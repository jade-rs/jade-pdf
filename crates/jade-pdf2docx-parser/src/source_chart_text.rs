//! 原本グラフの近傍にある独立ラベルの横位置を、文字列の結合で潰さない。
use crate::{ParsedBounds, SourceChartGrid};

/// 同一のTJで、確認済みグリッド付近に描かれた二つのラベルの広い間隔を残す。
pub(super) fn separates(
    grids: &[SourceChartGrid],
    left: ParsedBounds,
    right: ParsedBounds,
    baseline: f32,
    gap: f32,
    size: f32,
) -> bool {
    if grids.is_empty() || !(4. ..=24.).contains(&size) || gap < size * 0.8 {
        return false;
    }
    let in_plot = |bounds: ParsedBounds| {
        bounds.x0 < bounds.x1
            && grids.iter().any(|grid| {
                grid.left - 0.25 <= bounds.x0
                    && bounds.x1 <= grid.right + 0.25
                    && grid.bounds_near_level(
                        ParsedBounds {
                            y0: baseline,
                            ..bounds
                        },
                        (size * 3.).min(24.),
                        (size * 1.5).min(10.),
                    )
            })
    };
    in_plot(left) && in_plot(right)
}
