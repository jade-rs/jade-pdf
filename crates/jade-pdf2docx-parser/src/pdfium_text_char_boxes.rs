//! Pdfium の文字片の字ごとの矩形を、本文の字の位置と対にして取り出す。
use super::{centers::PageCenters, chars_in_rect, matched_chars};
use crate::{ParsedBounds, ParsedTextElement};
use pdfium_render::prelude::PdfPageTextChars;

/// 文字片の空白以外の字ごとに、本文の中の字の位置（空白を含めて数える）と Pdfium の字の矩形
/// （字の送りの幅の矩形、ページのユーザー空間）を返す。
///
/// 矩形の中の字で本文の字をすべて順にたどれない場合や、一つの字の矩形が本文の二字以上に
/// 当たる場合（合字など）は `None`。
pub(crate) fn char_boxes(
    element: &ParsedTextElement,
    characters: &PdfPageTextChars<'_>,
    centers: &PageCenters,
) -> Option<Vec<(u32, ParsedBounds)>> {
    let infos = chars_in_rect(element.bounds, characters, centers, 0.5)?;
    let expected = element
        .text
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect::<Vec<_>>();
    let keep = matched_chars(&infos, &expected)?;
    let mut offsets = element
        .text
        .chars()
        .enumerate()
        .filter(|(_, ch)| !ch.is_whitespace())
        .map(|(offset, _)| offset);
    let mut boxes = Vec::with_capacity(expected.len());
    for (info, keep) in infos.iter().zip(keep) {
        let glyphs = info.text.chars().filter(|ch| !ch.is_whitespace()).count();
        if !keep || glyphs == 0 {
            continue;
        }
        if glyphs != 1 {
            return None;
        }
        boxes.push((u32::try_from(offsets.next()?).ok()?, info.bounds));
    }
    Some(boxes)
}
