//! 横長ページの対照表と同じセルに描かれた図を、一つの用紙上に復元する。
use super::*;
use docx_rs::TablePositionProperty;
use landscape_positioned_page::{Plan, inside_page};

/// 罫線と行高を比較するときの許容差（pt）。
const GRID_TOLERANCE: f32 = 1.;

/// 同じ罫線段を持つ左右の表に、図のセルが対応するページだけを組み直す。
pub(super) fn plan<'a>(
    parsed: &'a ParsedDocument,
    text: &StructuredTextPage,
    tables: &[PositionedTable],
) -> Option<Plan<'a>> {
    let page = landscape_positioned_page::quarter_turn_page(parsed, text.page)?;
    let (width, height) = parsed_page_display_size_points(page);
    let mut tables = tables
        .iter()
        .filter(|table| table.page == text.page)
        .collect::<Vec<_>>();
    tables.sort_by(|a, b| {
        b.bounds
            .y1
            .total_cmp(&a.bounds.y1)
            .then(a.bounds.x0.total_cmp(&b.bounds.x0))
    });
    let [left, right, remaining @ ..] = tables.as_slice() else {
        return None;
    };
    let (a, b) = (left.bounds, right.bounds);
    if a.x1 >= b.x0
        || (a.y1 - b.y1).abs() > GRID_TOLERANCE
        || (a.y0 - b.y0).abs() > GRID_TOLERANCE
        || left.column_widths_twips != right.column_widths_twips
        || left.row_heights_twips != right.row_heights_twips
        || left.row_heights_twips.len() < 2
        || left.column_widths_twips.len() < 2
        || remaining.len() > 1
        || remaining.iter().any(|table| {
            table.bounds.y1 > a.y0.min(b.y0) || table.bounds.x0 > a.x0 || table.bounds.x1 < b.x1
        })
        || tables.iter().any(|table| {
            !table.nested_tables.is_empty()
                || table.vertical_notice.is_some()
                || table.table.validate().is_err()
                || !inside_page(table.bounds, width, height)
        })
    {
        return None;
    }
    let graphics = table_rule_topology::page(parsed, text.page);
    if !adjacent_source_tables::has_column_rule(left, right, &graphics) {
        return None;
    }
    let images = matching_illustrations(parsed, page, left, right)?;
    let mut paragraphs = landscape_positioned_page::paragraphs(text, width, height, |bounds| {
        tables
            .iter()
            .any(|table| source_image_rows::overlap(bounds, table.bounds))
    })?;
    paragraphs.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    let tables = tables
        .into_iter()
        .map(|table| positioned_table(table, height).map(|output| (table.bounds.y1, output)))
        .collect::<Option<Vec<_>>>()?;
    Some(Plan {
        page,
        images,
        paragraphs,
        tables,
    })
}

/// 背景が一枚で、左右の表の同じセルにそれぞれ一枚の図があるか検査する。
fn matching_illustrations(
    parsed: &ParsedDocument,
    page: &ParsedPage,
    left: &PositionedTable,
    right: &PositionedTable,
) -> Option<Vec<usize>> {
    let mut background = None;
    let mut illustrations = Vec::new();
    let mut left_cells = BTreeSet::new();
    let mut right_cells = BTreeSet::new();
    for (index, image) in parsed
        .image_elements
        .iter()
        .enumerate()
        .filter(|(_, image)| image.page == page.page_number)
    {
        if image_anchor::matches_rotated_background(image, page) {
            if background.replace(index).is_some() {
                return None;
            }
            continue;
        }
        if !image.floating || image_anchor::upright_extent(image).is_none() {
            return None;
        }
        let inserted = if let Some(cell) = owned_cell(left, image.bounds) {
            left_cells.insert(cell)
        } else {
            right_cells.insert(owned_cell(right, image.bounds)?)
        };
        if !inserted {
            return None;
        }
        illustrations.push(index);
    }
    if left_cells.is_empty() || left_cells != right_cells {
        return None;
    }
    illustrations.insert(0, background?);
    Some(illustrations)
}

/// 図全体が入るセルの行と列。図が罫線に掛かる場合は未確認扱いにする。
fn owned_cell(table: &PositionedTable, image: ParsedBounds) -> Option<(usize, usize)> {
    let b = table.bounds;
    if image.x0 <= b.x0 || image.x1 >= b.x1 || image.y0 <= b.y0 || image.y1 >= b.y1 {
        return None;
    }
    let mut top = b.y1;
    let row = table.row_heights_twips.iter().position(|height| {
        let bottom = top - height / 20.;
        let inside = image.y0 >= bottom + GRID_TOLERANCE && image.y1 <= top - GRID_TOLERANCE;
        top = bottom;
        inside
    })?;
    let mut left = b.x0;
    let column = table.column_widths_twips.iter().position(|width| {
        let right = left + *width as f32 / 20.;
        let inside = image.x0 >= left + GRID_TOLERANCE && image.x1 <= right - GRID_TOLERANCE;
        left = right;
        inside
    })?;
    Some((row, column))
}

/// 行とセルの書式を変えず、表の左上を表示用紙原点から指定する。
fn positioned_table(table: &PositionedTable, page_height: f32) -> Option<Table> {
    let b = positioned_table_layout_bounds(table);
    let x = pdf_points_to_indent_twips(b.x0)?;
    let y = pdf_points_to_indent_twips(page_height - b.y1)?;
    Some(
        docx_table_from_structured_table(table, table.bounds.x0, TablePlacement::Floating)
            .position(
                TablePositionProperty::new()
                    .vertical_anchor("page")
                    .horizontal_anchor("page")
                    .position_x(x)
                    .position_y(y)
                    .left_from_text(0)
                    .right_from_text(0),
            ),
    )
}
