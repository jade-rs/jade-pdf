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
        if !native_numeric_alignment::numeric_token(amount) {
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
