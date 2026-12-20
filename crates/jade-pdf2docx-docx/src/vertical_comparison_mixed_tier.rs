//! 縦書きの同じ段に並ぶ本文と対照表を、物理用紙の左右に置く。
use super::*;
use docx_rs::TableBorders;
use std::ops::Range;

/// 物理的な段の制約と、確保できる行送りの種類。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// 前後の段へ続く表。
    Continued,
    /// 原本の上下に空きがある、完結した表。
    Complete,
    /// 全高の領域と並べるため、境界を原本の罫線で確認する段。
    Region,
}

/// 本文と表の段を組み直す対象は、隣の段を一表だけで占める対照表の続きに限る。
pub(super) fn has_partner(
    blocks: &[StructuredBlock],
    previous: Option<&[StructuredBlock]>,
    next: Option<&[StructuredBlock]>,
) -> bool {
    if let Some([upper]) = previous
        && blocks
            .first()
            .is_some_and(|lower| matching_cut(upper, lower))
    {
        return true;
    }
    if let Some([lower]) = next {
        return blocks
            .last()
            .is_some_and(|upper| matching_cut(upper, lower));
    }
    false
}

/// 上下の表が同じ位置で途切れ、対照表の二欄が原本の同じ幅を持つことを確かめる。
fn matching_cut(upper: &StructuredBlock, lower: &StructuredBlock) -> bool {
    let (StructuredBlock::Table { table: upper, .. }, StructuredBlock::Table { table: lower, .. }) =
        (upper, lower)
    else {
        return false;
    };
    let [left, right] = upper.column_widths_twips.as_slice() else {
        return false;
    };
    // 罫線の計測差 1 pt までは同じ幅の二欄として扱う。
    left.abs_diff(*right) <= 20
        && upper.column_widths_twips == lower.column_widths_twips
        && upper.tier_cut_edges[0].is_some()
        && upper.tier_cut_edges[0] == lower.tier_cut_edges[1]
}

/// 段の各領域を、原本の空きを含めて左右に並べた一行の表に収める。
pub(super) fn assemble(
    blocks: &[StructuredBlock],
    band: Range<u32>,
    offset: f32,
    page_width: f32,
    margin: &PageMargin,
    rules: &[&ParsedGraphicElement],
    mode: Mode,
) -> Option<Table> {
    let leading = usize::try_from(margin.left).ok()?;
    let mut end = leading;
    let mut widths = Vec::new();
    let mut cells = Vec::new();
    let adjacent_prose = |a: &StructuredBlock, b: &StructuredBlock| {
        matches!(a, StructuredBlock::Paragraph { .. })
            && matches!(b, StructuredBlock::Paragraph { .. })
    };
    for group in blocks.chunk_by(adjacent_prose).rev() {
        let (start, width, cell) = match group {
            [StructuredBlock::Table { table, .. }] => {
                table_cell(table, &band, offset, page_width, leading, rules, mode)?
            }
            _ => prose_cell(group, &band, offset)?,
        };
        let gap = start.checked_sub(end)?;
        if gap > 0 {
            widths.push(gap);
            cells.push(
                TableCell::new()
                    .width(gap, WidthType::Dxa)
                    .add_paragraph(vertical_table_lanes::gap(1)),
            );
        }
        widths.push(width);
        cells.push(cell);
        end = start.checked_add(width)?;
    }
    if widths.len() > WORD_MAX_CELLS_PER_ROW || end > pdf_points_to_twips(page_width)? {
        return None;
    }
    let row = TableRow::new(cells)
        .row_height(band.end.checked_sub(band.start)? as f32)
        .height_rule(HeightRule::Exact)
        .cant_split();
    Some(
        Table::without_borders(vec![row])
            .set_borders(TableBorders::new().clear_all())
            .layout(TableLayoutType::Fixed)
            .margins(TableCellMargins::new().margin(0, 0, 0, 0))
            .width(end - leading, WidthType::Dxa)
            .set_grid(widths),
    )
}

