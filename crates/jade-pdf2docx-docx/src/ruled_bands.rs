//! 縦の辺の無い罫線の帯（見出しの帯・表の行）の下の線を、字の下線の候補から外す。
//!
//! 字の下線は字の下に 1 本だけ引く。見出しの帯（官報 0181 の「官庁報告」）や縦の罫線を
//! 引かない表の行（官報 0075 の正誤表の「正　誤」）は、同じ幅の 2 本の線で 1 行の字を上下から
//! 挟む。下の線は帯の辺で、字の下線ではない。分数の中の分数は上下の線の幅が違う
//! （外の分数の線と内の分数の線）ので帯にしない。左右の辺のある 1 行の囲みは `joined_rules` が
//! 囲んだ語の下線として残す（官報 1179）ので、ここでも帯にしない。
use super::*;

/// 帯の上下の線の端がそろうとみなす距離（pt）。
const EDGE_ALIGN_PT: f32 = 1.5;

/// 帯の上の線を字の上端から探す距離（字の大きさに対する比）。見出しの帯は 0.2 倍、正誤表の行は 0.6 倍ほど。
const ABOVE_REACH_EM: f32 = 0.7;

/// 字の下の横の線 `rule` が、`text` を上下から挟む帯の下の辺か。
///
/// `rule` と同じ幅の線が字の上端のすぐ上にあれば帯とみなす。左右の端に 1 行の囲みの縦の辺が
/// あれば帯にしない。
pub(super) fn is_band_bottom(
    rule: &ParsedBounds,
    text: &ParsedTextElement,
    graphics: &[ParsedGraphicElement],
) -> bool {
    let text_bounds = normalized_bounds(text.bounds);
    let reach = text.font_size.max(1.0) * ABOVE_REACH_EM;
    let page_lines = || {
        graphics
            .iter()
            .filter(|graphic| graphic.page == text.page)
            .map(|graphic| normalized_bounds(graphic.bounds))
    };
    let top = page_lines().find(|other| {
        is_horizontal_line(other)
            && other.y0 >= text_bounds.y1 - EDGE_ALIGN_PT
            && other.y0 <= text_bounds.y1 + reach
            && (other.x0 - rule.x0).abs() <= EDGE_ALIGN_PT
            && (other.x1 - rule.x1).abs() <= EDGE_ALIGN_PT
    });
    let Some(top) = top else {
        return false;
    };
    let side_at = |x: f32| {
        page_lines().any(|side| {
            is_vertical_line(&side)
                && (side.x0 - x).abs() <= EDGE_ALIGN_PT
                && side.y0 <= rule.y0 + EDGE_ALIGN_PT
                && side.y1 >= top.y0 - EDGE_ALIGN_PT
        })
    };
    !(side_at(rule.x0) && side_at(rule.x1))
}
