//! PDFで明示された和文のTcと数値TJの実測断片を、未変更の水平文字要素と照合する。
use crate::{ParsedTextElement, decode::DecodeBudget, font_widths::Layout, text_draws::State};
use std::cmp::Ordering;

#[path = "source_measured_text_fragments.rs"]
mod measured_fragments;
#[path = "source_numeric_tj_pairs.rs"]
mod numeric_pairs;

/// 原本の字間・数値断片を確認でき、正規化後の文字と座標が一意な要素の索引。
#[derive(Default)]
pub struct SourceCharacterSpacing {
    /// 座標・本文・font順の確認済み要素。該当がなければ確保しない。
    entries: Vec<Entry>,
    /// 通常IRで結合したまま保持する、別々に実測済みの数値operand。
    pairs: numeric_pairs::Index,
    /// 同じ親へ結合したTj/TJから、ラベルを含めて実測した断片。
    fragments: measured_fragments::Index,
}

/// 座標と書式の値を、浮動小数点近似なしで比較するキー。
type Geometry = (usize, [u32; 6]);

/// native再照合や本文の表示外除去の後にも、元の要素を誤認しないための根拠。
struct Entry {
    /// ページ、範囲、基線、文字サイズ。
    geometry: Geometry,
    /// 対応する一つの日本語文字列。
    text: String,
    /// 元のfont名、または同じ原本programを指す検証済みのページ別名。
    font: Option<String>,
    /// DOCXの符号付きtwip字間。
    spacing: i32,
    /// 正規化済みの原本で同じキーを持つ要素数。
    matches: usize,
}

impl SourceCharacterSpacing {
    /// 結合済み本文の一意な親へ対応する実測断片を返す。セル所属は利用側で検証する。
    pub fn measured_text_fragments(
        &self,
        element: &ParsedTextElement,
    ) -> Option<&[ParsedTextElement]> {
        self.fragments.get(element)
    }

    /// 同じ表示原点へ正規化済みの断片と、その一意な親を保存する。
    pub(crate) fn push_fragments(
        &mut self,
        budget: &DecodeBudget,
        owner: &ParsedTextElement,
        fragments: Vec<ParsedTextElement>,
    ) -> Option<()> {
        self.fragments.push(budget, owner, fragments)
    }

    /// 同じTJで別々に実測された二数値を返す。表の列への所属は利用側で別途検証する。
    pub fn numeric_tj_pair(&self, element: &ParsedTextElement) -> Option<&[ParsedTextElement; 2]> {
        self.pairs.get(element)
    }

    /// 同じ表示座標へ正規化できた親と数値断片を保存する。
    pub(crate) fn push_pair(
        &mut self,
        budget: &DecodeBudget,
        owner: &ParsedTextElement,
        pair: [ParsedTextElement; 2],
    ) -> Option<()> {
        self.pairs.push(budget, owner, pair)
    }

    /// 座標・本文・fontが原本と一致する要素の明示字間を返す。
    pub fn get(&self, element: &ParsedTextElement) -> Option<i32> {
        self.index(element).map(|i| self.entries[i].spacing)
    }

    /// 所属を確認済みのページだけを一走査で付け替え、元の座標・本文・一意性は変えない。
    pub(crate) fn rename_font_in_pages(
        &mut self,
        budget: &DecodeBudget,
        from: &str,
        to: &str,
        belongs: impl Fn(usize) -> bool,
    ) -> Option<bool> {
        let mut changed = false;
        for entry in &mut self.entries {
            if budget.is_stopped() {
                return None;
            }
            if belongs(entry.geometry.0)
                && entry
                    .font
                    .as_deref()
                    .is_some_and(|name| name.eq_ignore_ascii_case(from) && name != to)
            {
                entry.font = Some(crate::metadata_map::copy(budget, to)?);
                changed = true;
            }
        }
        let pair_changed = self.pairs.rename(budget, from, to, &belongs)?;
        Some(changed | pair_changed | self.fragments.rename(budget, from, to, belongs)?)
    }

    /// 別名の変更後に一度だけ整列し、getの完全一致索引を復元する。
    pub(crate) fn sort_font_keys(&mut self) {
        self.entries.sort_unstable_by(|a, b| {
            (&a.geometry, &a.text, &a.font).cmp(&(&b.geometry, &b.text, &b.font))
        });
        self.pairs.sort();
        self.fragments.sort();
    }

    /// 正規化後の文字へ確保済み予算内で根拠を付ける。
    pub(crate) fn push(
        &mut self,
        budget: &DecodeBudget,
        element: &ParsedTextElement,
        spacing: i32,
    ) -> Option<()> {
        let Some(geometry) = geometry(element) else {
            return Some(());
        };
        let entry = Entry {
            geometry,
            text: crate::text_result_storage::copy(budget, Some(&element.text))??,
            font: crate::text_result_storage::copy(budget, element.font_name.as_deref())?,
            spacing,
            matches: 0,
        };
        crate::metadata_workspace::try_push(budget, &mut self.entries, entry)
    }

