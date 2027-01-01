//! Pdfiumが1回ごとに全文字を走査する検索を、ページの文字矩形の索引で行う。
//!
//! 結果はPdfiumの`FPDFText_GetBoundedText`・`FPDFText_GetCharIndexAtPos`・`FPDFText_GetRect`と
//! 同じにする。文字と矩形の多いページで、変換時間が文字数の2乗に比例するのを避ける。
use crate::decode::DecodeBudget;
use pdfium_render::prelude::*;

/// 矩形の列を分けて求めるときの、1回に渡す文字数の目安。
const CHUNK: usize = 512;
/// Pdfiumが矩形を作る文字の辺の下限（0.01pt）より、丸めの分だけ大きくした値。
const MIN_SIDE_PT: f32 = 0.02;

/// 索引の1文字。
struct Glyph {
    /// Unicodeの値。
    value: u32,
    /// 左・下・右・上の順の字形の矩形。
    bounds: [f32; 4],
    /// 描画の原点のy座標。
    origin_y: f32,
}

/// ページの文字を、Pdfiumの文字順と高さの順で引く索引。
pub(crate) struct TextIndex {
    /// Pdfiumの文字順の文字。
    glyphs: Vec<Glyph>,
    /// 下端の順に並べた文字の番号。
    by_bottom: Vec<u32>,
    /// 最も背の高い文字の高さ。
    tallest: f32,
    /// 各文字より前にある、空白以外の文字の数。
    inked_before: Vec<u32>,
}

impl TextIndex {
    /// 文字の矩形を一度だけ読む。読めない文字か非有限の値があれば`None`を返す。
    pub(crate) fn new(budget: &DecodeBudget, characters: &PdfPageTextChars<'_>) -> Option<Self> {
        let size = std::mem::size_of::<Glyph>() + 2 * std::mem::size_of::<u32>();
        budget
            .charge_metadata_workspace_bytes((characters.len() as u64).saturating_mul(size as u64));
        if budget.is_stopped() {
            return None;
        }
        let glyphs = characters
            .iter()
            .map(|character| {
                let bounds = character.tight_bounds().ok()?;
                let (x0, x1) = (bounds.left().value, bounds.right().value);
                let (y0, y1) = (bounds.bottom().value, bounds.top().value);
                let glyph = Glyph {
                    value: character.unicode_value(),
                    bounds: [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)],
                    origin_y: character.origin_y().ok()?.value,
                };
                (glyph.origin_y.is_finite() && glyph.bounds.iter().all(|value| value.is_finite()))
                    .then_some(glyph)
            })
            .collect::<Option<Vec<_>>>()?;
        (glyphs.len() == characters.len()).then(|| Self::from_glyphs(glyphs))
    }

    /// Pdfiumの文字順の文字から索引を作る。
    fn from_glyphs(glyphs: Vec<Glyph>) -> Self {
        let mut by_bottom: Vec<_> = (0..glyphs.len() as u32).collect();
        by_bottom.sort_by(|&left, &right| {
            let bottom = |index: u32| glyphs[index as usize].bounds[1];
            bottom(left).total_cmp(&bottom(right))
        });
        let mut inked = 0;
        let mut inked_before: Vec<_> = glyphs
            .iter()
            .map(|glyph| {
                let before = inked;
                inked += u32::from(glyph.value != u32::from(' '));
                before
            })
            .collect();
        inked_before.push(inked);
        Self {
            tallest: glyphs
                .iter()
                .map(|glyph| glyph.bounds[3] - glyph.bounds[1])
                .fold(0.0, f32::max),
            by_bottom,
            inked_before,
            glyphs,
        }
    }

    /// 縦の範囲に触れうる文字の番号を、文字順で返す。
    fn near(&self, bottom: f32, top: f32, matches: impl Fn(&Glyph) -> bool) -> Vec<usize> {
        // 引き算の丸めで端の文字を落とさないよう、範囲を少し広げる。
        let slack = 0.01 + (bottom.abs() + top.abs() + self.tallest) * 1e-5;
        let bottom_of = |index: &u32| self.glyphs[*index as usize].bounds[1];
        let first = self
            .by_bottom
            .partition_point(|index| bottom_of(index) < bottom - self.tallest - slack);
        let mut found: Vec<_> = self.by_bottom[first..]
            .iter()
            .take_while(|index| bottom_of(index) <= top + slack)
            .map(|index| *index as usize)
            .filter(|index| matches(&self.glyphs[*index]))
            .collect();
        found.sort_unstable();
        found
    }

    /// 矩形に重なる文字を、Pdfiumと同じ規則で空白と改行を補ってつなぐ。
    ///
    /// UTF-16の組を含むなど、単純につなげない文字があれば`None`を返す。
    pub(crate) fn text(&self, rect: &PdfRect) -> Option<String> {
        let (left, right) = ordered(rect.left().value, rect.right().value);
        let (bottom, top) = ordered(rect.bottom().value, rect.top().value);
        let found = self.near(bottom, top, |glyph| {
            let [x0, y0, x1, y1] = glyph.bounds;
            x0.max(left) < x1.min(right) && y0.max(bottom) < y1.min(top)
        });
        let mut text = String::new();
        let mut line = 0.0_f32;
        // 直前の文字が矩形の中にあるか。矩形の外の、空白以外の文字をまたいだか。
        let (mut inside, mut crossed) = (false, false);
        let mut next = 0;
        for index in found {
            if next < index {
                if inside && self.glyphs[next].value == u32::from(' ') {
                    text.push(' ');
                }
                crossed |= self.inked_before[index] > self.inked_before[next];
            }
            let glyph = &self.glyphs[index];
            if crossed && line != glyph.origin_y {
                line = glyph.origin_y;
                if !text.is_empty() {
                    text.push_str("\r\n");
                }
            }
            (inside, crossed) = (true, false);
            if glyph.value != 0 {
                text.push(
                    char::from_u32(glyph.value).filter(|character| {
                        character.len_utf16() == 1 && *character < '\u{fffe}'
                    })?,
                );
            }
            next = index + 1;
        }
        // 最後の文字の直後にある空白も、Pdfiumは行の続きとして返す。
        if inside
            && self
                .glyphs
                .get(next)
                .is_some_and(|glyph| glyph.value == u32::from(' '))
        {
            text.push(' ');
        }
        Some(text)
    }

    /// 点を含む最初の文字か、許容幅の中で最も近い文字の番号を返す。
    pub(crate) fn nearest(
        &self,
        (x, tolerance_x): (PdfPoints, PdfPoints),
        (y, tolerance_y): (PdfPoints, PdfPoints),
    ) -> Option<usize> {
        let (x, y) = (x.value, y.value);
        let (wide, high) = (tolerance_x.value, tolerance_y.value);
        let holds = |[x0, y0, x1, y1]: [f32; 4]| x0 <= x && x <= x1 && y0 <= y && y <= y1;
        let searches = wide > 0.0 || high > 0.0;
        let (half_wide, half_high) = (wide / 2.0, high / 2.0);
        let found = self.near(y - half_high.max(0.0), y + half_high.max(0.0), |glyph| {
            let [x0, y0, x1, y1] = glyph.bounds;
            let extended = [
                x0 - half_wide,
                y0 - half_high,
                x1 + half_wide,
                y1 + half_high,
            ];
            holds(glyph.bounds) || (searches && holds(extended))
        });
        let mut best = (10_000.0_f64, None);
        for index in found {
            let bounds = self.glyphs[index].bounds;
            if holds(bounds) {
                return Some(index);
            }
            let gap = |value: f32, low: f32, high: f32| {
                f64::from((value - low).abs().min((value - high).abs()))
            };
            let distance = gap(x, bounds[0], bounds[2]) + gap(y, bounds[1], bounds[3]);
            if distance < best.0 {
                best = (distance, Some(index));
            }
        }
        best.1
    }

    /// 字形に面積があり、Pdfiumが矩形の列に含める文字か。
    fn has_area(&self, index: usize) -> bool {
        let [x0, y0, x1, y1] = self.glyphs[index].bounds;
        x1 - x0 >= MIN_SIDE_PT && y1 - y0 >= MIN_SIDE_PT
    }
}

