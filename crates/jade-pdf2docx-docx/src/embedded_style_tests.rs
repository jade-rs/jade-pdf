//! 埋め込みfont内部のstyleと権利をDOCXまで伝播する回帰。
use super::*;
use std::io::{Cursor, Read};

/// styleだけを検証する所有SFNTを作る。描画用fontの代替には使わない。
pub(super) fn metadata_font(selection: u16, permission: u16) -> Vec<u8> {
    let mut bytes = vec![0u8; 176];
    bytes[..4].copy_from_slice(b"OTTO");
    bytes[4..6].copy_from_slice(&2u16.to_be_bytes());
    for (index, (tag, offset, length)) in [(b"head", 44u32, 54u32), (b"OS/2", 98, 78)]
        .into_iter()
        .enumerate()
    {
        let entry = 12 + index * 16;
        bytes[entry..entry + 4].copy_from_slice(tag);
        bytes[entry + 8..entry + 12].copy_from_slice(&offset.to_be_bytes());
        bytes[entry + 12..entry + 16].copy_from_slice(&length.to_be_bytes());
    }
    bytes[44..48].copy_from_slice(&0x00010000u32.to_be_bytes());
    bytes[56..60].copy_from_slice(&0x5f0f3cf5u32.to_be_bytes());
    bytes[106..108].copy_from_slice(&permission.to_be_bytes());
    bytes[160..162].copy_from_slice(&selection.to_be_bytes());
    bytes
}

/// 単一の埋め込みfaceを本文に選択したDOCXを作る。
fn package(selection: u16, permission: u16, name: &str) -> Vec<u8> {
    let mut parsed = jade_pdf2docx_parser::parse_pdf_bytes(
        "owned-style.pdf",
        b"%PDF-1.4\n1 0 obj << /Type /Page /MediaBox [0 0 200 200] >> endobj\n",
    )
    .unwrap();
    parsed.text_elements = vec![ParsedTextElement {
        horizontal_scale: None,
        underline: None,
        source_background: None,
        fill_stroke_width: None,
        font_weight: None,
        baseline_y: Some(100.),
        page: 0,
        bounds: ParsedBounds {
            x0: 20.,
            y0: 100.,
            x1: 60.,
            y1: 110.,
        },
        font_size: 10.,
        font_name: Some(name.into()),
        fill_color: None,
        text: "test".into(),
    }];
    parsed.embedded_fonts = vec![ParsedEmbeddedFont {
        font_name: name.into(),
        bytes: metadata_font(selection, permission),
    }];
    let docx = build_structured_docx_from_parsed(&parsed, &None, &[]).unwrap();
    pack_docx_to_bytes(docx, &parsed.embedded_fonts).unwrap()
}

/// DOCX内の指定XMLを読む。
fn xml(bytes: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 名前にstyleを含まないfaceでも、runと埋め込みslotを一致させる。
#[test]
fn embedded_style_uses_intrinsic_attributes_in_runs_and_font_table() {
    for (selection, bold, italic, slot) in [
        (32, true, false, "embedBold"),
        (1, false, true, "embedItalic"),
        (33, true, true, "embedBoldItalic"),
        (64, false, false, "embedRegular"),
    ] {
        let bytes = package(selection, 0, "JadeT1-hash");
        let document = xml(&bytes, "word/document.xml");
        assert_eq!(document.contains("<w:b />"), bold, "{document}");
        assert_eq!(document.contains("<w:i />"), italic, "{document}");
        assert!(xml(&bytes, "word/fontTable.xml").contains(&format!("<w:{slot} ")));
    }
}

/// ランダムな識別名の部分文字列をstyleの根拠にしない。
#[test]
fn embedded_style_ignores_bold_italic_substrings_in_derived_name() {
    let bytes = package(64, 0, "JadeT1-BOLDITALIC-hash");
    let document = xml(&bytes, "word/document.xml");
    assert!(!document.contains("<w:b />"), "{document}");
    assert!(!document.contains("<w:i />"), "{document}");
}

/// 全glyphを保つno-subsetting faceにsubsetted=trueを宣言しない。
#[test]
fn embedded_style_preserves_no_subsetting_permission() {
    let bytes = package(64, 0x100, "JadeT1-full");
    assert!(xml(&bytes, "word/fontTable.xml").contains("w:subsetted=\"false\""));
}

/// OS/2がないfaceではheadのstyleを使い、壊れたdirectoryを拒否する。
#[test]
fn embedded_style_reads_head_fallback_and_rejects_invalid_offsets() {
    let mut bytes = metadata_font(0, 0);
    bytes[28..32].copy_from_slice(b"name");
    bytes[88..90].copy_from_slice(&3u16.to_be_bytes());
    let face = embedded_face::Face::read(&bytes).unwrap();
    assert!(face.bold && face.italic);
    for offset in [0u32, 12, 43, 175, u32::MAX] {
        let mut corrupt = bytes.clone();
        corrupt[20..24].copy_from_slice(&offset.to_be_bytes());
        assert!(embedded_face::Face::read(&corrupt).is_none());
    }
}

proptest::proptest! {
    /// 任意のstyle/rightsビットでも、既知の各属性だけを独立に伝える。
    #[test]
    fn embedded_style_flags_are_independent(selection in proptest::prelude::any::<u16>(), rights in proptest::prelude::any::<u16>()) {
        let mut bytes = metadata_font(selection, rights);
        bytes[98..100].copy_from_slice(&4u16.to_be_bytes());
        let face = embedded_face::Face::read(&bytes).unwrap();
        proptest::prop_assert_eq!(face.bold, selection & 32 != 0);
        proptest::prop_assert_eq!(face.italic, selection & 513 != 0);
        proptest::prop_assert_eq!(face.no_subsetting, rights & 256 != 0);
    }

    /// 切断・任意データのmetadata検査はpanicせず、借用範囲の外を読まない。
    #[test]
    fn embedded_style_arbitrary_metadata_is_bounded(bytes in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..1024)) {
        let _ = embedded_face::Face::read(&bytes);
        let original = metadata_font(33, 256);
        for end in 0..original.len() {
            proptest::prop_assert!(embedded_face::Face::read(&original[..end]).is_none());
        }
    }
}

