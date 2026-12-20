//! Pdfium の文字片の字の矩形から、空けて描いた描画の始まりを求める。
//!
//! pure Rust 抽出と文字数が合わないページは Pdfium の文字片で組むため、pure Rust 抽出が
//! 記録した描画ごとの始まり（一つの TJ に組んだ表の行を罫線で分ける手がかり）が使えない。
//! Pdfium は字ごとの送りの矩形を返すので、前の字の送りの終わりから空いて始まる字を、
//! 別の描画の始まりとみなす。
use crate::{ParsedBounds, ParsedTextElement};

/// 前の字の送りの終わりから、この em 数を超えて空いた字を別の描画の始まりとする
/// （官報 0206 の表の行は欄ごとに 0.125em 空ける）。
const DRAW_GAP_EM: f32 = 0.05;

/// 字の送りの矩形の始まりが前の字より戻ってよい長さ（pt。重ねて組んだ約物の端数）。
const BACKTRACK_PT: f32 = 0.5;

/// 表示座標の横書きの文字片の、空けて描いた描画の始まり（字の位置と左端の x）を返す。
///
/// `boxes` は空白以外の字ごとの字の位置と表示座標の矩形。最初の始まりは文字片の左端。
/// 縦長の文字片、字の並びが左から右でない文字片、空けた字の無い文字片は `None`。
pub(super) fn spaced_starts(
    element: &ParsedTextElement,
    boxes: &[(u32, ParsedBounds)],
) -> Option<Vec<(u32, f32)>> {
    let bounds = element.bounds;
    if (bounds.x1 - bounds.x0).abs() < (bounds.y1 - bounds.y0).abs() || boxes.len() < 2 {
        return None;
    }
    let gap = DRAW_GAP_EM * element.font_size.abs();
    let mut starts = vec![(0, bounds.x0.min(bounds.x1))];
    for pair in boxes.windows(2) {
        let [(_, previous), (offset, current)] = pair else {
            continue;
        };
        let (left, right) = (previous.x0.min(previous.x1), previous.x0.max(previous.x1));
        let start = current.x0.min(current.x1);
        if start < left - BACKTRACK_PT {
            return None;
        }
        if start - right > gap {
            starts.push((*offset, start));
        }
    }
    (starts.len() > 1).then_some(starts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 表示座標の矩形。
    fn rect(x0: f32, x1: f32) -> ParsedBounds {
        ParsedBounds {
            x0,
            y0: 100.0,
            x1,
            y1: 108.0,
        }
    }

    /// 本文と矩形の文字片（8pt）。
    fn element(text: &str, x0: f32, x1: f32) -> ParsedTextElement {
        ParsedTextElement {
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
            baseline_y: None,
            page: 0,
            bounds: rect(x0, x1),
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: text.into(),
        }
    }

    /// 欄ごとに 1pt 空けて続けた字（官報 0206 の「しＳＨＥ 24時間令和８年９月」）は、空いた字ごとに
    /// 始まりを記録する。Pdfium が空きに入れた空白は字の位置に数える。
    #[test]
    fn spaced_columns_start_new_draws() {
        let text = element("しＳＨ 24時", 263.75, 313.75);
        let boxes = [
            (0, rect(263.75, 271.75)),
            (1, rect(272.75, 280.75)),
            (2, rect(280.75, 288.75)),
            (4, rect(289.75, 293.75)),
            (5, rect(293.75, 297.75)),
            (6, rect(297.75, 305.75)),
        ];
        assert_eq!(
            spaced_starts(&text, &boxes),
            Some(vec![(0, 263.75), (1, 272.75), (4, 289.75)])
        );
    }

    /// 詰めて続けた字だけの文字片、縦長の文字片、右から左へ並ぶ字は記録しない。
    #[test]
    fn unspaced_vertical_or_reversed_runs_have_no_starts() {
        let boxes = [(0, rect(10.0, 18.0)), (1, rect(18.0, 26.0))];
        assert_eq!(spaced_starts(&element("令和", 10.0, 26.0), &boxes), None);
        let mut tall = element("令和", 10.0, 18.0);
        tall.bounds.y1 = 130.0;
        let spaced = [(0, rect(10.0, 18.0)), (1, rect(20.0, 28.0))];
        assert_eq!(spaced_starts(&tall, &spaced), None);
        let reversed = [(0, rect(20.0, 28.0)), (1, rect(10.0, 18.0))];
        assert_eq!(spaced_starts(&element("令和", 10.0, 28.0), &reversed), None);
    }
}
