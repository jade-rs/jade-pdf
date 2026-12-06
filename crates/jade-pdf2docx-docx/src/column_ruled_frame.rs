//! 列の罫線だけが表の高さいっぱいに並び、上下の辺が無い表（横に寝かせた官報の価格表など）の枠を
//! 閉じる。行の罫線は欄ごとに一部の列にしかなく、閉じないと列の組ごとに別の表になる。

use super::*;

/// 同じ範囲にそろうとみる、罫線の端の差（pt）。
const SAME_END_PT: f32 = 2.0;
/// 続く切れ端とみる、縦罫線の切れ目（pt）。
const JOIN_GAP_PT: f32 = 1.0;
/// 枠を閉じる列の罫線の最小の本数。
const MIN_COLUMN_RULES: usize = 5;
/// 枠を閉じる列の罫線の最小の長さ（pt）。
const MIN_COLUMN_RULE_PT: f32 = 200.0;

/// 上下の辺を足した罫線を返す（閉じる表が無ければ空）。
pub(super) fn closing_edges(graphics: &[ParsedGraphicElement]) -> Vec<ParsedGraphicElement> {
    let mut verticals = graphics
        .iter()
        .filter(|graphic| !graphic.dashed)
        .map(|graphic| (normalized_bounds(graphic.bounds), graphic))
        .filter(|(bounds, _)| bounds.x1 - bounds.x0 <= 0.5)
        .collect::<Vec<_>>();
    verticals.sort_by(|a, b| a.0.x0.total_cmp(&b.0.x0).then(a.0.y0.total_cmp(&b.0.y0)));
    let mut joined: Vec<(ParsedBounds, &ParsedGraphicElement)> = Vec::new();
    for (bounds, graphic) in verticals {
        match joined.last_mut() {
            Some((last, _))
                if (last.x0 - bounds.x0).abs() <= 0.5 && bounds.y0 <= last.y1 + JOIN_GAP_PT =>
            {
                last.y1 = last.y1.max(bounds.y1);
            }
            _ => joined.push((bounds, graphic)),
        }
    }
    let long = joined
        .iter()
        .filter(|(bounds, _)| bounds.y1 - bounds.y0 >= MIN_COLUMN_RULE_PT)
        .collect::<Vec<_>>();
    let horizontal_across = |y: f32, x0: f32, x1: f32| {
        graphics.iter().any(|graphic| {
            let bounds = normalized_bounds(graphic.bounds);
            bounds.y1 - bounds.y0 <= 0.5
                && (bounds.y0 - y).abs() <= SAME_END_PT
                && bounds.x0 <= x0 + SAME_END_PT
                && bounds.x1 >= x1 - SAME_END_PT
        })
    };
    let mut edges = Vec::new();
    let mut used = vec![false; long.len()];
    for index in 0..long.len() {
        if used[index] {
            continue;
        }
        let (anchor, graphic) = long[index];
        let members = (index..long.len())
            .filter(|&other| {
                !used[other]
                    && (long[other].0.y0 - anchor.y0).abs() <= SAME_END_PT
                    && (long[other].0.y1 - anchor.y1).abs() <= SAME_END_PT
            })
            .collect::<Vec<_>>();
        if members.len() < MIN_COLUMN_RULES {
            continue;
        }
        for &member in &members {
            used[member] = true;
        }
        let x0 = members
            .iter()
            .map(|&m| long[m].0.x0)
            .fold(f32::INFINITY, f32::min);
        let x1 = members
            .iter()
            .map(|&m| long[m].0.x1)
            .fold(f32::NEG_INFINITY, f32::max);
        // 外枠の縦線だけでは、同じ高さの二つの表との区別がつかない。
        // 内側を横切る原本の行罫線で、左右の列が同じ表に属することを確認する。
        let center = (x0 + x1) * 0.5;
        let has_shared_row = graphics
            .iter()
            .filter(|graphic| !graphic.dashed)
            .any(|graphic| {
                let bounds = normalized_bounds(graphic.bounds);
                bounds.y1 - bounds.y0 <= 0.5
                    && bounds.y0 >= anchor.y0 - SAME_END_PT
                    && bounds.y0 <= anchor.y1 + SAME_END_PT
                    && bounds.x0 < center - SAME_END_PT
                    && bounds.x1 > center + SAME_END_PT
            });
        if !has_shared_row {
            continue;
        }
        // 両端の列の罫線は、どの行の罫線にも触れない外枠の線（触れるなら、それぞれの欄の表が
        // 並んでいるだけ）。
        let bare = |x: f32| {
            !graphics.iter().any(|graphic| {
                let bounds = normalized_bounds(graphic.bounds);
                bounds.y1 - bounds.y0 <= 0.5
                    && bounds.y0 >= anchor.y0 - SAME_END_PT
                    && bounds.y0 <= anchor.y1 + SAME_END_PT
                    && bounds.x0 <= x + SAME_END_PT
                    && bounds.x1 >= x - SAME_END_PT
            })
        };
        if !bare(x0) || !bare(x1) {
            continue;
        }
        for y in [anchor.y0, anchor.y1] {
            if !horizontal_across(y, x0, x1) {
                edges.push(ParsedGraphicElement {
                    bounds: ParsedBounds {
                        x0,
                        y0: y,
                        x1,
                        y1: y,
                    },
                    dashed: false,
                    ..(*graphic).clone()
                });
            }
        }
    }
    edges
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用の分割前の罫線を作る。
    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    /// 列の罫線が高さいっぱいに並び（切れ端に分かれてもよい）、行の罫線は一部の列にしか無い
    /// 表（官報 0023 の価格表）は、上下の辺を足して 1 つの表にする。
    #[test]
    fn column_rules_without_top_and_bottom_edges_are_closed() {
        let mut graphics = [70.0, 142.0, 422.0, 526.0, 630.0, 686.0, 742.0, 781.0]
            .into_iter()
            .flat_map(|x| [rule(x, 46.0, x, 266.0), rule(x, 266.0, x, 549.0)])
            .collect::<Vec<_>>();
        graphics.push(rule(142.0, 234.6, 526.0, 234.6));
        graphics.push(rule(630.0, 108.9, 742.0, 108.9));
        let edges = closing_edges(&graphics)
            .into_iter()
            .map(|edge| {
                (
                    edge.bounds.x0,
                    edge.bounds.y0,
                    edge.bounds.x1,
                    edge.bounds.y1,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            edges,
            vec![(70.0, 46.0, 781.0, 46.0), (70.0, 549.0, 781.0, 549.0)]
        );
    }

    /// 両端の列の罫線に行の罫線が触れるのは、欄ごとの表が並んでいるだけなので閉じない。
    #[test]
    fn side_by_side_tables_with_their_own_rows_are_not_joined() {
        let mut graphics = [70.0, 142.0, 230.0, 422.0, 526.0]
            .into_iter()
            .map(|x| rule(x, 46.0, x, 549.0))
            .collect::<Vec<_>>();
        graphics.push(rule(70.0, 100.0, 230.0, 100.0));
        graphics.push(rule(422.0, 100.0, 526.0, 100.0));
        assert!(closing_edges(&graphics).is_empty());
    }

    /// どちらの欄も外枠だけが離れていて、行の罫線が欄間を渡らない場合は連結しない。
    #[test]
    fn side_by_side_tables_with_detached_outer_rules_are_not_joined() {
        let mut graphics = [70.0, 83.0, 115.0, 411.0, 439.0, 471.0, 767.0, 781.0]
            .into_iter()
            .map(|x| rule(x, 46.0, x, 549.0))
            .collect::<Vec<_>>();
        graphics.push(rule(83.0, 100.0, 411.0, 100.0));
        graphics.push(rule(439.0, 100.0, 767.0, 100.0));

        assert!(closing_edges(&graphics).is_empty());
    }
}
