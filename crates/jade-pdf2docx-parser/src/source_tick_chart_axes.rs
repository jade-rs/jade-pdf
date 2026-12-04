//! 実線で接続された軸と目盛りから、隣接グラフの表示範囲を確認する。
use crate::{ParsedBounds, ParsedGraphicElement, ParsedTextElement, SourceChartGrid};
use std::collections::BTreeMap;

/// 一つのプロットの左軸と、短い目盛りの実座標。
struct Axis {
    left: f32,
    right: f32,
    levels: Vec<f32>,
}

/// 短い目盛りから確認できる、横に並んだ三つ以上のプロット。
pub struct SourceTickChartAxes(Vec<Axis>);

impl SourceTickChartAxes {
    /// 下軸、縦軸、等間隔の短い目盛りが同じ点でつながるプロットを確認する。
    pub fn detect(graphics: &[ParsedGraphicElement], page_width: f32) -> Option<Self> {
        if graphics.len() < 21 {
            return None;
        }
        let verticals = graphics.iter().filter_map(|g| {
            let b = g.bounds;
            (!g.dashed
                && g.stroke_width > 0.
                && b.x0 == b.x1
                && (0. ..=page_width).contains(&b.x0)
                && (40. ..=240.).contains(&(b.y1 - b.y0)))
            .then_some(b)
        });
        if verticals.clone().take(3).count() < 3 {
            return None;
        }
        let mut rules = verticals
            .clone()
            .map(|b| (b.x0.to_bits(), Vec::new()))
            .collect::<BTreeMap<_, _>>();
        for graphic in graphics.iter().filter(|g| !g.dashed && g.stroke_width > 0.) {
            let b = graphic.bounds;
            let width = b.x1 - b.x0;
            if b.y0 == b.y1
                && b.y0.is_finite()
                && b.x0 >= 0.
                && b.x1 <= page_width
                && ((1. ..=4.).contains(&width) || (64. ..=page_width / 3.).contains(&width))
                && let Some(lines) = rules.get_mut(&b.x0.to_bits())
            {
                lines.push(b);
            }
        }
        let mut axes = verticals
            .filter_map(|b| {
                let lines = rules.get(&b.x0.to_bits())?;
                let base = lines
                    .iter()
                    .find(|line| line.y0 == b.y0 && line.x1 - b.x0 >= 64.)?;
                let mut levels = vec![b.y0];
                levels.extend(lines.iter().filter_map(|line| {
                    (line.x1 - b.x0 <= 4. && b.y0 < line.y0 && line.y0 <= b.y1).then_some(line.y0)
                }));
                levels.sort_unstable_by(f32::total_cmp);
                levels.dedup();
                if levels.len() < 6 || (levels.last()? - b.y1).abs() > 0.5 {
                    return None;
                }
                let pitch = (levels.last()? - levels[0]) / (levels.len() - 1) as f32;
                ((6. ..=32.).contains(&pitch)
                    && levels
                        .windows(2)
                        .all(|pair| (pair[1] - pair[0] - pitch).abs() <= 0.5))
                .then_some(Axis {
                    left: b.x0,
                    right: base.x1,
                    levels,
                })
            })
            .collect::<Vec<_>>();
        axes.sort_unstable_by(|a, b| a.left.total_cmp(&b.left));
        axes.windows(3)
            .any(|axes| axes.windows(2).all(|pair| pair[0].parallel_to(&pair[1])))
            .then_some(Self(axes))
    }

    /// 三つの同じ数値が、それぞれ隣接するプロットの同じ段の目盛りに対応する。
    pub fn confirms(&self, row: &[&ParsedTextElement]) -> bool {
        let mut labels = row
            .iter()
            .copied()
            .filter(|text| !text.text.trim().is_empty());
        let (Some(first), Some(second), Some(third), None) =
            (labels.next(), labels.next(), labels.next(), labels.next())
        else {
            return false;
        };
        let label = first.text.trim();
        if label.len() > 8
            || !label.bytes().all(|digit| digit.is_ascii_digit())
            || [second, third].iter().any(|text| text.text.trim() != label)
        {
            return false;
        }
        self.0.windows(3).any(|axes| {
            if !axes.windows(2).all(|pair| pair[0].parallel_to(&pair[1])) {
                return false;
            }
            let level = axes[0].label_level(first);
            level.is_some()
                && axes[1].label_level(second) == level
                && axes[2].label_level(third) == level
        })
    }

