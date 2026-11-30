//! Type3の字形が実際に塗る細い矩形を、本文と区別して罫線へ渡す。
use super::{concat_matrix, thin_rect_to_line};
use crate::{
    ParsedBounds, ParsedGraphicElement,
    decode::DecodeBudget,
    metadata,
    metadata_workspace::try_push,
    resource_resolver::ResourceResolver,
    syntax::{Lexer, Token},
    text_draws::State,
    text_geometry::TextGeometry,
};

#[path = "type3_rule_font.rs"]
mod font_data;
pub(super) use font_data::{Font, read as font};

/// 純Rustの描画根拠と、native文字除外に使う元ページ座標。
pub(crate) struct Recovered {
    /// Word表検出に渡す軸方向の細線。
    pub(crate) graphic: ParsedGraphicElement,
    /// 同じ字形から直後に続くもう一本の平行罫線がある。
    pub(crate) double_start: bool,
    /// PdfiumのFont識別と一致すべき間接object。
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) font: u32,
    /// Pdfiumが返す文字基線の原点と照合する。
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) origin: [f32; 2],
    /// Pdfiumの実際のglyph矩形と照合する。
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) ink: ParsedBounds,
}

impl Font {
    /// 確認できない文字を含む描画は、罫線も文字の除外も確定しない。
    pub(super) fn recover(
        &self,
        budget: &DecodeBudget,
        bytes: &[u8],
        page: usize,
        raw: &[u8],
        state: &State,
        geometry: TextGeometry<'_>,
        output: &mut Vec<Recovered>,
    ) -> Option<f32> {
        if state.size <= 0.
            || state.horizontal_scale <= 0.
            || state.alpha.fill != 1.
            || !state.rendering.paints_for(true, budget.is_pdf20())
            || state
                .color
                .as_deref()
                .is_some_and(|color| color != "000000")
        {
            return None;
        }
        let frame = budget
            .page_crop_box(page)?
            .or_else(|| budget.page_media_box(page))?;
        let scaled = concat_matrix([state.size, 0., 0., state.size, 0., 0.], self.matrix);
        let start = output.len();
        let mut advance = 0.;
        let result = crate::pdf_binary_string::visit_string(raw, |code| {
            let rule = self.rule(budget, bytes, code)?;
            let glyph_origin = geometry.transformed([1., 0., 0., 1., advance, 0.]);
            let glyph = glyph_origin.transformed(scaled);
            let [a, b, c, d, _, _] = glyph.matrix;
            if !glyph.matrix.iter().all(|v| v.is_finite())
                || !((b == 0. && c == 0. && a != 0. && d != 0.)
                    || (a == 0. && d == 0. && b != 0. && c != 0.))
            {
                return None;
            }
            #[cfg(not(target_arch = "wasm32"))]
            let glyph_ink = rule.second.map(|[x, y, w, h]| {
                let [first_x, first_y, first_w, first_h] = rule.rect;
                let left = x.min(first_x);
                let bottom = y.min(first_y);
                super::transform_rect_bounds(
                    glyph.matrix,
                    left,
                    bottom,
                    (x + w).max(first_x + first_w) - left,
                    (y + h).max(first_y + first_h) - bottom,
                )
            });
            for (index, [x, y, w, h]) in std::iter::once(rule.rect).chain(rule.second).enumerate() {
                if !glyph.contains_local_rect([x, y, x + w, y + h]) {
                    return None;
                }
                let ink = super::transform_rect_bounds(glyph.matrix, x, y, w, h);
                if ink.x0 < frame[0] || ink.y0 < frame[1] || ink.x1 > frame[2] || ink.y1 > frame[3]
                {
                    return None;
                }
                let width = ink.x1 - ink.x0;
                let height = ink.y1 - ink.y0;
                if width.max(height) < 1.5 * state.size * geometry.vertical_scale() {
                    return None;
                }
                let (bounds, stroke_width) = thin_rect_to_line(ink.x0, ink.y0, width, height)?;
                if stroke_width <= 0. {
                    return None;
                }
                try_push(
                    budget,
                    output,
                    Recovered {
                        graphic: ParsedGraphicElement {
                            page,
                            bounds,
                            stroke_width,
                            dashed: false,
                        },
                        double_start: index == 0 && rule.second.is_some(),
                        #[cfg(not(target_arch = "wasm32"))]
                        font: self.object,
                        #[cfg(not(target_arch = "wasm32"))]
                        origin: [glyph_origin.matrix[4], glyph_origin.matrix[5]],
                        #[cfg(not(target_arch = "wasm32"))]
                        ink: glyph_ink.unwrap_or(ink),
                    },
                )?;
            }
            advance += rule.advance * scaled[0]
                + state.character_spacing
                + if code == b' ' { state.word_spacing } else { 0. };
            advance.is_finite().then_some(())
        });
        if result.is_some() && (advance * state.horizontal_scale).is_finite() {
            Some(advance * state.horizontal_scale)
        } else {
            output.truncate(start);
            None
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Recovered {
    /// 同じFontの同じ字形原点と実際の描画外接矩形だけを除外する。
    pub(crate) fn matches(&self, font: u32, origin: [f32; 2], ink: ParsedBounds) -> bool {
        self.font == font
            && self
                .origin
                .into_iter()
                .zip(origin)
                .all(|(a, b)| (a - b).abs() <= 0.01)
            && [self.ink.x0, self.ink.y0, self.ink.x1, self.ink.y1]
                .into_iter()
                .zip([ink.x0, ink.y0, ink.x1, ink.y1])
                .all(|(a, b)| (a - b).abs() <= 0.01)
    }
}

/// 所属Resource名から型と実描画を確定したFontへの対応。
pub(super) type Fonts = crate::metadata_map::Map<String, Font>;

/// ページのFont辞書から使用glyphだけを開くための借用データ。
#[derive(Clone, Copy)]
pub(super) struct Page<'a> {
    /// ページ内のFont選択対応。
    pub(super) fonts: &'a Fonts,
    /// 構造を検証した元PDF。
    pub(super) bytes: &'a [u8],
}

/// すべての文字列を確認した場合だけ、文字描画命令のType3診断を外す。
#[derive(Default)]
pub(crate) struct Shows {
    /// ページ・演算子位置の順で積んだ各描画。
    entries: Vec<Show>,
}

/// 同じTJに含まれるすべての部分文字列の診断根拠。
struct Show {
    /// ページと、結合済みContentsの描画演算子位置。
    key: (usize, usize),
    /// 選択時の最新Font object。
    font: u32,
    /// 文字列が一つでも未復元なら偽。
    complete: bool,
}

impl Shows {
    /// 同じTJの一部だけが復元できた場合も未対応診断を残す。
    pub(super) fn observed(
        &mut self,
        budget: &DecodeBudget,
        page: usize,
        position: usize,
        font: u32,
        recovered: bool,
    ) -> Option<()> {
        let key = (page, position);
        if let Some(show) = self.entries.last_mut()
            && show.key == key
        {
            show.complete &= recovered && show.font == font;
        } else if self.entries.last().is_none_or(|show| show.key < key) {
            try_push(
                budget,
                &mut self.entries,
                Show {
                    key,
                    font,
                    complete: recovered,
                },
            )?;
        } else {
            // 通常の本文と異なる演算子順なら、その位置の診断を抑止しない。
            if let Ok(index) = self.entries.binary_search_by_key(&key, |show| show.key) {
                self.entries[index].complete = false;
            }
        }
        Some(())
    }

    /// 元のページ・演算子・Fontがすべて一致した完全な描画だけを返す。
    pub(crate) fn contains(&self, page: usize, position: usize, font: Option<u32>) -> bool {
        self.entries
            .binary_search_by_key(&(page, position), |show| show.key)
            .ok()
            .is_some_and(|index| {
                let show = &self.entries[index];
                show.complete && Some(show.font) == font
            })
    }
}

/// Type3が実際に選択された本文だけ、罫線用の資源と塗りを追加検証する。
pub(super) fn uses_rules_on_supported_page(
    budget: &DecodeBudget,
    content: &[u8],
    fonts: &Fonts,
) -> bool {
    let mut lexer = Lexer {
        bytes: content,
        cursor: 0,
    };
    let mut selected = false;
    let mut name = None;
    while let Some(token) = lexer.next() {
        if budget.is_stopped() {
            return false;
        }
        match token {
            Token::Word(b"cs" | b"sc" | b"scn" | b"Do" | b"BI" | b"sh" | b"BDC") => {
                return false;
            }
            Token::Name(raw) if !selected => name = Some(raw),
            Token::Word(b"Tf") if !selected => {
                if let Some(raw) = name.take() {
                    selected = if raw.is_ascii() && !raw.contains(&b'#') {
                        std::str::from_utf8(raw)
                            .ok()
                            .is_some_and(|name| fonts.get(name).is_some())
                    } else {
                        crate::metadata_names::resource_name(budget, raw)
                            .is_some_and(|name| fonts.get(name.as_str()).is_some())
                    };
                }
            }
            Token::Word(word)
                if !selected && name.is_some() && crate::syntax::number_word(word).is_some() => {}
            _ => name = None,
        }
    }
    selected
}

/// 所属ページのFont辞書で、escapeを含む同名の参照が一つに定まるか確認する。
pub(super) fn unambiguous_fonts(budget: &DecodeBudget, source: &[u8], page: usize) -> bool {
    checked_fonts(budget, source, page).is_some()
}

/// 完全なResourceと一意なFont名を、通常のFont解決と同じobjectから読み直す。
fn checked_fonts(budget: &DecodeBudget, source: &[u8], page: usize) -> Option<()> {
    let objects = crate::object_index::build(budget, source)?;
    let mut resolver = ResourceResolver::new(&objects, budget);
    let resources = if let Some(pages) = budget.page_resources_from_objects(&objects) {
        pages.get(page).copied().flatten()?
    } else {
        let page = *budget.page_dictionaries(source).get(page)?;
        super::stroked_rectangles::resources::inherited(budget, &mut resolver, page)??
    };
    if !metadata::dictionary_entries_complete(resources) {
        return None;
    }
    let (fonts, _) = resolver.resolve(font_data::value(resources, b"Font")?)?;
    if !metadata::dictionary_entries_complete(fonts) {
        return None;
    }
    let mut seen = crate::metadata_map::Map::default();
    for (raw, _) in metadata::entries(fonts)? {
        let name = crate::metadata_names::resource_name(budget, raw)?;
        if seen.get(&name).is_some() {
            return None;
        }
        seen.insert(budget, name, ())?;
    }
    Some(())
}
