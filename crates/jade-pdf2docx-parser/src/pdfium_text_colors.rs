//! 読めなかった文字色と、半透明で薄く見える文字色を、Pdfiumが求めた色で補う。
use crate::{ParsedTextElement, decode::DecodeBudget};
use std::collections::{BTreeMap, BTreeSet};

/// 色のない要素に、その範囲に描かれた文字が一色だけのとき、その色を付ける。
/// 黒は色の指定がない場合と同じ見た目なので付けない。既知の色は、同じ大きさの文字が
/// 透けて白に近づいた一色のときだけ置き換える。
pub(super) fn restore(
    budget: &DecodeBudget,
    elements: &mut [ParsedTextElement],
    native: &[ParsedTextElement],
) {
    let visible = |element: &&ParsedTextElement| !element.text.trim().is_empty();
    let colored: BTreeSet<_> = native
        .iter()
        .filter(visible)
        .filter(|element| color(element).is_some())
        .map(|element| element.page)
        .collect();
    let mut pages: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for element in native.iter().filter(visible) {
        if colored.contains(&element.page) {
            pages.entry(element.page).or_default().push(element);
        }
    }
    for element in elements {
        if budget.is_stopped() {
            return;
        }
        let mut colors = pages
            .get(&element.page)
            .into_iter()
            .flatten()
            .filter(|source| overlaps(element, source))
            .filter(|source| {
                element.fill_color.is_none()
                    || (source.font_size - element.font_size).abs() <= 0.1 * element.font_size
            })
            .map(|source| color(source));
        let Some(Some(first)) = colors.next() else {
            continue;
        };
        if element
            .fill_color
            .as_deref()
            .is_some_and(|known| !is_faded(known, first))
        {
            continue;
        }
        if colors.all(|other| other == Some(first))
            && let Some(copied) = crate::text_result_storage::copy(budget, Some(first))
        {
            element.fill_color = copied;
        }
    }
}

/// 黒以外の色を返す。
fn color(element: &ParsedTextElement) -> Option<&str> {
    element
        .fill_color
        .as_deref()
        .filter(|color| *color != "000000")
}

/// `faded`が、`color`を同じ割合だけ白に近づけた色か。
fn is_faded(color: &str, faded: &str) -> bool {
    let channels = |color: &str| {
        let value = u32::from_str_radix(color, 16).ok()?;
        (color.len() == 6).then(|| [16, 8, 0].map(|shift| f64::from(value >> shift & 0xff)))
    };
    let (Some(color), Some(faded)) = (channels(color), channels(faded)) else {
        return false;
    };
    // 最も濃い成分は丸めの影響が小さいので、そこから不透明度を求める。
    let darkest = color.iter().copied().fold(255.0, f64::min);
    let shown = faded.iter().copied().fold(255.0, f64::min);
    if darkest >= 255.0 || shown <= darkest || shown >= 255.0 {
        return false;
    }
    let alpha = (255.0 - shown) / (255.0 - darkest);
    color
        .into_iter()
        .zip(faded)
        .all(|(color, faded)| (255.0 - (255.0 - color) * alpha - faded).abs() <= 1.5)
}

/// どちらかの中心が、もう一方の範囲に入るか。
fn overlaps(left: &ParsedTextElement, right: &ParsedTextElement) -> bool {
    let holds = |outer: &ParsedTextElement, inner: &ParsedTextElement| {
        let (outer, inner) = (outer.bounds, inner.bounds);
        let (x, y) = ((inner.x0 + inner.x1) / 2.0, (inner.y0 + inner.y1) / 2.0);
        (outer.x0..=outer.x1).contains(&x) && (outer.y0..=outer.y1).contains(&y)
    };
    holds(left, right) || holds(right, left)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ParsedBounds, limits::ParseLimits};

    /// 横位置と色だけを変えた要素を作る。
    fn element(x: f32, color: Option<&str>) -> ParsedTextElement {
        ParsedTextElement {
            source_background: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0: 0.0,
                x1: x + 10.0,
                y1: 10.0,
            },
            font_size: 10.0,
            font_weight: None,
            fill_stroke_width: None,
            font_name: None,
            fill_color: color.map(Into::into),
            text: "A".into(),
            underline: None,
            horizontal_scale: None,
        }
    }

    /// 同じ位置の一色だけを補い、既知の色・黒・離れた文字の色は変えない。
    #[test]
    fn only_missing_colors_are_restored() {
        let budget = DecodeBudget::new(&ParseLimits::default());
        let mut elements = [
            element(0.0, None),
            element(20.0, Some("112233")),
            element(40.0, None),
            element(60.0, None),
        ];
        let native = [
            element(0.0, Some("FFFFFF")),
            element(20.0, Some("445566")),
            element(40.0, Some("000000")),
        ];
        restore(&budget, &mut elements, &native);
        assert_eq!(
            elements.map(|element| element.fill_color),
            [Some("FFFFFF".into()), Some("112233".into()), None, None]
        );
    }

    /// 透けた色へ置き換えるのは、同じ大きさの文字が同じ割合で白に近づいたときだけにする。
    #[test]
    fn a_translucent_color_replaces_the_opaque_one() {
        let budget = DecodeBudget::new(&ParseLimits::default());
        let mut elements = [
            element(0.0, Some("FF0000")),
            element(20.0, Some("FF0000")),
            element(40.0, Some("FF0000")),
        ];
        let mut small = element(0.0, Some("000001"));
        small.font_size = 2.0;
        let mut other_size = element(40.0, Some("FFD9D9"));
        other_size.font_size = 20.0;
        let native = [
            element(0.0, Some("FFD9D9")),
            small,
            element(20.0, Some("D9FFD9")),
            other_size,
        ];
        restore(&budget, &mut elements, &native);
        assert_eq!(
            elements.map(|element| element.fill_color.unwrap()),
            ["FFD9D9", "FF0000", "FF0000"]
        );
    }
}
