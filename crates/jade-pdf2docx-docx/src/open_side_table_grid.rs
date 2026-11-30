//! 外側の縦線を描かない表の範囲を、共通する横罫線の端点から確認する。
use super::ParsedBounds;

/// 三本以上の同じ全幅横線と内部縦線が確認できる場合だけ、開いた両側を列端へ戻す。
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
