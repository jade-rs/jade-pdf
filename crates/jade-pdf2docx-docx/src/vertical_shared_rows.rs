//! 比較表と全幅の本文・表が混在する縦書きページで、同じ送りにある本文断片を揃える。
use super::*;

/// 原本罫線で確認した比較表の前後で、両側の本文が共有する送りを重ねる。
pub(super) fn align(
    blocks: &mut Vec<StructuredBlock>,
    page: &ParsedPage,
    rules: &table_rule_topology::PageRules<'_>,
    origin: f32,
) {
    let mut rows = Vec::new();
    for (index, pair) in blocks.windows(2).enumerate() {
        let [
            StructuredBlock::Table { table: left, .. },
            StructuredBlock::Table { table: right, .. },
        ] = pair
        else {
            continue;
        };
        let Some([left, right]) =
            vertical_table_pairs::source_pair(left, right, page, rules, origin)
        else {
            continue;
        };
        let before = &blocks[..index];
        let start = before
            .iter()
            .rposition(|b| !matches!(b, StructuredBlock::Paragraph { .. }))
            .map_or(0, |i| i + 1);
        let after = &blocks[index + 2..];
        let Some(end) = after
            .iter()
            .position(|b| !matches!(b, StructuredBlock::Paragraph { .. }))
        else {
            continue;
        };
        let StructuredBlock::Table { table: full, .. } = &after[end] else {
            continue;
        };
        let full = normalized_bounds(positioned_table_layout_bounds(full));
        if full.x0 > left.x0
            || full.x1 < right.x1
            || full.y1 > left.y0.min(right.y0)
            || vertical_pages::tier_of(page, full.y1) != vertical_pages::tier_of(page, left.y1)
            || !vertical_table_pairs::has_source_ends(rules.rules(page.page_number), full)
        {
            continue;
        }
        let divider = f32::midpoint(left.x1, right.x0);
        let preceding = shared_rows(&before[start..], origin, divider, page.width)
            .filter(|(i, _)| before[start + i + 1].bottom_y() >= left.y1.max(right.y1))
            .map(|(i, stop)| (start + i, stop));
        let following = shared_rows(&after[..end], origin, divider, page.width)
            .filter(|(i, _)| after[*i].top_y() <= left.y0.min(right.y0))
            .map(|(i, stop)| (index + 2 + i, stop));
        let mut preceding = preceding.peekable();
        let Some(first) = preceding.next() else {
            continue;
        };
        let mut following = following.peekable();
        let Some(last) = following.next() else {
            continue;
        };
        if preceding.peek().is_some() && following.peek().is_some() {
            rows.extend(std::iter::once(first).chain(preceding));
            rows.extend(std::iter::once(last).chain(following));
        }
    }
    let mut removed = Vec::with_capacity(rows.len());
    for (index, stop) in rows {
        let (left, right) = blocks.split_at_mut(index + 1);
        if split_body_row_tabs::merge_positioned_tab(
            &mut left[index],
            &mut right[0],
            stop,
            TabValueType::Left,
        ) {
            removed.push(index + 1);
        }
    }
    if !removed.is_empty() {
        let mut removed = removed.into_iter().peekable();
        let mut index = 0;
        blocks.retain(|_| {
            let keep = removed.next_if_eq(&index).is_none();
            index += 1;
            keep
        });
    }
}

/// 同じ行高と送り位置で、表の段間をまたがない二つの本文断片だけを選ぶ。
fn shared_rows(
    blocks: &[StructuredBlock],
    origin: f32,
    divider: f32,
    width: f32,
) -> impl Iterator<Item = (usize, usize)> + '_ {
    blocks
        .windows(2)
        .enumerate()
        .filter_map(move |(index, pair)| {
            let [
                StructuredBlock::Paragraph {
                    line: left,
                    tabs: None,
                    ..
                },
                StructuredBlock::Paragraph {
                    line: right,
                    tabs: None,
                    ..
                },
            ] = pair
            else {
                return None;
            };
            let size = structured_line_max_font_size(left);
            let same_y = |y: f32| (left.top_y - y).abs() <= 0.05;
            if !(same_y(right.top_y)
                && native_line_pitch::height_twips(size)?
                    == native_line_pitch::height_twips(structured_line_max_font_size(right))?
                && left.left_x >= origin
                && left.right_x + size <= divider
                && right.left_x >= divider
                && right.right_x + size <= width)
                || left
                    .runs
                    .iter()
                    .chain(&right.runs)
                    .any(|run| run.style.ruby.is_some())
                || index
                    .checked_sub(1)
                    .is_some_and(|i| same_y(blocks[i].top_y()))
                || blocks
                    .get(index + 2)
                    .is_some_and(|next| same_y(next.top_y()))
            {
                return None;
            }
            Some((index, pdf_points_to_twips(right.left_x - origin)?))
        })
}
