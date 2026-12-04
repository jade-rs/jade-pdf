//! 外側を開いた原本表の境界と本文行を、罫線や共通の基線から復元する。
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

/// 同幅の横線と一部の行帯だけを区切る縦線が確認できる場合に、開いた両側を列端へ戻す。
pub(super) fn columns(
    seed: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
    horizontal: &[ParsedBounds],
) -> Option<Vec<i32>> {
    if seed.is_empty() || ys.len() < 3 || ys.windows(2).any(|p| p[0] >= p[1]) {
        return None;
    }
    let bottom = *ys.first()? as f32;
    let top = *ys.last()? as f32;
    let base = horizontal
        .iter()
        .filter(|line| finite(line) && (line.y0 - bottom).abs() <= 1.)
        .max_by(|a, b| (a.x1 - a.x0).total_cmp(&(b.x1 - b.x0)))?;
    let base = if seed.len() == 1 {
        header_envelope_with_bottom_cover(ys, vertical, horizontal, base).unwrap_or(base)
    } else {
        base
    };
    let left = coordinate(base.x0)?;
    let right = coordinate(base.x1)?;
    if left >= right || seed.iter().any(|&x| x <= left || x >= right) {
        return None;
    }
    let full_width = |line: &&ParsedBounds| {
        finite(line) && (line.x0 - base.x0).abs() <= 1. && (line.x1 - base.x1).abs() <= 1.
    };
    let spans_table = |line: &ParsedBounds| line.y0 <= bottom + 1. && line.y1 >= top - 1.;
    if !horizontal
        .iter()
        .filter(full_width)
        .any(|line| (line.y0 - top).abs() <= 1.)
        || !ys[1..ys.len() - 1].iter().any(|&y| {
            horizontal
                .iter()
                .filter(full_width)
                .any(|line| (line.y0 - y as f32).abs() <= 1.)
        })
        || vertical.iter().filter(|line| finite(line)).any(|line| {
            ((line.x0 - base.x0).abs() <= 1. || (line.x0 - base.x1).abs() <= 1.)
                && line.y1 >= bottom
                && line.y0 <= top
        })
        || !vertical
            .iter()
            .filter(|line| finite(line))
            .any(|line| line.x0 > base.x0 + 1. && line.x0 < base.x1 - 1. && spans_table(line))
    {
        return None;
    }
    let mut xs = vec![left, right];
    for line in vertical.iter().filter(|line| finite(line)) {
        let x = coordinate(line.x0)?;
        if x > left
            && x < right
            && ys
                .windows(2)
                .any(|band| line.y0 <= band[0] as f32 + 1. && line.y1 >= band[1] as f32 - 1.)
        {
            xs.push(x);
        }
    }
    xs.sort();
    xs.dedup();
    if xs.len() < 4 || seed.iter().any(|x| xs.binary_search(x).is_err()) {
        return None;
    }
    // 全高の区切りだけでは、隣り合うグラフパネルと区別できない。
    let has_partial_column = xs[1..xs.len() - 1].iter().any(|&x| {
        !vertical
            .iter()
            .any(|line| finite(line) && coordinate(line.x0) == Some(x) && spans_table(line))
    });
    if !has_partial_column {
        return None;
    }
    // 一部に無関係な横線が混在する候補を、この経路の証拠だけで受理しない。
    ys.iter()
        .all(|&y| {
            horizontal.iter().any(|line| {
                finite(line)
                    && (line.y0 - y as f32).abs() <= 1.
                    && xs.windows(2).any(|band| {
                        line.x0 <= band[0] as f32 + 1. && line.x1 >= band[1] as f32 - 1.
                    })
            })
        })
        .then_some(xs)
}

