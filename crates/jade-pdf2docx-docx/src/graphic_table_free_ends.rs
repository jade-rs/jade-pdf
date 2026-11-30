//! 表の内部列として採用する縦線の端点が、実在する罫線へ接続しているか確認する。
use super::{ParsedBounds, TABLE_RULE_JOIN_TOLERANCE_PT};

/// 複数の実在する横罫線を横切る自由端の棒を、部分罫線の列境界と断定しない。
pub(super) fn has_unanchored_column(
    xs: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
    horizontal: &[ParsedBounds],
) -> bool {
    check(xs, ys, vertical, horizontal, false)
}

/// 横線の共通端点で確認した開いた表だけ、同じ行帯内の列線の中断を許す。
pub(super) fn has_unanchored_open_side_column(
    xs: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
    horizontal: &[ParsedBounds],
) -> bool {
    check(xs, ys, vertical, horizontal, true)
}

/// 列全体を覆う線分の証拠がない場合は、既存の自由端検査を維持する。
fn check(
    xs: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
    horizontal: &[ParsedBounds],
    allow_band_interruptions: bool,
) -> bool {
    if xs.len() < 3 || ys.len() < 2 {
        return false;
    }
    let bottom = ys[0] as f32;
    let top = ys[ys.len() - 1] as f32;
    let tolerance = TABLE_RULE_JOIN_TOLERANCE_PT as f32;
    xs[1..xs.len() - 1].iter().any(|&x| {
        if allow_band_interruptions {
            match interruption(x, ys, vertical, tolerance) {
                Interruption::WithinBand => return false,
                Interruption::CrossesRow => return true,
                Interruption::None => {}
            }
        }
        vertical.iter().any(|line| {
            if (line.x0 - x as f32).abs() > 1. || line.y1 < bottom || line.y0 > top {
                return false;
            }
            // 横線のない見出し内で止まる区切りや二重罫線の中断は従来の結合表経路へ残す。
            let crossings = ys[1..ys.len() - 1]
                .iter()
                .filter(|&&row| {
                    let y = row as f32;
                    y > line.y0 + tolerance
                        && y < line.y1 - tolerance
                        && horizontal.iter().any(|h| {
                            (h.y0 - y).abs() <= 1.
                                && h.x0 <= line.x0 + tolerance
                                && h.x1 >= line.x0 - tolerance
                        })
                })
                .take(2)
                .count();
            if crossings < 2 {
                return false;
            }
            [line.y0, line.y1].into_iter().any(|y| {
                y > bottom + tolerance
                    && y < top - tolerance
                    && !horizontal.iter().any(|h| {
                        (h.y0 - y).abs() <= tolerance
                            && h.x0 <= line.x0 + tolerance
                            && h.x1 >= line.x0 - tolerance
                    })
                    && !vertical.iter().any(|other| {
                        (other.x0 - line.x0).abs() <= 1.
                            && other.y0 <= y + tolerance
                            && other.y1 >= y - tolerance
                            && (other.y0 < y - tolerance && line.y0 == y
                                || other.y1 > y + tolerance && line.y1 == y)
                    })
            })
        })
    })
}

/// 上下端へ達する同一直線の線分間に、物理行の境界を横切る欠落があるか。
enum Interruption {
    /// 同じ列の上下端を結ぶ独立した線分の根拠がない。
    None,
    /// 全ての欠落が一つずつの行帯の内側に収まる。
    WithinBand,
    /// 少なくとも一つの欠落が行の境界に達する。
    CrossesRow,
}

/// 外側に接続した実線分の和集合を調べ、離れた棒や横線をまたぐ穴を列線にしない。
fn interruption(x: i32, ys: &[i32], vertical: &[ParsedBounds], tolerance: f32) -> Interruption {
    let bottom = ys[0] as f32;
    let top = ys[ys.len() - 1] as f32;
    let mut intervals = vertical
        .iter()
        .filter(|line| {
            [line.x0, line.y0, line.x1, line.y1]
                .into_iter()
                .all(f32::is_finite)
                && (line.x0 - x as f32).abs() <= 1.
                && line.y0 < line.y1
                && line.y0 < top
                && line.y1 > bottom
        })
        .map(|line| (line.y0.max(bottom), line.y1.min(top)))
        .collect::<Vec<_>>();
    if intervals.len() < 2 {
        return Interruption::None;
    }
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    if intervals[0].0 > bottom + tolerance
        || !intervals.iter().any(|line| line.1 >= top - tolerance)
    {
        return Interruption::None;
    }
    let mut end = intervals[0].1;
    let mut interrupted = false;
    for &(next, upper) in &intervals[1..] {
        if next > end + tolerance {
            if !ys
                .windows(2)
                .any(|band| end > band[0] as f32 + tolerance && next < band[1] as f32 - tolerance)
            {
                return Interruption::CrossesRow;
            }
            interrupted = true;
        }
        end = end.max(upper);
    }
    if interrupted {
        Interruption::WithinBand
    } else {
        Interruption::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 同じ格子上で、実在する横線と途中までの縦線を作る。
    fn geometry() -> (Vec<ParsedBounds>, Vec<ParsedBounds>) {
        let vertical = vec![ParsedBounds {
            x0: 100.,
            x1: 100.,
            y0: 0.,
            y1: 250.,
        }];
        let horizontal = [0., 100., 200., 300.]
            .into_iter()
            .map(|y| ParsedBounds {
                x0: 0.,
                x1: 200.,
                y0: y,
                y1: y,
            })
            .collect();
        (vertical, horizontal)
    }

    /// 二つの横線を横切って止まる棒は、そのまま列境界へ採用しない。
    #[test]
    fn crossing_free_end_is_not_a_column_boundary() {
        let (v, h) = geometry();
        assert!(has_unanchored_column(
            &[0, 100, 200],
            &[0, 100, 200, 300],
            &v,
            &h
        ));
    }

    /// 列位置へ届かない同じ高さの横線を、端点の接続として扱わない。
    #[test]
    fn distant_horizontal_does_not_anchor_the_endpoint() {
        let (v, mut h) = geometry();
        h.push(ParsedBounds {
            x0: 0.,
            x1: 50.,
            y0: 250.,
            y1: 250.,
        });
        assert!(has_unanchored_column(
            &[0, 100, 200],
            &[0, 100, 200, 300],
            &v,
            &h
        ));
    }

    /// 分割線の継続や実在する部分横罫線へ接続した端点は、自由端として数えない。
    #[test]
    fn actual_junction_or_collinear_continuation_keeps_a_boundary() {
        let (v, h) = geometry();
        let mut joined = h.clone();
        joined.push(ParsedBounds {
            x0: 80.,
            x1: 120.,
            y0: 250.,
            y1: 250.,
        });
        assert!(!has_unanchored_column(
            &[0, 100, 200],
            &[0, 100, 200, 300],
            &v,
            &joined
        ));
        let mut continued = v;
        continued.push(ParsedBounds {
            x0: 100.,
            x1: 100.,
            y0: 250.,
            y1: 300.,
        });
        assert!(!has_unanchored_column(
            &[0, 100, 200],
            &[0, 100, 200, 300],
            &continued,
            &h
        ));
    }
}
