//! PDFで明示された和文のTcを、未変更の水平文字要素と照合する。
use crate::{ParsedTextElement, decode::DecodeBudget, font_widths::Layout, text_draws::State};
use std::{cmp::Ordering, ops::Range};

/// Wordへ渡す、正規化後の原本の字間・フォーム欄・描画の根拠。
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct SourceCharacterSpacing {
    /// 元ページで罫線として保持したType3 glyphのnative照合根拠。
    /// 解析中だけ使うので中間JSONには書かない。
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(skip)]
    pub(crate) type3_rules: Vec<crate::parser::type3_rules::Recovered>,
    /// 一つのType3字形から復元した二重罫線。表示座標でページ順に並ぶ。
    pub(crate) type3_double_rules: Vec<[crate::ParsedGraphicElement; 2]>,
    /// 座標・本文・font順の確認済み要素。該当がなければ確保しない。
    entries: Vec<Entry>,
    /// 原本で表示位置と整列を確認したフォーム欄。
    widget_anchors: Vec<WidgetEntry>,
    /// 明示的なFooter印の中で実際に描かれた文字の表示矩形。
    pub(crate) tagged_page_footers: Vec<(usize, crate::ParsedBounds)>,
    /// 原本のグラフ内で確認済みの描画順を保持する。
    pub(crate) chart_vectors: Vec<crate::SourceChartPath>,
    /// 原本の色と座標が確認できた独立した実線。
    pub(crate) body_rules: Vec<crate::SourceChartPath>,
    /// 矩形に引いた枠線。描画順に並ぶ。
    #[serde(default)]
    pub(crate) box_outlines: Vec<crate::SourceBoxOutline>,
    /// 正規化後に連続する、同じTJで描いた確認済みグラフラベル。
    pub(crate) chart_label_groups: Vec<Range<usize>>,
    /// 複数の描画をつないだ要素の、描画ごとの始まり（字の位置と表示座標の左端）。
    draw_starts: Vec<DrawStarts>,
    /// Pdfium の要素の、字ごとの原点。
    glyph_origins: Vec<GlyphOrigins>,
}

/// 一つの要素の、字ごとの原点。
#[derive(serde::Serialize, serde::Deserialize)]
struct GlyphOrigins {
    /// ページ、範囲、文字サイズ（[`DrawStarts::key`] と同じ）。
    key: (usize, [u32; 5]),
    /// 要素の字数。
    chars: u32,
    /// 空白以外の字の位置と、表示座標の原点（大きさの無い矩形）。
    origins: Vec<(u32, crate::ParsedBounds)>,
}

/// 複数の描画をつないだ一つの要素と、描画ごとの始まり。
#[derive(serde::Serialize, serde::Deserialize)]
struct DrawStarts {
    /// ページ、範囲、文字サイズ（文字列は後の置換で変わりうるので含めない）。
    key: (usize, [u32; 5]),
    /// 要素の字数。
    chars: u32,
    /// 描画の始まりの字の位置と、表示座標の左端。最初の描画を含む。
    starts: Vec<(u32, f32)>,
    /// 描画ごとの表示座標の矩形（`starts` と同じ順と数）。分からない要素は空。
    boxes: Vec<crate::ParsedBounds>,
}

/// 描画の始まりを照合するキー。
fn draw_key(element: &ParsedTextElement) -> (usize, [u32; 5]) {
    (
        element.page,
        [
            element.bounds.x0,
            element.bounds.y0,
            element.bounds.x1,
            element.bounds.y1,
            element.font_size,
        ]
        .map(f32::to_bits),
    )
}

/// PDFのフォーム欄で確認済みの文字の整列。
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SourceWidgetAlignment {
    /// 左揃え。
    Left,
    /// 中央揃え。
    Center,
    /// 右揃え。
    Right,
}

/// フォーム欄の表示位置。両端の空白を差し引いた範囲を持つ。
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SourceWidgetAnchor {
    /// 表示文字の左端。
    pub left: f32,
    /// 表示文字の右端。
    pub right: f32,
    /// 表示座標の基線。
    pub baseline: f32,
    /// 原本の欄内での整列。
    pub alignment: SourceWidgetAlignment,
}

