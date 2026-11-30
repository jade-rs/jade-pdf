//! 座標が対応する独立したグラフの水平グリッドを見つける。
use crate::{ParsedBounds, ParsedGraphicElement};
use std::collections::BTreeMap;

/// 左右端が異なる多数の線を含む図では、グリッドの組合せ探索を抑える。
const MAX_GRID_SPANS: usize = 128;

/// 同じ左右端に描かれた水平のグリッド線。
pub struct SourceChartGrid {
    /// グリッドの左端。
    pub left: f32,
    /// グリッドの右端。
    pub right: f32,
    /// 下から上へのグリッド線の高さ。
    pub levels: Vec<f32>,
}

/// 同じ高さを持つ十分な数の水平線から、左右のグリッドを照合する。
pub fn paired_chart_grids(graphics: &[ParsedGraphicElement], width: f32) -> Vec<SourceChartGrid> {
    if graphics.len() < 8 {
        return Vec::new();
    }
    let mut groups = BTreeMap::<(u32, u32), SourceChartGrid>::new();
    for graphic in graphics {
        let ParsedBounds { x0, x1, y0, y1 } = graphic.bounds;
        let span = x1 - x0;
        if y0 != y1
            || !y0.is_finite()
            || !x0.is_finite()
            || x0 < 0.
            || x1 > width
            || !(64. ..=width / 3.).contains(&span)
            || !(0.1..=2.).contains(&graphic.stroke_width)
        {
            continue;
        }
        groups
            .entry((x0.to_bits(), x1.to_bits()))
            .or_insert_with(|| SourceChartGrid {
                left: x0,
                right: x1,
                levels: Vec::new(),
            })
            .levels
            .push(y0);
        if groups.len() > MAX_GRID_SPANS {
            return Vec::new();
        }
    }
    let mut groups = groups.into_values().collect::<Vec<_>>();
    groups.retain_mut(|grid| {
        grid.levels.sort_unstable_by(f32::total_cmp);
        grid.levels.dedup();
        grid.levels.len() >= 4
    });
    let mut paired = vec![false; groups.len()];
    for (i, left) in groups.iter().enumerate() {
        let first = groups.partition_point(|right| right.left < left.right + 4.);
        for (j, right) in groups.iter().enumerate().skip(first) {
            if right.left > left.right + 60. {
                break;
            }
            if matched_levels(&left.levels, &right.levels) {
                paired[i] = true;
                paired[j] = true;
            }
        }
    }
    let grids: Vec<_> = groups
        .into_iter()
        .zip(paired)
        .filter_map(|(grid, paired)| paired.then_some(grid))
        .collect();
    grids
}

/// 高さの近い線が両方に複数あり、一行の下線同士の偶然の一致ではないことを確かめる。
fn matched_levels(left: &[f32], right: &[f32]) -> bool {
    let mut matches = 0;
    let mut right = right.iter().copied().peekable();
    for &y in left {
        while right.peek().is_some_and(|other| *other < y - 3.) {
            right.next();
        }
        if right.next_if(|other| *other <= y + 3.).is_some() {
            matches += 1;
            if matches == 4 {
                return true;
            }
        }
    }
    false
}

/// 横の罫線を出力範囲と照合するとき、目盛りの上下の余白を限定する。
impl SourceChartGrid {
    /// 近傍に原本グリッド線があることを確認する。
    pub fn bounds_near_level(&self, bounds: ParsedBounds, below: f32, above: f32) -> bool {
        let index = self.levels.partition_point(|&y| y < bounds.y0 - below);
        self.levels
            .get(index)
            .is_some_and(|&y| y <= bounds.y0 + above)
    }
}
