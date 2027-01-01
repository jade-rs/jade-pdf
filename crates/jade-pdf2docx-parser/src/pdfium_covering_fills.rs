//! 塗りつぶしの色をPdfiumの値で確かめ、文字より後に描かれて文字を隠すものに印を付ける。
use crate::{
    ParseError, ParsedBounds, ParsedFillElement,
    decode::DecodeBudget,
    parser::{ParsedPageViewport, normalize_bounds_for_page},
};
use pdfium_render::prelude::*;

/// 同じ矩形とみなす辺の差（pt）。
const TOLERANCE_PT: f32 = 1.5;

/// ページ直下のobjectを描画順にたどり、塗りの色を直して、先に描かれた文字を覆うものへ印を付ける。
///
/// Formの中の順序は調べない。その塗りは印の無いまま、文字の背面に置かれる。
pub(crate) fn mark<'a>(
    budget: &DecodeBudget,
    page: usize,
    viewports: &[ParsedPageViewport],
    objects: &'a impl PdfPageObjectsCommon<'a>,
    fills: &mut [ParsedFillElement],
) -> Result<(), ParseError> {
    let mut order: Vec<usize> = Vec::new();
    for (index, _) in fills
        .iter()
        .enumerate()
        .filter(|(_, fill)| fill.page == page)
    {
        crate::metadata_workspace::push(budget, &mut order, index)?;
    }
    if order.is_empty() {
        return Ok(());
    }
    order.sort_by(|&left, &right| fills[left].bounds.x0.total_cmp(&fills[right].bounds.x0));
    let mut texts: Vec<ParsedBounds> = Vec::new();
    for object in objects.iter() {
        budget.check()?;
        let Ok(bounds) = object.bounds().map(|bounds| bounds.to_rect()) else {
            continue;
        };
        let mut bounds = ParsedBounds {
            x0: bounds.left().value,
            y0: bounds.bottom().value,
            x1: bounds.right().value,
            y1: bounds.top().value,
        };
        // 解析した塗りと同じ、CropBoxと回転を反映した表示座標で比べる。
        if !normalize_bounds_for_page(page, &mut bounds, viewports) {
            continue;
        }
        if object.as_text_object().is_some() {
            crate::metadata_workspace::push(budget, &mut texts, bounds)?;
        } else if let Some(path) = object.as_path_object()
            // 枠線だけのpathも、使わない塗り色を持つ。
            && path
                .fill_mode()
                .is_ok_and(|mode| mode != PdfPathFillMode::None)
            && let Ok(color) = object.fill_color()
        {
            let first =
                order.partition_point(|&index| fills[index].bounds.x0 < bounds.x0 - TOLERANCE_PT);
            let mut matching = order[first..]
                .iter()
                .copied()
                .take_while(|&index| fills[index].bounds.x0 <= bounds.x0 + TOLERANCE_PT)
                .filter(|&index| same(fills[index].bounds, bounds))
                .peekable();
            if matching.peek().is_none() {
                continue;
            }
            let matching: Vec<usize> = matching.collect();
            let covers =
                color.alpha() == u8::MAX && texts.iter().any(|text| holds_center(bounds, *text));
            for index in matching {
                let fill = &mut fills[index];
                fill.over_text |= covers;
                fill.color = on_white(color);
            }
        }
    }
    Ok(())
}

/// 白い紙に重ねて見える色を、RGB hexで返す。
fn on_white(color: PdfColor) -> String {
    let alpha = f32::from(color.alpha()) / 255.0;
    let blend = |channel: u8| (255.0 - (255.0 - f32::from(channel)) * alpha).round() as u8;
    format!(
        "{:02X}{:02X}{:02X}",
        blend(color.red()),
        blend(color.green()),
        blend(color.blue())
    )
}

/// `inner`の中心が`outer`の中にあるか。
fn holds_center(outer: ParsedBounds, inner: ParsedBounds) -> bool {
    let x = f32::midpoint(inner.x0, inner.x1);
    let y = f32::midpoint(inner.y0, inner.y1);
    (outer.x0..=outer.x1).contains(&x) && (outer.y0..=outer.y1).contains(&y)
}

/// 二つの矩形の四辺がそろうか。
fn same(left: ParsedBounds, right: ParsedBounds) -> bool {
    [
        (left.x0, right.x0),
        (left.y0, right.y0),
        (left.x1, right.x1),
        (left.y1, right.y1),
    ]
    .iter()
    .all(|(left, right)| (left - right).abs() <= TOLERANCE_PT)
}
