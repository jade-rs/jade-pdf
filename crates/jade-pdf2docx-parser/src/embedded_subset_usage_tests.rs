//! 未使用の空字形を持つsubsetと、原本で必要な字形の欠落を区別する。
use super::*;
use proptest::prelude::*;

#[allow(dead_code)]
#[path = "../tests/support/page_attribute_pdf.rs"]
mod page_attribute_pdf;

/// 必要なASCII字形だけに輪郭があり、未使用の別文字もcmapに残る所有fontを作る。
fn font(required: u16, stale: u16, fs_type: u16, shaping: bool) -> Vec<u8> {
    let mut entries = [(required, 1u16), (stale, 2u16)];
    entries.sort_unstable();
    let mut sub = Vec::new();
    for value in [4u16, 40, 0, 6, 4, 1, 2] {
        sub.extend_from_slice(&value.to_be_bytes());
    }
    for value in [
        entries[0].0,
        entries[1].0,
        0xffff,
        0,
        entries[0].0,
        entries[1].0,
        0xffff,
        entries[0].1.wrapping_sub(entries[0].0),
        entries[1].1.wrapping_sub(entries[1].0),
        1,
        0,
        0,
        0,
    ] {
        sub.extend_from_slice(&value.to_be_bytes());
    }
    let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 1, 0, 0, 0, 12];
    cmap.extend(sub);
    let mut os2 = vec![0; 10];
    os2[8..10].copy_from_slice(&fs_type.to_be_bytes());
    let mut head = vec![0; 54];
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    let tables = [
        (*b"OS/2", os2),
        (*b"cmap", cmap),
        (*b"glyf", vec![0; 10]),
        (*b"head", head),
        (*b"loca", vec![0, 0, 0, 0, 0, 5, 0, 5]),
        (*b"maxp", vec![0, 1, 0, 0, 0, 3]),
    ];
    let mut tables = tables.to_vec();
    if shaping {
        tables.push((*b"GSUB", vec![0; 10]));
    }
    let mut bytes = vec![0; 12 + tables.len() * 16];
    bytes[..4].copy_from_slice(&[0, 1, 0, 0]);
    bytes[4..6].copy_from_slice(&(tables.len() as u16).to_be_bytes());
    for (index, (tag, data)) in tables.iter().enumerate() {
        while bytes.len() % 4 != 0 {
            bytes.push(0);
        }
        let start = 12 + index * 16;
        let offset = bytes.len() as u32;
        bytes[start..start + 4].copy_from_slice(tag);
        bytes[start + 8..start + 12].copy_from_slice(&offset.to_be_bytes());
        bytes[start + 12..start + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
        bytes.extend(data);
    }
    bytes
}

/// 一つの明示WinAnsi・非記号TrueType resourceだけを同じdescriptorへ結び付ける。
fn source(extra: &str) -> Vec<u8> {
    format!(
        "1 0 obj << /Type /FontDescriptor /FontName /ABCDEF+Owned /Flags 32 /FontFile2 3 0 R >> endobj\n\
         2 0 obj << /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+Owned /FontDescriptor 1 0 R /Encoding /WinAnsiEncoding /ToUnicode 4 0 R /FirstChar 32 /LastChar 126 {extra} >> endobj\n"
    )
    .into_bytes()
}

/// 明示ToUnicodeの全対応を渡し、再利用するfont programは変更せず比較する。
fn embedded(source: &[u8], bytes: &[u8], mappings: &[(u16, u16)]) -> Vec<ParsedEmbeddedFont> {
    let entries: String = mappings
        .iter()
        .map(|(code, unicode)| format!("<{code:02X}> <{unicode:04X}>\n"))
        .collect();
    let raw = format!(
        "1 begincodespacerange <00> <FF> endcodespacerange\n{} beginbfchar\n{entries}endbfchar",
        mappings.len()
    );
    let mapping = crate::text::parse_tounicode_body(&DecodeBudget::default(), raw.as_bytes());
    build(
        &DecodeBudget::default(),
        source,
        |_| Some(bytes.to_vec()),
        |_| mapping.clone(),
    )
}

/// 原本の明示対応に必要なAは存在し、未使用のBだけが空なら元bytesをそのまま使う。
#[test]
fn unused_missing_outline_does_not_discard_verified_source_subset() {
    let bytes = font(65, 66, 8, false);
    assert!(!crate::font_validation::subset_unicode_cmap_is_complete(
        &bytes
    ));
    let fonts = embedded(&source(""), &bytes, &[(65, 65)]);
    assert_eq!(fonts.len(), 1);
    assert_eq!(
        fonts[0].bytes, bytes,
        "do not rewrite or subset the source font"
    );
}