    /// 字間指定のないものを含め、同じ内容と座標の文字が重なる場合は根拠を破棄する。
    pub(crate) fn keep_unique(&mut self, budget: &DecodeBudget, elements: &[ParsedTextElement]) {
        self.pairs.keep_unique(budget, elements);
        self.fragments.keep_unique(budget, elements);
        if self.entries.is_empty() {
            return;
        }
        self.sort_font_keys();
        for text in elements {
            if budget.is_stopped() {
                return;
            }
            if let Some(index) = self.index(text) {
                self.entries[index].matches += 1;
            }
        }
        self.entries.retain(|entry| entry.matches == 1);
    }

    /// 元の要素を、近接やUnicodeの置換を許さずに確認する。
    fn index(&self, element: &ParsedTextElement) -> Option<usize> {
        if self.entries.is_empty() {
            return None;
        }
        let geometry = geometry(element)?;
        self.entries
            .binary_search_by(|candidate| compare(candidate, geometry, element))
            .ok()
    }
}

/// 文字要素の座標を元の値から丸めず、安定した比較用キーにする。
fn geometry(element: &ParsedTextElement) -> Option<Geometry> {
    Some((
        element.page,
        [
            element.bounds.x0,
            element.bounds.y0,
            element.bounds.x1,
            element.bounds.y1,
            element.baseline_y?,
            element.font_size,
        ]
        .map(f32::to_bits),
    ))
}

/// 照合時は文字列やfont名を複製しない。
fn compare(entry: &Entry, geometry: Geometry, element: &ParsedTextElement) -> Ordering {
    (entry.geometry, entry.text.as_str(), entry.font.as_deref()).cmp(&(
        geometry,
        element.text.as_str(),
        element.font_name.as_deref(),
    ))
}

/// Contents・Formを連結する前の文字要素番号と、有効な明示字間。
#[derive(Default)]
pub(crate) struct Pending {
    /// 現在のstreamより前に追加済みの文字要素の数。
    pub(crate) offset: usize,
    /// 元の文字要素番号順の符号付き字間。通常入力では空のまま。
    pub(crate) entries: Vec<(usize, i32)>,
    /// 元の文字要素番号と、結合前の二つの数値断片。
    pub(crate) pairs: numeric_pairs::Pending,
    /// 同じ要素へ結合した、最大六十四個の実測断片。
    pub(crate) fragments: measured_fragments::Pending,
}

impl Pending {
    /// Contents・Formを連結する前の番号へ、隣接する実測描画の断片を対応させる。
    pub(crate) fn record_fragments(
        &mut self,
        budget: &DecodeBudget,
        position: usize,
        previous: &ParsedTextElement,
        draw: (&str, crate::ParsedBounds, Option<f32>),
        eligible: bool,
    ) -> Option<()> {
        self.fragments.record(
            budget,
            self.offset.checked_add(position)?,
            previous,
            draw,
            eligible,
        )
    }

    /// 同じ親へさらにoperandを結合した場合は、既存の二断片の根拠を先に無効化する。
    pub(crate) fn record_pair(
        &mut self,
        budget: &DecodeBudget,
        position: usize,
        previous: &ParsedTextElement,
        text: &str,
        bounds: crate::ParsedBounds,
        eligible: bool,
    ) -> Option<()> {
        self.pairs.record(
            budget,
            self.offset.checked_add(position)?,
            previous,
            text,
            bounds,
            eligible,
        )
    }
}

impl Pending {
    /// 結合後もすべて同じTcかつ原本の文字送りが連続する場合にだけ記録を保つ。
    pub(crate) fn record(
        &mut self,
        budget: &DecodeBudget,
        position: usize,
        spacing: Option<i32>,
        merged: bool,
    ) -> Option<()> {
        let index = self.offset.checked_add(position)?;
        if merged {
            if let Some(&(previous, value)) = self.entries.last()
                && previous == index
                && spacing != Some(value)
            {
                self.entries.pop();
            }
        } else if let Some(spacing) = spacing {
            crate::metadata_workspace::try_push(budget, &mut self.entries, (index, spacing))?;
        }
        Some(())
    }
}

/// 測定済みの水平和文で各glyphに一文字が対応する場合、Tcを表示座標のtwipへ変換する。
pub(crate) fn measured(
    state: &State,
    matrix: Option<[f32; 6]>,
    layout: &Layout,
    text: &str,
) -> Option<i32> {
    let matrix = matrix?;
    let tracking = state.character_spacing;
    if !tracking.is_finite()
        || tracking == 0.
        || state.word_spacing != 0.
        || !state.size.is_finite()
        || state.size <= 0.
        || (matrix[0] - matrix[3]).abs() > matrix[3] * 0.0001
        || layout.glyph_count < 2
    {
        return None;
    }
    let mut count = 0usize;
    for ch in text.chars() {
        if !matches!(ch, '\u{3001}'..='\u{3003}' | '\u{3005}'..='\u{301f}'
            | '\u{3041}'..='\u{3096}' | '\u{30a1}'..='\u{30fa}' | '\u{30fc}'
            | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{ff01}'..='\u{ff60}')
        {
            return None;
        }
        count += 1;
    }
    let width = state.size * count as f32 + tracking * count.saturating_sub(1) as f32;
    if count != layout.glyph_count
        || !width.is_finite()
        || state.size + tracking <= 0.
        || layout.left != 0.
        || (layout.right - width).abs() > 0.005_f32.max(width * 0.00001)
    {
        return None;
    }
    let twips = (tracking * matrix[0] * 20.).round();
    ((-31680. ..=31680.).contains(&twips) && twips != 0.).then_some(twips as i32)
}