/// フォーム欄と実際に追加した文字を、近似なしで照合する根拠。
#[derive(serde::Serialize, serde::Deserialize)]
struct WidgetEntry {
    /// ページ・文字領域・基線・サイズ。
    geometry: Geometry,
    /// 保持したUnicode。
    text: String,
    /// 表示時に使う標準Font名。
    font: Option<String>,
    /// 欄で確認した整列と位置。
    anchor: SourceWidgetAnchor,
}

impl WidgetEntry {
    /// 元の文字を一意に識別する比較キー。
    fn key(&self) -> (Geometry, &str, Option<&str>) {
        (self.geometry, &self.text, self.font.as_deref())
    }
}

/// 座標と書式の値を、浮動小数点近似なしで比較するキー。
type Geometry = (usize, [u32; 6]);

/// native再照合や本文の表示外除去の後にも、元の要素を誤認しないための根拠。
#[derive(serde::Serialize, serde::Deserialize)]
struct Entry {
    /// ページ、範囲、基線、文字サイズ。
    geometry: Geometry,
    /// 対応する一つの日本語文字列。
    text: String,
    /// 元のfont名。
    font: Option<String>,
    /// DOCXの符号付きtwip字間。
    spacing: i32,
    /// 正規化済みの原本で同じキーを持つ要素数。
    matches: usize,
}

impl SourceCharacterSpacing {
    /// 要素番号で持つ根拠が、指定した数の文字要素に収まるか確かめる。
    pub(crate) fn fits(&self, text_elements: usize) -> bool {
        self.chart_label_groups
            .iter()
            .all(|group| group.start <= group.end && group.end <= text_elements)
    }

    /// 指定ページに一つだけ確認できたFooter文字の表示矩形を返す。
    pub fn tagged_page_footer(&self, page: usize) -> Option<crate::ParsedBounds> {
        let first = self.tagged_page_footers.partition_point(|(p, _)| *p < page);
        let last = self
            .tagged_page_footers
            .partition_point(|(p, _)| *p <= page);
        let [(_, bounds)] = &self.tagged_page_footers[first..last] else {
            return None;
        };
        Some(*bounds)
    }

    /// 元の同じTJでつながった左右のspanを、正規化後の要素番号でまとめる。
    pub(crate) fn add_chart_break(&mut self, budget: &DecodeBudget, right: usize) -> Option<()> {
        if let Some(group) = self.chart_label_groups.last_mut()
            && group.end == right
        {
            group.end += 1;
        } else {
            crate::metadata_workspace::try_push(
                budget,
                &mut self.chart_label_groups,
                right - 1..right + 1,
            )?;
        }
        Some(())
    }

    /// 指定ページで同じType3字形が描いた二本の罫線を返す。
    pub fn type3_double_rules(&self, page: usize) -> &[[crate::ParsedGraphicElement; 2]] {
        let first = self
            .type3_double_rules
            .partition_point(|pair| pair[0].page < page);
        let last = self
            .type3_double_rules
            .partition_point(|pair| pair[0].page <= page);
        &self.type3_double_rules[first..last]
    }

    /// Wordへ出力できるグラフの可視ベクターを描画順で返す。
    pub fn chart_vectors(&self) -> &[crate::SourceChartPath] {
        &self.chart_vectors
    }

    /// 本文の行間に置く候補の実線を、原本の描画順で返す。
    pub fn body_rules(&self) -> &[crate::SourceChartPath] {
        &self.body_rules
    }

    /// 矩形に引いた枠線を、原本の描画順で返す。
    pub fn box_outlines(&self) -> &[crate::SourceBoxOutline] {
        &self.box_outlines
    }

    /// フォーム欄の横位置を取得できる候補が存在するか返す。
    pub fn has_widget_anchors(&self) -> bool {
        !self.widget_anchors.is_empty()
    }