/// 二つの値を小さい順に並べる。
fn ordered(left: f32, right: f32) -> (f32, f32) {
    (left.min(right), left.max(right))
}

/// ページの文字objectごとの矩形を、Pdfiumの順で返す。
///
/// Pdfiumは矩形を一つ返すたびに、渡した範囲の全文字から矩形を求め直す。文字objectの境目で範囲を
/// 区切ると、同じ矩形のまま求め直す文字を減らせる。
pub(crate) fn rects(
    text: &PdfPageText<'_>,
    characters: &PdfPageTextChars<'_>,
    index: Option<&TextIndex>,
) -> Vec<PdfRect> {
    let count = characters.len();
    let mut result = Vec::new();
    let mut start = 0;
    while start < count {
        let end = index
            .and_then(|index| {
                (start + CHUNK..count).find(|&end| starts_object(index, characters, end))
            })
            .unwrap_or(count);
        // 範囲の型に収まらないページは、区切らずに求める。
        let (Ok(first), Ok(length)) = (start.try_into(), (end - start).try_into()) else {
            return text
                .segments()
                .iter()
                .map(|segment| segment.bounds())
                .collect();
        };
        result.extend(
            text.segments_subset(first, length)
                .iter()
                .map(|segment| segment.bounds()),
        );
        start = end;
    }
    result
}

/// 直前の文字と別の文字objectに属し、そこで区切っても矩形が変わらない文字か。
fn starts_object(index: &TextIndex, characters: &PdfPageTextChars<'_>, at: usize) -> bool {
    if !(index.has_area(at - 1) && index.has_area(at)) {
        return false;
    }
    let identity = |at: usize| {
        let character = characters.get(at).ok()?;
        if character.is_generated().ok()? {
            return None;
        }
        let object = character.text_object().ok()?;
        let bounds = object.bounds().ok()?.to_rect();
        let matrix = object.matrix().ok()?;
        Some((bounds, [matrix.e(), matrix.f()]))
    };
    // 範囲や位置が違えば必ず別のobjectである。同じなら区切らずに次の文字を調べる。
    matches!((identity(at - 1), identity(at)), (Some(left), Some(right)) if left != right)
}

#[cfg(test)]
#[path = "pdfium_text_index_tests.rs"]
mod tests;
