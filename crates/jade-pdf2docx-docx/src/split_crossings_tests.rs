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

/// 横長の段に表を並べたときは、右端の原本に何も無い空きを段幅へ含めない。
#[test]
fn landscape_table_bands_stop_at_the_measured_right_edge() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.pages[0].width = 842.;
    parsed.pages[0].height = 595.;
    parsed.pages[0].rotation = 0;
    let sample = infer_positioned_tables_from_pdf_graphics(&parsed).remove(0);
    parsed.text_elements.clear();
    parsed.graphics.clear();
    let tables = [(107., 411.), (462.5, 766.5)].map(|(x0, x1)| {
        let mut table = sample.clone();
        table.bounds = ParsedBounds {
            x0,
            x1,
            y0: 300.,
            y1: 470.,
        };
        table.source_rule_grid = None;
        table
    });
    let page = StructuredTextPage {
        page: 0,
        lines: vec![
            line("左の表題", 75.2, 140., 500.),
            line("右の表題", 430.7, 498., 500.),
        ],
        column_rule_x: None,
        band_split_lines: None,
        landscape_prose: None,
        has_charts: false,
        positioned_report: false,
    };
    let layout = BandLayout {
        bands: vec![(0., 420., 75.2), (420., 842., 430.7)],
        above: Vec::new(),
        source_note: None,
        raster_text: Vec::new(),
        below: Vec::new(),
        top: 510.,
        bottom: 280.,
        split: Some(280.),
    };
    let docx = add_band_columns(
        Docx::new(),
        &parsed,
        &page,
        &tables,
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
    assert_eq!(table.grid, [7110, 6716]);
}

/// 段の下半分の縦罫線は、その左右の行が段のセルの中で 2 段に並べられるときだけ段の区切りにする（官報
/// 1102）。罫線の上から下まで続く行の束を途中の全幅の行がまたぐ段では使わない（官報 0270・0391）。
#[test]
fn a_partial_rule_needs_lines_that_form_columns() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.pages[0].width = 600.;
    parsed.pages[0].height = 800.;
    parsed.text_elements.clear();
    parsed.graphics.clear();
    let rule = ParsedBounds {
        x0: 400.,
        x1: 400.,
        y0: 100.,
        y1: 500.,
    };
    let page = |across: &[f32]| {
        let mut lines = across
            .iter()
            .map(|&y| line("段の幅いっぱいの行", 310., 580., y))
            .collect::<Vec<_>>();
        for k in 0..10 {
            let y = 480. - 12. * k as f32;
            lines.push(line("左の行", 310., 380., y));
            lines.push(line("右の行", 420., 580., y));
        }
        StructuredTextPage {
            page: 0,
            lines,
            column_rule_x: None,
            band_split_lines: None,
            landscape_prose: None,
            has_charts: false,
            positioned_report: false,
        }
    };
    let columns = |page| lines_form_columns(&parsed, &page, &[], &rule, 300., 600.);
    assert!(columns(page(&[700., 680.])));
    let mut continued = page(&[700., 680.]);
    for k in 0..10 {
        let y = 660. - 12. * k as f32;
        continued.lines.push(line("左の行", 310., 380., y));
        continued.lines.push(line("右の行", 420., 580., y));
    }
    continued
        .lines
        .push(line("段の幅いっぱいの行", 310., 580., 600.));
    assert!(!columns(continued));
}

/// 境界へ少し掛かる見出しは右の段に所属し、左の段は罫線まで使える。
#[test]
fn a_heading_overhanging_the_divider_keeps_the_band_boundary() {
    let parsed = source_grid_selection_tests::source();
    let page = StructuredTextPage {
        page: 0,
        lines: vec![line("第 27 期 決 算 公 告", 370.43, 473.5, 408.8)],
        column_rule_x: None,
        band_split_lines: None,
        landscape_prose: None,
        has_charts: false,
        positioned_report: false,
    };
    let band = BandRange {
        x0: 376.285,
        x1: 595.,
        y0: 0.,
        y1: 842.,
        left: 376.3,
        flat: false,
    };
    assert_eq!(
        band_content_left_edge(&parsed, &page, &[], &band, &[band.x0], &BTreeSet::new()),
        Some(band.x0),
    );
}

