//! 上下の段と、それらの横にある全高の領域を同じ物理用紙に置く。
use super::*;

#[path = "vertical_region_split_frame.rs"]
mod split_frame;

/// 表を含む上下の段と全高の領域を、横に並ぶ二つのセルで固定する。
pub(crate) fn region_plan(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    margin: &PageMargin,
    rules: &table_rule_topology::PageRules<'_>,
    region: vertical_pages::FullHeightRegion,
) -> Option<Vec<(u32, Table)>> {
    if vertical_pages::tier_count(page) != 3
        || !blocks
            .iter()
            .any(|block| matches!(block, StructuredBlock::Table { .. }))
    {
        return None;
    }
    let mut bands = blocks.chunk_by(|a, b| {
        vertical_pages::tier_of(page, a.top_y()) == vertical_pages::tier_of(page, b.top_y())
    });
    let mut next_band = |index| {
        bands
            .next()
            .filter(|band| vertical_pages::tier_of(page, band[0].top_y()) == index)
    };
    let [first, second, third] = [next_band(0)?, next_band(1)?, next_band(2)?];
    if bands.next().is_some() {
        return None;
    }

    let page_width = page.height / 3.0;
    let left = usize::try_from(margin.left).ok()?;
    let right =
        pdf_points_to_twips(page_width)?.checked_sub(usize::try_from(margin.right).ok()?)?;
    let top = u32::try_from(margin.top).ok()?;
    let bottom = u32::try_from(pdf_points_to_twips(page.width)?)
        .ok()?
        .checked_sub(u32::try_from(margin.bottom).ok()?)?
        .checked_sub(1)?;
    let (full, upper, lower, full_offset, upper_offset, lower_offset, full_side, split_side) =
        if region.first {
            let gap = region.leading_gap(page_width);
            (
                first,
                second,
                third,
                2.0 * page_width,
                page_width + gap,
                gap,
                1,
                0,
            )
        } else {
            (
                third,
                first,
                second,
                page_width - region.rows.0,
                2.0 * page_width,
                page_width,
                0,
                1,
            )
        };
    let candidate = pdf_points_to_twips(if region.first {
        region.rows.1
    } else {
        region.rows.0
    })?;
    let bands = [
        (full, full_offset, full_side),
        (upper, upper_offset, split_side),
        (lower, lower_offset, split_side),
    ];
    let horizontal = region_divider(candidate, &bands)?;
    let vertical = u32::try_from(pdf_points_to_twips(region.rule_x)?).ok()?;
    let widths = [
        horizontal.checked_sub(left)?,
        right.checked_sub(horizontal)?,
    ];
    if widths.contains(&0) || vertical <= top || vertical >= bottom.checked_sub(1)? {
        return None;
    }

    let side = |index: usize| {
        let (left, right) = if index == 0 {
            (left, horizontal)
        } else {
            (horizontal, right)
        };
        Some((
            PageMargin::new().left(i32::try_from(left).ok()?),
            right as f32 / 20.0,
        ))
    };
    let rules = rules.rules(page.page_number);
    let assemble = |blocks, band, offset, index| {
        let (margin, right) = side(index)?;
        mixed_tier::assemble(
            blocks,
            band,
            offset,
            right,
            &margin,
            rules,
            mixed_tier::Mode::Region,
        )
    };
    let full_bottom = content_bottom(full, 1.0)?;
    let leading = if split_side == 0 { left } else { horizontal };
    let (upper_span, lower_span) = (content_span(upper)?, content_span(lower)?);
    let frame = split_frame::split_frame(
        rules,
        &split_frame::SplitSide {
            columns: region.rows,
            edge: horizontal,
            offsets: [upper_offset, lower_offset],
            top,
            divider_row: vertical,
            content_top: upper_span.0,
            content_bottom: lower_span.1,
        },
    );
    // 枠が中身に 1pt まで食い込むときは、中身を切らないよう段の範囲を中身まで広げる。下の段は
    // 行の終わりから字の大きさの半分までを残す（枠の下端ちょうどで終わる行は、exact の高さの
    // 行で最後の字が折り返して隠れる。官報 1323 の 27 ページは 4 分の 1 でも折り返す）。
    let upper_top = frame
        .top
        .as_ref()
        .map_or(top, |crossing| crossing.row.min(upper_span.0));
    let lower_bottom = match &frame.bottom {
        Some(crossing) => crossing.row.max(content_bottom(lower, FRAMED_END_ROOM_EM)?),
        None => content_bottom(lower, 1.0)?,
    };
    let end = full_bottom.max(lower_bottom).checked_add(1)?;
    let height = end.checked_sub(top)?;
    if end > bottom {
        return None;
    }
    let full = TableCell::new()
        .width(widths[full_side], WidthType::Dxa)
        .add_table(assemble(full, top..full_bottom, full_offset, full_side)?)
        .add_paragraph(vertical_table_lanes::gap(1));
    let divider = frame.divider.map(|size| (horizontal, size));
    let mut upper = assemble(upper, upper_top..vertical - 1, upper_offset, split_side)?;
    let limit = if split_side == 0 { horizontal } else { right };
    split_frame::draw(
        &mut upper,
        leading,
        limit,
        frame.top.as_ref(),
        frame.middle.as_ref(),
        divider,
    );
    let mut lower = assemble(lower, vertical..lower_bottom, lower_offset, split_side)?;
    split_frame::draw(
        &mut lower,
        leading,
        limit,
        None,
        frame.bottom.as_ref(),
        divider,
    );
    let mut split = TableCell::new().width(widths[split_side], WidthType::Dxa);
    if upper_top > top {
        split = split.add_paragraph(vertical_table_lanes::gap(upper_top - top));
    }
    let split = split
        .add_table(upper)
        .add_paragraph(vertical_table_lanes::gap(1))
        .add_table(lower)
        .add_paragraph(vertical_table_lanes::gap(1));
    let cells = if region.first {
        vec![split, full]
    } else {
        vec![full, split]
    };
    let row = TableRow::new(cells)
        .row_height(height as f32)
        .height_rule(HeightRule::Exact)
        .cant_split();
    let table = Table::without_borders(vec![row])
        .set_borders(docx_rs::TableBorders::new().clear_all())
        .layout(TableLayoutType::Fixed)
        .margins(TableCellMargins::new().margin(0, 0, 0, 0))
        .width(widths.iter().sum(), WidthType::Dxa)
        .set_grid(widths.to_vec());
    Some(vec![(0, table)])
}

