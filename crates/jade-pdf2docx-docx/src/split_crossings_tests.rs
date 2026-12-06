//! 上の段の区切りをまたぐ行が下の部分にだけあるページを、その上で分けて段に組む回帰。
use super::*;

fn line(text: &str, x0: f32, x1: f32, y: f32) -> StructuredTextLine {
    StructuredTextLine {
        text: text.into(),
        top_y: y,
        left_x: x0,
        right_x: x1,
        alignment: ParagraphAlignment::Left,
        runs: vec![StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_size: 8.,
                ..Default::default()
            },
        }],
        tab_baseline: None,
        algorithm_marker_baseline: None,
        split_from_row: false,
    }
}

/// 上の囲みの列の溝（x=200）は下の段の囲み（60〜280）だけがまたぎ、下の段の溝（x=300）は
/// 上の右の囲み（220〜380）がまたぐ（官報 1109 などの決算公告の囲みの並び）。上の段を x=200
/// で分け、下の段を上の段の下に分ける。
#[test]
fn notice_grid_is_split_above_a_differently_divided_bottom_row() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.pages[0].width = 600.;
    parsed.pages[0].height = 800.;
    parsed.text_elements.clear();
    parsed.graphics.clear();
    let mut lines = Vec::new();
    for y in [700., 680., 660., 640.] {
        lines.push(line("上の左の囲み", 60., 180., y));
        lines.push(line("上の右の囲み", 220., 380., y));
    }
    for y in [300., 280.] {
        lines.push(line("下の左の広い囲み", 60., 280., y));
        lines.push(line("下の右の囲み", 320., 380., y));
    }
    let page = StructuredTextPage {
        page: 0,
        lines,
        column_rule_x: None,
        band_split_lines: None,
        landscape_prose: None,
        has_charts: false,
        positioned_report: false,
    };
    let layout = band_columns(&parsed, &page, &[], &[200., 300.], None).unwrap();
    assert_eq!(layout.bands.len(), 2);
    assert_eq!(layout.bands[0].1, 200.);
    assert!(layout.split.is_some_and(|cut| cut > 300. && cut < 640.));
    assert_eq!(layout.below.len(), 4);
    // 区切りが一本だけなら、この分け方は使わない。
    assert!(band_columns(&parsed, &page, &[], &[200.], None).is_none());
}
