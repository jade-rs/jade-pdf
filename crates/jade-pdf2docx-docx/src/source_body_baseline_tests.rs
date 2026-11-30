//! 一致した原本fontの自然なascentから、本文の基線と行間を保持する回帰。
use super::*;
use std::io::{Cursor, Read};

/// 二ページに二行ずつ、同じ寸法と確認済みbaselineを持つ所有本文を作る。
fn source() -> ParsedDocument {
    let mut parsed = source_grid_selection_tests::source();
    parsed.graphics.clear();
    parsed.text_elements.clear();
    parsed.page_count = 2;
    parsed.pages = (0..2)
        .map(|page_number| ParsedPage {
            page_number,
            width: 200.,
            height: 200.,
            rotation: 0,
        })
        .collect();
    parsed.embedded_fonts = vec![source_grid_selection_tests::owned_character_font(
        "OwnedBodyBaseline",
        '日' as u16,
    )];
    for page in 0..2 {
        for baseline in [120., 80.] {
            parsed.text_elements.push(ParsedTextElement {
                page,
                text: "日日".into(),
                font_size: 12.,
                font_name: Some("OwnedBodyBaseline".into()),
                baseline_y: Some(baseline),
                bounds: ParsedBounds {
                    x0: 20.,
                    x1: 44.,
                    y0: baseline,
                    y1: baseline + 12.,
                },
                fill_color: Some("123456".into()),
                font_weight: Some(400),
                fill_stroke_width: None,
                source_background: None,
            });
        }
    }
    parsed
}

/// 本文builderと実際の梱包を通して、Word本文とfont定義を読む。
fn output(parsed: &ParsedDocument) -> (String, String) {
    let docx = build_structured_docx_from_parsed(parsed, &None, &[]).unwrap();
    let bytes = package::pack_docx_to_bytes(docx, &parsed.embedded_fonts).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut document = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut document)
        .unwrap();
    let mut fonts = String::new();
    zip.by_name("word/fontTable.xml")
        .unwrap()
        .read_to_string(&mut fonts)
        .unwrap();
    (document, fonts)
}

/// 原本baseline120ptとascent9.6ptから上余白70.4ptを求め、40ptの行間を保つ。
#[test]
fn verified_uniform_body_uses_natural_font_line_and_source_baseline() {
    let parsed = source();
    let before = parsed.clone();
    let (xml, fonts) = output(&parsed);
    assert_eq!(xml.matches("w:lineRule=\"atLeast\"").count(), 4);
    assert!(xml.contains("<w:pgMar w:top=\"1408\""));
    assert_eq!(xml.matches("w:before=\"560\"").count(), 2);
    assert_eq!(xml.matches('日').count(), 8);
    assert_eq!(xml.matches("<w:sz w:val=\"24\"").count(), 8);
    assert!(fonts.contains("OwnedBodyBaseline"));
    assert!(!fonts.contains("JadeLineMetrics-"));
    assert!(!xml.contains("w:position"));
    assert_eq!(parsed, before);
}

/// 一行でも元baselineが不明なら、文書を部分的に自然行高へ変えない。
#[test]
fn one_unknown_baseline_keeps_all_original_paragraphs() {
    let mut parsed = source();
    parsed.text_elements[2].baseline_y = None;
    let (xml, _) = output(&parsed);
    assert!(!xml.contains("w:lineRule=\"atLeast\""));
    assert!(xml.contains("<w:pgMar w:top=\"1360\""));
}

/// fontのlineGapを持つ制御例には、検証していない自然行高を適用しない。
#[test]
fn nonzero_font_line_gap_keeps_the_existing_layout() {
    let mut parsed = source();
    let font = &mut parsed.embedded_fonts[0];
    let face = ttf_parser::Face::parse(&font.bytes, 0).unwrap();
    let at = face
        .raw_face()
        .table_records
        .into_iter()
        .find(|record| record.tag == ttf_parser::Tag::from_bytes(b"hhea"))
        .unwrap()
        .offset as usize;
    font.bytes[at + 8..at + 10].copy_from_slice(&200u16.to_be_bytes());
    let (xml, _) = output(&parsed);
    assert!(!xml.contains("w:lineRule=\"atLeast\""));
}

/// ページごとに先頭基線が異なるとき、共有section余白で位置を推測しない。
#[test]
fn distinct_page_origins_keep_the_existing_shared_section() {
    let mut parsed = source();
    for text in &mut parsed.text_elements[2..] {
        text.bounds.y0 -= 10.;
        text.bounds.y1 -= 10.;
        text.baseline_y = text.baseline_y.map(|y| y - 10.);
    }
    let (xml, _) = output(&parsed);
    assert!(!xml.contains("w:lineRule=\"atLeast\""));
}

/// 元の文字背後のpaintがある文書では、行boxの変更で背景範囲を変えない。
#[test]
fn source_text_background_keeps_the_existing_line_box() {
    let mut parsed = source();
    parsed.text_elements[0].source_background = Some(jade_pdf2docx_parser::ParsedTextBackground {
        bounds: parsed.text_elements[0].bounds,
        rgb: [240, 240, 0],
    });
    let (xml, _) = output(&parsed);
    assert!(!xml.contains("w:lineRule=\"atLeast\""));
}

/// 一行幅に収まらない字列を自然行高へ変え、未検証の折り返しを増やさない。
#[test]
fn glyph_sequence_that_would_wrap_keeps_the_existing_line_box() {
    let mut parsed = source();
    parsed.text_elements[1].text = "日".repeat(200);
    let (xml, _) = output(&parsed);
    assert!(!xml.contains("w:lineRule=\"atLeast\""));
}
