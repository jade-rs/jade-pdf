//! 実段組みの段末にある表と、その脇の本文を同じ送り幅に置く。
use super::*;
use vertical_table_lanes::{gap, prose, with_table};

/// 次の段へ進む前にまとめて出す表の領域。
pub(super) struct Plan {
    /// その領域に含める最後の本文ブロック。
    pub(super) last: usize,
    /// 直前の本文から領域の上端までの空き。
    pub(super) before: u32,
    /// 表と本文を含む原本の下端。
    pub(super) bottom: f32,
    /// 原本の横位置を保つ編集可能な表と本文。
    pub(super) table: Table,
}

/// 段境界の直前に並ぶ二つの罫線表と、周囲に収まる本文を確認する。
pub(super) fn plans(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
    tiers: &[(f32, f32)],
    tier_origin: impl Fn(usize) -> f32,
) -> BTreeMap<usize, Plan> {
    if tiers.len() < 2 {
        return BTreeMap::new();
    }
    blocks
        .windows(2)
        .enumerate()
        .filter_map(|(index, pair)| {
            let [
                StructuredBlock::Table { table: left, .. },
                StructuredBlock::Table { table: right, .. },
            ] = pair
            else {
                return None;
            };
            let tier = vertical_pages::tier_of(page, pair[0].top_y());
            let origin = tier_origin(tier);
            let limit = tiers.get(tier + 1)?.0;
            let bounds = vertical_table_pairs::source_pair(left, right, page, page_rules, origin)?;
            let [a, b] = bounds;
            let top = a.y1.max(b.y1);
            let bottom = a.y0.min(b.y0);
            let next = index
                + 2
                + blocks[index + 2..]
                    .iter()
                    .position(|block| vertical_pages::tier_of(page, block.top_y()) > tier)?;
            let first = index.checked_sub(1)?;
            let lead = &blocks[first];
            if lead.top_y() < top || lead.bottom_y() >= top || next == index + 2 {
                return None;
            }
            let top = lead.top_y();
            let previous = blocks[..first].last()?;
            if !matches!(previous, StructuredBlock::Paragraph { .. })
                || vertical_pages::tier_of(page, previous.top_y()) != tier
            {
                return None;
            }
            let before = pdf_vertical_blank_gap_between_y(previous.bottom_y(), top)?;
            let (table, bottom) = assemble(
                std::iter::once(lead).chain(&blocks[index + 2..next]),
                [left, right],
                bounds,
                origin,
                limit,
                top,
                bottom,
            )?;
            Some((
                first,
                Plan {
                    last: next - 1,
                    before,
                    bottom,
                    table,
                },
            ))
        })
        .collect()
}

/// 表に重なる本文を、罫線間または罫線の外側に完全に収まる場合だけセルへ置く。
fn assemble<'a>(
    blocks: impl Iterator<Item = &'a StructuredBlock>,
    [left, right]: [&PositionedTable; 2],
    [a, b]: [ParsedBounds; 2],
    origin: f32,
    limit: f32,
    top: f32,
    bottom: f32,
) -> Option<(Table, f32)> {
    let mut lanes = [Vec::new(), Vec::new(), Vec::new()];
    let mut end = b.x1;
    let mut lowest = bottom;
    for block in blocks {
        let StructuredBlock::Paragraph {
            line, tabs: None, ..
        } = block
        else {
            return None;
        };
        let size = structured_line_max_font_size(line);
        let right_edge = line.right_x + 0.5 * size;
        if line.top_y > top || line.top_y <= bottom || block.bottom_y() < bottom - size {
            return None;
        }
        let lane = if line.left_x >= origin && line.right_x <= a.x0 {
            &mut lanes[0]
        } else if line.left_x >= a.x1 && line.right_x <= b.x0 {
            &mut lanes[1]
        } else if line.left_x >= b.x1 && right_edge <= limit {
            end = end.max(right_edge);
            &mut lanes[2]
        } else {
            return None;
        };
        lane.push(line);
        lowest = lowest.min(block.bottom_y());
    }
    let [before, middle, after] = lanes;
    if before.is_empty() || middle.is_empty() || after.is_empty() {
        return None;
    }
    let widths = [
        pdf_points_to_twips(a.x0 - origin)?,
        vertical_table_pairs::source_width(left, a)?,
        pdf_points_to_twips(b.x0 - a.x1)?,
        vertical_table_pairs::source_width(right, b)?,
        pdf_points_to_twips(end - b.x1)?,
    ];
    if widths.contains(&0) {
        return None;
    }
    left.table.validate().ok()?;
    right.table.validate().ok()?;
    let cell = |index: usize| TableCell::new().width(widths[index], WidthType::Dxa);
    let table = |index, table, bounds: ParsedBounds| {
        let mut cell = cell(index);
        if let Some(before) = pdf_vertical_blank_gap_between_y(top, bounds.y1)
            && before > 0
        {
            cell = cell.add_paragraph(gap(before));
        }
        with_table(cell, table, bounds.x0)
    };
    let cells = vec![
        prose(cell(0), &before, origin, top)?.0,
        table(1, left, a),
        prose(cell(2), &middle, a.x1, top)?.0,
        table(3, right, b),
        prose(cell(4), &after, b.x1, top)?.0,
    ];
    Some((
        vertical_table_pairs::without_borders(cells, widths.to_vec(), 0),
        lowest,
    ))
}
