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

/// 全幅の表（区切りをまたぐ）の下から始まる区切り線で左右に分かれる部分（官報 1216 の財務諸表）
/// は、表の下で分け、表を全幅に、下を段に組む。区切り線が表の上から通るなら分けない。
#[test]
fn full_width_table_stays_above_a_divider_that_starts_below_it() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.pages[0].width = 600.;
    parsed.pages[0].height = 800.;
    parsed.text_elements.clear();
    parsed.graphics.clear();
    let mut table =
        infer_positioned_tables_from_pdf_graphics(&source_grid_selection_tests::source()).remove(0);
    table.bounds = ParsedBounds {
        x0: 60.,
        y0: 600.,
        x1: 540.,
        y1: 760.,
    };
    parsed.graphics.push(ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds {
            x0: 300.,
            y0: 100.,
            x1: 300.,
            y1: 580.,
        },
        stroke_width: 0.36,
        dashed: false,
    });
    let mut lines = vec![line("表の題名", 60., 200., 775.)];
    for y in [560., 540., 520., 500.] {
        lines.push(line("左の段", 60., 280., y));
        lines.push(line("右の段", 320., 540., y));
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
    let tables = [table];
    let layout = band_columns(&parsed, &page, &tables, &[300.], None).unwrap();
    assert_eq!(layout.bands.len(), 2);
    assert_eq!(layout.above, vec![0]);
    // 区切り線が表の上から通るなら、この分け方は使わない。
    parsed.graphics[0].bounds.y1 = 780.;
    assert!(band_columns(&parsed, &page, &tables, &[300.], None).is_none());
}

/// 横長の全幅段では左の空きを表の格子に含め、原本で測った本文幅を縮めない。
#[test]
fn full_width_landscape_bands_keep_the_source_leading_space() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.pages[0].width = 842.;
    parsed.pages[0].height = 595.;
    parsed.pages[0].rotation = 0;
    parsed.text_elements.clear();
    parsed.graphics.clear();
    let page = StructuredTextPage {
        page: 0,
        lines: vec![
            line("左の段の本文", 61., 421., 500.),
            line("右の段の本文", 429., 789., 500.),
        ],
        column_rule_x: None,
        band_split_lines: None,
        landscape_prose: None,
        has_charts: false,
        positioned_report: false,
    };
    let layout = BandLayout {
        bands: vec![(0., 425., 61.), (425., 842., 429.)],
        above: Vec::new(),
        source_note: None,
        raster_text: Vec::new(),
        below: Vec::new(),
        top: 510.,
        bottom: 60.,
        split: None,
    };
    let docx = add_band_columns(
        Docx::new(),
        &parsed,
        &page,
        &[],
        &layout,
        842.,
        StructuredPageSectionRefs {
            band: Some(BandRange {
                x0: 0.,
                x1: 842.,
                y0: 0.,
                y1: 595.,
                left: 0.,
                flat: false,
            }),
            ..Default::default()
        },
        &mut None,
        &source_image_rows::Source::new(&parsed),
        &table_rule_topology::PageRules::new(&parsed),
    )
    .unwrap();
    let table = docx
        .document
        .children
        .iter()
        .find_map(|child| match child {
            docx_rs::DocumentChild::Table(table) => Some(table),
            _ => None,
        })
        .unwrap();
    assert_eq!(table.grid, [1220, 7360, 8260]);
}