/// 左の本文に縦線がなく、右側の欄だけが全高の二本の線で囲まれる表を照合する。
pub(super) fn right_framed_columns(
    seed: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
    horizontal: &[ParsedBounds],
) -> Option<Vec<i32>> {
    let [spine, right] = *seed else {
        return None;
    };
    let [bottom, _, .., body_top, top] = *ys else {
        return None;
    };
    let base = horizontal
        .iter()
        .filter(|line| finite(line) && (line.y0 - bottom as f32).abs() <= 1.)
        .max_by(|a, b| (a.x1 - a.x0).total_cmp(&(b.x1 - b.x0)))?;
    let left = coordinate(base.x0)?;
    if left >= spine || spine >= right || (base.x1 - right as f32).abs() > 1. {
        return None;
    }
    let full_vertical = |x| {
        vertical.iter().any(|line| {
            finite(line)
                && coordinate(line.x0) == Some(x)
                && (line.y0 - bottom as f32).abs() <= 1.
                && (line.y1 - top as f32).abs() <= 1.
        })
    };
    if !full_vertical(spine)
        || !full_vertical(right)
        || !ys.iter().all(|&y| {
            horizontal.iter().any(|line| {
                finite(line)
                    && (line.y0 - y as f32).abs() <= 1.
                    && (line.x0 - base.x0).abs() <= 1.
                    && (line.x1 - base.x1).abs() <= 1.
            })
        })
    {
        return None;
    }
    let mut header = Vec::new();
    for line in vertical.iter().filter(|line| finite(line)) {
        let x = coordinate(line.x0)?;
        if !(left..spine).contains(&x) {
            continue;
        }
        if (line.y0 - body_top as f32).abs() > 1.
            || line.y1 - line.y0 < 9.
            || line.y1 > top as f32 + 1.
        {
            return None;
        }
        header.push(x);
    }
    header.sort_unstable();
    // 二重罫のすき間は、文字を持つ独立した表列として扱わない。
    header.dedup_by(|next, prior| i64::from(*next) - i64::from(*prior) <= 2);
    if header.len() < 4 || header.first() != Some(&left) {
        return None;
    }
    header.extend([spine, right]);
    Some(header)
}

/// 上端と独立した中間線の共通端点を、短く右へ張り出す実在の下端線で覆える場合に限る。
fn header_envelope_with_bottom_cover<'a>(
    ys: &[i32],
    vertical: &[ParsedBounds],
    horizontal: &'a [ParsedBounds],
    bottom: &ParsedBounds,
) -> Option<&'a ParsedBounds> {
    let top = *ys.last()? as f32;
    let mut envelope: Option<&ParsedBounds> = None;
    for candidate in horizontal.iter().filter(|line| {
        finite(line)
            && (line.y0 - top).abs() <= 1.
            && (line.x0 - bottom.x0).abs() <= 1.
            && bottom.x1 > line.x1 + 1.
    }) {
        let Some(last_column) = vertical
            .iter()
            .filter(|line| {
                finite(line)
                    && line.x0 > candidate.x0 + 1.
                    && line.x0 < candidate.x1 - 1.
                    && ys.windows(2).any(|band| {
                        line.y0 <= band[0] as f32 + 1. && line.y1 >= band[1] as f32 - 1.
                    })
            })
            .map(|line| line.x0)
            .max_by(f32::total_cmp)
        else {
            continue;
        };
        if bottom.x1 - candidate.x1 > (candidate.x1 - last_column) * 0.5
            || !ys[1..ys.len() - 1].iter().any(|&y| {
                horizontal.iter().any(|line| {
                    finite(line)
                        && (line.y0 - y as f32).abs() <= 1.
                        && (line.x0 - candidate.x0).abs() <= 1.
                        && (line.x1 - candidate.x1).abs() <= 1.
                })
            })
        {
            continue;
        }
        if envelope.is_some_and(|prior| {
            (prior.x0 - candidate.x0).abs() > 1. || (prior.x1 - candidate.x1).abs() > 1.
        }) {
            return None;
        }
        envelope.get_or_insert(candidate);
    }
    envelope
}

/// 一本の本文縦線を持つ表は、最下段の別々の数値列に共通基線がある場合にだけ広げる。
pub(super) fn has_aligned_body_values(
    xs: &[i32],
    ys: &[i32],
    text: &native_table_text::TableTextSource<'_>,
    page: usize,
) -> bool {
    let [bottom, body_top, ..] = ys else {
        return false;
    };
    let mut values = text
        .nonempty_texts(page)
        .flat_map(|item| {
            std::iter::once(item).chain(text.measured_fragments(item).into_iter().flatten())
        })
        .filter_map(|item| {
            let baseline = item
                .baseline_y
                .filter(|y| *y > *bottom as f32 && *y < *body_top as f32)?;
            if !source_numeric_table_pairs::decimal(&item.text) {
                return None;
            }
            let column = source_numeric_table_pairs::column(item, xs)?;
            (column > 0).then_some((baseline, column))
        })
        .collect::<Vec<_>>();
    values.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    values
        .windows(2)
        .any(|pair| pair[0].1 != pair[1].1 && pair[1].0 - pair[0].0 <= 0.05)
}

/// NaN・無限大・整数範囲外の値を列座標へ飽和変換しない。
fn coordinate(value: f32) -> Option<i32> {
    let rounded = f64::from(value).round();
    (rounded.is_finite() && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&rounded))
        .then_some(rounded as i32)
}