/// 原本で必要な文字の欠落や、cmapにないUnicodeを未使用と読み替えない。
#[test]
fn every_declared_source_character_must_have_its_own_outline() {
    let bytes = font(65, 66, 8, false);
    for mappings in [vec![(66, 66)], vec![(65, 65), (66, 66)], vec![(67, 67)]] {
        assert!(embedded(&source(""), &bytes, &mappings).is_empty());
    }
}

/// 明示WinAnsiとToUnicodeの矛盾・独自encoding・記号font・共有descriptorは補完しない。
#[test]
fn ambiguous_source_mapping_does_not_enable_subset_reuse() {
    let bytes = font(65, 66, 8, false);
    assert!(embedded(&source(""), &bytes, &[(66, 65)]).is_empty());
    for (from, to) in [
        ("/Flags 32", "/Flags 4"),
        ("/WinAnsiEncoding", "/MacRomanEncoding"),
        ("/WinAnsiEncoding", "<< /BaseEncoding /WinAnsiEncoding >>"),
        ("/ToUnicode 4 0 R", "/ToUnicode null"),
        ("/ToUnicode 4 0 R", "/ToUnicode 4 1 R"),
        ("/Subtype /TrueType", "/Subtype /Type1"),
    ] {
        let text = String::from_utf8(source("")).unwrap().replace(from, to);
        assert!(embedded(text.as_bytes(), &bytes, &[(65, 65)]).is_empty());
    }
    assert!(embedded(&source("/Encoding /WinAnsiEncoding"), &bytes, &[(65, 65)]).is_empty());
    let mut shared = source("");
    shared.extend_from_slice(b"5 0 obj << /Type /Font /FontDescriptor 1 0 R >> endobj");
    assert!(embedded(&shared, &bytes, &[(65, 65)]).is_empty());
}

/// 権利の制限と、対応表外の字形を選び得るshaping tableは新経路でも除外する。
#[test]
fn subset_usage_keeps_permission_and_shaping_guards() {
    for fs_type in [2, 4, 0x200, 0x208] {
        assert!(embedded(&source(""), &font(65, 66, fs_type, false), &[(65, 65)]).is_empty());
    }
    assert!(embedded(&source(""), &font(65, 66, 8, true), &[(65, 65)]).is_empty());
}

/// WinAnsiの字形選択はToUnicodeのcodespaceに依存せず、既存の文字lookup自体は変えない。
#[test]
fn identity_ascii_font_proof_does_not_rewrite_tounicode_lookup() {
    let bytes = font(65, 66, 8, false);
    let mapping = crate::text::parse_tounicode_body(
        &DecodeBudget::default(),
        b"1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfchar <41> <0041> endbfchar",
    );
    assert_eq!(mapping.lookup_byte(65), None);
    let fonts = build(
        &DecodeBudget::default(),
        &source(""),
        |_| Some(bytes.clone()),
        |_| mapping.clone(),
    );
    assert_eq!(fonts.len(), 1);
    assert_eq!(fonts[0].bytes, bytes);
    assert_eq!(mapping.lookup_byte(65), None);
}

/// 不整合codespaceでも、別文字・複数文字・二byte keyの宣言をASCII一致とみなさない。
#[test]
fn raw_font_proof_rejects_nonidentity_or_nonbyte_declarations() {
    let bytes = font(65, 66, 8, false);
    for entry in [
        "<41> <0042>",
        "<41> <00410041>",
        "<0041> <0041>",
        "<01> <0001>",
    ] {
        let raw = format!(
            "1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfchar {entry} endbfchar"
        );
        let mapping = crate::text::parse_tounicode_body(&DecodeBudget::default(), raw.as_bytes());
        assert!(
            build(
                &DecodeBudget::default(),
                &source(""),
                |_| Some(bytes.clone()),
                |_| mapping.clone(),
            )
            .is_empty(),
            "{entry}"
        );
    }
}

/// 正式なメモリ内PDFで、ToUnicodeの宣言と実際に描いた文字を独立に指定する。
fn parsed_usage(required: u16, drawn: u16) -> crate::ParsedDocument {
    parsed_usage_with_fallback(required, drawn, required + 1, None)
}

