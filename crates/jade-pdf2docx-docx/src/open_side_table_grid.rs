//! 側辺と本文の横罫線を省いた表を、原本の列線と共通の基線から復元する。
use super::*;

/// 列線と文字を照合した、見出し二行を持つ開いた原本表。
pub(super) struct Grid {
    /// 左右の開いた辺と内側の列境界。
    pub(super) xs: Vec<i32>,
    /// 本文の反復基線と原本の罫線で確認した行境界。
    pub(super) ys: Vec<i32>,
}

/// 見出しの境界を持ち、すべての列で本文の基線が一致する表を確認する。
pub(super) fn detect(
    xs: &[i32],
    ys: &[i32],
    horizontal: &[ParsedBounds],
    vertical: &[ParsedBounds],
    text: &native_table_text::TableTextSource<'_>,
    page: usize,
) -> Option<Grid> {
    let [first_column, _, .., last_column] = xs else {
        return None;
    };
    let [bottom, .., body_top_rule, header_bottom] = ys else {
        return None;
    };
    let rule = horizontal.first()?;
    let (left, right) = (rule.x0 as i32, rule.x1 as i32);
    if xs.len() > 8
        || i64::from(*first_column) - i64::from(left) < 8
        || i64::from(right) - i64::from(*last_column) < 8
        || !(1..=3).contains(&(i64::from(*header_bottom) - i64::from(*body_top_rule)))
        || vertical.len() != 2 * xs.len()
        || horizontal
            .iter()
            .any(|line| line.x0 != rule.x0 || line.x1 != rule.x1)
    {
        return None;
    }
    let body_top = ((i64::from(*body_top_rule) + i64::from(*header_bottom) + 1) / 2) as i32;
    let headers = header_ends(xs, vertical, *bottom, *body_top_rule, *header_bottom)?;
    let xs = [left]
        .into_iter()
        .chain(xs.iter().copied())
        .chain([right])
        .collect::<Vec<_>>();
    let mut rows = body_rows(&xs, ys, *bottom, body_top, text, page)?;
    rows.extend(headers);
    Some(Grid { xs, ys: rows })
}

/// 本文列線の上下端と、最上段だけが横結合する二段見出しを照合する。
fn header_ends(
    columns: &[i32],
    vertical: &[ParsedBounds],
    bottom: i32,
    body_top: i32,
    header_bottom: i32,
) -> Option<[i32; 2]> {
    let mut ends = Vec::with_capacity(columns.len());
    for &column in columns {
        let mut lines = vertical.iter().filter(|line| line.x0 == column as f32);
        let (first, second) = (lines.next()?, lines.next()?);
        let (body, header) = if first.y0 < second.y0 {
            (first, second)
        } else {
            (second, first)
        };
        if lines.next().is_some()
            || (body.y0 - bottom as f32).abs() > 1.
            || (body.y1 - body_top as f32).abs() > 2.
            || (header.y0 - header_bottom as f32).abs() > 1.
        {
            return None;
        }
        ends.push(header.y1 as i32);
    }
    let [top, lower, rest @ ..] = ends.as_slice() else {
        return None;
    };
    let lower_height = i64::from(*lower) - i64::from(header_bottom);
    let upper_height = i64::from(*top) - i64::from(*lower);
    (lower_height >= 8
        && (upper_height - lower_height).abs() <= 2
        && rest
            .iter()
            .all(|value| (i64::from(*value) - i64::from(*lower)).abs() <= 1))
    .then_some([*lower, *top])
}

/// 各列に独立して存在する本文の基線から、空の行を作らずに共通行の境界を返す。
fn body_rows(
    xs: &[i32],
    drawn: &[i32],
    bottom: i32,
    top: i32,
    text: &native_table_text::TableTextSource<'_>,
    page: usize,
) -> Option<Vec<i32>> {
    let source = text
        .nonempty_texts(page)
        .filter_map(|item| {
            let center_x = item.bounds.x0 / 2. + item.bounds.x1 / 2.;
            let center_y = item.bounds.y0 / 2. + item.bounds.y1 / 2.;
            let baseline = item.baseline_y.filter(|y| y.is_finite())?;
            let col = column_index_for_x(center_x, xs)?;
            (center_y > bottom as f32
                && center_y < top as f32
                && item.font_size.is_finite()
                && item.font_size > 0.)
                .then_some((col, baseline, center_y, item.font_size))
        })
        .collect::<Vec<_>>();
    let main_size = source.iter().map(|r| r.3).fold(0., f32::max);
    let mut columns = vec![Vec::new(); xs.len() - 1];
    for (col, baseline, center, size) in source {
        if size >= main_size * 0.85 {
            columns[col].push((baseline, center));
        }
    }
    for column in &mut columns {
        column.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        column.dedup_by(|a, b| (a.0 - b.0).abs() <= 0.5);
    }
    let (first, rest) = columns.split_first()?;
    if first.len() < 6
        || rest.iter().any(|column| {
            first.len() != column.len()
                || first
                    .iter()
                    .zip(column)
                    .any(|(a, b)| (a.0 - b.0).abs() > 0.75)
        })
    {
        return None;
    }
    let mut rows = vec![bottom];
    for pair in first.windows(2) {
        let middle = (pair[0].1 / 2. + pair[1].1 / 2.).round() as i32;
        let boundary = drawn.iter().copied().find(|edge| {
            *edge > bottom && *edge < top && (i64::from(*edge) - i64::from(middle)).abs() <= 2
        });
        rows.push(boundary.unwrap_or(middle));
    }
    rows.push(top);
    rows.windows(2)
        .all(|pair| i64::from(pair[1]) - i64::from(pair[0]) >= 8)
        .then_some(rows)
}