    /// 隣接する三つの組に属する軸だけを、描画との照合に使う。
    pub(crate) fn into_grids(self) -> Vec<SourceChartGrid> {
        let selected = self.participating_axes();
        self.0
            .into_iter()
            .zip(selected)
            .filter(|(_, keep)| *keep)
            .map(|(axis, _)| SourceChartGrid {
                left: axis.left,
                right: axis.right,
                levels: axis.levels,
            })
            .collect()
    }

    /// 確認済みの軸で囲まれた、データ描画の範囲。
    pub fn plot_bounds(&self) -> impl Iterator<Item = ParsedBounds> + '_ {
        self.0
            .iter()
            .zip(self.participating_axes())
            .filter(|(_, keep)| *keep)
            .map(|(axis, _)| ParsedBounds {
                x0: axis.left,
                x1: axis.right,
                y0: axis.levels[0],
                y1: axis.levels[axis.levels.len() - 1],
            })
    }

    fn participating_axes(&self) -> Vec<bool> {
        let mut selected = vec![false; self.0.len()];
        for (index, axes) in self.0.windows(3).enumerate() {
            if axes.windows(2).all(|pair| pair[0].parallel_to(&pair[1])) {
                selected[index..index + 3].fill(true);
            }
        }
        selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.7,
            dashed: false,
        }
    }

    fn label(axis_x: f32, baseline: f32) -> ParsedTextElement {
        ParsedTextElement {
            page: 0,
            text: "120".into(),
            baseline_y: Some(baseline),
            bounds: ParsedBounds {
                x0: axis_x - 17.,
                y0: baseline,
                x1: axis_x - 5.,
                y1: baseline + 7.,
            },
            font_size: 7.,
            font_name: None,
            font_weight: None,
            fill_color: None,
            fill_stroke_width: None,
            source_background: None,
        }
    }

    fn plots() -> (Vec<ParsedGraphicElement>, [ParsedTextElement; 3]) {
        let mut graphics = Vec::new();
        let labels = std::array::from_fn(|i| {
            let x = 70. + i as f32 * 170.;
            let bottom = 150. - i as f32 * 0.35;
            graphics.extend([
                rule(x, bottom, x + 140., bottom),
                rule(x, bottom, x, bottom + 120.),
            ]);
            for tick in 1..=6 {
                let level = bottom + tick as f32 * 20.;
                graphics.push(rule(x, level, x + 2., level));
            }
            label(x, bottom + 100. - 2.5)
        });
        (graphics, labels)
    }

    #[test]
    fn aligned_plot_ticks_allow_small_baseline_drift() {
        let (graphics, mut labels) = plots();
        let axes = SourceTickChartAxes::detect(&graphics, 600.).unwrap();
        assert!(axes.confirms(&[&labels[0], &labels[1], &labels[2]]));
        labels[2].baseline_y = labels[2].baseline_y.map(|baseline| baseline - 20.);
        assert!(!axes.confirms(&[&labels[0], &labels[1], &labels[2]]));
        labels[2] = labels[1].clone();
        assert!(!axes.confirms(&[&labels[0], &labels[1], &labels[2]]));
    }

    #[test]
    fn similar_labels_without_connected_ticks_are_not_chart_evidence() {
        let (mut graphics, labels) = plots();
        let last = graphics.last_mut().unwrap();
        last.bounds.x0 += 0.25;
        assert!(SourceTickChartAxes::detect(&graphics, 600.).is_none());

        let (graphics, _) = plots();
        let axes = SourceTickChartAxes::detect(&graphics, 600.).unwrap();
        let mut different_value = labels[2].clone();
        different_value.text = "125".into();
        assert!(!axes.confirms(&[&labels[0], &labels[1], &different_value]));
    }
}

impl Axis {
    /// 同じ高さにある、幅と目盛り間隔が近い独立のプロットを照合する。
    fn parallel_to(&self, other: &Self) -> bool {
        let width = self.right - self.left;
        (4. ..=60.).contains(&(other.left - self.right))
            && (width - (other.right - other.left)).abs() <= width * 0.04
            && self.levels.len() == other.levels.len()
            && self
                .levels
                .iter()
                .zip(&other.levels)
                .all(|(l, r)| (l - r).abs() <= 1.)
    }

    /// 縦軸のすぐ左で、目盛りが文字の実基線から一em内にあることを確認する。
    fn label_level(&self, label: &ParsedTextElement) -> Option<usize> {
        let y = label.baseline_y?;
        let size = label.font_size;
        if !(4. ..=12.).contains(&size)
            || !(0.5..=size * 2.).contains(&(self.left - label.bounds.x1))
        {
            return None;
        }
        self.levels
            .iter()
            .position(|level| (0.5..=size * 0.7).contains(&(level - y)))
    }
}
