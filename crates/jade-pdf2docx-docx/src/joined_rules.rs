//! 縦の線と接する横の線（表・枠の罫線）を、字の下線の候補から外す。
//!
//! 字の下線は字の下に単独で引いた線で、縦の線とは接しない。字のすぐ下に来る表の罫線・欄の
//! 枠の辺は、端か途中で縦の罫線と接する（官報 0052 の対照表の枠、0133 の破線の記入欄、
//! 0322 の日付の欄の下の罫線）。ただし 1 行の語だけを囲む低い囲みの下の辺は、囲んだ語の
//! 下線として残す（官報 1179 の破線の囲み。囲みが表の欄の罫線の 1pt 内側に接していても残す）。
use super::*;

/// 線と縦の線が接するとみなす距離（pt）。整数の座標に丸めた罫線どうしの接続。
const EXACT_JOIN_PT: f32 = 0.5;

/// 字の側へ立ち上がる縦の線を接するとみなす距離（pt）。縦書きのページを回して丸めた罫線は、
/// 交わる線どうしでも 1pt 離れる（官報 0052 の対照表の枠）。反対の側で 1pt 手前に終わる縦の
/// 線は、線のすぐ下にある別の表（子表の上辺）に接するもので、線とは接しない。
const RISING_JOIN_PT: f32 = 1.0;

/// 語を囲む 1 行の囲みの縦の辺とみなす高さの上限（pt）。`body_table_rules` の囲みと同じ値。
const ONE_LINE_ENCLOSURE_MAX_HEIGHT_PT: f32 = 16.0;

/// 字の下の横の線 `rule` が `graphics` の縦の線と接し、表や枠の罫線とみなせるか。
///
/// `rule` が 1 行の語の囲みの下の辺なら、他の線と接していても罫線とみなさない。
pub(super) fn is_joined(
    rule: &ParsedBounds,
    page: usize,
    graphics: &[ParsedGraphicElement],
) -> bool {
    let verticals = graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(|other| is_vertical_line(other) && touches(other, rule))
        .collect::<Vec<_>>();
    if verticals.is_empty() {
        return false;
    }
    let side_at = |x: f32| {
        verticals
            .iter()
            .any(|side| (side.x0 - x).abs() <= RISING_JOIN_PT && is_enclosure_side(side, rule))
    };
    !(side_at(rule.x0) && side_at(rule.x1))
}

/// 縦の線 `other` が横の線 `rule` に端か途中で接するか。
fn touches(other: &ParsedBounds, rule: &ParsedBounds) -> bool {
    let rising = other.y0 >= rule.y0 - EXACT_JOIN_PT;
    let reach = if rising {
        RISING_JOIN_PT
    } else {
        EXACT_JOIN_PT
    };
    other.x0 >= rule.x0 - RISING_JOIN_PT
        && other.x0 <= rule.x1 + RISING_JOIN_PT
        && other.y0 <= rule.y0 + reach
        && other.y1 >= rule.y0 - EXACT_JOIN_PT
}

/// `side` が `rule` の上に立つ 1 行の高さの縦の線（語の囲みの左右の辺）か。
fn is_enclosure_side(side: &ParsedBounds, rule: &ParsedBounds) -> bool {
    (side.y0 - rule.y0).abs() <= RISING_JOIN_PT
        && side.y1 - side.y0 <= ONE_LINE_ENCLOSURE_MAX_HEIGHT_PT
}
