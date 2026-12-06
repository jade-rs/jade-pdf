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

/// 一つの表だけで構成したページで、下端近くの表内の空きにある画像を選ぶ。
pub(super) fn inside_enclosing_table(
    source: &Source<'_>,
    page: usize,
    tables: &[PositionedTable],
) -> Option<usize> {
    let parsed = source.parsed;
    if parsed.image_elements.is_empty() {
        return None;
    }
    let mut tables = tables.iter().filter(|table| table.page == page);
    let table = tables.next()?.bounds;
    if tables.next().is_some() || !positive(table) {
        return None;
    }
    let mut images = parsed
        .image_elements
        .iter()
        .enumerate()
        .filter(|(_, image)| image.page == page);
    let (index, image) = images.next()?;
    let geometry = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page)?;
    let bounds = image.bounds;
    if images.next().is_some()
        || image.floating
        || !image_anchor::verified_page_frame(image, geometry)
        || table.x0 < 0.
        || table.y0 < 0.
        || table.x1 > geometry.width
        || table.y1 > geometry.height
        || bounds.x0 < table.x0 + 1.
        || bounds.x1 > table.x1 - 1.
        || bounds.y0 < table.y0 + 1.
        || bounds.y1 > table.y1 - 1.
        || table.y0 >= bounds.y1 - bounds.y0
    {
        return None;
    }
    let text = source.text(page);
    if text.is_empty()
        || text.len() > 4096
        || text
            .iter()
            .any(|text| !positive(text.bounds) || overlap(text.bounds, bounds))
    {
        return None;
    }
    let rules = parsed
        .graphics
        .iter()
        .filter(|rule| rule.page == page)
        .map(|rule| (rule.bounds, rule.stroke_width));
    let diagonals = parsed
        .source_diagonals
        .iter()
        .filter(|rule| rule.page == page)
        .map(|rule| {
            let bounds = ParsedBounds {
                x0: rule.start[0],
                y0: rule.start[1],
                x1: rule.end[0],
                y1: rule.end[1],
            };
            (bounds, rule.stroke_width)
        });
    (!rules
        .chain(diagonals)
        .any(|(rule, width)| stroke_touches_image(rule, width, bounds)))
    .then_some(index)
}

/// 幅0のhairlineも含め、元の罫線を画像で覆う可能性があるか確かめる。
fn stroke_touches_image(rule: ParsedBounds, width: f32, image: ParsedBounds) -> bool {
    if [rule.x0, rule.y0, rule.x1, rule.y1, width]
        .iter()
        .any(|value| !value.is_finite())
    {
        return true;
    }
    let rule = normalized_bounds(rule);
    let radius = width.max(0.5) * 0.5;
    overlap(
        ParsedBounds {
            x0: rule.x0 - radius,
            x1: rule.x1 + radius,
            y0: rule.y0 - radius,
            y1: rule.y1 + radius,
        },
        image,
    )
}

/// 所有画像のbytesを一度だけ移し、原本用紙座標の描画runを組む。
pub(super) fn anchored_run(
    parsed: &ParsedDocument,
    index: usize,
    payloads: &mut Option<Vec<Vec<u8>>>,
) -> Run {
    let mut image = parsed.image_elements[index].clone();
    if let Some(payloads) = payloads {
        image.png_bytes = std::mem::take(&mut payloads[index]);
    }
    image.floating = true;
    let page = parsed
        .pages
        .iter()
        .find(|source| source.page_number == image.page);
    Run::new().add_image(image_anchor::picture(image, page))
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
pub(super) fn overlap(a: ParsedBounds, b: ParsedBounds) -> bool {
    a.x0.max(b.x0) < a.x1.min(b.x1) && a.y0.max(b.y0) < a.y1.min(b.y1)
}
