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

/// [`spaced_starts`] の描画ごとの、表示座標の矩形（字の矩形を合わせた範囲。縦は文字片の範囲）。
/// 字の矩形の無い描画があれば空。
pub(super) fn draw_boxes(
    element: &ParsedTextElement,
    starts: &[(u32, f32)],
    boxes: &[(u32, ParsedBounds)],
) -> Vec<ParsedBounds> {
    let (y0, y1) = (
        element.bounds.y0.min(element.bounds.y1),
        element.bounds.y0.max(element.bounds.y1),
    );
    // 始まりは字の位置の順に並ぶ。字ごとに描画を二分探索し、矩形を一度だけ走査する。
    let mut rights = vec![None::<f32>; starts.len()];
    for (offset, bounds) in boxes {
        let draw = starts.partition_point(|start| start.0 <= *offset);
        let Some(right) = draw.checked_sub(1).and_then(|draw| rights.get_mut(draw)) else {
            continue;
        };
        let end = bounds.x0.max(bounds.x1);
        *right = Some(right.map_or(end, |right| right.max(end)));
    }
    starts
        .iter()
        .zip(rights)
        .map(|(&(_, x0), right)| right.map(|x1| ParsedBounds { x0, y0, x1, y1 }))
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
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
            horizontal_scale: None,
            underline: None,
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

    /// 描画ごとの矩形は、描画の字の矩形を合わせた範囲（縦は文字片の範囲）。官報 0000 の 2 行の
    /// 期間の大きな括弧の下半分（左右の半分の間に「至令和８年３月31日」を描く）。
    #[test]
    fn draw_boxes_cover_the_characters_of_each_draw() {
        let text = element("\u{EAEE}\u{EAF0}", 617.0, 713.0);
        let boxes = [(0, rect(617.0, 625.0)), (1, rect(705.0, 713.0))];
        let starts = spaced_starts(&text, &boxes).unwrap();
        assert_eq!(
            draw_boxes(&text, &starts, &boxes),
            vec![rect(617.0, 625.0), rect(705.0, 713.0)]
        );
    }

    /// 描画の右端は、描画の中で最も右にある字の右端。字の矩形の無い描画が一つでもあれば、どの描画の
    /// 矩形も返さない。
    #[test]
    fn draw_boxes_take_the_rightmost_character_or_nothing() {
        let text = element("令和8年", 10.0, 60.0);
        let boxes = [
            (0, rect(10.0, 18.0)),
            (1, rect(17.0, 17.5)),
            (3, rect(52.0, 60.0)),
        ];
        assert_eq!(
            draw_boxes(&text, &[(0, 10.0), (3, 52.0)], &boxes),
            vec![rect(10.0, 18.0), rect(52.0, 60.0)]
        );
        assert_eq!(
            draw_boxes(&text, &[(0, 10.0), (2, 40.0), (3, 52.0)], &boxes),
            Vec::new()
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
