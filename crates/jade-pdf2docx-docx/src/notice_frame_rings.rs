//! 二重罫の囲みで、外罫の内側に平行に引かれた細い枠（内線）を見つける。
use super::*;

/// 外罫から内線までの最大の間隔（pt）。官報の二重罫は約 2.1pt。
const MAX_INSET: f32 = 4.0;
/// 四辺の間隔と罫線の端の一致に許す幅（pt）。
const INSET_TOLERANCE: f32 = 0.3;

/// 外罫と同じ間隔で四辺そろって内側に引かれた枠を、位置と最も太い線幅で返す。
pub(super) fn inner_ring(
    graphics: &[ParsedGraphicElement],
    page: usize,
    frame: ParsedBounds,
) -> Option<(ParsedBounds, f32)> {
    let rules: Vec<_> = graphics
        .iter()
        .filter(|g| g.page == page && !g.dashed)
        .map(|g| (normalized_bounds(g.bounds), g.stroke_width))
        .collect();
    rules.iter().find_map(|(rule, _)| {
        let inset = rule.x0 - frame.x0;
        if rule.x0 != rule.x1 || !(INSET_TOLERANCE..=MAX_INSET).contains(&inset) {
            return None;
        }
        let ring = ParsedBounds {
            x0: frame.x0 + inset,
            y0: frame.y0 + inset,
            x1: frame.x1 - inset,
            y1: frame.y1 - inset,
        };
        let sides = [
            side(&rules, true, ring.x0, (ring.y0, ring.y1))?,
            side(&rules, true, ring.x1, (ring.y0, ring.y1))?,
            side(&rules, false, ring.y0, (ring.x0, ring.x1))?,
            side(&rules, false, ring.y1, (ring.x0, ring.x1))?,
        ];
        let [x0, x1, y0, y1] = sides.map(|(at, _)| at);
        let stroke = sides
            .into_iter()
            .map(|(_, stroke)| stroke)
            .fold(0., f32::max);
        Some((ParsedBounds { x0, y0, x1, y1 }, stroke))
    })
}

/// 指定の位置に、辺の全長を覆う縦（`vertical`）または横の罫線があれば、その位置と線幅を返す。
fn side(
    rules: &[(ParsedBounds, f32)],
    vertical: bool,
    at: f32,
    (start, end): (f32, f32),
) -> Option<(f32, f32)> {
    let near = |a: f32, b: f32| (a - b).abs() <= INSET_TOLERANCE;
    rules.iter().find_map(|&(rule, stroke)| {
        let (cross0, cross1, along0, along1) = if vertical {
            (rule.x0, rule.x1, rule.y0, rule.y1)
        } else {
            (rule.y0, rule.y1, rule.x0, rule.x1)
        };
        (cross0 == cross1
            && near(cross0, at)
            && along0 <= start + INSET_TOLERANCE
            && along1 >= end - INSET_TOLERANCE)
            .then_some((cross0, stroke))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 枠の辺にする罫線。
    fn rule(x0: f32, y0: f32, x1: f32, y1: f32, stroke_width: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width,
            dashed: false,
        }
    }

    /// 4 本の罫線で閉じた長方形。
    fn rectangle(b: ParsedBounds, stroke_width: f32) -> Vec<ParsedGraphicElement> {
        vec![
            rule(b.x0, b.y0, b.x0, b.y1, stroke_width),
            rule(b.x1, b.y0, b.x1, b.y1, stroke_width),
            rule(b.x0, b.y0, b.x1, b.y0, stroke_width),
            rule(b.x0, b.y1, b.x1, b.y1, stroke_width),
        ]
    }

    /// 官報 1278（令和8年10月20日）第5期の囲みの外罫（1.08pt）。
    const FRAME: ParsedBounds = ParsedBounds {
        x0: 47.1,
        y0: 606.1,
        x1: 376.9,
        y1: 779.9,
    };

    /// 官報 1278 の囲みは外罫の 2.1pt 内側に 0.36pt の内線を引いた二重罫なので、内線を返す。
    #[test]
    fn double_ruled_notice_frame_returns_its_thin_inner_ring() {
        let inner = ParsedBounds {
            x0: 49.2,
            y0: 608.2,
            x1: 374.8,
            y1: 777.8,
        };
        let mut graphics = rectangle(FRAME, 1.08);
        graphics.extend(rectangle(inner, 0.36));
        // 囲みの中の表の罫線（外罫から 11pt 内側）は内線にしない。
        graphics.extend(rectangle(
            ParsedBounds {
                x0: 59.5,
                y0: 609.8,
                x1: 202.,
                y1: 727.2,
            },
            1.08,
        ));
        assert_eq!(inner_ring(&graphics, 0, FRAME), Some((inner, 0.36)));
    }

    /// 一辺でも欠けるか長さが足りなければ、二重罫とみなさない。
    #[test]
    fn partial_inner_rules_are_not_a_ring() {
        let mut graphics = rectangle(FRAME, 1.08);
        graphics.extend([
            rule(49.2, 608.2, 49.2, 777.8, 0.36),
            rule(374.8, 608.2, 374.8, 777.8, 0.36),
            rule(49.2, 608.2, 374.8, 608.2, 0.36),
            rule(49.2, 777.8, 200., 777.8, 0.36),
        ]);
        assert_eq!(inner_ring(&graphics, 0, FRAME), None);
        assert_eq!(inner_ring(&graphics[..8], 0, FRAME), None);
    }
}
