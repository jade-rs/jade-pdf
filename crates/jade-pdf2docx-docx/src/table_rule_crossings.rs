//! 別々に描かれた罫線が交差する実線でつながるとき、欠けた表の辺を照合する。
use super::{ParsedBounds, ParsedGraphicElement, normalized_bounds};

/// 中心線と原本の線幅を保つ一方向の罫線。
#[derive(Clone, Copy)]
struct Rule {
    /// 中心線に直交する向きの座標。
    fixed: f32,
    /// 中心線に沿った始点。
    start: f32,
    /// 中心線に沿った終点。
    end: f32,
    /// 原本で実際に描いた幅。
    width: f32,
}

/// 原本の線はそのままにし、交差線が覆う区間だけを表の整数化前に補う。
pub(super) fn add(
    lines: &mut Vec<ParsedGraphicElement>,
    page: usize,
    schedule_heading: impl FnOnce() -> bool,
) {
    if !lines
        .iter()
        .any(|line| !line.dashed && line.stroke_width > 1.)
        || !schedule_heading()
    {
        return;
    }
    let mut horizontal = Vec::new();
    let mut vertical = Vec::new();
    for line in lines
        .iter()
        .filter(|line| !line.dashed && line.stroke_width > 1.)
    {
        let b = normalized_bounds(line.bounds);
        if ![b.x0, b.x1, b.y0, b.y1, line.stroke_width]
            .iter()
            .all(|x| x.is_finite())
        {
            continue;
        }
        let width = line.stroke_width;
        if b.y0 == b.y1 && b.x0 < b.x1 {
            horizontal.push(Rule {
                fixed: b.y0,
                start: b.x0,
                end: b.x1,
                width,
            });
        } else if b.x0 == b.x1 && b.y0 < b.y1 {
            vertical.push(Rule {
                fixed: b.x0,
                start: b.y0,
                end: b.y1,
                width,
            });
        }
    }
    if horizontal.len() < 2 || vertical.len() < 2 {
        return;
    }
    for direction in [&mut horizontal, &mut vertical] {
        direction.sort_unstable_by(|a, b| {
            a.fixed
                .total_cmp(&b.fixed)
                .then(a.width.total_cmp(&b.width))
                .then(a.start.total_cmp(&b.start))
                .then(a.end.total_cmp(&b.end))
        });
    }
    add_covered_gaps(lines, page, &horizontal, &vertical, false);
    add_covered_gaps(lines, page, &vertical, &horizontal, true);
}

/// 同幅の交差罫線にちょうど覆われた隙間を中心線でつなぐ。
fn add_covered_gaps(
    lines: &mut Vec<ParsedGraphicElement>,
    page: usize,
    aligned: &[Rule],
    crossing: &[Rule],
    vertical: bool,
) {
    // f32の描画座標を丸める前に、交差線の中心と半幅で隙間全体を照合する。
    const TOLERANCE: f32 = 0.015;
    for pair in aligned.windows(2) {
        let [left, right] = [pair[0], pair[1]];
        let (start, end) = (left.end, right.start);
        if left.fixed != right.fixed
            || left.width != right.width
            || end.round() - start.round() <= 1.
            || ((end - start) - left.width).abs() > TOLERANCE
        {
            continue;
        }
        let middle = start + (end - start) * 0.5;
        let first = crossing.partition_point(|rule| rule.fixed < middle - TOLERANCE);
        if !crossing[first..]
            .iter()
            .take_while(|rule| rule.fixed <= middle + TOLERANCE)
            .any(|rule| {
                rule.width == left.width
                    && rule.start <= left.fixed + TOLERANCE
                    && rule.end >= left.fixed - TOLERANCE
                    && rule.fixed - rule.width * 0.5 <= start + TOLERANCE
                    && rule.fixed + rule.width * 0.5 >= end - TOLERANCE
            })
        {
            continue;
        }
        let (x0, x1, y0, y1) = if vertical {
            (left.fixed, left.fixed, start, end)
        } else {
            (start, end, left.fixed, left.fixed)
        };
        lines.push(ParsedGraphicElement {
            page,
            bounds: ParsedBounds { x0, x1, y0, y1 },
            stroke_width: left.width,
            dashed: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 交差線が覆う境界と、交差位置の手前で終わる境界を区別する。
    #[test]
    fn joins_only_gaps_covered_by_the_crossing_rule() {
        let line = |x0, y0, x1, y1| ParsedGraphicElement {
            page: 1,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 1.5,
            dashed: false,
        };
        let mut original = vec![
            line(10., 20.8, 39.45, 20.8),
            line(40.95, 20.8, 65., 20.8),
            line(10., 30.8, 39.45, 30.8),
            line(40.95, 30.8, 65., 30.8),
            line(40.2, 12., 40.2, 29.),
            line(60., 12., 60., 29.),
        ];
        add(&mut original, 1, || false);
        assert_eq!(original.len(), 6);
        add(&mut original, 1, || true);
        assert_eq!(original.len(), 7);
        assert_eq!(original[6], line(39.45, 20.8, 40.95, 20.8));
    }
}
