//! 一枚の完成した表だけのページでは、原本罫線中心からWordの枠外原点を決める。
use super::*;
use proptest::prelude::*;

/// 全セルのfontと容量を確認できる所有表を、小数座標へ平行移動する。
fn source(dx: f32, dy: f32) -> ParsedDocument {
    let mut parsed = source_grid_selection_tests::source();
    for g in &mut parsed.graphics {
        g.bounds.x0 += dx;
        g.bounds.x1 += dx;
        g.bounds.y0 += dy;
        g.bounds.y1 += dy;
    }
    for t in &mut parsed.text_elements {
        t.bounds.x0 += dx;
        t.bounds.x1 += dx;
        t.bounds.y0 += dy;
        t.bounds.y1 += dy;
        t.baseline_y = t.baseline_y.map(|y| y + dy);
    }
    parsed.pages[0].width = 300.;
    parsed.pages[0].height = 200.;
    parsed
}

/// 確認済みの表だけを持つページの、実際のsection余白を読む。
fn margins(parsed: &ParsedDocument, body: bool) -> (PageMargin, PositionedTable) {
    let tables = infer_positioned_tables_from_pdf_graphics(parsed);
    assert_eq!(tables.len(), 1);
    let mut page = StructuredTextPage {
        page: 0,
        lines: Vec::new(),
        column_rule_x: None,
        has_charts: false,
        has_framed_heading: false,
        positioned_report: false,
    };
    if body {
        page.lines = text_lines_by_page_from_pdf_text_elements(parsed, &[])[0]
            .lines
            .clone();
    }
    let page_rules = table_rule_topology::PageRules::new(parsed);
    let (_, margin) = structured_page_layout(
        parsed,
        &tables,
        &page,
        &RepeatedPageChrome::default(),
        &page_rules,
    )
    .unwrap();
    (margin, tables[0].clone())
}

/// 整数の互換gridやraster用の二倍線幅補正を、確認済みの原本ページ原点へ足さない。
#[test]
fn isolated_verified_fractional_grid_uses_outer_half_border_origin() {
    let parsed = source(20.75, 20.75);
    let (margin, table) = margins(&parsed, false);
    assert!(source_grid_selection::verified(&table));
    assert!(table.source_rule_grid.is_some());
    assert_eq!(table.row_heights_twips, [800., 800.]);
    assert_eq!((margin.left, margin.top), (410, 1980));
}

/// 独立本文も存在するページでは、表だけの原点をsection全体へ適用しない。
#[test]
fn body_flow_does_not_take_the_table_only_page_origin() {
    let parsed = source(20.75, 20.75);
    let (margin, _) = margins(&parsed, true);
    assert_eq!((margin.left, margin.top), (420, 1965));
}

/// fontを確認できなければ、原本に近い軸があっても既存容量と原点を保つ。
#[test]
fn unverified_font_does_not_enable_precise_page_origin() {
    let mut parsed = source(20.75, 20.75);
    parsed.embedded_fonts.clear();
    let (margin, table) = margins(&parsed, false);
    assert!(!source_grid_selection::verified(&table));
    assert!(
        isolated_source_grid_origin::margins(
            &parsed,
            std::slice::from_ref(&table),
            &StructuredTextPage {
                page: 0,
                lines: Vec::new(),
                column_rule_x: None,
                has_charts: false,
                has_framed_heading: false,
                positioned_report: false,
            },
            &RepeatedPageChrome::default(),
        )
        .is_none()
    );
    // 現行mainはflow上端を決めた表だけへ薄罫線補正を適用し、この未検証表を補正しない。
    assert_eq!((margin.left, margin.top), (420, 2185));
}

/// 表の外に実線があるページでは、その実線を動かす表専用のsection原点を採用しない。
#[test]
fn outside_graphic_keeps_the_existing_page_frame() {
    let mut parsed = source(20.75, 20.75);
    parsed.graphics.push(ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds {
            x0: 5.,
            y0: 10.,
            x1: 15.,
            y1: 10.,
        },
        stroke_width: 0.5,
        dashed: false,
    });
    let (margin, _) = margins(&parsed, false);
    assert_eq!((margin.left, margin.top), (100, 1965));
}

/// 原本のem boxが外辺を少し越えても、既知の字形のinkとセル所有を確認できれば位置を保つ。
#[test]
fn source_em_box_is_not_mistaken_for_visible_ink_outside_the_table() {
    let mut parsed = source(20.75, 20.75);
    let face = ttf_parser::Face::parse(&parsed.embedded_fonts[0].bytes, 0).unwrap();
    let glyph = face
        .glyph_bounding_box(face.glyph_index('A').unwrap())
        .unwrap();
    let ink_height = f32::from(glyph.y_max) * 10. / f32::from(face.units_per_em());
    assert!(ink_height < 9.);
    let shift = 100.75 - ink_height - 0.1 - 80.75;
    for text in parsed.text_elements.iter_mut().take(4) {
        text.baseline_y = text.baseline_y.map(|y| y + shift);
        text.bounds.y0 += shift;
        text.bounds.y1 += shift;
    }
    assert!(parsed.text_elements[0].bounds.y1 > 100.75);
    let (margin, table) = margins(&parsed, false);
    assert!(source_grid_selection::verified(&table));
    assert_eq!(table.row_heights_twips, [800., 800.]);
    assert_eq!((margin.left, margin.top), (410, 1980));
}

/// 共通section余白を使う複数ページへ、最初の表だけの原点を波及させない。
#[test]
fn multipage_document_keeps_the_existing_common_section_origin() {
    let mut parsed = source(20.75, 20.75);
    parsed.page_count = 2;
    let mut next = parsed.pages[0].clone();
    next.page_number = 1;
    parsed.pages.push(next);
    let (margin, _) = margins(&parsed, false);
    assert_eq!((margin.left, margin.top), (420, 1965));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 四分ptの平行移動でも、列幅・行高を縮めず中心から半罫線分だけを引く。
    #[test]
    fn isolated_grid_origin_is_translation_invariant(dx in 65u16..100, dy in 65u16..100) {
        let x = f32::from(dx) / 4.;
        let y = f32::from(dy) / 4.;
        let parsed = source(x, y);
        let (margin, table) = margins(&parsed, false);
        prop_assume!(table.source_rule_grid.is_some());
        prop_assert!(source_grid_selection::verified(&table));
        prop_assert_eq!(table.column_widths_twips, [1600, 1600]);
        prop_assert_eq!(table.row_heights_twips, [800., 800.]);
        prop_assert_eq!(margin.left, ((x - 0.25) * 20.).round() as i32);
        prop_assert_eq!(margin.top, ((200. - (80. + y) - 0.25) * 20.).round() as i32);
    }
}
