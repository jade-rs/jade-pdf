//! 左右の段に分けて組んだ表の、見出しの無い後ろの半分（官報 0324 の右半分のキャッシュ・フロー
//! 計算書）の上下を閉じる。後ろの半分には欄の縦罫線しか無く、閉じないと罫線が表の成分にならず、
//! 字の行になる。
//!
//! 足す上下の辺は原本に無いので、表の形を決めるだけで、セルの罫線にも字の下線にもしない
//! （`body_table_rules::TableRules::leave_undrawn`）。
//!
//! 同じ高さの縦罫線だけが並ぶ面は、紙面の段の区切りや縦書きの行の罫線にもある。前の半分（横罫線で
//! 見出しを区切った、欄の幅が同じ表）が同じページにある面だけを表にする。

use super::*;

/// 同じ範囲にそろうとみる、罫線の端の差（pt）。
const SAME_END_PT: f32 = 2.0;
/// 前の半分と欄の幅が同じとみる差（pt）。
const SAME_WIDTH_PT: f32 = 1.0;
/// 枠を閉じる欄の罫線の最小の本数。
const MIN_COLUMN_RULES: usize = 3;
/// 枠を閉じる欄の罫線の最小の長さ（pt）。
const MIN_COLUMN_RULE_PT: f32 = 100.0;
/// 欄の幅がそろうとみる、最も狭い欄と最も広い欄の幅の比の下限。
const EVEN_COLUMNS_RATIO: f32 = 0.9;

/// ページ `page` の罫線 `graphics`（表推定の座標）に足す、上下の辺を返す。
pub(super) fn page_closing_edges(
    table_text: &native_table_text::TableTextSource<'_>,
    page: usize,
    graphics: &[ParsedGraphicElement],
) -> Vec<ParsedGraphicElement> {
    let texts = table_text
        .nonempty_texts(page)
        .map(|text| normalized_bounds(text.bounds))
        .collect::<Vec<_>>();
    let page_height = table_text
        .parsed
        .pages
        .iter()
        .find(|source| source.page_number == page)
        .map_or(f32::INFINITY, |source| display_page_size(source).1);
    closing_edges(graphics, &texts, page_height)
}

/// 上下の辺を足した罫線を返す（閉じる表が無ければ空）。`texts` はページの字の範囲、`page_height` は
/// 回転を当てたページの高さ（pt）。
///
/// 同じ範囲の縦罫線が並び、その範囲に触れる横罫線が無い面のうち、両端の字の無い欄（隣の段との
/// 間の罫線）を除いて [`MIN_COLUMN_RULES`] 本以上が残り、欄の幅が同じ前の半分がある面を閉じる。
fn closing_edges(
    graphics: &[ParsedGraphicElement],
    texts: &[ParsedBounds],
    page_height: f32,
) -> Vec<ParsedGraphicElement> {
    let solid = graphics
        .iter()
        .filter(|graphic| !graphic.dashed)
        .map(|graphic| (normalized_bounds(graphic.bounds), graphic))
        .collect::<Vec<_>>();
    let mut verticals = solid
        .iter()
        .filter(|(b, _)| b.x1 - b.x0 <= 0.5 && b.y1 > b.y0)
        .collect::<Vec<_>>();
    verticals.sort_by(|a, b| a.0.x0.total_cmp(&b.0.x0));
    let horizontal_within = |y0: f32, y1: f32, x0: f32, x1: f32| {
        solid.iter().any(|(b, _)| {
            b.y1 - b.y0 <= 0.5
                && b.y0 >= y0 - SAME_END_PT
                && b.y0 <= y1 + SAME_END_PT
                && b.x1 >= x0 - SAME_END_PT
                && b.x0 <= x1 + SAME_END_PT
        })
    };
    let same_range = |a: &ParsedBounds, b: &ParsedBounds| {
        (a.y0 - b.y0).abs() <= SAME_END_PT && (a.y1 - b.y1).abs() <= SAME_END_PT
    };
    // 欄の幅が `widths` の前の半分（その欄の左端から右端までをちょうど横罫線が通る表）があるか。
    let headed_twin = |widths: &[f32], face: &ParsedBounds| {
        verticals.iter().any(|(first, _)| {
            if same_range(first, face) {
                return false;
            }
            let mut x = first.x0;
            for width in widths {
                x += width;
                if !verticals
                    .iter()
                    .any(|(b, _)| (b.x0 - x).abs() <= SAME_WIDTH_PT && same_range(b, first))
                {
                    return false;
                }
            }
            let widest = solid
                .iter()
                .filter(|(b, _)| {
                    b.y1 - b.y0 <= 0.5
                        && b.y0 >= first.y0 - SAME_END_PT
                        && b.y0 <= first.y1 + SAME_END_PT
                        && (b.x0 - first.x0).abs() <= SAME_END_PT
                })
                .map(|(b, _)| b.x1)
                .fold(f32::NEG_INFINITY, f32::max);
            (widest - x).abs() <= SAME_END_PT
        })
    };
    let long = verticals
        .iter()
        .filter(|(b, _)| b.y1 - b.y0 >= MIN_COLUMN_RULE_PT)
        .collect::<Vec<_>>();
    let mut used = vec![false; long.len()];
    let mut edges = Vec::new();
    for index in 0..long.len() {
        if used[index] {
            continue;
        }
        let (face, graphic) = long[index];
        // 紙の端まで続く罫線は、clip で隠れた部分を含み、見える表の端を表さない。
        let reaches_paper_edge = face.y0 <= SAME_END_PT || face.y1 >= page_height - SAME_END_PT;
        let members = (index..long.len())
            .filter(|&other| !used[other] && same_range(&long[other].0, face))
            .collect::<Vec<_>>();
        for &member in &members {
            used[member] = true;
        }
        let has_text = |x0: f32, x1: f32| {
            texts.iter().any(|t| {
                let (cx, cy) = ((t.x0 + t.x1) * 0.5, (t.y0 + t.y1) * 0.5);
                cx > x0 && cx < x1 && cy > face.y0 && cy < face.y1
            })
        };
        let mut xs = members.iter().map(|&m| long[m].0.x0).collect::<Vec<_>>();
        while xs.len() >= 2 && !has_text(xs[0], xs[1]) {
            xs.remove(0);
        }
        while xs.len() >= 2 && !has_text(xs[xs.len() - 2], xs[xs.len() - 1]) {
            xs.pop();
        }
        if reaches_paper_edge || xs.len() < MIN_COLUMN_RULES || even_columns(&xs) {
            continue;
        }
        let (x0, x1) = (xs[0], xs[xs.len() - 1]);
        let widths = xs.windows(2).map(|p| p[1] - p[0]).collect::<Vec<_>>();
        if horizontal_within(face.y0, face.y1, x0, x1) || !headed_twin(&widths, face) {
            continue;
        }
        for y in [face.y0, face.y1] {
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
    edges
}

/// 罫線 `xs` の間の欄の幅がそろう（紙面の段の区切りや、新旧の対照表）か。
fn even_columns(xs: &[f32]) -> bool {
    let (narrow, wide) = xs
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .fold((f32::INFINITY, 0.0f32), |(n, w), width| {
            (n.min(width), w.max(width))
        });
    narrow >= wide * EVEN_COLUMNS_RATIO
}

#[cfg(test)]
#[path = "bare_column_frame_tests.rs"]
mod tests;
