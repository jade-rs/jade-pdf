//! 縦書きの末尾で、並んだ表とその上下の本文に原本と同じ送り幅を割り当てる。
use super::*;

#[path = "vertical_ruled_columns.rs"]
mod ruled_columns;

#[path = "vertical_comparison_columns.rs"]
mod comparison_columns;

/// 原本の同じ送り範囲に入る末尾の表・本文を一行にまとめた結果。
pub(super) struct Plan {
    /// この表にまとめる最初のブロックの位置。以降の末尾までをすべて含む。
    pub(super) first: usize,
    /// 直前の表とこの領域の間の空き（twips）。
    pub(super) before: u32,
    /// 各領域を原本の位置に並べた表。
    pub(super) table: Table,
}

/// 上下の本文と中間の二つの表が、単一段の末尾で同じ送り範囲を持つ場合にまとめる。
pub(super) fn plan(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
    origin: f32,
) -> Option<Plan> {
    if page.rotation != vertical_pages::MARK + 360 {
        return None;
    }
    blocks
        .windows(3)
        .enumerate()
        .find_map(|(index, group)| {
            let [
                StructuredBlock::Table {
                    table: previous, ..
                },
                StructuredBlock::Table { table: first, .. },
                StructuredBlock::Table { table: second, .. },
            ] = group
            else {
                return None;
            };
            let pair = vertical_table_pairs::source_pair(first, second, page, page_rules, origin)?;
            assemble(
                previous,
                [first, second],
                pair,
                &blocks[index + 3..],
                origin,
                page,
                page_rules,
            )
            .map(|(table, before)| Plan {
                first: index + 1,
                before,
                table,
            })
        })
        .or_else(|| ruled_columns::plan(blocks, page, page_rules, origin))
        .or_else(|| comparison_columns::plan(blocks, page, page_rules, origin))
}

/// 直前の全幅表とそろう範囲で、上・中・下の領域を原本位置へ並べる。
fn assemble(
    previous: &PositionedTable,
    [first, second]: [&PositionedTable; 2],
    [a, b]: [ParsedBounds; 2],
    trailing: &[StructuredBlock],
    origin: f32,
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
) -> Option<(Table, u32)> {
    let previous = normalized_bounds(positioned_table_layout_bounds(previous));
    let top = a.y1.max(b.y1);
    let bottom = a.y0.min(b.y0);
    if !(previous.x0 <= a.x0
        && previous.x1 >= b.x1
        && previous.y0 >= top
        && previous.y0 - top <= 16.0)
    {
        return None;
    }
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    let mut last_table = None;
    for block in trailing {
        if block.top_y() > top || block.bottom_y() < bottom - 1.0 {
            return None;
        }
        match block {
            StructuredBlock::Paragraph {
                line, tabs: None, ..
            } => {
                let right = line.right_x + structured_line_max_font_size(line);
                if line.left_x >= origin && right <= a.x0 {
                    upper.push(line);
                } else if line.left_x >= b.x1 && right <= page.width && last_table.is_none() {
                    lower.push(line);
                } else {
                    return None;
                }
            }
            StructuredBlock::Table { table, .. } if last_table.is_none() => {
                let bounds = normalized_bounds(positioned_table_layout_bounds(table));
                if bounds.x0 < b.x1
                    || bounds.x1 > page.width
                    || (bounds.y0 - bottom).abs() > 2.0
                    || !table.nested_tables.is_empty()
                    || table.vertical_notice.is_some()
                    || !vertical_table_pairs::has_source_ends(
                        page_rules.rules(page.page_number),
                        bounds,
                    )
                {
                    return None;
                }
                last_table = Some((table, bounds));
            }
            _ => return None,
        }
    }
    let (last, last_bounds) = last_table?;
    if upper.len() < 2 || lower.len() < 2 {
        return None;
    }
    let right = lower
        .iter()
        .map(|line| line.right_x + structured_line_max_font_size(line))
        .fold(last_bounds.x1, f32::max);
    let widths = [
        pdf_points_to_twips(a.x0 - origin)?,
        vertical_table_pairs::source_width(first, a)?,
        pdf_points_to_twips(b.x0 - a.x1)?,
        vertical_table_pairs::source_width(second, b)?,
        pdf_points_to_twips(right - b.x1)?,
    ];
    if widths.contains(&0) {
        return None;
    }
    vertical_table_pairs::source_width(last, last_bounds)?;
    first.table.validate().ok()?;
    second.table.validate().ok()?;
    last.table.validate().ok()?;
    let cell = |width| TableCell::new().width(width, WidthType::Dxa);
    let (upper, _) = prose(cell(widths[0]), &upper, origin, top)?;
    let (mut lower, last_y) = prose(cell(widths[4]), &lower, b.x1, top)?;
    if last_y < last_bounds.y1 {
        return None;
    }
    if let Some(before) = pdf_vertical_blank_gap_between_y(last_y, last_bounds.y1)
        && before > 0
    {
        lower = lower.add_paragraph(gap(before));
    }
    let cells = vec![
        upper,
        with_table(cell(widths[1]), first, a.x0),
        cell(widths[2]).add_paragraph(page_end::empty_page(None)),
        with_table(cell(widths[3]), second, b.x0),
        with_table(lower, last, b.x1),
    ];
    Some((
        vertical_table_pairs::without_borders(cells, widths.to_vec(), 0),
        pdf_vertical_blank_gap_between_y(previous.y0, top).unwrap_or(0),
    ))
}

/// 前の行の字の枠と次の行の字の枠の重なりの許容（pt）。字の大きさと同じ送りのベタ組みでは、
/// 字の枠が丸めで僅かに重なる（官報 1321 の 7 ページの囲みの前の行で 0.14pt）。
const SOLID_OVERLAP: f32 = 0.5;

/// 同じ領域に入る本文行の字下げと送りを原本座標から求める。
pub(super) fn prose(
    mut cell: TableCell,
    lines: &[&StructuredTextLine],
    origin: f32,
    mut bottom: f32,
) -> Option<(TableCell, f32)> {
    for line in lines {
        if line.top_y > bottom + SOLID_OVERLAP {
            return None;
        }
        let before = pdf_vertical_blank_gap_between_y(bottom, line.top_y).unwrap_or(0);
        let size = structured_line_max_font_size(line);
        let mut line = (*line).clone();
        line.alignment = ParagraphAlignment::Left;
        let spacing = native_line_pitch::spacing(size, before, 0)?;
        let paragraph =
            position_structured_paragraph(vertical_line_runs(&line), &line, origin, None, None)
                .line_spacing(spacing);
        cell = cell.add_paragraph(paragraph);
        bottom = line.top_y - size;
    }
    Some((cell, bottom))
}

/// 表の字下げを領域の原点で求め、セルの末尾に必要な段落も置く。
pub(super) fn with_table(cell: TableCell, table: &PositionedTable, origin: f32) -> TableCell {
    cell.add_table(docx_table_from_structured_table(
        table,
        origin,
        TablePlacement::Inline,
    ))
    .add_paragraph(page_end::empty_page(None))
}

/// 原本の空きを同じ送り幅の空段落にする。
pub(super) fn gap(twips: u32) -> Paragraph {
    Paragraph::new().line_spacing(
        LineSpacing::new()
            .before(0)
            .after(0)
            .line(i32::try_from(twips.max(1)).unwrap_or(i32::MAX))
            .line_rule(docx_rs::LineSpacingType::Exact),
    )
}
