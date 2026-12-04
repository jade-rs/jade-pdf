//! 罫線格子から結合セルと各セル辺の罫線有無を求める。
//!
//! 格子の隣り合うマスの境界に罫線があるかを、その辺を覆う罫線区間の和で判定する。
//! 罫線のない境界で隣接するマスを 1 つのセルへまとめ（union-find）、
//! DOCX で表せない矩形でないまとまりは行ごとの横結合へ分ける。

/// 罫線 1 本（水平なら `at` が y、垂直なら x）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rule {
    /// 線の位置（水平線の y、垂直線の x）。
    pub(crate) at: f32,
    /// 線の始点（水平線の x0、垂直線の y0）。
    pub(crate) start: f32,
    /// 線の終点（水平線の x1、垂直線の y1）。
    pub(crate) end: f32,
}

/// 線の位置ずれとして許す距離（pt）。
const POSITION_TOLERANCE: f32 = 1.5;
/// 線端の隙間として許す距離（pt）。
const END_TOLERANCE: f32 = 1.5;
/// 境界のこの割合以上が罫線で覆われていれば罫線ありとみなす。
const COVERED_RATIO: f32 = 0.6;

/// 位置 `at` 付近の罫線区間が `[from, to]` を覆う割合を返す。
pub(crate) fn coverage(rules: &[Rule], at: f32, from: f32, to: f32) -> f32 {
    let (from, to) = (from.min(to), from.max(to));
    let length = to - from;
    if length <= 0.0 {
        return 0.0;
    }
    let mut intervals = rules
        .iter()
        .filter(|rule| (rule.at - at).abs() <= POSITION_TOLERANCE)
        .map(|rule| {
            (
                rule.start.min(rule.end) - END_TOLERANCE,
                rule.start.max(rule.end) + END_TOLERANCE,
            )
        })
        .filter_map(|(start, end)| {
            let start = start.max(from);
            let end = end.min(to);
            (end > start).then_some((start, end))
        })
        .collect::<Vec<_>>();
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut covered = 0.0;
    let mut current: Option<(f32, f32)> = None;
    for (start, end) in intervals {
        match current {
            Some((current_start, current_end)) if start <= current_end => {
                current = Some((current_start, current_end.max(end)));
            }
            Some((current_start, current_end)) => {
                covered += current_end - current_start;
                current = Some((start, end));
            }
            None => current = Some((start, end)),
        }
    }
    if let Some((start, end)) = current {
        covered += end - start;
    }
    covered / length
}

/// 境界が罫線で区切られているか判定する。
pub(crate) fn is_ruled(rules: &[Rule], at: f32, from: f32, to: f32) -> bool {
    coverage(rules, at, from, to) >= COVERED_RATIO
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 分割描画された罫線でも区間の和で覆われていれば区切りとみなす。
    #[test]
    fn segmented_rules_cover_the_edge() {
        let rules = [
            Rule {
                at: 10.0,
                start: 0.0,
                end: 50.0,
            },
            Rule {
                at: 10.0,
                start: 50.0,
                end: 100.0,
            },
        ];
        assert!(coverage(&rules, 10.0, 0.0, 100.0) > 0.99);
        assert!(coverage(&rules, 20.0, 0.0, 100.0) < 0.01);
    }
}