/// 表の外枠を確かめ、段の上端から原本と同じ空きを取って子表を置く。
fn table_cell(
    table: &PositionedTable,
    band: &Range<u32>,
    offset: f32,
    page_width: f32,
    leading: usize,
    rules: &[&ParsedGraphicElement],
    mode: Mode,
) -> Option<(usize, usize, TableCell)> {
    let bounds = normalized_bounds(positioned_table_layout_bounds(table));
    let complete = mode == Mode::Complete;
    if (mode != Mode::Region && !table.nested_tables.is_empty())
        || !has_physical_bounds(table, bounds, offset, page_width, rules, complete)
    {
        return None;
    }
    if pdf_points_to_twips(bounds.x1)? > band.end as usize {
        return None;
    }
    let source_height = vertical_table_pairs::source_width(table, bounds)?;
    let top = u32::try_from(pdf_points_to_twips(bounds.x0)?).ok()?;
    let before = top.checked_sub(band.start)?;
    let start = bounds.y0 - offset;
    let mut left = pdf_points_to_twips(start)?;
    let (mut widths, mut width) = physical_grid(table, start, offset, page_width)?;
    let mut output = docx_table_from_structured_table(table, bounds.x0, TablePlacement::Transposed);
    let mut model = table.docx_table.as_ref().map(std::borrow::Cow::Borrowed);
    if mode == Mode::Region && left < leading {
        let removed = *widths.first()?;
        left = ruled_empty_outside_row(
            table,
            bounds,
            offset,
            leading,
            left.checked_add(removed)?,
            rules,
        )?;
        widths.remove(0);
        width = width.checked_sub(removed)?;
        output.rows.pop()?;
        if let Some(model) = model.as_mut() {
            model.to_mut().rows.pop()?;
        }
    }
    let mut output = if table.nested_tables.is_empty() {
        transpose_rectangular(&output, model.as_deref(), widths, 0)?
    } else {
        nested::transpose(table, &output, widths, bounds, rules)?
    };
    if complete {
        let height = u32::try_from(source_height).ok()?;
        let available = band.end.checked_sub(top)?.checked_sub(1)?;
        let rows = u32::try_from(output.rows.len()).ok()?;
        let clearance = available
            .checked_sub(height)?
            .checked_div(rows)?
            .min(COMPLETE_TABLE_ROW_CLEARANCE_TWIPS);
        complete_table_row_clearance(
            &mut output,
            &table.column_widths_twips,
            height,
            available,
            clearance,
        )?;
    }
    let mut cell = TableCell::new().width(width, WidthType::Dxa);
    if before > 0 {
        cell = cell.add_paragraph(vertical_table_lanes::gap(before));
    }
    cell = cell
        .add_table(output)
        .add_paragraph(vertical_table_lanes::gap(1));
    Some((left, width, cell))
}

/// 過剰に推定された空行だけを、領域の原本罫線で確認して除く。
fn ruled_empty_outside_row(
    table: &PositionedTable,
    bounds: ParsedBounds,
    offset: f32,
    leading: usize,
    inner: usize,
    rules: &[&ParsedGraphicElement],
) -> Option<usize> {
    if inner.abs_diff(leading) > 20
        || !table.nested_tables.is_empty()
        || !table
            .table
            .rows
            .last()?
            .iter()
            .all(|value| value.trim().is_empty())
        || table.docx_table.as_ref().is_some_and(|model| {
            model.rows.last().is_none_or(|row| {
                row.iter()
                    .any(|cell| cell.vertical_merge.is_some() || !cell.text.trim().is_empty())
            })
        })
    {
        return None;
    }
    rules.iter().filter(|rule| !rule.dashed).find_map(|rule| {
        let line = normalized_bounds(rule.bounds);
        let y = pdf_points_to_twips(line.y0 - offset)?;
        (line.y1 - line.y0 <= 0.25
            && line.x0 <= bounds.x0 + 1.0
            && line.x1 >= bounds.x1 - 1.0
            && y >= leading
            && y.abs_diff(inner) <= 20)
            .then_some(y)
    })
}

/// 続く本文行は、段の先頭からの字下げと行間を保って一つの縦書きセルに入れる。
fn prose_cell(
    blocks: &[StructuredBlock],
    band: &Range<u32>,
    offset: f32,
) -> Option<(usize, usize, TableCell)> {
    let top = band.start as f32 / 20.0;
    let bottom = band.end as f32 / 20.0;
    let lines = blocks
        .iter()
        .map(|block| match block {
            StructuredBlock::Paragraph {
                line, tabs: None, ..
            } if line.left_x >= top && line.right_x <= bottom => Some(line),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let first = lines.first()?.top_y;
    let last = lines.last()?;
    let last_edge = last.top_y - structured_line_max_font_size(last);
    let left = pdf_points_to_twips(last_edge - offset)?;
    let width = pdf_points_to_twips(first - offset)?.checked_sub(left)?;
    if width == 0 {
        return None;
    }
    let cell = TableCell::new()
        .width(width, WidthType::Dxa)
        .text_direction(TextDirectionType::TbRlV);
    let (cell, _) = vertical_table_lanes::prose_within(cell, &lines, top, bottom, first)?;
    Some((left, width, cell))
}