/// 正規化済みの有限な原本罫線だけを証拠にする。
fn finite(line: &ParsedBounds) -> bool {
    [line.x0, line.y0, line.x1, line.y1]
        .into_iter()
        .all(f32::is_finite)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_frame_keeps_header_columns_without_a_column_for_the_double_rule_gap() {
        let ys = [0, 30, 70, 100];
        let horizontal = ys.map(|y| ParsedBounds {
            x0: 0.,
            x1: 160.,
            y0: y as f32,
            y1: y as f32,
        });
        let mut vertical = [0., 20., 40., 41., 60., 80., 160.].map(|x| ParsedBounds {
            x0: x,
            x1: x,
            y0: if x < 80. { 70. } else { 0. },
            y1: 100.,
        });
        assert_eq!(
            right_framed_columns(&[80, 160], &ys, &vertical, &horizontal),
            Some(vec![0, 20, 40, 60, 80, 160])
        );
        vertical[6].y0 = 12.;
        assert!(right_framed_columns(&[80, 160], &ys, &vertical, &horizontal).is_none());
    }

    /// 所有する三行・四列の開いた表の線を作る。
    fn rules() -> (Vec<ParsedBounds>, Vec<ParsedBounds>) {
        let vertical = [(50., 0., 100.), (100., 70., 85.), (150., 0., 100.)]
            .into_iter()
            .map(|(x, bottom, top)| ParsedBounds {
                x0: x,
                y0: bottom,
                x1: x,
                y1: top,
            })
            .collect();
        let horizontal = [0., 70., 85., 100.]
            .into_iter()
            .map(|y| ParsedBounds {
                x0: 0.,
                y0: y,
                x1: 200.,
                y1: y,
            })
            .collect();
        (vertical, horizontal)
    }

    /// 実線がない左右端も列の範囲に含める。
    #[test]
    fn aligned_horizontal_envelope_keeps_partial_columns() {
        let (v, h) = rules();
        assert_eq!(
            columns(&[50, 150], &[0, 70, 85, 100], &v, &h),
            Some(vec![0, 50, 100, 150, 200])
        );
    }

    /// 一本の全高線と実在する見出し区切りでも、共通する横線から列を確定できる。
    #[test]
    fn one_full_height_spine_and_header_stubs_keep_the_envelope() {
        let (mut v, h) = rules();
        v[2].y0 = 70.;
        v[2].y1 = 85.;
        assert_eq!(
            columns(&[50], &[0, 70, 85, 100], &v, &h),
            Some(vec![0, 50, 100, 150, 200])
        );
    }

    /// 内部区切りが一本だけでは、見出しの三列以上を発明しない。
    #[test]
    fn one_spine_without_header_stubs_is_not_a_multicolumn_grid() {
        let (v, h) = rules();
        assert_eq!(columns(&[50], &[0, 70, 85, 100], &v[..1], &h), None);
    }

    /// 同じ高さの区切りだけで並ぶ複数のパネルを、欠けた列線のある表として扱わない。
    #[test]
    fn aligned_panels_with_only_full_height_dividers_are_not_partial_tables() {
        let (mut vertical, horizontal) = rules();
        vertical[1].y0 = vertical[0].y0;
        vertical[1].y1 = vertical[0].y1;
        assert!(columns(&[50, 100, 150], &[0, 70, 85, 100], &vertical, &horizontal).is_none());
    }

    /// 上端と本文開始線が一致するとき、短く張り出す下端線を最後の列端と誤認しない。
    #[test]
    fn single_spine_bottom_overhang_keeps_the_two_rule_header_envelope() {
        let (mut v, mut h) = rules();
        v[2].y0 = 70.;
        v[2].y1 = 85.;
        h[0].x1 = 210.;
        assert_eq!(
            columns(&[50], &[0, 70, 85, 100], &v, &h),
            Some(vec![0, 50, 100, 150, 200])
        );
    }

    /// 下端の張り出しを、従来の複数本文線を持つ候補へ一般化しない。
    #[test]
    fn bottom_overhang_does_not_relax_the_multiple_spine_envelope() {
        let (v, mut h) = rules();
        h[0].x1 = 210.;
        assert_eq!(columns(&[50, 150], &[0, 70, 85, 100], &v, &h), None);
    }

    /// 左右の不一致・短い下端・列幅に対して長すぎる張り出しは範囲の根拠にしない。
    #[test]
    fn single_spine_bottom_cover_must_share_left_and_stay_within_half_a_column() {
        let (mut v, original) = rules();
        v[2].y0 = 70.;
        v[2].y1 = 85.;
        for (left, right) in [(-10., 210.), (0., 190.), (0., 226.)] {
            let mut h = original.clone();
            h[0].x0 = left;
            h[0].x1 = right;
            assert_eq!(columns(&[50], &[0, 70, 85, 100], &v, &h), None);
        }
    }

    /// 上端以外の共通端点を独立して確認できなければ下端を切り詰めない。
    #[test]
    fn single_spine_overhang_requires_an_independent_full_width_interior_rule() {
        let (mut v, mut h) = rules();
        v[2].y0 = 70.;
        v[2].y1 = 85.;
        h[0].x1 = 210.;
        h[1].x0 = 50.;
        h[2].x0 = 50.;
        assert_eq!(columns(&[50], &[0, 70, 85, 100], &v, &h), None);
    }

    /// 下端が長くても、本文までの線や実在する見出し列がなければ採用しない。
    #[test]
    fn single_spine_overhang_requires_body_and_header_column_evidence() {
        let (v, mut h) = rules();
        h[0].x1 = 210.;
        assert_eq!(columns(&[50], &[0, 70, 85, 100], &v[..1], &h), None);
        let short = v
            .into_iter()
            .map(|mut line| {
                line.y0 = 70.;
                line.y1 = 85.;
                line
            })
            .collect::<Vec<_>>();
        assert_eq!(columns(&[50], &[0, 70, 85, 100], &short, &h), None);
    }

    /// 張り出しの上限は実在する最後の列の半幅で、直後の値を丸めて受理しない。
    #[test]
    fn single_spine_bottom_cover_uses_the_measured_half_column_boundary() {
        let (mut v, mut h) = rules();
        v[2].y0 = 70.;
        v[2].y1 = 85.;
        h[0].x1 = 225.;
        assert_eq!(
            columns(&[50], &[0, 70, 85, 100], &v, &h),
            Some(vec![0, 50, 100, 150, 200])
        );
        h[0].x1 = 225.1;
        assert_eq!(columns(&[50], &[0, 70, 85, 100], &v, &h), None);
    }

    /// 異なる二つの見出し範囲が同じ下端で覆える場合、いずれかを恣意的に選ばない。
    #[test]
    fn conflicting_header_envelopes_are_not_bottom_cover_evidence() {
        let (mut v, mut h) = rules();
        v[2].y0 = 70.;
        v[2].y1 = 85.;
        h[0].x1 = 220.;
        for y in [70., 100.] {
            h.push(ParsedBounds {
                x0: 0.,
                y0: y,
                x1: 210.,
                y1: y,
            });
        }
        assert_eq!(columns(&[50], &[0, 70, 85, 100], &v, &h), None);
    }

    /// 横線の端点だけでは内部の列境界を発明しない。
    #[test]
    fn horizontal_rules_without_internal_verticals_are_not_proof() {
        let (_, h) = rules();
        assert_eq!(columns(&[50, 150], &[0, 70, 85, 100], &[], &h), None);
    }

    /// 見出しだけの区切りでは、本文まで同じ列であると断定しない。
    #[test]
    fn short_stubs_without_a_full_height_separator_are_not_proof() {
        let (mut v, h) = rules();
        for line in &mut v {
            line.y0 = 70.;
            line.y1 = 85.;
        }
        assert_eq!(columns(&[50, 150], &[0, 70, 85, 100], &v, &h), None);
    }

    /// 表の外の枠を全ページの最大矩形として混ぜない。
    #[test]
    fn unrelated_upper_box_does_not_extend_the_envelope() {
        let (v, mut h) = rules();
        h.push(ParsedBounds {
            x0: 20.,
            y0: 150.,
            x1: 180.,
            y1: 150.,
        });
        assert_eq!(columns(&[50, 150], &[0, 70, 85, 100, 150], &v, &h), None);
    }

    /// 上下端点の不一致や第三の全幅線の欠落を受理しない。
    #[test]
    fn matching_top_bottom_and_interior_full_width_rules_are_required() {
        let (v, mut h) = rules();
        h[3].x1 += 10.;
        assert_eq!(columns(&[50, 150], &[0, 70, 85, 100], &v, &h), None);
        let (_, mut h) = rules();
        h[1].x0 = 50.;
        h[2].x0 = 50.;
        assert_eq!(columns(&[50, 150], &[0, 70, 85, 100], &v, &h), None);
    }

    /// 不明な端点や飽和castに依存して列の範囲を作らない。
    #[test]
    fn invalid_coordinates_are_not_envelope_evidence() {
        let (v, h) = rules();
        for value in [f32::NAN, f32::INFINITY, i32::MAX as f32] {
            let mut bad = h.clone();
            for line in &mut bad {
                line.x1 = value;
            }
            assert_eq!(columns(&[50, 150], &[0, 70, 85, 100], &v, &bad), None);
        }
    }
}
