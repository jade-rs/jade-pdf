//! 外側の縦線を描かない表の範囲を、共通する横罫線の端点から確認する。
use super::ParsedBounds;

/// 同じ範囲を示す横線と内部縦線から、外枠のない列端を確認する。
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
        || !vertical.iter().filter(|line| finite(line)).any(|line| {
            line.x0 > base.x0 + 1.
                && line.x0 < base.x1 - 1.
                && line.y0 <= bottom + 1.
                && line.y1 >= top - 1.
        })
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
