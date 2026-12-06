//! 横長の段にある引用の括弧と表を、原本と同じ高さへ置く。
use super::*;
use vertical_table_lanes::{prose, with_table};

/// 同じ送り範囲に収まる本文または表。
struct Slot<'a> {
    /// 原本の横位置。
    sides: [f32; 2],
    /// 同じ横位置に収まる上部の本文。
    lines: Vec<&'a StructuredTextLine>,
    /// 本文より下の表。
    table: Option<(&'a PositionedTable, ParsedBounds)>,
}

/// 段を分ける実線が横長の原本にあることを確かめる。
pub(super) fn ruled_divider(parsed: &ParsedDocument, source: &ParsedPage, x: f32) -> bool {
    matches!(source.rotation.rem_euclid(360), 90 | 270)
        && x.is_finite()
        && parsed.graphics.iter().any(|rule| {
            let b = normalized_bounds(rule.bounds);
            rule.page == source.page_number
                && !rule.dashed
                && is_vertical_line(&b)
                && (b.x0 - x).abs() <= 1.
                && b.y1 - b.y0 >= 0.75 * parsed_page_display_size_points(source).1
        })
}

/// 同じ下端へそろう表の周囲で、本文と表の全ブロックを置ける領域だけを組む。
pub(super) fn plans(
    blocks: &[StructuredBlock],
    origin: f32,
    limit: f32,
) -> BTreeMap<usize, vertical_side_prose::Plan> {
    let mut plans = BTreeMap::new();
    let mut next = 0;
    for (index, block) in blocks.iter().enumerate() {
        if index < next {
            continue;
        }
        let StructuredBlock::Table { table, .. } = block else {
            continue;
        };
        let bounds = normalized_bounds(positioned_table_layout_bounds(table));
        if let Some((first, plan)) = assemble(blocks, index, bounds, origin, limit)
            && first >= next
        {
            next = plan.last + 1;
            plans.insert(first, plan);
        }
    }
    plans
}

/// 原本の引用を含む、連続かつ交差しない領域を一行の表として作る。
fn assemble(
    blocks: &[StructuredBlock],
    index: usize,
    bounds: ParsedBounds,
    origin: f32,
    limit: f32,
) -> Option<(usize, vertical_side_prose::Plan)> {
    let first = blocks[..index]
        .iter()
        .rposition(|block| block.top_y() > bounds.y1 + 4.)
        .map_or(0, |i| i + 1);
    let last = index
        + blocks[index + 1..]
            .iter()
            .take_while(|block| block.top_y() > bounds.y0 + 1.)
            .count();
    let mut slots = Vec::new();
    let mut top = bounds.y1;
    for block in &blocks[first..=last] {
        if let StructuredBlock::Table { table, .. } = block {
            let b = normalized_bounds(positioned_table_layout_bounds(table));
            if (b.y0 - bounds.y0).abs() > 1.
                || table.vertical_notice.is_some()
                || !table.nested_tables.is_empty()
                || table.table.validate().is_err()
            {
                return None;
            }
            top = top.max(b.y1);
            slots.push(Slot {
                sides: [b.x0, b.x1],
                lines: Vec::new(),
                table: Some((table, b)),
            });
        }
    }
    let mut quote = false;
    for block in &blocks[first..=last] {
        match block {
            StructuredBlock::Table { .. } => {}
            StructuredBlock::Paragraph {
                line, tabs: None, ..
            } => {
                let height = structured_line_max_font_size(line);
                if let Some(slot) = slots.iter_mut().find(|slot| {
                    slot.table.is_some_and(|(_, b)| {
                        line.left_x >= b.x0 - 0.5
                            && line.right_x <= b.x1 + 0.5
                            && line.top_y - height >= b.y1 - 1.
                    })
                }) {
                    top = top.max(line.top_y);
                    slot.lines.push(line);
                } else if slots.iter().any(|slot| {
                    slot.table.is_some_and(|(_, b)| {
                        line.top_y <= top + height
                            && line.top_y - height >= b.y0 - 1.
                            && quoted_table_label(line, b)
                    })
                }) {
                    quote = true;
                    top = top.max(line.top_y);
                    slots.push(Slot {
                        sides: [line.left_x, line.right_x],
                        lines: vec![line],
                        table: None,
                    });
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }
    if !quote {
        return None;
    }
    slots.sort_by(|a, b| a.sides[0].total_cmp(&b.sides[0]));
    let start = slots.first()?.sides[0];
    let mut cells = Vec::new();
    let mut widths = Vec::new();
    for (i, slot) in slots.iter().enumerate() {
        let left = slot.sides[0];
        let right = slots
            .get(i + 1)
            .map_or((slot.sides[1] + 8.).min(limit), |next| next.sides[0]);
        if left < origin - 1. || right < slot.sides[1] - 0.5 || right > limit + 0.5 {
            return None;
        }
        let width = pdf_points_to_twips(right - left).filter(|w| *w > 0)?;
        let (mut cell, bottom) = prose(
            TableCell::new().width(width, WidthType::Dxa),
            &slot.lines,
            left,
            top,
        )?;
        if let Some((table, b)) = slot.table {
            if let Some(before) = pdf_vertical_blank_gap_between_y(bottom, b.y1).filter(|&v| v > 0)
            {
                cell = cell.add_paragraph(vertical_table_lanes::gap(before));
            }
            cell = with_table(cell, table, left);
        }
        cells.push(cell);
        widths.push(width);
    }
    let before = first
        .checked_sub(1)
        .and_then(|i| {
            if matches!(blocks[i], StructuredBlock::Paragraph { .. })
                && matches!(blocks[first], StructuredBlock::Table { .. })
            {
                None
            } else {
                pdf_vertical_blank_gap_between_y(blocks[i].bottom_y(), top)
            }
        })
        .unwrap_or(0);
    let indent = pdf_points_to_indent_twips((start - origin).max(0.)).unwrap_or(0);
    Some((
        first,
        vertical_side_prose::Plan {
            last,
            before,
            bottom: bounds.y0,
            table: vertical_table_pairs::without_borders(cells, widths, indent),
        },
    ))
}
