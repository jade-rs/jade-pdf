//! 官報の決算公告などの囲み（二重線の枠）を、表の罫線から外す。
//!
//! 囲みは公告一つを囲む枠で、表ではない。枠を表とすると、枠の中の文字（貸借対照表の表の字を
//! 含む）が一つのマスに集まり、中の表と同じ字が二度出る。囲みは外側の線と、その少し内側の
//! 線の二重の長方形で引かれる。二重の長方形の辺だけを表の罫線から外す（囲みの間の溝は段の
//! 区切りとして別に使う）。中の表の外枠（一重の長方形）はそのまま残す。枠の内側に接する罫線の
//! ある二重線の枠（行を罫線で分けた様式の枠）は表なので残す。

use super::*;

/// 二重線の外側と内側の長方形の間隔の範囲（pt）。
const DOUBLE_GAP_PT: (f32, f32) = (1.0, 3.5);
/// 長方形の辺の端を同じ角とみなす差（pt。罫線は整数に丸めてある）。
const CORNER_PT: f32 = 1.0;

/// 罫線（整数に丸めて結合したもの）から、二重線の枠の辺を除く。
pub(super) fn without_double_frames(rules: Vec<ParsedGraphicElement>) -> Vec<ParsedGraphicElement> {
    without_frames(rules, false)
}

/// 縦書きのページでは、中に罫線（貸借対照表の表など）のある二重線の枠は表として残す（横書きの
/// 囲みを周りの縦書きの行と混ぜないため）。中に罫線の無い枠（本文だけの公告）と、中の表が枠に
/// 2.5pt 以内まで近い枠は外す。
pub(super) fn without_plain_double_frames(
    rules: Vec<ParsedGraphicElement>,
) -> Vec<ParsedGraphicElement> {
    without_frames(rules, true)
}

fn without_frames(
    rules: Vec<ParsedGraphicElement>,
    keep_enclosing: bool,
) -> Vec<ParsedGraphicElement> {
    let rectangles = rectangles(&rules);
    let mut framed = BTreeSet::new();
    for (outer, outer_sides) in &rectangles {
        for (inner, inner_sides) in &rectangles {
            if double(outer, inner)
                && !touches_inside(&rules, inner, outer_sides, inner_sides)
                && !(keep_enclosing
                    && encloses_rules(&rules, inner, outer_sides, inner_sides)
                    && !hugs_inside(&rules, inner, outer_sides, inner_sides))
            {
                framed.extend(outer_sides.iter().chain(inner_sides).copied());
            }
        }
    }
    if framed.is_empty() {
        return rules;
    }
    rules
        .into_iter()
        .enumerate()
        .filter(|(index, _)| !framed.contains(index))
        .map(|(_, rule)| rule)
        .collect()
}

/// 枠の内側の長方形の辺に端が接する罫線（様式の枠の中の行の罫線など）があるか。公告の
/// 囲みの中の表は枠から離れて置かれ、枠に接する罫線を持たない。
fn touches_inside(
    rules: &[ParsedGraphicElement],
    inner: &ParsedBounds,
    outer_sides: &[usize; 4],
    inner_sides: &[usize; 4],
) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() <= CORNER_PT;
    rules.iter().enumerate().any(|(index, rule)| {
        if outer_sides.contains(&index) || inner_sides.contains(&index) {
            return false;
        }
        let b = normalized_bounds(rule.bounds);
        if b.x0 == b.x1 {
            b.x0 > inner.x0 && b.x0 < inner.x1 && (near(b.y0, inner.y0) || near(b.y1, inner.y1))
        } else {
            b.y0 > inner.y0 && b.y0 < inner.y1 && (near(b.x0, inner.x0) || near(b.x1, inner.x1))
        }
    })
}

/// 枠の内側に（枠に接しない）罫線があるか。
fn encloses_rules(
    rules: &[ParsedGraphicElement],
    inner: &ParsedBounds,
    outer_sides: &[usize; 4],
    inner_sides: &[usize; 4],
) -> bool {
    rules.iter().enumerate().any(|(index, rule)| {
        let b = normalized_bounds(rule.bounds);
        !outer_sides.contains(&index)
            && !inner_sides.contains(&index)
            && b.x0 > inner.x0
            && b.x1 < inner.x1
            && b.y0 > inner.y0
            && b.y1 < inner.y1
    })
}

/// `inner` が `outer` の少し内側に引いた二重線の内側の長方形か。
fn double(outer: &ParsedBounds, inner: &ParsedBounds) -> bool {
    [
        inner.x0 - outer.x0,
        inner.y0 - outer.y0,
        outer.x1 - inner.x1,
        outer.y1 - inner.y1,
    ]
    .iter()
    .all(|gap| *gap >= DOUBLE_GAP_PT.0 && *gap <= DOUBLE_GAP_PT.1)
}

