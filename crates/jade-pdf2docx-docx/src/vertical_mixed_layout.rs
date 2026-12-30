//! 横書きの囲みと縦書き本文が混在する原本で、本文の送りを区切り罫に合わせる。
use super::*;
use vertical_side_prose::Plan;

/// 横書きの囲みを除くと縦書きが優勢で、本文の途中に原本の区切り罫があるか確かめる。
pub(super) fn source_divider(
    parsed: &ParsedDocument,
    page: &ParsedPage,
    (width, height): (f32, f32),
    (vertical, horizontal): (usize, usize),
) -> Option<ParsedBounds> {
    if page.rotation != 0 || vertical < 50 || horizontal < 50 {
        return None;
    }
    let boxes = vertical_blocks::upright_boxes(parsed, page.page_number);
    if boxes.len() < 2 {
        return None;
    }
    let boxes_have_more_text = vertical < horizontal;
    let (vertical, horizontal) = vertical_pages::writing_counts(parsed, page.page_number, |b| {
        let x = f32::midpoint(b.x0, b.x1);
        let y = f32::midpoint(b.y0, b.y1);
        !boxes
            .iter()
            .any(|b| x > b.x0 && x < b.x1 && y > b.y0 && y < b.y1)
    });
    if vertical < 50 || vertical <= 2 * horizontal {
        return None;
    }
    let (left, upper) = (
        boxes.iter().map(|b| b.x0).reduce(f32::min)?,
        boxes.iter().map(|b| b.y1).reduce(f32::max)?,
    );
    let rules = parsed
        .graphics
        .iter()
        .filter(|g| g.page == page.page_number)
        .map(|g| normalized_bounds(g.bounds))
        .filter(|b| b.y1 - b.y0 < 1. && b.y0 > upper && (b.x0 - left).abs() <= 8.);
    let divides_prose = |b: &ParsedBounds| (0.55 * height..=0.85 * height).contains(&b.y0);
    if !boxes_have_more_text {
        let mut partial = rules
            .clone()
            .filter(|b| divides_prose(b) && (0.55 * width..0.8 * width).contains(&(b.x1 - b.x0)));
        if let Some(rule) = partial.next() {
            return partial.all(|b| (b.y0 - rule.y0).abs() < 1.).then_some(rule);
        }
    }

    // 決算公告が段の下に並ぶページでは、表の上の境界罫と本文の段間罫が両方ある。
    let right = boxes.iter().map(|b| b.x1).reduce(f32::max)?;
    let full_width = rules.filter(|b| (b.x1 - right).abs() <= 8. && b.x1 - b.x0 >= 0.8 * width);
    let boundary = full_width.clone().find(|b| b.y0 - upper <= 12.)?;
    // 枠が一行だけなら、枠の上はどこも縦書きの本文か、画像だけの段。
    if one_notice_row(&boxes) {
        return Some(boundary);
    }
    if !aligned_notice_grid(&boxes) {
        return None;
    }
    let mut dividers = full_width.filter(|b| b.y0 - upper > 12. && divides_prose(b));
    let rule = dividers.next()?;
    dividers
        .all(|b| (b.y0 - rule.y0).abs() < 1.)
        .then_some(rule)
}

/// 横書き枠が、上端と下端をそろえて一行に並んでいるか確かめる。
fn one_notice_row(boxes: &[ParsedBounds]) -> bool {
    boxes
        .windows(2)
        .all(|pair| (pair[0].y0 - pair[1].y0).abs() <= 1. && (pair[0].y1 - pair[1].y1).abs() <= 1.)
}