fn parsed_usage_with_fallback(
    required: u16,
    drawn: u16,
    stale: u16,
    fallback: Option<u16>,
) -> crate::ParsedDocument {
    let program = font(required, stale, 8, false);
    let widths = ["500"; 224].join(" ");
    let mapping = format!(
        "1 begincodespacerange <00> <FF> endcodespacerange 1 beginbfchar <{required:02X}> <{required:04X}> endbfchar"
    );
    let mut content = format!("BT /F0 10 Tf 20 100 Td <{drawn:02X}> Tj ET");
    if let Some(code) = fallback {
        content.push_str(&format!(" BT /F1 10 Tf 20 80 Td <{code:02X}> Tj ET"));
    }
    let mut bytes = page_attribute_pdf::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F0 5 0 R /F1 9 0 R >> >> >>".into(),
        page_attribute_pdf::stream(&content),
        format!("<< /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+Owned /FontDescriptor 6 0 R /Encoding /WinAnsiEncoding /ToUnicode 8 0 R /FirstChar 32 /LastChar 255 /Widths [{widths}] >>"),
        "<< /Type /FontDescriptor /FontName /ABCDEF+Owned /Flags 32 /FontFile2 7 0 R /Ascent 800 /Descent -200 /FontBBox [0 0 1000 1000] >>".into(),
        page_attribute_pdf::stream(&"0".repeat(program.len())),
        page_attribute_pdf::stream(&mapping),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /WinAnsiEncoding >>".into(),
    ]);
    // 同長の所有programへ置き換え、既存writerが計算したxrefとLengthを維持する。
    let marker = format!("7 0 obj\n<< /Length {} >>\nstream\n", program.len());
    let start = bytes
        .windows(marker.len())
        .position(|v| v == marker.as_bytes())
        .unwrap()
        + marker.len();
    bytes[start..start + program.len()].copy_from_slice(&program);
    crate::parse_pdf_bytes("owned-subset-source-usage.pdf", &bytes).unwrap()
}

/// 宣言も実使用もAなら、公開parserでも変更していない原本programを再利用する。
#[test]
fn public_parser_reuses_the_subset_when_actual_text_is_covered() {
    let parsed = parsed_usage(65, 65);
    assert!(parsed.text_elements.iter().any(|t| t.text.contains('A')));
    assert_eq!(parsed.embedded_fonts.len(), 1);
    assert_eq!(parsed.embedded_fonts[0].bytes, font(65, 66, 8, false));
}

/// 未宣言のBを実際に描く場合、その空字形を「未使用」としてWordへ渡さない。
#[test]
fn public_parser_checks_actual_text_not_only_declared_subset_mapping() {
    let parsed = parsed_usage(65, 66);
    assert!(parsed.text_elements.iter().any(|t| t.text.contains('B')));
    assert!(parsed.embedded_fonts.is_empty());
}

#[test]
fn incomplete_subset_cannot_hide_a_character_drawn_with_another_font() {
    // WinAnsi 0xB5 is U+00B5, which remains in the subset's cmap with an
    // empty outline. DOCX font fallback can choose that outline.
    let parsed = parsed_usage_with_fallback(65, 65, 0xB5, Some(0xB5));
    assert!(
        parsed
            .text_elements
            .iter()
            .any(|text| text.text.contains('µ'))
    );
    assert!(parsed.embedded_fonts.is_empty());

    // An unused mapping must still allow the byte-exact original program
    // when a different character relies on fallback.
    let parsed = parsed_usage_with_fallback(65, 65, 66, Some(0xB5));
    assert_eq!(parsed.embedded_fonts.len(), 1);
    assert_eq!(parsed.embedded_fonts[0].bytes, font(65, 66, 8, false));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 必要文字の位置に依存せず、未使用の空字形だけを無視して元programを保つ。
    #[test]
    fn source_ascii_coverage_preserves_original_font_bytes(code in 33u16..125) {
        let bytes = font(code, code + 1, 8, false);
        let fonts = embedded(&source(""), &bytes, &[(code, code)]);
        prop_assert_eq!(fonts.len(), 1);
        prop_assert_eq!(&fonts[0].bytes, &bytes);
        prop_assert!(embedded(&source(""), &bytes, &[(code + 1, code + 1)]).is_empty());
    }

    /// 任意の印字ASCIIでも、宣言外で実際に使った空字形だけを含むfontは公開しない。
    #[test]
    fn actual_drawn_ascii_cannot_be_hidden_as_an_unused_mapping(code in 33u16..125) {
        let covered = parsed_usage(code, code);
        prop_assert_eq!(covered.embedded_fonts.len(), 1);
        let missing = parsed_usage(code, code + 1);
        prop_assert!(!missing.text_elements.is_empty());
        prop_assert!(missing.embedded_fonts.is_empty());
    }
}