    /// 表示座標・文字・Fontが一致する一意なフォーム欄だけを返す。
    pub fn widget_anchor(&self, element: &ParsedTextElement) -> Option<SourceWidgetAnchor> {
        if self.widget_anchors.is_empty() {
            return None;
        }
        let key = (
            geometry(element)?,
            element.text.as_str(),
            element.font_name.as_deref(),
        );
        let index = self
            .widget_anchors
            .partition_point(|entry| entry.key() < key);
        let entry = self.widget_anchors.get(index)?;
        (entry.key() == key
            && self
                .widget_anchors
                .get(index + 1)
                .is_none_or(|next| next.key() != key))
        .then_some(entry.anchor)
    }

    /// 照合用の文字・Fontを予算内で記録する。
    pub(crate) fn push_widget_anchor(
        &mut self,
        budget: &DecodeBudget,
        element: &ParsedTextElement,
        anchor: SourceWidgetAnchor,
    ) -> Option<()> {
        let entry = WidgetEntry {
            geometry: geometry(element)?,
            text: crate::text_result_storage::copy(budget, Some(&element.text))??,
            font: crate::text_result_storage::copy(budget, element.font_name.as_deref())?,
            anchor,
        };
        crate::metadata_workspace::try_push(budget, &mut self.widget_anchors, entry)
    }

    /// 確認済みの横位置を本文から二分探索できる順序にする。
    pub(crate) fn sort_widget_anchors(&mut self) {
        self.widget_anchors
            .sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    }

    /// 座標と字数が原本と一致する要素の、描画ごとの始まり（字の位置と表示座標の左端）を返す。
    /// 一つの要素へつないだ描画が二つ以上のときだけ記録する。
    pub fn draw_starts(&self, element: &ParsedTextElement) -> Option<&[(u32, f32)]> {
        if self.draw_starts.is_empty() {
            return None;
        }
        let key = draw_key(element);
        let index = self.draw_starts.partition_point(|entry| entry.key < key);
        let entry = self.draw_starts.get(index)?;
        let chars = u32::try_from(element.text.chars().count()).ok()?;
        (entry.key == key
            && entry.chars == chars
            && self
                .draw_starts
                .get(index + 1)
                .is_none_or(|next| next.key != key))
        .then_some(entry.starts.as_slice())
    }

    /// [`Self::draw_starts`] と同じ要素の、描画ごとの表示座標の矩形（描画の始まりと同じ順）を返す。
    /// 描画の矩形が分かる要素（pure parser の最初の描画の矩形を記録した要素と、Pdfium の字の矩形から
    /// 描画を分けた要素）だけ。
    pub fn draw_boxes(&self, element: &ParsedTextElement) -> Option<&[crate::ParsedBounds]> {
        let starts = self.draw_starts(element)?;
        let key = draw_key(element);
        let index = self.draw_starts.partition_point(|entry| entry.key < key);
        let boxes = &self.draw_starts.get(index)?.boxes;
        (boxes.len() == starts.len()).then_some(boxes.as_slice())
    }

    /// 正規化後の要素へ描画ごとの始まりを記録する。
    pub(crate) fn push_draw_starts(
        &mut self,
        budget: &DecodeBudget,
        element: &ParsedTextElement,
        starts: Vec<(u32, f32)>,
        boxes: Vec<crate::ParsedBounds>,
    ) -> Option<()> {
        let entry = DrawStarts {
            key: draw_key(element),
            chars: u32::try_from(element.text.chars().count()).ok()?,
            starts,
            boxes,
        };
        crate::metadata_workspace::try_push(budget, &mut self.draw_starts, entry)
    }

    /// 描画の始まりと字ごとの原点を二分探索できる順序にする。
    pub(crate) fn sort_draw_starts(&mut self) {
        self.draw_starts.sort_unstable_by(|a, b| a.key.cmp(&b.key));
        self.glyph_origins
            .sort_unstable_by(|a, b| a.key.cmp(&b.key));
    }

    /// 座標と字数が原本と一致する Pdfium の要素の、空白以外の字の位置と、表示座標の字の原点
    /// （大きさの無い矩形）を返す。
    ///
    /// 要素の範囲は Pdfium では字面の範囲で、始め括弧で始まる要素は半 em 内側から始まる。原点の
    /// 間隔は字の送りなので、その影響を受けない。
    pub fn glyph_origins(
        &self,
        element: &ParsedTextElement,
    ) -> Option<&[(u32, crate::ParsedBounds)]> {
        let key = draw_key(element);
        let index = self.glyph_origins.partition_point(|entry| entry.key < key);
        let entry = self.glyph_origins.get(index)?;
        let chars = u32::try_from(element.text.chars().count()).ok()?;
        (entry.key == key
            && entry.chars == chars
            && self
                .glyph_origins
                .get(index + 1)
                .is_none_or(|next| next.key != key))
        .then_some(entry.origins.as_slice())
    }