/// fontTableから埋め込まれたfamilyだけを定義順に読む。
fn embedded_names(bytes: &[u8]) -> Vec<String> {
    xml(bytes, "word/fontTable.xml")
        .split(r#"<w:font w:name=""#)
        .skip(1)
        .filter(|part| part.split("</w:font>").next().unwrap().contains("<w:embed"))
        .map(|part| part.split('"').next().unwrap().to_owned())
        .collect()
}

/// 同名でも異なるフォント本体は、別の文書を開いた場合に同じ別名を共有しない。
#[test]
fn word_source_alias_includes_the_embedded_program_identity() {
    let source = "ABCDEE+An Embedded Source Font With A Long Name";
    let italic = embedded_names(&package(1, 0x100, source));
    let regular = embedded_names(&package(64, 0x100, source));
    assert_eq!(italic.len(), 1);
    assert_eq!(regular.len(), 1);
    assert_ne!(italic, regular);
}

/// Wordの31文字上限を超える選択だけに別名を使い、各part・face・元の文字列を保持する。
#[test]
fn overlong_source_fonts_receive_distinct_word_aliases() {
    use docx_rs::{Docx, Header, Paragraph, Run, RunFonts};
    let long = "ABCDEE+Source Family With A Long & Shared Prefix";
    let other = "ABCDEE+Source Family With A Long & Shared Variant";
    let long_utf16 = "𐐀".repeat(16);
    let unused = "ABCDEE+Unused Font Only Mentioned In Ordinary Text";
    let fonts: Vec<_> = [long, other, long_utf16.as_str(), unused]
        .into_iter()
        .enumerate()
        .map(|(index, font_name)| ParsedEmbeddedFont {
            font_name: font_name.into(),
            bytes: metadata_font(if index == 0 { 1 } else { 64 }, 0x100),
        })
        .collect();
    let make = |occupied: Option<&str>| {
        let mut paragraph = Paragraph::new()
            .add_run(Run::new().add_text(format!("{long} and {unused}")))
            .add_run(
                Run::new()
                    .fonts(
                        RunFonts::new()
                            .ascii(long)
                            .hi_ansi(long)
                            .east_asia(long)
                            .cs(long),
                    )
                    .italic()
                    .add_text("first"),
            )
            .add_run(
                Run::new()
                    .fonts(RunFonts::new().ascii(other))
                    .add_text("second"),
            );
        if let Some(name) = occupied {
            paragraph = paragraph.add_run(
                Run::new()
                    .fonts(RunFonts::new().ascii(name))
                    .add_text("reserved"),
            );
        }
        Docx::new().add_paragraph(paragraph).header(
            Header::new().add_paragraph(
                Paragraph::new().add_run(
                    Run::new()
                        .fonts(RunFonts::new().ascii(long_utf16.as_str()))
                        .add_text("header"),
                ),
            ),
        )
    };
    let initial = pack_docx_to_bytes(make(None), &fonts).unwrap();
    let aliases = embedded_names(&initial);
    assert_eq!(aliases.len(), 3, "{aliases:?}");
    assert!(aliases.iter().all(|name| name.encode_utf16().count() <= 31));
    assert_ne!(aliases[0], aliases[1]);

    let collision = aliases[0].to_ascii_uppercase();
    let bytes = pack_docx_to_bytes(make(Some(&collision)), &fonts).unwrap();
    assert_eq!(
        bytes,
        pack_docx_to_bytes(make(Some(&collision)), &fonts).unwrap()
    );
    let mut duplicate = fonts.clone();
    duplicate.push(ParsedEmbeddedFont {
        font_name: long.into(),
        bytes: metadata_font(64, 0),
    });
    assert_eq!(
        bytes,
        pack_docx_to_bytes(make(Some(&collision)), &duplicate).unwrap()
    );
    let renamed = embedded_names(&bytes);
    assert!(!renamed[0].eq_ignore_ascii_case(&collision));
    assert_eq!(&renamed[1..], &aliases[1..]);
    let body = xml(&bytes, "word/document.xml");
    for key in ["ascii", "hAnsi", "eastAsia", "cs"] {
        assert!(body.contains(&format!("w:{key}=\"{}\"", renamed[0])));
    }
    assert!(body.contains(&format!("w:ascii=\"{collision}\"")));
    assert!(body.contains("Shared Prefix and ABCDEE+Unused Font"));
    assert!(xml(&bytes, "word/header1.xml").contains(&renamed[2]));
    let table = xml(&bytes, "word/fontTable.xml");
    assert!(table.contains("embedItalic"));
    assert_eq!(table.matches(r#"w:subsetted="false""#).count(), 3);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut file = crate::package::pack_docx_to_file(make(Some(&collision)), &fonts).unwrap();
        let mut file_bytes = Vec::new();
        file.read_to_end(&mut file_bytes).unwrap();
        assert_eq!(file_bytes, bytes);
    }
}
