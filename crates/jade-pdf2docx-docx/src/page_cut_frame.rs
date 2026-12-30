//! ページや段の端で切れて前後へ続く表の、開いた端を閉じる。
//!
//! 端に横罫線が無いと格子が閉じず、行の罫線が一部の列にしか無い部分が表から落ちて、罫線の無い
//! 字の行になる（官報 0327 の対象 IC の表、1218 の定価の表）。
//!
//! 足す辺は原本に無いので、表の形を決めるだけで、セルの罫線にも字の下線にもしない
//! （`body_table_rules::TableRules::leave_undrawn`）。

use super::*;

/// 同じ高さで切れたとみる、縦罫線の端の差（pt）。
const SAME_END_PT: f32 = 1.0;
/// 切れた端に並ぶ縦罫線の最小の本数（2 本は囲みの枠と区別がつかない）。
const MIN_COLUMN_RULES: usize = 3;
/// 切れた端から最も近い横罫線までの最小の高さ（pt）。1 行分に満たない切れ端は表に足さない。
const MIN_CUT_HEIGHT_PT: f32 = 8.0;
/// 紙面の枠（段の間の罫線など）の端を表す縦罫線の最小の長さ（pt）。
const MIN_FRAME_RULE_PT: f32 = 100.0;
/// 切れた表に新しく取り込む部分の最小の高さ（pt）。すでに端の近くまで届く表は作り直さない。
const MIN_GAIN_PT: f32 = 20.0;
/// 閉じる前の表と同じ範囲を覆うとみる差（pt）。
const SAME_TABLE_PT: f32 = 3.0;

/// 切れた端を閉じる辺。
#[derive(Clone, Debug)]
pub(super) struct ClosedEnd {
    /// 端に足す、原本に無い水平の辺。下端は、枠より下へ出る最後の行の字の下端に置く。
    pub(super) edge: ParsedGraphicElement,
    /// 表が切れた、紙面の枠の端の高さ。
    frame_y: f32,
    /// 紙面の枠の、反対側の端の高さ。
    other_y: f32,
    /// 表の上端か（`false` は下端）。
    top: bool,
    /// 端まで続く縦罫線の x（表推定の整数の座標）。
    pub(super) columns: Vec<i32>,
    /// 切れた端から最も近い、左端から右端まで届く横罫線の高さ。
    full_row: f32,
}

impl ClosedEnd {
    /// 枠の端まで続く縦罫線を辺にそろえる。用紙の端まで続く罫線の、紙面の切り抜きで隠れた部分は、
    /// 反対側の端でも除く（官報 0495）。
    pub(super) fn align_rules(&self, graphics: &mut [ParsedGraphicElement]) {
        let edge = self.edge.bounds;
        for graphic in graphics {
            let mut b = normalized_bounds(graphic.bounds);
            if !is_vertical_line(&b)
                || b.x0 < edge.x0 - SAME_END_PT
                || b.x0 > edge.x1 + SAME_END_PT
                || !reaches(&b, self.frame_y)
            {
                continue;
            }
            if self.top {
                b.y1 = edge.y0;
                if b.y0 < self.other_y - MIN_CUT_HEIGHT_PT {
                    b.y0 = self.other_y;
                }
            } else {
                b.y0 = edge.y0;
                if b.y1 > self.other_y + MIN_CUT_HEIGHT_PT {
                    b.y1 = self.other_y;
                }
            }
            graphic.bounds = b;
        }
    }

    /// 端を閉じて表に取り込む部分の、下端と上端。
    pub(super) fn gained(&self) -> (f32, f32) {
        (
            self.full_row.min(self.frame_y),
            self.full_row.max(self.frame_y),
        )
    }

    /// 下端の辺を、枠の端に中央が入る字 `texts` の下端まで下げる。最後の行の字形は罫線の端より下へ
    /// 出ることがあり、行の高さが足りないと描画で切れる（官報 1120）。
    fn below_last_line(mut self, texts: &[ParsedBounds]) -> Self {
        let edge = &mut self.edge.bounds;
        if !self.top {
            let y = texts
                .iter()
                .filter(|t| {
                    let x = (t.x0 + t.x1) / 2.0;
                    x > edge.x0 && x < edge.x1 && (t.y0 + t.y1) / 2.0 > self.frame_y
                })
                .map(|t| t.y0)
                .fold(edge.y0, f32::min)
                .floor();
            (edge.y0, edge.y1) = (y, y);
        }
        self
    }
}