/// 枠の内側の長方形から 2.5pt 以内に、中の表の外枠の辺が平行に並ぶか。表の罫線を連結するときに
/// 枠と中の表が一つの表になり、囲みの見出しの行が中の表の列に分かれるので、その囲みは表にしない。
fn hugs_inside(
    rules: &[ParsedGraphicElement],
    inner: &ParsedBounds,
    outer_sides: &[usize; 4],
    inner_sides: &[usize; 4],
) -> bool {
    const HUG_PT: f32 = 2.5;
    let close = |a: f32, b: f32| (a - b).abs() <= HUG_PT;
    rules.iter().enumerate().any(|(index, rule)| {
        if outer_sides.contains(&index) || inner_sides.contains(&index) {
            return false;
        }
        let b = normalized_bounds(rule.bounds);
        let inside = b.x0 > inner.x0 && b.x1 < inner.x1 && b.y0 > inner.y0 && b.y1 < inner.y1;
        inside
            && if b.x0 == b.x1 {
                close(b.x0, inner.x0) || close(b.x0, inner.x1)
            } else {
                close(b.y0, inner.y0) || close(b.y0, inner.y1)
            }
    })
}

/// 4 本の罫線で閉じた長方形と、その辺の罫線の番号。
fn rectangles(rules: &[ParsedGraphicElement]) -> Vec<(ParsedBounds, [usize; 4])> {
    let bounds = rules
        .iter()
        .map(|rule| normalized_bounds(rule.bounds))
        .collect::<Vec<_>>();
    let vertical = |index: &usize| bounds[*index].x0 == bounds[*index].x1;
    let verticals = (0..bounds.len()).filter(vertical).collect::<Vec<_>>();
    let horizontals = (0..bounds.len())
        .filter(|index| !vertical(index))
        .collect::<Vec<_>>();
    let near = |a: f32, b: f32| (a - b).abs() <= CORNER_PT;
    let mut out = Vec::new();
    for &left in &verticals {
        let l = bounds[left];
        for &right in &verticals {
            let r = bounds[right];
            if r.x0 <= l.x0 || !near(l.y0, r.y0) || !near(l.y1, r.y1) {
                continue;
            }
            let side = |y: f32| {
                horizontals.iter().copied().find(|&index| {
                    let h = bounds[index];
                    near(h.y0, y) && near(h.x0, l.x0) && near(h.x1, r.x0)
                })
            };
            if let (Some(bottom), Some(top)) = (side(l.y0), side(l.y1)) {
                out.push((
                    ParsedBounds {
                        x0: l.x0,
                        y0: l.y0,
                        x1: r.x0,
                        y1: l.y1,
                    },
                    [left, right, bottom, top],
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    fn rectangle(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<ParsedGraphicElement> {
        vec![
            rule(x0, y0, x0, y1),
            rule(x1, y0, x1, y1),
            rule(x0, y0, x1, y0),
            rule(x0, y1, x1, y1),
        ]
    }

    /// 二重線の枠の辺だけを外し、中の一重の表の枠と罫線は残す。
    #[test]
    fn double_frames_are_not_table_rules() {
        let mut rules = rectangle(47.0, 606.0, 209.0, 780.0);
        rules.extend(rectangle(49.0, 608.0, 207.0, 778.0));
        rules.extend(rectangle(216.0, 606.0, 378.0, 780.0));
        rules.extend(rectangle(218.0, 608.0, 376.0, 778.0));
        let table = rectangle(57.0, 610.0, 199.0, 735.0);
        rules.extend(table.clone());
        rules.push(rule(82.0, 610.0, 82.0, 726.0));
        let kept = without_double_frames(rules);
        assert_eq!(kept.len(), 5);
        assert!(table.iter().all(|side| kept.contains(side)));
    }

    /// 内側に接する行の罫線がある二重線の枠（様式の枠）は表の罫線のまま残す。
    #[test]
    fn a_form_in_a_double_frame_stays() {
        let mut rules = rectangle(81.0, 378.0, 413.0, 521.0);
        rules.extend(rectangle(83.0, 380.0, 411.0, 519.0));
        rules.push(rule(83.0, 397.0, 411.0, 397.0));
        assert_eq!(without_double_frames(rules.clone()), rules);
    }

    /// 縦書きのページでは、中に表のある囲みを表として残す。ただし中の表が枠に 2.5pt 以内まで
    /// 近い囲みは外す（表の罫線と一つの表になるため）。
    #[test]
    fn a_frame_hugging_its_table_is_dropped_on_vertical_pages() {
        let frame = |gap: f32| {
            let mut rules = rectangle(47.0, 54.0, 293.0, 228.0);
            rules.extend(rectangle(49.0, 56.0, 291.0, 226.0));
            rules.extend(rectangle(55.0, 56.0 + gap, 285.0, 178.0));
            rules
        };
        assert_eq!(without_plain_double_frames(frame(1.6)).len(), 4);
        let apart = frame(3.0);
        assert_eq!(without_plain_double_frames(apart.clone()), apart);
    }
}
