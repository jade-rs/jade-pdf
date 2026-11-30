//! 一致した原本fontの自然なascentから、本文の基線と行間を保持する回帰。
use super::*;
use proptest::prelude::*;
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

/// 試験側のSFNT directoryを使い、hhea・typo・Winを一致させてchecksumを更新する。
fn change_metrics(font: &mut ParsedEmbeddedFont, ascent: u16) {
    let face = ttf_parser::Face::parse(&font.bytes, 0).unwrap();
    let records = face
        .raw_face()
        .table_records
        .into_iter()
        .collect::<Vec<_>>();
    let at = |tag: &[u8; 4]| {
        records
            .iter()
            .find(|r| r.tag == ttf_parser::Tag::from_bytes(tag))
            .unwrap()
            .offset as usize
    };
    let (h, o, head) = (at(b"hhea"), at(b"OS/2"), at(b"head"));
    let descent = (i32::from(ascent) - 1000) as i16 as u16;
    for (offset, value) in [
        (h + 4, ascent),
        (h + 6, descent),
        (o + 68, ascent),
        (o + 70, descent),
        (o + 74, ascent),
        (o + 76, 1000 - ascent),
    ] {
        font.bytes[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
    }
    font.bytes[head + 8..head + 12].fill(0);
    let checksum = |bytes: &[u8]| {
        bytes.chunks(4).fold(0u32, |sum, chunk| {
            let mut word = [0; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            sum.wrapping_add(u32::from_be_bytes(word))
        })
    };
    for (index, record) in records.iter().enumerate() {
        let start = record.offset as usize;
        let end = start + record.length as usize;
        let sum = checksum(&font.bytes[start..end]);
        font.bytes[12 + index * 16 + 4..12 + index * 16 + 8].copy_from_slice(&sum.to_be_bytes());
    }
    let adjustment = 0xb1b0afbau32.wrapping_sub(checksum(&font.bytes));
    font.bytes[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    assert_eq!(checksum(&font.bytes), 0xb1b0afba);
}

/// 特定の0.8emを固定せず、確認済みの0.7/0.9em ascentから実際の余白を求める。
#[test]
fn different_consistent_source_ascents_determine_their_own_margins() {
    for (ascent, expected) in [(700, 1432), (900, 1384)] {
        let mut parsed = source();
        change_metrics(&mut parsed.embedded_fonts[0], ascent);
        let (xml, _) = output(&parsed);
        assert_eq!(xml.matches("w:lineRule=\"atLeast\"").count(), 4);
        assert!(xml.contains(&format!("<w:pgMar w:top=\"{expected}\"")));
        assert_eq!(xml.matches('日').count(), 8);
    }
}

/// 同じsection内で自然ascentの異なるfontを混在させず、全段落を従来配置に残す。
#[test]
fn mixed_font_ascents_do_not_share_a_guessed_margin() {
    let mut parsed = source();
    let mut other =
        source_grid_selection_tests::owned_character_font("OtherBodyBaseline", '日' as u16);
    change_metrics(&mut other, 700);
    parsed.embedded_fonts.push(other);
    for text in &mut parsed.text_elements[2..] {
        text.font_name = Some("OtherBodyBaseline".into());
    }
    let (xml, _) = output(&parsed);
    assert!(!xml.contains("w:lineRule=\"atLeast\""));
}

/// fontの自然ascent外へ出る実字形を、行高の推測でclipしない。
#[test]
fn glyph_outside_natural_font_line_keeps_fallback() {
    let mut parsed = source();
    change_metrics(&mut parsed.embedded_fonts[0], 600);
    let (xml, _) = output(&parsed);
    assert!(!xml.contains("w:lineRule=\"atLeast\""));
}

/// 回転・診断・同名font・混合sizeのいずれも、部分的な行高変更を認めない。
#[test]
fn unverified_document_contexts_keep_all_original_lines() {
    for case in 0..4 {
        let mut parsed = source();
        match case {
            0 => parsed.pages[1].rotation = 90,
            1 => parsed
                .quality
                .issues
                .push(jade_pdf2docx_parser::QualityIssue::UnsupportedCurvedPath { page: 1 }),
            2 => parsed.embedded_fonts.push(parsed.embedded_fonts[0].clone()),
            _ => {
                parsed.text_elements[2].font_size = 14.;
                parsed.text_elements[2].bounds.y1 += 2.;
            }
        }
        let (xml, _) = output(&parsed);
        assert!(!xml.contains("w:lineRule=\"atLeast\""), "case {case}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 座標と縮尺を独立に変えても、原本のbaseline・ascent・行間から同じ配置を得る。
    #[test]
    fn natural_baseline_plan_follows_source_translation_and_scale(scale in 1u16..5, dx in 20u16..60, dy in 50u16..100) {
        let s=f32::from(scale);let mut parsed=source();
        for page in &mut parsed.pages {page.width=1000.;page.height=1000.;}
        for text in &mut parsed.text_elements {
            text.bounds.x0=text.bounds.x0*s+f32::from(dx);text.bounds.x1=text.bounds.x1*s+f32::from(dx);
            text.bounds.y0=text.bounds.y0*s+f32::from(dy);text.bounds.y1=text.bounds.y1*s+f32::from(dy);
            text.baseline_y=text.baseline_y.map(|v|v*s+f32::from(dy));text.font_size*=s;
        }
        let before=parsed.clone();let (xml,_)=output(&parsed);
        let top=((1000.-(120.*f64::from(scale)+f64::from(dy))-9.6*f64::from(scale))*20.).round() as i32;
        let expected_margin=format!("<w:pgMar w:top=\"{top}\"");
        prop_assert!(xml.contains(&expected_margin));
        prop_assert_eq!(xml.matches("w:lineRule=\"atLeast\"").count(),4);
        prop_assert_eq!(xml.matches(&format!("w:before=\"{}\"",560*scale)).count(),2);
        prop_assert_eq!(xml.matches('日').count(),8);prop_assert_eq!(parsed,before);
    }
}
