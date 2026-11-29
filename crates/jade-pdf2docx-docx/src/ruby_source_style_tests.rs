//! 読みの書式を本文と独立に検証する。所有SFNTは属性検査専用で、描画の根拠にはしない。
use super::super::*;
use std::io::{Cursor, Read};

/// 本文の間に読みを描いた中間表現を梱包し、読み部分のXMLだけを返す。
fn reading_xml(selection: Option<u16>, weight: u16, stroke: Option<f32>) -> String {
    let mut parsed = jade_pdf2docx_parser::parse_pdf_bytes(
        "owned-ruby-style.pdf",
        b"%PDF-1.4\n1 0 obj << /Type /Page /MediaBox [0 0 200 200] >> endobj\n",
    )
    .unwrap();
    parsed.text_elements = [
        ("前", 30., 42., 100., 12., "ABCDEF+OwnedGothic"),
        ("漢字", 42., 66., 100., 12., "ABCDEF+OwnedGothic"),
        ("かんじ", 45., 63., 111., 6., "GHIJKL+OwnedGothic"),
        ("後", 66., 78., 100., 12., "ABCDEF+OwnedGothic"),
    ]
    .into_iter()
    .map(|(text, x0, x1, y, font_size, name)| ParsedTextElement {
        source_background: None,
        fill_stroke_width: (font_size == 6.).then_some(stroke).flatten(),
        font_weight: Some(weight),
        baseline_y: Some(y),
        page: 0,
        bounds: ParsedBounds {
            x0,
            x1,
            y0: y,
            y1: y + font_size,
        },
        font_size,
        font_name: Some(name.into()),
        fill_color: Some("123456".into()),
        text: text.into(),
    })
    .collect();
    if let Some(selection) = selection {
        parsed.embedded_fonts = ["ABCDEF+OwnedGothic", "GHIJKL+OwnedGothic"]
            .into_iter()
            .map(|name| ParsedEmbeddedFont {
                font_name: name.into(),
                bytes: embedded_style_tests::metadata_font(selection, 0),
            })
            .collect();
    }
    let docx = build_structured_docx_from_parsed(&parsed, &None, &[]).unwrap();
    let bytes = pack_docx_to_bytes(docx, &parsed.embedded_fonts).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    let (_, ruby) = xml
        .split_once("<w:rt>")
        .expect("owned geometry must produce ruby");
    let (reading, _) = ruby.split_once("</w:rt>").unwrap();
    assert!(reading.contains(">かんじ<"), "{reading}");
    assert!(reading.contains("w:color w:val=\"123456\""), "{reading}");
    assert!(reading.contains("w:sz w:val=\"12\""), "{reading}");
    reading.to_owned()
}

/// 同族でも異なるsubsetの読みは、自分の埋め込みfontと内部faceを選ぶ。
#[test]
fn reading_keeps_embedded_subset_and_intrinsic_face() {
    for (selection, bold, italic) in [
        (64, false, false),
        (32, true, false),
        (1, false, true),
        (33, true, true),
    ] {
        let xml = reading_xml(Some(selection), if bold { 400 } else { 900 }, None);
        assert!(xml.contains("w:eastAsia=\"GHIJKL+OwnedGothic\""), "{xml}");
        assert!(!xml.contains("ABCDEF+OwnedGothic"), "{xml}");
        assert_eq!(xml.contains("<w:b />"), bold, "{xml}");
        assert_eq!(xml.contains("<w:i />"), italic, "{xml}");
        assert_eq!(xml.contains("<w:b w:val=\"false\""), !bold, "{xml}");
    }
}

/// fontが埋め込まれなくても、確認済みdescriptor weightを読みへ渡す。
#[test]
fn reading_keeps_descriptor_weight_with_fallback_font() {
    for weight in [400, 700] {
        let xml = reading_xml(None, weight, None);
        assert_eq!(xml.contains("<w:b />"), weight >= 700, "{xml}");
        assert!(!xml.contains("GHIJKL+OwnedGothic"), "{xml}");
    }
}

/// 同色Tr2の確認済み線幅だけを太字へ写し、極細線から強調を発明しない。
#[test]
fn reading_keeps_verified_fill_stroke_emphasis() {
    for (width, bold) in [(0.12, true), (0.001, false)] {
        let xml = reading_xml(Some(64), 400, Some(width));
        assert_eq!(xml.contains("<w:b />"), bold, "{xml}");
    }
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(32))]
    /// 読みでも埋め込みfaceを任意の反対weightで上書きしない。
    #[test]
    fn reading_face_precedes_any_descriptor_weight(bold in proptest::prelude::any::<bool>(), weight in 1u16..=1000) {
        let xml = reading_xml(Some(if bold {32} else {64}), weight, None);
        proptest::prop_assert_eq!(xml.contains("<w:b />"), bold);
        proptest::prop_assert_eq!(xml.contains("<w:b w:val=\"false\""), !bold);
        proptest::prop_assert!(xml.contains("w:eastAsia=\"GHIJKL+OwnedGothic\""));
    }
}
