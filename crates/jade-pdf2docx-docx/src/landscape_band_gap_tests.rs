//! 横長のページの段を、柱の下から原本の高さに組む回帰（官報 1050・1195）。
use super::*;

/// 8pt の本文の行を、上端 `top` に作る。
fn line(text: &str, x0: f32, x1: f32, top: f32) -> StructuredTextLine {
    let mut line = region_ocr::structured_line(
        ParsedBounds {
            x0,
            y0: top - 8.,
            x1,
            y1: top,
        },
        text.into(),
    );
    line.runs[0].style.font_size = 8.;
    line
}

/// 柱の下の、本文で始まる左の段と表で始まる右の段に、どちらも原本の空きを置く。
#[test]
fn landscape_bands_start_at_their_source_height() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.pages[0].width = 842.;
    parsed.pages[0].height = 595.;
    parsed.pages[0].rotation = 0;
    let mut table = infer_positioned_tables_from_pdf_graphics(&parsed).remove(0);
    parsed.text_elements.clear();
    parsed.graphics.clear();
    table.bounds = ParsedBounds {
        x0: 438.,
        x1: 781.,
        y0: 420.,
        y1: 549.,
    };
    table.source_rule_grid = None;
    let page = StructuredTextPage {
        page: 0,
        lines: vec![
            line("官報（柱）", 60., 789., 595.),
            line("左の段の本文", 70., 413., 540.),
        ],
        column_rule_x: None,
        band_split_lines: None,
        landscape_prose: None,
        has_charts: false,
        positioned_report: false,
    };
    let layout = BandLayout {
        bands: vec![(0., 425., 70.), (425., 842., 438.)],
        above: vec![0],
        source_note: None,
        raster_text: Vec::new(),
        below: Vec::new(),
        top: 549.,
        bottom: 420.,
        split: None,
    };
    let docx = add_band_columns(
        Docx::new(),
        &parsed,
        &page,
        &[table],
        &layout,
        842.,
        StructuredPageSectionRefs::default(),
        &mut None,
        &source_image_rows::Source::new(&parsed),
        &table_rule_topology::PageRules::new(&parsed),
    )
    .unwrap();
    let bands = docx
        .document
        .children
        .iter()
        .find_map(|child| match child {
            docx_rs::DocumentChild::Table(table) => Some(table),
            _ => None,
        })
        .unwrap();
    let docx_rs::TableChild::TableRow(row) = &bands.rows[0];
    let first = |index: usize| {
        let docx_rs::TableRowChild::TableCell(cell) = &row.cells[index];
        let docx_rs::TableCellContent::Paragraph(paragraph) = &cell.children[0] else {
            panic!("the band has no gap before its table");
        };
        paragraph.property.line_spacing.clone().unwrap()
    };
    // 柱の下端 587pt から、左は本文の上端 540pt まで、右は表の上端 549pt まで。
    assert_eq!(
        first(0),
        LineSpacing::new()
            .before(940)
            .after(0)
            .line(160)
            .line_rule(docx_rs::LineSpacingType::Exact)
    );
    assert_eq!(
        first(1),
        LineSpacing::new()
            .before(0)
            .after(0)
            .line(760)
            .line_rule(docx_rs::LineSpacingType::Exact)
    );
}
