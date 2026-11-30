//! 文章や別の画像と横に並ぶ画像を、原本のページ座標に置く。
use std::cell::OnceCell;

use super::*;

/// 画像候補を評価する際だけ、原本の文字範囲をページ別に再利用する。
pub(super) struct Source<'a> {
    /// ページ・画像・文字の原本情報。
    parsed: &'a ParsedDocument,
    /// 画像のあるページの空でない文字。候補があれば一度だけ作る。
    text_by_page: OnceCell<BTreeMap<usize, Vec<&'a ParsedTextElement>>>,
}

impl<'a> Source<'a> {
    /// 変換中に参照する原本の画像と文字を借りる。
    pub(super) fn new(parsed: &'a ParsedDocument) -> Self {
        Self {
            parsed,
            text_by_page: OnceCell::new(),
        }
    }

    /// 既存の文字数上限をページごとに守りながら、原本要素を索引化する。
    fn text(&self, page: usize) -> &[&'a ParsedTextElement] {
        self.text_by_page
            .get_or_init(|| {
                let image_pages = self
                    .parsed
                    .image_elements
                    .iter()
                    .map(|image| image.page)
                    .collect::<BTreeSet<_>>();
                let mut pages = BTreeMap::<usize, Vec<_>>::new();
                for text in &self.parsed.text_elements {
                    if image_pages.contains(&text.page) && !text.text.trim().is_empty() {
                        let elements = pages.entry(text.page).or_default();
                        if elements.len() < 4097 {
                            elements.push(text);
                        }
                    }
                }
                pages
            })
            .get(&page)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

/// 正立ページ内で、文字や他の画像に横並びする画像の原本番号を返す。
pub(super) fn select(
    source: &Source<'_>,
    page: usize,
    tables: &[PositionedTable],
    has_text_columns: bool,
) -> Vec<usize> {
    let parsed = source.parsed;
    if has_text_columns || tables.iter().any(|table| table.page == page) {
        return Vec::new();
    }
    let Some(geometry) = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page)
    else {
        return Vec::new();
    };
    let mut images = parsed
        .image_elements
        .iter()
        .enumerate()
        .filter(|(_, image)| image.page == page)
        .take(65)
        .collect::<Vec<_>>();
    if !(1..=64).contains(&images.len())
        || images
            .iter()
            .any(|(_, image)| image.floating || !image_anchor::verified_page_frame(image, geometry))
    {
        return Vec::new();
    }
    let text = source.text(page);
    if text.is_empty() || text.len() > 4096 || text.iter().any(|text| !positive(text.bounds)) {
        return Vec::new();
    }
    if let [(index, image)] = images.as_slice() {
        return beside_text(image.bounds, text)
            .then_some(*index)
            .into_iter()
            .collect();
    }
    for (at, (_, a)) in images.iter().enumerate() {
        if images[at + 1..]
            .iter()
            .any(|(_, b)| overlap(a.bounds, b.bounds))
        {
            return Vec::new();
        }
    }
    // 本文と重なる画像自体は従来のflowへ残し、独立した横並び画像を妨げない。
    let original_count = images.len();
    images.retain(|(_, image)| !text.iter().any(|text| overlap(text.bounds, image.bounds)));
    let unresolved_flow = images.len() != original_count;
    if images.len() < 2 {
        return Vec::new();
    }
    let mut row_members = vec![false; images.len()];
    for (at, (_, a)) in images.iter().enumerate() {
        for (next, (_, b)) in images.iter().enumerate().skip(at + 1) {
            let across = a.bounds.x1 + 1. <= b.bounds.x0 || b.bounds.x1 + 1. <= a.bounds.x0;
            let common = a.bounds.y1.min(b.bounds.y1) - a.bounds.y0.max(b.bounds.y0);
            let smaller = (a.bounds.y1 - a.bounds.y0).min(b.bounds.y1 - b.bounds.y0);
            if across && common >= smaller * 0.5 {
                row_members[at] = true;
                row_members[next] = true;
            }
        }
    }
    if !row_members.iter().any(|member| *member) {
        return Vec::new();
    }
    images
        .into_iter()
        .enumerate()
        .filter_map(|(at, (index, _))| (!unresolved_flow || row_members[at]).then_some(index))
        .collect()
}

/// 画像と重ならず、同じ側で画像の高さに並ぶ二つ以上の原本文字行を確かめる。
fn beside_text(image: ParsedBounds, text: &[&ParsedTextElement]) -> bool {
    let mut sides = [[f32::INFINITY, f32::NEG_INFINITY]; 2];
    for text in text {
        let bounds = text.bounds;
        if overlap(image, bounds) {
            return false;
        }
        let common = image.y1.min(bounds.y1) - image.y0.max(bounds.y0);
        if common < (bounds.y1 - bounds.y0) * 0.5 {
            continue;
        }
        let side = if bounds.x1 + 1. <= image.x0 {
            0
        } else if image.x1 + 1. <= bounds.x0 {
            1
        } else {
            continue;
        };
        let [bottom_line_top, top_line_bottom] = &mut sides[side];
        *bottom_line_top = bottom_line_top.min(bounds.y1);
        *top_line_bottom = top_line_bottom.max(bounds.y0);
    }
    // 同じ行の文字断片を数えず、上下の範囲が1pt以上離れる二行を要求する。
    sides.into_iter().any(|[end, start]| start >= end + 1.)
}

/// 非有限・反転・面積0の本文矩形を、重なりなしの根拠に使わない。
fn positive(bounds: ParsedBounds) -> bool {
    [bounds.x0, bounds.x1, bounds.y0, bounds.y1]
        .iter()
        .all(|x| x.is_finite())
        && bounds.x0 < bounds.x1
        && bounds.y0 < bounds.y1
}

/// 正面積の交差だけを重なりとして扱い、接する原本端を推測で広げない。
fn overlap(a: ParsedBounds, b: ParsedBounds) -> bool {
    a.x0.max(b.x0) < a.x1.min(b.x1) && a.y0.max(b.y0) < a.y1.min(b.y1)
}