    /// 範囲を測り直した要素のために、範囲へ収まる唯一の記録から字の原点を返す。
    ///
    /// ページ・字数・字の大きさが同じ記録だけを調べる。候補が二つ以上あれば`None`。
    pub fn glyph_origins_within(
        &self,
        element: &ParsedTextElement,
    ) -> Option<&[(u32, crate::ParsedBounds)]> {
        let chars = u32::try_from(element.text.chars().count()).ok()?;
        let (bounds, margin) = (element.bounds, 0.5 * element.font_size);
        let first = self
            .glyph_origins
            .partition_point(|entry| entry.key.0 < element.page);
        let mut found = self.glyph_origins[first..]
            .iter()
            .take_while(|entry| entry.key.0 == element.page)
            .filter(|entry| {
                entry.chars == chars
                    && (f32::from_bits(entry.key.1[4]) - element.font_size).abs()
                        <= 0.01 * element.font_size
                    && entry.origins.iter().all(|(_, origin)| {
                        (bounds.x0 - margin..=bounds.x1 + margin).contains(&origin.x0)
                            && (bounds.y0 - margin..=bounds.y1 + margin).contains(&origin.y0)
                    })
            });
        let entry = found.next()?;
        found.next().is_none().then_some(entry.origins.as_slice())
    }

    /// 字ごとの原点だけを持つ根拠を作る（座標を移した要素に、移した原点を添えるため）。
    pub fn from_glyph_origins<'a>(
        elements: impl IntoIterator<Item = (&'a ParsedTextElement, Vec<(u32, crate::ParsedBounds)>)>,
    ) -> Self {
        let mut spacing = Self::default();
        spacing.glyph_origins = elements
            .into_iter()
            .filter_map(|(element, origins)| {
                Some(GlyphOrigins {
                    key: draw_key(element),
                    chars: u32::try_from(element.text.chars().count()).ok()?,
                    origins,
                })
            })
            .collect();
        spacing.sort_draw_starts();
        spacing
    }

    /// 描画ごとの始まりの字の位置と矩形（最初の描画を含み、横に並ぶ）だけを持つ根拠を作る。
    pub fn from_draws<'a>(
        elements: impl IntoIterator<Item = (&'a ParsedTextElement, Vec<(u32, crate::ParsedBounds)>)>,
    ) -> Self {
        let mut spacing = Self::default();
        spacing.draw_starts = elements
            .into_iter()
            .filter_map(|(element, draws)| {
                Some(DrawStarts {
                    key: draw_key(element),
                    chars: u32::try_from(element.text.chars().count()).ok()?,
                    starts: draws.iter().map(|(at, bounds)| (*at, bounds.x0)).collect(),
                    boxes: draws.into_iter().map(|(_, bounds)| bounds).collect(),
                })
            })
            .collect();
        spacing.sort_draw_starts();
        spacing
    }

    /// 要素 `element` の字の間に空白を足した後も、字ごとの原点を引けるようにする。`inserted` は、足す前の
    /// 字の位置（その字の前に足す）と足した字数で、位置の順に並ぶ。描画の始まりも同じだけずらす。
    pub fn insert_spaces(&mut self, element: &ParsedTextElement, inserted: &[(u32, u32)]) {
        let key = draw_key(element);
        // 足す位置と、その位置までに足した字数の合計。
        let shifts = inserted
            .iter()
            .scan(0, |sum, &(at, count)| {
                *sum += count;
                Some((at, *sum))
            })
            .collect::<Vec<(u32, u32)>>();
        let total = shifts.last().map_or(0, |(_, sum)| *sum);
        let moved = |offset: u32| {
            let count = shifts.partition_point(|(at, _)| *at <= offset);
            offset + count.checked_sub(1).map_or(0, |last| shifts[last].1)
        };
        let first = self.glyph_origins.partition_point(|entry| entry.key < key);
        for entry in self.glyph_origins[first..]
            .iter_mut()
            .take_while(|entry| entry.key == key)
        {
            entry.chars += total;
            for origin in &mut entry.origins {
                origin.0 = moved(origin.0);
            }
        }
        let first = self.draw_starts.partition_point(|entry| entry.key < key);
        for entry in self.draw_starts[first..]
            .iter_mut()
            .take_while(|entry| entry.key == key)
        {
            entry.chars += total;
            for start in &mut entry.starts {
                start.0 = moved(start.0);
            }
        }
    }

