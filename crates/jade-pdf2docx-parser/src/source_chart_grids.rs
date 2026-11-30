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

/// グリッドを照合した結果。異なる目盛りは追加の原本根拠を伴う。
pub struct SourceChartGridPlan {
    /// 横罫線の位置を保った左右のグリッド。
    pub grids: Vec<SourceChartGrid>,
    /// 同じ副目盛りの上に別々の主目盛りがある場合の原本枠。
    pub independent_scale_frame: Option<ParsedBounds>,
}

/// 同じ高さを持つ十分な数の水平線から、左右のグリッドを照合する。
pub fn paired_chart_grids(graphics: &[ParsedGraphicElement], width: f32) -> Vec<SourceChartGrid> {
    source_chart_grid_plan(graphics, width, false).grids
}

/// 同じ目盛りを優先し、追加の原本枠から異なる目盛りを持つ左右のグラフも照合する。
pub fn source_chart_grid_plan(
    graphics: &[ParsedGraphicElement],
    width: f32,
    allow_independent_scales: bool,
) -> SourceChartGridPlan {
    let groups = grid_groups(graphics, width);
    let mut paired = vec![false; groups.len()];
    let mut different = None;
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
    if allow_independent_scales && !paired.iter().any(|&matched| matched) {
        different = independent_pair(&groups, graphics);
        if let Some((i, j, _)) = different {
            paired[i] = true;
            paired[j] = true;
        }
    }
    SourceChartGridPlan {
        grids: groups
            .into_iter()
            .zip(paired)
            .filter_map(|(grid, paired)| paired.then_some(grid))
            .collect(),
        independent_scale_frame: different.map(|(_, _, frame)| frame),
    }
}

/// 同じ左右端で描いた長い水平線だけを候補にする。
fn grid_groups(graphics: &[ParsedGraphicElement], width: f32) -> Vec<SourceChartGrid> {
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
    groups
}

/// 同じ副目盛りと原本枠が一意なときだけ、異なる主目盛りを採用する。
fn independent_pair(
    candidates: &[SourceChartGrid],
    graphics: &[ParsedGraphicElement],
) -> Option<(usize, usize, ParsedBounds)> {
    let mut found = None;
    let mut rules = None;
    for (i, left) in candidates.iter().enumerate() {
        let first = candidates.partition_point(|right| right.left < left.right + 4.);
        for (j, right) in candidates.iter().enumerate().skip(first) {
            if right.left > left.right + 60. {
                break;
            }
            if !shared_lower_scale(left, right) {
                continue;
            }
            let rules = rules.get_or_insert_with(|| FrameRules::new(graphics));
            if let Some(frame) = rules.find(left, right) {
                if found.is_some() {
                    return None;
                }
                found = Some((i, j, frame));
            }
        }
    }
    found
}

/// 同じ間隔で並ぶ下側の三本を照合し、上側には別の二本以上があることを確認する。
fn shared_lower_scale(left: &SourceChartGrid, right: &SourceChartGrid) -> bool {
    if left.levels.len() < 5 || right.levels.len() < 5 {
        return false;
    }
    let width = left.right - left.left;
    let low = &left.levels[..3];
    let pitch = low[1] - low[0];
    (width - (right.right - right.left)).abs() <= width * 0.05
        && (4. ..=16.).contains(&pitch)
        && ((low[2] - low[1]) - pitch).abs() <= 0.3
        && low
            .iter()
            .zip(&right.levels[..3])
            .all(|(l, r)| (l - r).abs() <= 0.25)
}

/// 枠の候補になる罫線を座標順に保持する。
struct FrameRules<'a> {
    /// 高さ順の水平罫線。
    horizontal: Vec<&'a ParsedGraphicElement>,
    /// 左端順の縦仕切り。
    vertical: Vec<&'a ParsedGraphicElement>,
}

impl<'a> FrameRules<'a> {
    /// グリッドの幅を超える罫線と、上下をつなぐ長さの仕切りを集める。
    fn new(graphics: &'a [ParsedGraphicElement]) -> Self {
        let mut horizontal = Vec::new();
        let mut vertical = Vec::new();
        for graphic in graphics {
            let b = graphic.bounds;
            if b.y0 == b.y1 && b.y0.is_finite() && b.x1 - b.x0 >= 172. {
                horizontal.push(graphic);
            } else if b.x0 == b.x1 && b.x0.is_finite() && (40. ..=200.).contains(&(b.y1 - b.y0)) {
                vertical.push(graphic);
            }
        }
        horizontal.sort_by(|l, r| l.bounds.y0.total_cmp(&r.bounds.y0));
        vertical.sort_by(|l, r| l.bounds.x0.total_cmp(&r.bounds.x0));
        Self {
            horizontal,
            vertical,
        }
    }

    /// 左の表との仕切りを覆う上下罫線から、二つのグリッドの共通枠を確認する。
    fn find(&self, left: &SourceChartGrid, right: &SourceChartGrid) -> Option<ParsedBounds> {
        let low = left.levels.first()?.min(*right.levels.first()?);
        let high = left.levels.last()?.max(*right.levels.last()?);
        let first = self
            .vertical
            .partition_point(|rule| rule.bounds.x0 < left.left - 15.);
        self.vertical[first..]
            .iter()
            .take_while(|rule| rule.bounds.x0 <= left.left - 1.)
            .find_map(|divider| {
                let b = divider.bounds;
                if b.y0 > low || b.y1 < high {
                    return None;
                }
                let boundary = |y: f32| {
                    let first = self
                        .horizontal
                        .partition_point(|rule| rule.bounds.y0 < y - 2.);
                    self.horizontal[first..]
                        .iter()
                        .take_while(|rule| rule.bounds.y0 <= y + 2.)
                        .find(|rule| {
                            let r = rule.bounds;
                            let join =
                                ((rule.stroke_width + divider.stroke_width) / 2.).clamp(0.1, 2.);
                            (r.y0 - y).abs() <= join
                                && r.x0 + 40. <= left.left
                                && r.x1 >= right.right
                        })
                };
                let (bottom, top) = boundary(b.y0).zip(boundary(b.y1))?;
                Some(ParsedBounds {
                    x0: bottom.bounds.x0.max(top.bounds.x0),
                    y0: bottom.bounds.y0,
                    x1: bottom.bounds.x1.min(top.bounds.x1),
                    y1: top.bounds.y0,
                })
            })
    }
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
