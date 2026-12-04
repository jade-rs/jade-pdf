//! 金額欄だけに横罫線がある原本から、科目の行を罫線を補わずに復元する。
use super::{
    ParsedBounds, ParsedGraphicElement, is_horizontal_line, is_vertical_line,
    native_numeric_alignment, normalized_bounds,
};

/// 金額欄の罫線成分へ、同じ高さで途中に別の罫線がない科目欄の外枠を候補として足す。
pub(super) fn with_detached_label_frame(
    amount: &[ParsedGraphicElement],
    components: &[Vec<ParsedGraphicElement>],
) -> Option<Vec<ParsedGraphicElement>> {
    if amount.len() < 6 {
        return None;
    }
    let bounds = amount.iter().map(|rule| normalized_bounds(rule.bounds));
    let mut vertical = bounds.clone().filter(is_vertical_line);
    let (a, b) = (vertical.next()?, vertical.next()?);
    if vertical.next().is_some() || !near(a.y0, b.y0) || !near(a.y1, b.y1) {
        return None;
    }
    let (left, right) = if a.x0 < b.x0 { (a, b) } else { (b, a) };
    if bounds.filter(|rule| !is_vertical_line(rule)).any(|rule| {
        !is_horizontal_line(&rule) || !near(rule.x0, left.x0) || !near(rule.x1, right.x0)
    }) {
        return None;
    }
    let frame = components
        .iter()
        .filter_map(|component| {
            let [rule] = component.as_slice() else {
                return None;
            };
            let bounds = normalized_bounds(rule.bounds);
            (is_vertical_line(&bounds)
                && bounds.x0 < left.x0 - 2.0
                && near(bounds.y0, left.y0)
                && near(bounds.y1, left.y1))
            .then_some((rule, bounds.x0))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    if components.iter().flatten().any(|rule| {
        let bounds = normalized_bounds(rule.bounds);
        bounds.x0 < left.x0 - 1.0
            && bounds.x1 > frame.1 + 1.0
            && bounds.y0 < left.y1
            && bounds.y1 > left.y0
    }) {
        return None;
    }
    let mut combined = amount.to_vec();
    combined.push(frame.0.clone());
    Some(combined)
}

/// 罫線を丸めても同じ辺を表す1pt以内の差を許す。
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1.0
}

/// 同じ高さの縦罫線三本と、右欄だけを区切る横罫線を確認する。
pub(super) fn matches_frame(
    xs: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
    horizontal: &[ParsedBounds],
) -> bool {
    let [left, divider, right] = xs else {
        return false;
    };
    let [bottom, _, _, .., top] = ys else {
        return false;
    };
    let [left, divider, right, bottom, top] =
        [*left, *divider, *right, *bottom, *top].map(|v| v as f32);
    let Some(frame) = vertical.iter().find(|rule| near(rule.x0, left)) else {
        return false;
    };
    vertical.len() == 3
        && frame.y0 <= bottom + 1.0
        && frame.y1 >= top - 1.0
        && [divider, right].into_iter().all(|x| {
            vertical
                .iter()
                .any(|rule| near(rule.x0, x) && near(rule.y0, frame.y0) && near(rule.y1, frame.y1))
        })
        && horizontal.iter().all(|rule| {
            near(rule.x0, divider)
                && near(rule.x1, right)
                && (bottom - 1.0..=top + 1.0).contains(&rule.y0)
        })
}

/// 同じ高さの縦罫線三本の枠で、横罫線が金額欄だけを区切り、科目欄にかかるのは枠の上下の辺
/// だけの表（官報の横長のページの損益計算書など）の、列と行の境界を返す。行は金額欄の横罫線と
/// 枠の上下の端で分ける（科目欄の横罫線が無いので、全幅の横罫線だけでは行に分けられない）。
pub(super) fn framed_amount_grid(
    vertical: &[ParsedBounds],
    horizontal: &[ParsedBounds],
) -> Option<(Vec<i32>, Vec<i32>)> {
    let [a, b, c] = vertical else {
        return None;
    };
    let mut sides = [*a, *b, *c];
    sides.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    let [left, divider, right] = sides;
    // 金額欄は右の、科目欄より狭い欄（左の狭い欄で行をまとめる表は別の形）。
    if right.x0 - divider.x0 >= divider.x0 - left.x0
        || [divider, right]
            .iter()
            .any(|rule| !near(rule.y0, left.y0) || !near(rule.y1, left.y1))
    {
        return None;
    }
    let amount_only = |rule: &&ParsedBounds| near(rule.x0, divider.x0) && near(rule.x1, right.x0);
    let edge = |rule: &&ParsedBounds| {
        near(rule.x0, left.x0)
            && near(rule.x1, right.x0)
            && (near(rule.y0, left.y0) || near(rule.y0, left.y1))
    };
    if horizontal.iter().filter(amount_only).count() < MIN_AMOUNT_RULES
        || !horizontal.iter().any(|rule| edge(&rule))
        || !horizontal
            .iter()
            .all(|rule| amount_only(&rule) || edge(&rule))
    {
        return None;
    }
    let xs = [left.x0, divider.x0, right.x0]
        .map(|x| x.round() as i32)
        .to_vec();
    let mut ys = horizontal
        .iter()
        .map(|rule| rule.y0)
        .chain([left.y0, left.y1])
        .map(|y| y.round() as i32)
        .collect::<Vec<_>>();
    ys.sort_unstable();
    ys.dedup_by(|a, b| (*a - *b).abs() <= 1);
    Some((xs, ys))
}

/// 縦罫線が一番上・下の横罫線より先まで続く表（前のページから続く表など）は、縦罫線の端までを
/// 行にする（その間の科目と金額を表の外に出さない）。
pub(super) fn with_frame_ends(ys: &[i32], vertical: &[ParsedBounds]) -> Vec<i32> {
    let (Some(&low), Some(&high)) = (ys.first(), ys.last()) else {
        return ys.to_vec();
    };
    let bottom = vertical
        .iter()
        .map(|rule| rule.y0)
        .fold(f32::INFINITY, f32::min);
    let top = vertical
        .iter()
        .map(|rule| rule.y1)
        .fold(f32::NEG_INFINITY, f32::max);
    let mut ys = ys.to_vec();
    if bottom < low as f32 - 2.0 {
        ys.insert(0, bottom.round() as i32);
    }
    if top > high as f32 + 2.0 {
        ys.push(top.round() as i32);
    }
    ys
}

/// 金額欄だけの横罫線とみなす本数の下限。
const MIN_AMOUNT_RULES: usize = 3;

/// 金額の欄の字（行ごとの金額を空白で区切ったもの）が、どれも数か。前に付く減の記号は許す
/// （減の記号は前の金額に空白無しで続くことがある）。
fn amounts(text: &str) -> Option<usize> {
    let tokens = text
        .split(|ch: char| ch.is_whitespace() || matches!(ch, '△' | '▲'))
        .filter(|token| !token.is_empty())
        .collect::<Vec<_>>();
    (!tokens.is_empty()
        && tokens
            .iter()
            .all(|token| native_numeric_alignment::numeric_token(token)))
    .then_some(tokens.len())
}

/// 科目と右揃えの金額が同じ行に反復するときだけ、罫線のない科目欄を独立したセルにする。
pub(super) fn has_paired_rows(cells: &[Vec<String>], bounds: &[Vec<Option<ParsedBounds>>]) -> bool {
    let mut right_edge: Option<f32> = None;
    let mut paired = 0;
    for (row, (cells, bounds)) in cells.iter().zip(bounds).enumerate() {
        let [label, amount] = cells.as_slice() else {
            return false;
        };
        let [Some(label_bounds), Some(amount_bounds)] = bounds.as_slice() else {
            if label.is_empty() && amount.is_empty() {
                continue;
            }
            return false;
        };
        if label.chars().all(|ch| !ch.is_alphabetic())
            || label_bounds.y0 >= amount_bounds.y1
            || amount_bounds.y0 >= label_bounds.y1
        {
            return false;
        }
        if amounts(amount).is_none() {
            if row == 0 {
                continue;
            }
            return false;
        }
        let reference = *right_edge.get_or_insert(amount_bounds.x1);
        if (amount_bounds.x1 - reference).abs() > 2.0 {
            return false;
        }
        paired += 1;
    }
    paired >= 3
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedBounds {
        ParsedBounds { x0, y0, x1, y1 }
    }

    /// 金額欄だけの横罫線と枠の下辺の全幅の罫線の表は、金額欄の罫線と枠の端で行に分ける
    /// （官報 0959 の損益計算書の座標）。
    #[test]
    fn a_frame_with_amount_column_rules_splits_rows_at_them() {
        let vertical = [
            rule(69.5, 304.4, 69.5, 549.0),
            rule(300.5, 304.4, 300.5, 549.0),
            rule(412.5, 304.4, 412.5, 549.0),
        ];
        let horizontal = [
            rule(69.5, 304.4, 412.5, 304.4),
            rule(300.5, 466.1, 412.5, 466.1),
            rule(300.5, 483.4, 412.5, 483.4),
            rule(300.5, 436.8, 412.5, 436.8),
        ];
        assert_eq!(
            framed_amount_grid(&vertical, &horizontal),
            Some((vec![70, 301, 413], vec![304, 437, 466, 483, 549]))
        );
        // 科目欄の中ほどにかかる横罫線があれば、この形の表ではない。
        let mut crossing = horizontal.to_vec();
        crossing.push(rule(69.5, 400.0, 412.5, 400.0));
        assert_eq!(framed_amount_grid(&vertical, &crossing), None);
        // 全幅の辺の無い枠は、既存の金額欄の表として扱う。
        assert_eq!(framed_amount_grid(&vertical, &horizontal[1..]), None);
        // 左の欄が狭い枠（左の欄で行をまとめる表）は、この形の表ではない。
        let grouped = [
            rule(69.5, 304.4, 69.5, 549.0),
            rule(100.0, 304.4, 100.0, 549.0),
            rule(412.5, 304.4, 412.5, 549.0),
        ];
        let grouped_rules = [
            rule(69.5, 304.4, 412.5, 304.4),
            rule(100.0, 466.1, 412.5, 466.1),
            rule(100.0, 483.4, 412.5, 483.4),
            rule(100.0, 436.8, 412.5, 436.8),
        ];
        assert_eq!(framed_amount_grid(&grouped, &grouped_rules), None);
    }

    /// 縦罫線が横罫線より上まで続く表（前のページから続く表）は、縦罫線の端までを行にする。
    #[test]
    fn rows_reach_the_ends_of_open_vertical_rules() {
        let vertical = [rule(438.0, 46.0, 438.0, 595.0)];
        assert_eq!(
            with_frame_ends(&[46, 63, 459], &vertical),
            vec![46, 63, 459, 595]
        );
        assert_eq!(with_frame_ends(&[46, 595], &vertical), vec![46, 595]);
    }

    /// 金額の欄の字は、行ごとの金額と、前の金額に空白無しで続く減の記号の金額を数える。
    #[test]
    fn amounts_count_lines_and_attached_minus_marks() {
        assert_eq!(amounts("16,098,154,640△2,516,602,821 89,943,220"), Some(3));
        assert_eq!(amounts("2"), Some(1));
        assert_eq!(amounts("△"), None);
        assert_eq!(amounts("942,097,778 未定"), None);
    }
}