/// 縦罫線 `rule` が高さ `y` をまたぐか、そこで終わるか。
fn reaches(rule: &ParsedBounds, y: f32) -> bool {
    rule.y0 <= y + SAME_END_PT && rule.y1 >= y - SAME_END_PT
}

/// 罫線 `graphics` の、つながった成分ごとの切れた端を閉じる辺を返す。`page_height` は回転を当てた
/// ページの高さ（pt）、`texts` はページの字の範囲。
///
/// 切れた端は紙面の枠の端にある。用紙の端まで続く罫線は、枠の外が切り抜きで隠れているので、枠の
/// 端で切れたとみる（官報 0327）。
pub(super) fn closed_ends(
    graphics: &[ParsedGraphicElement],
    texts: &[ParsedBounds],
    page_height: f32,
) -> Vec<ClosedEnd> {
    let Some(frame) = page_frame(graphics, page_height) else {
        return Vec::new();
    };
    split_graphics_into_components_with_tolerance(graphics, 1.0)
        .iter()
        .flat_map(|component| [false, true].map(|top| closed_end(component, texts, frame, top)))
        .flatten()
        .map(|end| end.below_last_line(texts))
        .collect()
}

/// 用紙の端まで続かない長い縦罫線の、最も低い下端と最も高い上端。紙面の左右の端の罫線は、本文の
/// 枠より上下へ長く引かれるので除く。
fn page_frame(graphics: &[ParsedGraphicElement], page_height: f32) -> Option<(f32, f32)> {
    let long = graphics
        .iter()
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(|b| is_vertical_line(b) && b.y1 - b.y0 >= MIN_FRAME_RULE_PT)
        .collect::<Vec<_>>();
    let left = long.iter().map(|b| b.x0).reduce(f32::min)?;
    let right = long.iter().map(|b| b.x0).reduce(f32::max)?;
    long.iter()
        .filter(|b| {
            b.x0 > left + SAME_END_PT
                && b.x0 < right - SAME_END_PT
                && b.y0 > SAME_END_PT
                && b.y1 < page_height - SAME_END_PT
        })
        .map(|b| (b.y0, b.y1))
        .reduce(|frame, rule| (frame.0.min(rule.0), frame.1.max(rule.1)))
}