/// セル内の短い並列表は、結合セルの途中で改ページしない。
#[test]
fn short_parallel_tables_inside_a_cell_stay_together() {
    use docx_rs::BuildXML;

    let mut parsed = source_grid_selection_tests::source();
    parsed.pages[0].width = 600.;
    parsed.pages[0].height = 800.;
    let sample = infer_positioned_tables_from_pdf_graphics(&parsed).remove(0);
    parsed.text_elements.clear();
    parsed.graphics.clear();
    let page = StructuredTextPage {
        page: 0,
        lines: vec![
            line("左の表題", 60., 120., 550.),
            line("右の表題", 320., 380., 550.),
        ],
        column_rule_x: None,
        band_split_lines: None,
        landscape_prose: None,
        has_charts: false,
        positioned_report: false,
    };
    for (bottom, keep_together) in [(400., true), (300., false)] {
        let tables = [(60., 250.), (320., 510.)].map(|(x0, x1)| {
            let mut table = sample.clone();
            table.bounds = ParsedBounds {
                x0,
                x1,
                y0: bottom + 2.,
                y1: 530.,
            };
            table.source_rule_grid = None;
            table
        });
        let layout = BandLayout {
            bands: vec![(0., 300., 60.), (300., 600., 320.)],
            above: Vec::new(),
            source_note: None,
            raster_text: Vec::new(),
            below: Vec::new(),
            top: 551.,
            bottom,
            split: None,
        };
        let BandCell(cell) = add_band_columns(
            BandCell(TableCell::new()),
            &parsed,
            &page,
            &tables,
            &layout,
            600.,
            StructuredPageSectionRefs {
                band: Some(BandRange {
                    x0: 0.,
                    x1: 600.,
                    y0: 0.,
                    y1: 800.,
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
        let wrapper = cell
            .children
            .iter()
            .find_map(|child| match child {
                docx_rs::TableCellContent::Table(table) => Some(table),
                _ => None,
            })
            .unwrap();
        let docx_rs::TableChild::TableRow(row) = &wrapper.rows[0];
        let properties = String::from_utf8(row.property.build()).unwrap();
        assert_eq!(
            properties.contains("w:cantSplit"),
            keep_together,
            "{properties}"
        );
    }
}

/// 全幅の表の下を左右に分ける区切り線のほかに、表の脇の空白へ上に伸びる縦罫線（官報 0324 の
/// キャッシュ・フロー計算書の右半分の罫線。clip で隠れた部分が何もまたがず残る）があっても、
/// 表の下で分けて段に組む。上へ伸びた部分の左右の両方に上の部分の中身があるなら、その罫線は
/// 上の部分も分けるので、この分け方は使わない。
#[test]
fn a_divider_reaching_up_beside_the_full_width_table_still_bands_the_part_below() {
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
        x1: 420.,
        y1: 760.,
    };
    let rule = |x: f32, y1: f32| ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds {
            x0: x,
            y0: 100.,
            x1: x,
            y1,
        },
        stroke_width: 0.36,
        dashed: false,
    };
    // 表の下から始まる区切り線と、表の右の空白へ上に伸びる区切り線。
    parsed.graphics.push(rule(300., 580.));
    parsed.graphics.push(rule(460., 700.));
    let mut lines = vec![line("表の題名", 60., 200., 775.)];
    for y in [560., 540., 520., 500.] {
        lines.push(line("左の段", 60., 280., y));
        lines.push(line("中の段", 320., 440., y));
        lines.push(line("右の段", 480., 580., y));
    }
    let mut page = StructuredTextPage {
        page: 0,
        lines,
        column_rule_x: None,
        band_split_lines: None,
        landscape_prose: None,
        has_charts: false,
        positioned_report: false,
    };
    let tables = [table];
    let layout = band_columns(&parsed, &page, &tables, &[300., 460.], None).unwrap();
    assert_eq!(layout.bands.len(), 3);
    assert_eq!(layout.above, vec![0]);
    // 上へ伸びた部分の右にも上の部分の行があれば、表の下で分けない。
    page.lines.push(line("表の右の注記", 480., 580., 650.));
    assert!(
        band_columns(&parsed, &page, &tables, &[300., 460.], None)
            .is_none_or(|layout| layout.bands.len() < 3)
    );
}

/// 全幅の表とその前の全幅の告示の上だけを、表のすぐ上で終わる一本の縦罫線で左右に分けたページ
/// （官報 0569 の罫線の無い肥料の登録の一覧）は、上の部分に表が無くても、またぐ行の上で分けて
/// 上を段に組む。
#[test]
fn text_columns_above_a_full_width_table_split_at_a_divider_ending_above() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.pages[0].width = 600.;
    parsed.pages[0].height = 800.;
    parsed.text_elements.clear();
    parsed.graphics.clear();
    let mut table =
        infer_positioned_tables_from_pdf_graphics(&source_grid_selection_tests::source()).remove(0);
    table.bounds = ParsedBounds {
        x0: 60.,
        y0: 100.,
        x1: 540.,
        y1: 250.,
    };
    parsed.graphics.push(ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds {
            x0: 300.,
            y0: 300.,
            x1: 300.,
            y1: 760.,
        },
        stroke_width: 0.36,
        dashed: false,
    });
    let mut lines = Vec::new();
    for y in [700., 680., 660., 640.] {
        lines.push(line("左の段", 60., 280., y));
        lines.push(line("右の段", 320., 540., y));
    }
    // 表の前の全幅の告示の行（区切りをまたぐ）と、その間の左の日付と右の署名。
    lines.push(line("全幅の告示の本文", 60., 540., 292.));
    lines.push(line("日付", 60., 120., 280.));
    lines.push(line("署名", 450., 540., 280.));
    lines.push(line("全幅の告示の本文の続き", 60., 540., 268.));
    // 表の下の短い附則の行（左の段の幅に収まる）。
    lines.push(line("附則", 60., 100., 90.));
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
    assert_eq!(layout.below, vec![8, 9, 10, 11, 12]);
}
