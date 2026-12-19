//! 縦書きの行の中の囲みが段の終わり（または始まり）で切れて次の行へ続くとき、段の罫線の手前で
//! 開いた囲みの端を閉じる。
//!
//! 原本は囲みを次の行へ続けるので、段の端の側には辺を引かない（官報 1321 の 7 ページの
//! 「総所得金額、上場株式等に係る…」の囲み）。閉じないと囲みが一つの列の表にしかならず、
//! 表として扱われない。
//!
//! 同じ行に他の囲みがある囲み（官報 1321 の 19 ページの、10 行分の囲みの後に続く囲み）は閉じない。
//! 一行の表には囲みを一つしか載せられないので、閉じると囲みが行から外れて 1 行分を取る。
use super::*;

/// 囲みの開いた端と段の罫線の間の上限（pt）。字一つ分より狭い。
const TIER_GAP_PT: f32 = 6.0;
/// 囲みの二つの辺の端がそろうとみる差（pt）。
const SAME_END_PT: f32 = 0.5;
/// 段の罫線とみる、囲みの幅に対する長さの比の下限。
const MIN_TIER_RULE_RATIO: f32 = 3.0;

/// 回した座標の縦書きのページの罫線 `graphics` で、段の罫線の手前で開いた囲みの端を閉じる辺。
///
/// 囲みの二つの辺（行の向きの罫線）が同じ所で始まり同じ所で終わり、一方の端だけに閉じる辺があり、
/// 開いた端の [`TIER_GAP_PT`] 以内に囲みを横切る長い罫線（段の罫線）があれば、開いた端に辺を足す。
pub(super) fn closing_edges(graphics: &[ParsedGraphicElement]) -> Vec<ParsedGraphicElement> {
    let solid = graphics
        .iter()
        .filter(|graphic| !graphic.dashed)
        .map(|graphic| (normalized_bounds(graphic.bounds), graphic))
        .collect::<Vec<_>>();
    let sides = solid
        .iter()
        .filter(|(b, _)| b.y1 - b.y0 <= 0.5 && b.x1 > b.x0)
        .collect::<Vec<_>>();
    let across = |x: f32, y0: f32, y1: f32| {
        solid.iter().any(|(b, _)| {
            b.x1 - b.x0 <= 0.5
                && ((b.x0 + b.x1) / 2.0 - x).abs() <= SAME_END_PT
                && b.y0 <= y0 + SAME_END_PT
                && b.y1 >= y1 - SAME_END_PT
        })
    };
    let tier_rule = |from: f32, toward: f32, y0: f32, y1: f32| {
        let width = y1 - y0;
        solid.iter().any(|(b, _)| {
            let x = (b.x0 + b.x1) / 2.0;
            b.x1 - b.x0 <= 0.5
                && (x - from) * (toward - from).signum() >= 0.0
                && (x - from).abs() <= TIER_GAP_PT
                && b.y0 <= y0
                && b.y1 >= y1
                && b.y1 - b.y0 >= MIN_TIER_RULE_RATIO * width
        })
    };
    let mut edges = Vec::new();
    for (i, (a, graphic)) in sides.iter().enumerate() {
        for (b, _) in &sides[i + 1..] {
            let (y0, y1) = (a.y0.min(b.y0), a.y0.max(b.y0));
            if y1 - y0 <= 0.5
                || (a.x0 - b.x0).abs() > SAME_END_PT
                || (a.x1 - b.x1).abs() > SAME_END_PT
            {
                continue;
            }
            let (start, end) = (a.x0.min(b.x0), a.x1.max(b.x1));
            let open = match (across(start, y0, y1), across(end, y0, y1)) {
                (true, false) if tier_rule(end, end + 1.0, y0, y1) => end,
                (false, true) if tier_rule(start, start - 1.0, y0, y1) => start,
                _ => continue,
            };
            // 同じ行の他の囲み（閉じた端の側の、囲みの中央の行を横切る短い罫線）があれば閉じない。
            let center = (y0 + y1) / 2.0;
            let closed = if open == end { start } else { end };
            let shared = solid.iter().any(|(r, _)| {
                let x = (r.x0 + r.x1) / 2.0;
                r.x1 - r.x0 <= 0.5
                    && r.y0 < center
                    && r.y1 > center
                    && r.y1 - r.y0 < MIN_TIER_RULE_RATIO * (y1 - y0)
                    && if open == end {
                        x < closed - SAME_END_PT
                    } else {
                        x > closed + SAME_END_PT
                    }
            });
            if shared {
                continue;
            }
            edges.push(ParsedGraphicElement {
                bounds: ParsedBounds {
                    x0: open,
                    x1: open,
                    y0,
                    y1,
                },
                ..(*graphic).clone()
            });
        }
    }
    edges
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用の罫線（回した座標）。
    fn rule(x0: f32, x1: f32, y0: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    /// 官報 1321 の 7 ページの囲み（回した座標）。二つの辺は 193.5 から 421 まで、頭の辺だけがあり、
    /// 尻は 425 の段の罫線の手前で開いている。尻に辺を足す。
    #[test]
    fn a_box_open_before_the_tier_rule_is_closed() {
        let edges = closing_edges(&[
            rule(193.5, 193.5, 826.3, 859.3),
            rule(193.5, 421.0, 826.3, 826.3),
            rule(193.5, 421.0, 859.3, 859.3),
            rule(305.5, 305.5, 826.3, 859.3),
            rule(425.0, 425.0, 641.0, 1144.0),
        ]);
        assert_eq!(edges.len(), 1);
        let b = edges[0].bounds;
        assert_eq!((b.x0, b.x1, b.y0, b.y1), (421.0, 421.0, 826.3, 859.3));
    }

    /// 段の始まりの側で開いた囲み（次の行の頭の続き）も、段の罫線の手前で閉じる。
    #[test]
    fn a_box_open_after_the_tier_start_is_closed() {
        let edges = closing_edges(&[
            rule(88.5, 88.5, 790.0, 823.0),
            rule(61.0, 88.5, 790.0, 790.0),
            rule(61.0, 88.5, 823.0, 823.0),
            rule(57.0, 57.0, 633.0, 1153.0),
        ]);
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].bounds.x0, 61.0);
    }

    /// 官報 1321 の 19 ページの、10 行分の囲み（129.5〜384.5）の後に同じ行で続き、段の罫線の手前で
    /// 開いた囲み（401.5〜421）は閉じない。
    #[test]
    fn a_cut_box_after_another_box_on_its_line_stays_open() {
        assert!(
            closing_edges(&[
                rule(129.5, 129.5, 277.2, 358.2),
                rule(384.5, 384.5, 277.2, 358.2),
                rule(129.5, 384.5, 277.2, 277.2),
                rule(129.5, 384.5, 358.2, 358.2),
                rule(401.5, 401.5, 281.2, 354.2),
                rule(401.5, 421.0, 281.2, 281.2),
                rule(401.5, 421.0, 354.2, 354.2),
                rule(425.0, 425.0, 40.0, 560.0),
            ])
            .is_empty()
        );
    }

    /// 段の罫線から離れて開いた囲み（コの字の罫線）と、閉じた囲みには辺を足さない。
    #[test]
    fn boxes_away_from_a_tier_rule_or_closed_stay() {
        assert!(
            closing_edges(&[
                rule(193.5, 193.5, 826.3, 859.3),
                rule(193.5, 400.0, 826.3, 826.3),
                rule(193.5, 400.0, 859.3, 859.3),
                rule(425.0, 425.0, 641.0, 1144.0),
            ])
            .is_empty()
        );
        assert!(
            closing_edges(&[
                rule(193.5, 193.5, 826.3, 859.3),
                rule(421.0, 421.0, 826.3, 859.3),
                rule(193.5, 421.0, 826.3, 826.3),
                rule(193.5, 421.0, 859.3, 859.3),
                rule(425.0, 425.0, 641.0, 1144.0),
            ])
            .is_empty()
        );
    }
}