/// 横書き枠が同じ列境界を持つ複数の行に並んでいるか確かめる。
fn aligned_notice_grid(boxes: &[ParsedBounds]) -> bool {
    let mut boxes = boxes.to_vec();
    boxes.sort_by(|a, b| b.y1.total_cmp(&a.y1));
    let groups = boxes
        .chunk_by(|a, b| (a.y0 - b.y0).abs() <= 1. && (a.y1 - b.y1).abs() <= 1.)
        .map(|group| {
            let mut row = group.to_vec();
            row.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            row
        })
        .collect::<Vec<_>>();
    groups.len() >= 2
        && groups[0].len() >= 2
        && groups.iter().all(|row| {
            row.len() == groups[0].len()
                && row.windows(2).all(|pair| pair[0].x1 < pair[1].x0)
                && row
                    .iter()
                    .zip(&groups[0])
                    .all(|(a, b)| (a.x0 - b.x0).abs() <= 1. && (a.x1 - b.x1).abs() <= 1.)
        })
        && groups.windows(2).all(|pair| pair[0][0].y0 > pair[1][0].y1)
}

/// 同じ送り範囲で区切り罫の両側にある本文を、一行の罫なし表に収める。
pub(super) fn plans(
    blocks: &[StructuredBlock],
    divider: ParsedBounds,
    origin: f32,
) -> BTreeMap<usize, Plan> {
    let cut = f32::midpoint(divider.x0, divider.x1);
    let lane = |block| lane_of(block, divider, origin, cut);
    let mut plans = BTreeMap::new();
    let mut start = 0;
    while start < blocks.len() {
        if lane(&blocks[start]).is_none() {
            start += 1;
            continue;
        }
        let mut end = start;
        let mut lanes = [Vec::new(), Vec::new()];
        while let Some((side, line)) = blocks.get(end).and_then(lane) {
            lanes[side].push(line);
            end += 1;
        }
        if let Some(previous) = start.checked_sub(1)
            && let Some(plan) = assemble(
                &blocks[start..end],
                lanes,
                [origin, cut],
                blocks[previous].bottom_y(),
                end - 1,
            )
        {
            plans.insert(start, plan);
        }
        start = end;
    }
    plans
}

/// 原本罫線の範囲にあり、片側だけに収まる本文行を返す。
fn lane_of(
    block: &StructuredBlock,
    divider: ParsedBounds,
    origin: f32,
    cut: f32,
) -> Option<(usize, &StructuredTextLine)> {
    let StructuredBlock::Paragraph {
        line, tabs: None, ..
    } = block
    else {
        return None;
    };
    if line.top_y < divider.y0 || line.top_y > divider.y1 {
        return None;
    }
    if line.left_x >= origin && line.right_x <= cut {
        Some((0, line))
    } else if line.left_x >= cut {
        Some((1, line))
    } else {
        None
    }
}

/// 両側の文字が収まり、送りが各側で独立して計算できるときに表を組む。
fn assemble(
    blocks: &[StructuredBlock],
    [left, right]: [Vec<&StructuredTextLine>; 2],
    [origin, cut]: [f32; 2],
    previous_bottom: f32,
    last: usize,
) -> Option<Plan> {
    if left.is_empty() || right.is_empty() {
        return None;
    }
    let top = blocks.iter().map(StructuredBlock::top_y).reduce(f32::max)?;
    let bottom = blocks
        .iter()
        .map(StructuredBlock::bottom_y)
        .reduce(f32::min)?;
    let far = right
        .iter()
        .map(|line| line.right_x + 0.5 * structured_line_max_font_size(line))
        .reduce(f32::max)?;
    let widths = [
        pdf_points_to_twips(cut - origin)?,
        pdf_points_to_twips(far - cut)?,
    ];
    let before = pdf_vertical_blank_gap_between_y(previous_bottom, top)?;
    if widths.contains(&0) {
        return None;
    }
    let cell = |width| TableCell::new().width(width, WidthType::Dxa);
    let cells = vec![
        vertical_table_lanes::prose_within(cell(widths[0]), &left, origin, cut, top)?.0,
        vertical_table_lanes::prose_within(cell(widths[1]), &right, cut, far, top)?.0,
    ];
    Some(Plan {
        last,
        before,
        bottom,
        table: vertical_table_pairs::without_borders(cells, widths.to_vec(), 0),
    })
}