/// 一つの成分の上端（`top`）か下端が紙面の枠 `frame` で切れているとき、そこを閉じる辺を返す。
///
/// 成分の左右の端の縦罫線を含む 3 本以上が枠の端まで続き、その高さに横罫線が無い端を閉じる。
/// 成分には、それらの縦罫線の左端から右端まで届く横罫線（表の行の罫線）が要る。
/// 端までの間に、列の罫線を 2 本以上（内側に 1 本だけならその 1 本を）またぐ字があるときは、
/// 表の本体ではない（官報 0704 の表の上の告示文）。
fn closed_end(
    component: &[ParsedGraphicElement],
    texts: &[ParsedBounds],
    frame: (f32, f32),
    top: bool,
) -> Option<ClosedEnd> {
    let y = if top { frame.1 } else { frame.0 };
    let bounds = component
        .iter()
        .map(|graphic| normalized_bounds(graphic.bounds))
        .collect::<Vec<_>>();
    let mut xs = bounds
        .iter()
        .filter(|b| is_vertical_line(b) && reaches(b, y))
        .map(|b| b.x0)
        .collect::<Vec<_>>();
    xs.sort_by(f32::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() <= SAME_END_PT);
    if xs.len() < MIN_COLUMN_RULES {
        return None;
    }
    let (x0, x1) = (xs[0], xs[xs.len() - 1]);
    let extent = graphics_bounds(component)?;
    // 一部の列だけの行の罫線は、切れた端のすぐ内側にあってもよい（官報 0327 の左の段）。
    let full_rows = bounds
        .iter()
        .filter(|b| is_horizontal_line(b) && b.x0 <= x0 + SAME_END_PT && b.x1 >= x1 - SAME_END_PT)
        .map(|b| b.y0);
    let cut = full_rows
        .clone()
        .all(|row| (row - y).abs() >= MIN_CUT_HEIGHT_PT);
    let full_row = full_rows
        .filter(|row| (frame.0..=frame.1).contains(row))
        .min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs()))?;
    let strip = texts
        .iter()
        .filter(|text| {
            let middle = (text.y0 + text.y1) / 2.0;
            middle > y.min(full_row) && middle < y.max(full_row)
        })
        .copied()
        .collect::<Vec<_>>();
    // 欄いっぱいの金額（官報 0323）や隣と接する見出し（官報 1133）は、罫線 1 本だけに掛かる。
    let inner = &xs[1..xs.len() - 1];
    let crossed = inner.iter().filter(|&&x| runs_across(&strip, x)).count() >= inner.len().min(2);
    ((extent.x0 - x0).abs() <= SAME_END_PT
        && (extent.x1 - x1).abs() <= SAME_END_PT
        && cut
        && !crossed)
        .then(|| ClosedEnd {
            edge: ParsedGraphicElement {
                bounds: ParsedBounds {
                    x0,
                    y0: y,
                    x1,
                    y1: y,
                },
                dashed: false,
                ..component[0].clone()
            },
            frame_y: y,
            other_y: if top { frame.0 } else { frame.1 },
            top,
            columns: xs.iter().map(|x| x.round() as i32).collect(),
            full_row,
        })
}

/// 端 `end` を閉じて推定し直した `closed` が、閉じる前の表 `open` をどれも失わず、端の近くまで
/// 届いていなかった表を端まで広げたか、届いていた表の行を増やしたか（行の罫線が一部の列にしか無い
/// 行は、端を閉じる前の表では一つの行につぶれている）。
pub(super) fn extends(
    open: &[PositionedTable],
    closed: &[PositionedTable],
    end: &ClosedEnd,
) -> bool {
    let covers = |outer: ParsedBounds, inner: ParsedBounds, tolerance: f32| {
        outer.x0 <= inner.x0 + SAME_TABLE_PT
            && outer.x1 >= inner.x1 - SAME_TABLE_PT
            && outer.y0 <= inner.y0 + tolerance
            && outer.y1 >= inner.y1 - tolerance
    };
    // 用紙の端まで伸びていた表は、枠の両端まで縮めた範囲で比べる。
    let visible = |table: &PositionedTable| {
        let b = normalized_bounds(table.bounds);
        if b.x1 <= end.edge.bounds.x0 || b.x0 >= end.edge.bounds.x1 {
            return b;
        }
        let (low, high) = (end.frame_y.min(end.other_y), end.frame_y.max(end.other_y));
        ParsedBounds {
            y0: b.y0.max(low),
            y1: b.y1.min(high),
            ..b
        }
    };
    // 端に届く表の行の数（届く表が無ければ 0）。切れた表の幅より広い表は、隣の段の本文を巻き込んだ
    // 別の表なので数えない（官報 1234）。
    let rows_at_end = |tables: &[PositionedTable], tolerance: f32| {
        tables
            .iter()
            .filter(|table| {
                let (b, edge) = (normalized_bounds(table.bounds), end.edge.bounds);
                covers(b, edge, tolerance)
                    && b.x0 >= edge.x0 - SAME_TABLE_PT
                    && b.x1 <= edge.x1 + SAME_TABLE_PT
            })
            .map(|table| table.table.row_count())
            .max()
            .unwrap_or(0)
    };
    rows_at_end(closed, SAME_TABLE_PT) > rows_at_end(open, MIN_GAIN_PT)
        && open.iter().map(visible).all(|inner| {
            closed
                .iter()
                .any(|table| covers(normalized_bounds(table.bounds), inner, SAME_TABLE_PT))
        })
}

#[cfg(test)]
#[path = "page_cut_frame_tests.rs"]
mod tests;
