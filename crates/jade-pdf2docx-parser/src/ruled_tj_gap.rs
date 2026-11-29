//! 実測済みTJ断片の間を通る、同じページ座標系の実縦罫線だけを結合の境界にする。
use crate::{ParsedBounds, ParsedGraphicElement, ParsedTextElement, decode::DecodeBudget};

/// 未知の位置や破線を使わず、文字にも重ならない正幅の縦strokeを追加確保なしで照合する。
pub(crate) fn separates(
    budget: &DecodeBudget,
    rules: &[ParsedGraphicElement],
    previous: &ParsedTextElement,
    current: ParsedBounds,
    baseline: f32,
) -> bool {
    let left = previous.bounds;
    if ![left.x0, left.x1, current.x0, current.x1, baseline]
        .into_iter()
        .all(f32::is_finite)
        || left.x0 >= left.x1
        || current.x0 >= current.x1
        || left.x1 >= current.x0
        || previous.baseline_y.is_none()
        || !crate::text_baseline::compatible(previous.baseline_y, Some(baseline))
    {
        return false;
    }
    for rule in rules {
        if budget.is_stopped() {
            return false;
        }
        let b = rule.bounds;
        if rule.page != previous.page
            || rule.dashed
            || ![b.x0, b.x1, b.y0, b.y1, rule.stroke_width]
                .into_iter()
                .all(f32::is_finite)
            || rule.stroke_width <= 0.
            || b.x0 != b.x1
        {
            continue;
        }
        let half = rule.stroke_width * 0.5;
        if left.x1 < b.x0 - half
            && b.x0 + half < current.x0
            && b.y0.min(b.y1) < baseline
            && baseline < b.y0.max(b.y1)
        {
            return true;
        }
    }
    false
}
