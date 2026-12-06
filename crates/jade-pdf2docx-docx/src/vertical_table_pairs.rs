//! 縦書きの同じ横位置に並ぶ表を、原本の罫線位置で一行にまとめる。
use super::*;
use docx_rs::TableBorders;

/// 縦書き用の回転座標で、同じ段にある二つの罫線表が本文の送り幅を共有するか確かめる。
pub(super) fn table(
    first: &PositionedTable,
    second: &PositionedTable,
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
    origin: f32,
) -> Option<(Table, f32)> {
    let a = normalized_bounds(positioned_table_layout_bounds(first));
    let b = normalized_bounds(positioned_table_layout_bounds(second));
    let tier = vertical_pages::tier_of(page, a.y1);
    if !(a.x0 >= origin
        && a.x0 < a.x1
        && a.x1 < b.x0
        && b.x0 < b.x1
        && a.y0 < a.y1
        && b.y0 < b.y1
        && (a.y1 - b.y1).abs() <= 2.0
        && (a.y0 - b.y0).abs() <= 2.0
        && [a.y0, b.y0, b.y1]
            .into_iter()
            .all(|y| vertical_pages::tier_of(page, y) == tier)
        && first.nested_tables.is_empty()
        && second.nested_tables.is_empty()
        && first.vertical_notice.is_none()
        && second.vertical_notice.is_none())
    {
        return None;
    }
    let rules = page_rules.rules(page.page_number);
    if !has_source_ends(rules, a) || !has_source_ends(rules, b) {
        return None;
    }
    second.table.validate().ok()?;

    let a_width = pdf_points_to_twips(a.x1 - a.x0)?;
    let b_width = pdf_points_to_twips(b.x1 - b.x0)?;
    if a_width != first.column_widths_twips.iter().sum::<usize>()
        || b_width != second.column_widths_twips.iter().sum::<usize>()
    {
        return None;
    }
    let gap = pdf_points_to_twips(b.x0 - a.x0)?.checked_sub(a_width)?;
    let indent = pdf_points_to_indent_twips(a.x0 - origin)?;
    let widths = [a_width, gap, b_width];
    if widths.contains(&0) {
        return None;
    }
    let source_cell = |child, width, x| {
        TableCell::new()
            .width(width, WidthType::Dxa)
            .add_table(docx_table_from_structured_table(
                child,
                x,
                TablePlacement::Inline,
            ))
            .add_paragraph(page_end::empty_page(None))
    };
    let cells = vec![
        source_cell(first, a_width, a.x0),
        TableCell::new()
            .width(gap, WidthType::Dxa)
            .add_paragraph(page_end::empty_page(None)),
        source_cell(second, b_width, b.x0),
    ];
    Some((
        without_borders(cells, widths.to_vec(), indent),
        a.y0.min(b.y0),
    ))
}

/// 縦書きの同じ送り幅を共有する領域を、余白のない一行の表にする。
pub(super) fn without_borders(cells: Vec<TableCell>, widths: Vec<usize>, indent: i32) -> Table {
    Table::without_borders(vec![TableRow::new(cells)])
        .set_borders(TableBorders::new().clear_all())
        .align(TableAlignmentType::Left)
        .layout(TableLayoutType::Fixed)
        .margins(TableCellMargins::new().margin(0, 0, 0, 0))
        .indent(indent)
        .width(widths.iter().sum(), WidthType::Dxa)
        .set_grid(widths)
}

/// 回転前の上端と下端を、推定の表枠とは別に原本の罫線で確認する。
pub(super) fn has_source_ends(rules: &[&ParsedGraphicElement], bounds: ParsedBounds) -> bool {
    [bounds.x0, bounds.x1].into_iter().all(|edge| {
        rules.iter().any(|rule| {
            let line = normalized_bounds(rule.bounds);
            line.x1 - line.x0 <= 0.25
                && (line.x0 - edge).abs() <= 1.0
                && line.y0 <= bounds.y0 + 2.0
                && line.y1 >= bounds.y1 - 2.0
        })
    })
}