    /// 正規化後の要素へ字ごとの原点を記録する。
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn push_glyph_origins(
        &mut self,
        budget: &DecodeBudget,
        element: &ParsedTextElement,
        origins: Vec<(u32, crate::ParsedBounds)>,
    ) -> Option<()> {
        let entry = GlyphOrigins {
            key: draw_key(element),
            chars: u32::try_from(element.text.chars().count()).ok()?,
            origins,
        };
        crate::metadata_workspace::try_push(budget, &mut self.glyph_origins, entry)
    }

    /// 座標・本文・fontが原本と一致する要素の明示字間を返す。
    pub fn get(&self, element: &ParsedTextElement) -> Option<i32> {
        self.index(element).map(|i| self.entries[i].spacing)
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
        if self.entries.is_empty() {
            return;
        }
        self.entries.sort_unstable_by(|a, b| {
            (&a.geometry, &a.text, &a.font).cmp(&(&b.geometry, &b.text, &b.font))
        });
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
    /// 明示的なFooter印に対応した、正規化前の描画文字の矩形。
    pub(crate) tagged_page_footers: Vec<(usize, crate::ParsedBounds)>,
    /// ページの正規化前に実際の描画から回収したType3罫線。
    pub(crate) type3_rules: Vec<crate::parser::type3_rules::Recovered>,
    /// 範囲全体を復元できたType3文字描画の診断根拠。
    pub(crate) type3_shows: crate::parser::type3_rules::Shows,
    /// 実際にプロットを確認できたページの、位置判定用グリッド。
    pub(crate) chart_grids: Vec<(usize, Vec<crate::SourceChartGrid>)>,
    /// 文字を隠していた注釈を、ページの正規化前の位置に置く図形。
    pub(crate) annotation_fills: Vec<crate::ParsedFillElement>,
    /// 現在のstreamより前に追加済みの文字要素の数。
    pub(crate) offset: usize,
    /// 元の文字要素番号順の符号付き字間。通常入力では空のまま。
    pub(crate) entries: Vec<(usize, i32)>,
    /// 確認したTJの空きを持つ右側spanの、正規化前の要素番号。
    pub(crate) chart_breaks: Vec<usize>,
    /// 一つの要素へつないだ二つ目以降の描画の、正規化前の要素番号・字の位置・矩形・字面の矩形
    /// （字間を空けた描画の字は、字送りの矩形と字の幅だけの矩形）。
    pub(crate) draws: Vec<(usize, u32, crate::ParsedBounds, crate::ParsedBounds)>,
    /// 二つ目の描画をつないだ要素の、正規化前の要素番号と最初の描画（字間を空けた描画は最初の字）の
    /// 字面の矩形。要素番号の順。
    pub(crate) first_draws: Vec<(usize, crate::ParsedBounds)>,
}

impl Pending {
    /// 文字を隠していた注釈を、同じ位置の図形として記録する。本文と部品の両方で隠した注釈も一つにする。
    pub(crate) fn place_annotations(
        &mut self,
        budget: &DecodeBudget,
        page: usize,
        covers: &crate::text_covers::Covers,
    ) -> Option<()> {
        for (bounds, color) in covers.used_annotations() {
            let fill = crate::ParsedFillElement {
                page,
                bounds,
                color,
                over_text: true,
            };
            if !self.annotation_fills.contains(&fill) {
                crate::metadata_workspace::try_push(budget, &mut self.annotation_fills, fill)?;
            }
        }
        Some(())
    }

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
