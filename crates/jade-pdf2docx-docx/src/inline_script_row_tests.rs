//! 狭い段間をまたぐ大きな文字へ、索引数字や別段の添字を対応させない。
use super::*;

/// 4行で確認できる19ptの段間と、二つの独立した文字サイズを持つ所有IRを作る。
fn column_source(local_formula: bool) -> ParsedDocument {
    let mut parsed = source(2, &[]);
    parsed.page_count = 1;
    parsed.pages.truncate(1);
    parsed.text_elements.clear();
    let mut add = |text: &str, left: f32, right: f32, y: f32, size: f32| {
        parsed.text_elements.push(ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
            page: 0,
            text: text.into(),
            font_name: Some("Helvetica".into()),
            font_size: size,
            fill_color: None,
            baseline_y: Some(y),
            bounds: ParsedBounds {
                x0: left,
                x1: right,
                y0: y - size * 0.2,
                y1: y + size * 0.8,
            },
        });
    };
    for y in [720., 700., 680., 660.] {
        if local_formula && y == 700. {
            add("base", 50., 200., y, 9.);
            add("tail", 210., 296., y, 9.);
        } else {
            for index in 0..41 {
                let x = 50. + index as f32 * 6.;
                add("l", x, x + 6., y, 9.);
            }
        }
        for index in 0..39 {
            let x = 315. + index as f32 * 6.;
            add("r", x, x + 6., y, 9.);
        }
    }
    if local_formula {
        add("2", 201., 205., 704.5, 7.);
        add("H", 315., 325., 704.5, 12.);
    } else {
        for (index, text) in "entry..................................."
            .chars()
            .enumerate()
        {
            let x = 50. + index as f32 * 6.;
            add(&text.to_string(), x, x + 6., 690., 9.);
        }
        add("2", 294., 299., 690., 9.);
        add("H", 315., 325., 684.5, 12.);
    }
    parsed
}

/// 左の索引行の参照番号を、近くても右段の大きな見出しへ移さない。
#[test]
fn index_reference_does_not_attach_across_source_column_gutter() {
    let parsed = column_source(false);
    let pages = text_lines_by_page_from_pdf_text_elements(&parsed, &[]);
    let entry = pages[0]
        .lines
        .iter()
        .find(|line| line.text.contains("entry"))
        .unwrap();
    assert!(
        entry.text.ends_with('2'),
        "existing index reference must not attach across the source column gutter"
    );
}

/// 別段の大きな文字と同じ高さでも、左段の添字は左段の通常文字を基準に復元する。
#[test]
fn local_script_uses_its_own_column_font_scale() {
    let parsed = column_source(true);
    let pages = text_lines_by_page_from_pdf_text_elements(&parsed, &[]);
    let formula = pages[0]
        .lines
        .iter()
        .find(|line| line.text.contains("base"))
        .unwrap();
    assert!(
        formula.text.contains('2'),
        "the other column heading must not hide the local script's main font"
    );
}

/// 全幅の添字と同じ高さへ描かれたゼロ幅アクセントを、原本字形へ戻す。
#[test]
fn raised_combining_mark_keeps_its_math_row() {
    let mut parsed = column_source(false);
    parsed.text_elements.clear();
    for (text, left, right, y, size) in [
        ("12:", 79., 92., 700., 10.),
        ("NTT", 144., 168.35, 700., 12.),
        ("−1", 168.35, 179.3, 704.35, 8.4),
        ("(𝐀", 180., 195., 700., 12.),
        ("\u{302}", 193., 193., 702.9, 12.),
        (")", 200., 203., 700., 12.),
    ] {
        parsed.text_elements.push(ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
            page: 0,
            text: text.into(),
            font_name: Some("OwnedMath".into()),
            font_size: size,
            fill_color: None,
            baseline_y: Some(y),
            bounds: ParsedBounds {
                x0: left,
                x1: right,
                y0: y - size * 0.2,
                y1: y + size * 0.8,
            },
        });
    }
    let read = |parsed: &ParsedDocument| {
        let page = &text_lines_by_page_from_pdf_text_elements(parsed, &[])[0];
        page.lines
            .iter()
            .find(|line| line.text.contains("NTT"))
            .unwrap()
            .text
            .clone()
    };
    let formula = read(&parsed);
    assert!(
        formula.contains("−1") && formula.contains('\u{302}'),
        "{formula:?}"
    );

    parsed.text_elements[3].font_name = Some("AnotherFace".into());
    let formula = read(&parsed);
    assert!(!formula.contains('\u{302}'), "{formula:?}");
}

use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 段の平行移動・描画順・上付き下付きが変わっても、対応先と全文字を保つ。
    #[test]
    fn column_script_association_preserves_all_glyphs(
        x in -10_i32..=10, y in -50_i32..=20,
        formula in any::<bool>(), reverse in any::<bool>(), below in any::<bool>(),
        heading_size in 12_u8..=16,
    ) {
        let mut parsed = column_source(formula);
        for text in &mut parsed.text_elements {
            if formula && below && text.baseline_y == Some(704.5) {
                text.baseline_y = Some(695.5);
                text.bounds.y0 -= 9.;
                text.bounds.y1 -= 9.;
            }
            if text.text == "H" { text.font_size = f32::from(heading_size); }
            text.bounds.x0 += x as f32;
            text.bounds.x1 += x as f32;
            text.bounds.y0 += y as f32;
            text.bounds.y1 += y as f32;
            text.baseline_y = text.baseline_y.map(|b| b + y as f32);
        }
        if reverse { parsed.text_elements.reverse(); }
        let pages = text_lines_by_page_from_pdf_text_elements(&parsed, &[]);
        let owner = if formula { "base" } else { "entry" };
        let line = pages[0].lines.iter().find(|l| l.text.contains(owner)).unwrap();
        prop_assert!(line.text.contains('2'));
        let mut before = parsed.text_elements.iter().flat_map(|t| t.text.chars())
            .filter(|c| !c.is_whitespace()).collect::<Vec<_>>();
        let mut after = pages[0].lines.iter().flat_map(|l| l.text.chars())
            .filter(|c| !c.is_whitespace()).collect::<Vec<_>>();
        before.sort_unstable(); after.sort_unstable();
        prop_assert_eq!(before, after);
    }
}
