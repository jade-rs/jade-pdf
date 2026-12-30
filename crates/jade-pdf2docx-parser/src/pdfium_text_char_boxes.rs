//! Pdfium の文字片の字ごとの矩形を、本文の字の位置と対にして取り出す。
use super::{centers::PageCenters, chars_in_rect, matched_chars};
use crate::{ParsedBounds, ParsedTextElement};
use pdfium_render::prelude::PdfPageTextChars;

/// 文字片の空白以外の字ごとの、本文の中の字の位置（空白を含めて数える）と、ページのユーザー空間の
/// 矩形。
pub(crate) struct CharBoxes {
    /// Pdfium の字の矩形（字の送りの幅の矩形。字面の矩形を返す font もある）。
    pub(crate) glyphs: Vec<(u32, ParsedBounds)>,
    /// 字を描いた原点（大きさの無い矩形）。一字でも分からなければ空。
    pub(crate) origins: Vec<(u32, ParsedBounds)>,
}

/// 文字片の空白以外の字ごとの矩形と原点を返す。
///
/// 矩形の中の字で本文の字をすべて順にたどれない場合や、一つの字の矩形が本文の二字以上に
/// 当たる場合（合字など）は `None`。
pub(crate) fn char_boxes(
    element: &ParsedTextElement,
    characters: &PdfPageTextChars<'_>,
    centers: &PageCenters,
) -> Option<CharBoxes> {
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
    let mut glyphs_at = Vec::with_capacity(expected.len());
    let mut origins = Vec::with_capacity(expected.len());
    for (info, keep) in infos.iter().zip(keep) {
        let glyphs = info.text.chars().filter(|ch| !ch.is_whitespace()).count();
        if !keep || glyphs == 0 {
            continue;
        }
        if glyphs != 1 {
            return None;
        }
        let offset = u32::try_from(offsets.next()?).ok()?;
        glyphs_at.push((offset, info.bounds));
        if let Some((x, y)) = info.origin {
            origins.push((
                offset,
                ParsedBounds {
                    x0: x,
                    y0: y,
                    x1: x,
                    y1: y,
                },
            ));
        }
    }
    if origins.len() != glyphs_at.len() {
        origins.clear();
    }
    Some(CharBoxes {
        glyphs: glyphs_at,
        origins,
    })
}