/// 罫線の端が丸めで字に触れる場合は、左右の本文を切らない原本位置へ寄せる。
fn region_divider(candidate: usize, bands: &[(&[StructuredBlock], f32, usize)]) -> Option<usize> {
    let (mut left_end, mut right_start) = (0, usize::MAX);
    for &(blocks, offset, side) in bands {
        for block in blocks {
            if let StructuredBlock::Paragraph { line, .. } = block {
                if side == 0 {
                    left_end = left_end.max(pdf_points_to_twips(line.top_y - offset)?);
                } else {
                    right_start = right_start.min(pdf_points_to_twips(
                        line.top_y - structured_line_max_font_size(line) - offset,
                    )?);
                }
            }
        }
    }
    if left_end > right_start {
        return None;
    }
    let edge = candidate.clamp(left_end, right_start);
    (edge.abs_diff(candidate) <= 20).then_some(edge)
}

/// 段の中身（本文の行と表）の上端と下端（twips）。下端は字の送りの余裕を含まない。
fn content_span(blocks: &[StructuredBlock]) -> Option<(u32, u32)> {
    let (mut top, mut bottom) = (f32::INFINITY, 0.0_f32);
    for block in blocks {
        let (start, end) = match block {
            StructuredBlock::Paragraph { line, .. } => (line.left_x, line.right_x),
            StructuredBlock::Table { table, .. } => {
                let bounds = positioned_table_layout_bounds(table);
                (bounds.x0, bounds.x1)
            }
            StructuredBlock::Image { .. } => return None,
        };
        top = top.min(start);
        bottom = bottom.max(end);
    }
    let twips = |points| u32::try_from(pdf_points_to_twips(points)?).ok();
    Some((twips(top)?, twips(bottom)?))
}

/// 枠で閉じた下の段で、行の終わりから枠までに少なくとも残す空き（字の大きさ比）。
const FRAMED_END_ROOM_EM: f32 = 0.5;

/// 原本の末端と、縦書きセルで最後の字が折り返さないための送り（字の大きさの `room` 倍）を
/// 含む下端。
fn content_bottom(blocks: &[StructuredBlock], room: f32) -> Option<u32> {
    let mut bottom = 0.0_f32;
    for block in blocks {
        let right = match block {
            StructuredBlock::Paragraph { line, .. } => {
                line.right_x + room * structured_line_max_font_size(line)
            }
            StructuredBlock::Table { table, .. } => positioned_table_layout_bounds(table).x1,
            StructuredBlock::Image { .. } => return None,
        };
        bottom = bottom.max(right);
    }
    u32::try_from(pdf_points_to_twips((bottom * 20.0).ceil() / 20.0)?).ok()
}
