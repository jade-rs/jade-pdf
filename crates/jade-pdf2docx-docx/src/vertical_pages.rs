//! 縦書きのページ（官報の本紙など）を、読み順の通りの横組みの座標に回して組み、DOCX では
//! 縦書き（`w:textDirection w:val="tbRl"`）の section にする。
//!
//! 縦書きのページは、上下に重ねた段の中に、右から左へ縦の行を並べる。横組みのまま行を
//! 組むと、縦の行の字が別々の行に散らばり読めない。lawrenceanum の kanpo-parser が段に分けて
//! 右の行から読むのと同じ読み順にするため、ページを時計回りに 90 度回した座標で組む。
//! 回した座標では縦の行が上から下へ並ぶ横の行に、上下の段が左から右へ並ぶ段組みになり、
//! 横組みの行・段組み・表の推定をそのまま使える。Word の縦書きの section は回した座標を
//! 縦に組み直す（行は上から下へ、行の並びは右から左へ、段組みは上から下の段になる）ので、
//! 原本と同じ向きで表示される。
//!
//! 縦書きのページは [`ParsedPage::rotation`] に [`MARK`] を足して表す。回した座標の表示寸法は
//! 回転角の 90 度の差で入れ替わるので、`rotation.rem_euclid(180)` による表示寸法の計算は
//! 回した座標の寸法を返す。

use super::*;
use docx_rs::{Pic, RelativeFromHType, RelativeFromVType};

#[path = "landscape_glyph_frames.rs"]
pub(crate) mod glyph_frames;
#[path = "vertical_region_frame.rs"]
mod region_frame;
#[path = "vertical_tier_frame.rs"]
pub(super) mod tier_frame;
#[path = "vertical_tier_rules.rs"]
pub(crate) mod tier_rules;

/// 縦書きのページの印（回転角に足す。360 の倍数なので回転角としての意味は変えない）。
/// 印の後ろに段の数 × 360 を足して、段の数も持たせる。
pub(crate) const MARK: i32 = 3600;
/// 縦書きのページとみなす縦の行の字数の下限。
const MIN_VERTICAL_CHARS: usize = 40;
/// 縦の行・横の行とみなす文字片の縦横比。
const ASPECT: f32 = 1.5;
/// 同じ行の文字片をそのままつなぐ間の上限（字の大きさ比）。これ以上の間は全角の空白で埋める。
const JOIN_GAP_EM: f32 = 0.75;
/// 段と段の間とみなす、字の無い帯の幅の下限（pt）。
const MIN_TIER_GAP: f32 = 4.0;
/// 段を区切る罫線（ページの幅いっぱいの横の線、回した座標では縦の線）とみなす長さの割合と太さ。
const SEPARATOR_SPAN: f32 = 0.8;
/// 切れ端をつないだ区切りの罫線の、段の高さに対する最小の長さ。
const JOINED_SEPARATOR_SPAN: f32 = 0.72;
const MAX_SEPARATOR_THICKNESS: f32 = 6.0;
/// 用紙の端に届いているとみる、端からの距離（pt）。
const PAGE_EDGE_PT: f32 = 0.5;
/// 段を区切る罫線を横切るとみなす、罫線の両側へ出る長さ（pt）。
const CROSSING_PT: f32 = 2.0;
#[cfg(test)]
thread_local! {
    /// 小段の行を上下順に並べ直した回数。
    static SUB_TIER_SORTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// 段の区切り候補に対して、交差する罫線を探した回数。
    static SEPARATOR_CROSSING_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
/// 柱（ページの上端の、罫線の上に横組みで置いた日付・紙名・号数）を探す、ページの上からの
/// 範囲（表示の高さ比）。
const RUNNING_HEAD_ZONE: f32 = 0.15;
/// 柱の文字片を本文から外すときに、ページ番号へ足す印。柱は縦書きの section の header に
/// 横組みのまま置く（[`running_head`]）ので、回した本文の組みには加えない。
pub(crate) const RUNNING_HEAD_PAGE: usize = 1 << 30;
/// 浮かせた図の直下の横組みの添え書き（題字の下の発行者名など）を本文から外すときに、
/// ページ番号へ足す印。図と同じく header に原本の向きのまま置く（[`captions`]）。
pub(crate) const CAPTION_PAGE: usize = 1 << 29;
/// 本文から外した文字片の印。
pub(crate) const TAKEN_PAGE: usize = RUNNING_HEAD_PAGE | CAPTION_PAGE;
/// 図の下端から添え書きを探す範囲（pt）。
const CAPTION_REACH: f32 = 30.0;

/// 縦書きとして回したページか。
pub(crate) fn is_vertical(page: &ParsedPage) -> bool {
    page.rotation >= MARK
}

/// 縦書きのページの段の数（縦書きでなければ 1）。
pub(super) fn tier_count(page: &ParsedPage) -> usize {
    if is_vertical(page) {
        usize::try_from((page.rotation - MARK) / 360)
            .unwrap_or(1)
            .max(1)
    } else {
        1
    }
}

/// 回した座標で 1 段が占める高さ（原本の表示の幅）。
fn band_height(page: &ParsedPage) -> f32 {
    page.height / tier_count(page) as f32
}

/// 回した座標の高さ `y` が属する段の番号（上の段・原本の上の段から 0）。
pub(crate) fn tier_of(page: &ParsedPage, y: f32) -> usize {
    let count = tier_count(page);
    let index = ((page.height - y) / band_height(page)).floor();
    if index.is_finite() && index > 0.0 {
        (index as usize).min(count - 1)
    } else {
        0
    }
}

/// 段 `tier` の上端を、最初の段の上端 `top` から求める（段は 1 段の高さずつ下に積む）。
pub(crate) fn tier_top(page: &ParsedPage, top: f32, tier: usize) -> f32 {
    top - band_height(page) * tier as f32
}

/// 段 `tier` の範囲の下端（回した座標）。
pub(crate) fn band_bottom(page: &ParsedPage, tier: usize) -> f32 {
    page.height - band_height(page) * (tier + 1) as f32
}

/// 回した座標の高さ `y` を、最初の段の高さに戻す（段ごとの上端をそろえて比べる）。
pub(crate) fn in_first_tier(page: &ParsedPage, y: f32) -> f32 {
    y + band_height(page) * tier_of(page, y) as f32
}

/// 文字片の字数（空白を除く）。
fn char_count(text: &ParsedTextElement) -> usize {
    text.text.chars().filter(|ch| !ch.is_whitespace()).count()
}

/// ページの本文の大半が縦の行か（2 字以上の文字片の縦横比で数える）。
/// 縦書きとして回すページか（`rotate` で回す前のページ）。
pub(crate) fn will_rotate(parsed: &ParsedDocument, page: &ParsedPage) -> bool {
    !is_vertical(page) && page_is_vertical(parsed, page.page_number)
}

fn page_is_vertical(parsed: &ParsedDocument, page: usize) -> bool {
    let (vertical, horizontal) = writing_counts(parsed, page, |_| true);
    vertical >= MIN_VERTICAL_CHARS && vertical > 2 * horizontal
}

/// 指定範囲の縦書き・横書きの字数を原本の文字片ごとに数える。
pub(super) fn writing_counts(
    parsed: &ParsedDocument,
    page: usize,
    include: impl Fn(ParsedBounds) -> bool,
) -> (usize, usize) {
    let (mut vertical, mut horizontal) = (0usize, 0usize);
    for text in parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page && !is_rule_font(text))
    {
        let count = char_count(text);
        if count < 2 {
            continue;
        }
        let bounds = normalized_bounds(text.bounds);
        if !include(bounds) {
            continue;
        }
        let (width, height) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
        if height >= ASPECT * width {
            vertical += count;
        } else if width >= ASPECT * height {
            horizontal += count;
        }
    }
    (vertical, horizontal)
}

/// 罫線用フォント（MFHSLine など）の文字片か。
fn is_rule_font(text: &ParsedTextElement) -> bool {
    text.font_name
        .as_deref()
        .is_some_and(|font| font.contains("Line"))
}

/// 縦書きのページで、罫線用フォントの字で引いたページの幅いっぱいの点線（段の区切り）を、
/// 字として除かれる前に破線の罫線にする。段の区切りを見つけるのに使う。
///
/// 1 字ずつの文字片で引いた線は、`dotted` の枠の辺から取る（官報 0650 は、段の区切りの罫線の代わりに
/// 「本号で公布された法令のあらまし」の囲みの上の辺が段を分ける）。
pub(super) fn keep_separator_glyphs(
    parsed: &mut ParsedDocument,
    dotted: &crate::dotted_double_rules::DottedRules,
) {
    let pages = parsed
        .pages
        .iter()
        .filter(|page| !is_vertical(page) && page_is_vertical(parsed, page.page_number))
        .map(|page| (page.page_number, parsed_page_display_size_points(page).0))
        .collect::<Vec<_>>();
    for (page, width) in pages {
        let rules = parsed
            .text_elements
            .iter()
            .filter(|text| text.page == page && is_rule_font(text))
            .map(|text| normalized_bounds(text.bounds))
            .chain(
                dotted
                    .get(&page)
                    .into_iter()
                    .flatten()
                    .filter_map(crate::dotted_double_rules::DottedRule::frame_top),
            )
            .filter(|bounds| {
                bounds.y1 - bounds.y0 <= MAX_SEPARATOR_THICKNESS
                    && bounds.x1 - bounds.x0 >= SEPARATOR_SPAN * width
            })
            .map(|bounds| {
                let y = (bounds.y0 + bounds.y1) / 2.0;
                ParsedGraphicElement {
                    page,
                    bounds: ParsedBounds {
                        x0: bounds.x0,
                        y0: y,
                        x1: bounds.x1,
                        y1: y,
                    },
                    stroke_width: 0.5,
                    dashed: true,
                }
            })
            .collect::<Vec<_>>();
        parsed.graphics.extend(rules);
    }
}

/// 横書きのページで縦の区切り線とみなす、罫線用フォントの字の並びの長さの下限（ページの
/// 高さに対する割合）。
const DIVIDER_SPAN: f32 = 0.1;

/// 横書きのページで、罫線用フォントの字で引いた縦の点線（並べた公告の間の区切り）を、字として
/// 除かれる前に縦の破線の罫線にする。公告の間の区切りを見つけるのに使う。
pub(super) fn keep_divider_glyphs(parsed: &mut ParsedDocument) {
    let pages = parsed
        .pages
        .iter()
        .filter(|page| !is_vertical(page) && !page_is_vertical(parsed, page.page_number))
        .map(|page| (page.page_number, parsed_page_display_size_points(page).1))
        .collect::<Vec<_>>();
    for (page, height) in pages {
        let rules = parsed
            .text_elements
            .iter()
            .filter(|text| text.page == page && is_rule_font(text))
            .map(|text| normalized_bounds(text.bounds))
            .filter(|bounds| {
                bounds.x1 - bounds.x0 <= MAX_SEPARATOR_THICKNESS
                    && bounds.y1 - bounds.y0 >= DIVIDER_SPAN * height
            })
            .map(|bounds| {
                let x = (bounds.x0 + bounds.x1) / 2.0;
                ParsedGraphicElement {
                    page,
                    bounds: ParsedBounds {
                        x0: x,
                        y0: bounds.y0,
                        x1: x,
                        y1: bounds.y1,
                    },
                    stroke_width: 0.5,
                    dashed: true,
                }
            })
            .collect::<Vec<_>>();
        parsed.graphics.extend(rules);
    }
}

/// 縦書きのページの柱を、回す前に本文から外す（ページ番号に [`RUNNING_HEAD_PAGE`] を足す）。
///
/// 柱は、ページの上端近くの幅いっぱいの横罫線より上にある、横組みの 1 行の文字片とする。
/// 縦の行の字（2 字以上で縦長の文字片）がある場合は柱とみなさない。
fn take_running_head(parsed: &mut ParsedDocument, page: usize, (width, height): (f32, f32)) {
    let Some(rule) = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(|bounds| {
            bounds.y1 - bounds.y0 <= MAX_SEPARATOR_THICKNESS
                && bounds.x1 - bounds.x0 >= SEPARATOR_SPAN * width
                && bounds.y0 >= (1.0 - RUNNING_HEAD_ZONE) * height
        })
        .map(|bounds| bounds.y1)
        .reduce(f32::min)
    else {
        return;
    };
    let head = |text: &ParsedTextElement| {
        text.page == page
            && !is_rule_font(text)
            && normalized_bounds(text.bounds).y0 >= rule
            && !text.text.trim().is_empty()
    };
    let texts = parsed
        .text_elements
        .iter()
        .filter(|text| head(text))
        .collect::<Vec<_>>();
    let size = texts
        .iter()
        .map(|text| text.font_size)
        .fold(0.0f32, f32::max);
    let (low, high) = texts
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), text| {
            let bounds = normalized_bounds(text.bounds);
            (low.min(bounds.y0), high.max(bounds.y1))
        });
    let upright = texts.iter().any(|text| {
        let bounds = normalized_bounds(text.bounds);
        char_count(text) >= 2 && bounds.y1 - bounds.y0 >= ASPECT * (bounds.x1 - bounds.x0)
    });
    if texts.len() < 2 || upright || size <= 0.0 || high - low > 2.0 * size {
        return;
    }
    let mut indices = (0..parsed.text_elements.len())
        .filter(|&index| head(&parsed.text_elements[index]))
        .collect::<Vec<_>>();
    indices.sort_by(|&a, &b| {
        let (a, b) = (&parsed.text_elements[a], &parsed.text_elements[b]);
        normalized_bounds(a.bounds)
            .x0
            .total_cmp(&normalized_bounds(b.bounds).x0)
    });
    // 柱の語の間の広い空き（日付・紙名・号数の間）は全角の空白で埋め、原本の位置に近づける。
    for pair in indices.windows(2) {
        let next_x0 = normalized_bounds(parsed.text_elements[pair[1]].bounds).x0;
        let text = &mut parsed.text_elements[pair[0]];
        let bounds = normalized_bounds(text.bounds);
        let gap = next_x0 - bounds.x1.max(bounds.x0 + set_width(text));
        let count = (gap / text.font_size).round();
        if gap >= JOIN_GAP_EM * text.font_size && count >= 1.0 {
            text.text.truncate(text.text.trim_end().len());
            text.text.push_str(&"\u{3000}".repeat(count as usize));
            text.bounds = ParsedBounds {
                x1: next_x0,
                ..bounds
            };
        }
    }
    for index in indices {
        parsed.text_elements[index].page |= RUNNING_HEAD_PAGE;
    }
}

/// 縦書きのページの浮かせた図の直下にある横組みの添え書きを、回す前に本文から外す。
///
/// 図の左右の範囲に収まり、図の下端から [`CAPTION_REACH`] 以内に上端がある文字片で、縦の行の
/// 字（2 字以上で縦長）を含まないものとする。
fn take_captions(parsed: &mut ParsedDocument, page: usize) {
    let images = parsed
        .image_elements
        .iter()
        .filter(|image| image.page == page)
        .map(|image| normalized_bounds(image.bounds))
        .collect::<Vec<_>>();
    for image in images {
        let below = |text: &ParsedTextElement| {
            let bounds = normalized_bounds(text.bounds);
            text.page == page
                && !is_rule_font(text)
                && !text.text.trim().is_empty()
                && bounds.x0 >= image.x0 - text.font_size
                && bounds.x1 <= image.x1 + text.font_size
                && bounds.y1 <= image.y0 + 2.0
                && bounds.y1 >= image.y0 - CAPTION_REACH
        };
        let upright = parsed
            .text_elements
            .iter()
            .filter(|text| below(text))
            .any(|text| {
                let bounds = normalized_bounds(text.bounds);
                char_count(text) >= 2 && bounds.y1 - bounds.y0 >= ASPECT * (bounds.x1 - bounds.x0)
            });
        if upright {
            continue;
        }
        for text in parsed.text_elements.iter_mut().filter(|text| below(text)) {
            text.page |= CAPTION_PAGE;
        }
    }
}

/// 縦書きのページ `page` から外した添え書きの行（表示座標のまま、上の行から。行の中は左から）。
pub(crate) fn captions(parsed: &ParsedDocument, page: usize) -> Vec<Vec<&ParsedTextElement>> {
    let mut texts = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page | CAPTION_PAGE)
        .collect::<Vec<_>>();
    texts.sort_by(|a, b| {
        normalized_bounds(b.bounds)
            .y1
            .total_cmp(&normalized_bounds(a.bounds).y1)
    });
    let mut rows: Vec<Vec<&ParsedTextElement>> = Vec::new();
    for text in texts {
        let bounds = normalized_bounds(text.bounds);
        let centre = (bounds.y0 + bounds.y1) / 2.0;
        match rows.last_mut() {
            Some(row)
                if {
                    let first = normalized_bounds(row[0].bounds);
                    centre >= first.y0 && centre <= first.y1
                } =>
            {
                row.push(text)
            }
            _ => rows.push(vec![text]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
    }
    rows
}

/// 縦書きのページ `page` から外した柱の文字片（表示座標のまま、左から順）。
pub(crate) fn running_head(parsed: &ParsedDocument, page: usize) -> Vec<&ParsedTextElement> {
    let mut texts = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page | RUNNING_HEAD_PAGE)
        .collect::<Vec<_>>();
    texts.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
    texts
}

/// 縦書きのページの、原本の向きの表示寸法（幅、高さ。pt）。
pub(crate) fn display_size(page: &ParsedPage) -> (f32, f32) {
    (band_height(page), page.width)
}

/// 表示座標（左下原点）の矩形を時計回りに 90 度回す（`display_height` は回す前の表示の高さ）。
pub(crate) fn rotate_bounds(bounds: ParsedBounds, display_height: f32) -> ParsedBounds {
    let bounds = normalized_bounds(bounds);
    ParsedBounds {
        x0: display_height - bounds.y1,
        y0: bounds.x0,
        x1: display_height - bounds.y0,
        y1: bounds.x1,
    }
}

/// 回した座標の、段（原本の上下に重ねた段。回した座標では左右に並ぶ）の左右の範囲。
///
/// 文字・罫線・塗り・画像が覆う横の範囲を合わせ、[`MIN_TIER_GAP`] 以上空いた所で分ける。
/// 文字の無い範囲（罫線だけなど）は段にしない。ページの幅の大半にわたる罫線・塗り（囲み）と、
/// 段の間の罫線のような細い線は段をつなげてしまうので数えない。
/// 段間の空きで表を分けた場合は、用紙の向きに戻すための目印も返す。
fn detect_tiers(
    parsed: &ParsedDocument,
    page: usize,
    width: f32,
    height: f32,
) -> (Vec<(f32, f32)>, bool) {
    let mut spans = Vec::new();
    for text in parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page && char_count(text) > 0)
    {
        spans.push((text.bounds.x0, text.bounds.x1, true));
    }
    let wide = 0.6 * width;
    for bounds in parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| graphic.bounds)
        .chain(
            parsed
                .fills
                .iter()
                .filter(|fill| fill.page == page)
                .map(|fill| fill.bounds),
        )
        .chain(
            parsed
                .image_elements
                .iter()
                .filter(|image| image.page == page)
                .map(|image| image.bounds),
        )
    {
        // 段の間の罫線（回した座標では幅の無い縦の線）は段を区切る線なので、段をつながない。
        let span = bounds.x1 - bounds.x0;
        if (MIN_TIER_GAP..wide).contains(&span) {
            spans.push((bounds.x0, bounds.x1, false));
        }
    }
    spans.retain(|(x0, x1, _)| x0.is_finite() && x1.is_finite());
    let mut separators = separators(parsed, page, height);
    drop_straddled_edges(&mut separators, &spans);
    if !separators.is_empty() {
        let table_spans = spans
            .iter()
            .filter(|(_, _, has_text)| !has_text)
            .map(|&(x0, x1, _)| (x0, x1))
            .collect::<Vec<_>>();
        let text_spans = spans
            .iter()
            .filter(|(_, _, has_text)| *has_text)
            .map(|&(x0, x1, _)| (x0, x1))
            .collect::<Vec<_>>();
        // 段を区切る罫線があるページでは、罫線で区切られた帯ごとに 1 つの段にする
        // （目次の段の下端のページ番号も同じ段。余白の印が罫線をまたいでも段はつながない）。
        let mut cells: Vec<Option<(f32, f32)>> = vec![None; separators.len() + 1];
        for (x0, x1, has_text) in spans {
            let center = (x0 + x1) / 2.0;
            let cell = separators.partition_point(|&rule| rule < center);
            let low = if cell == 0 {
                f32::MIN
            } else {
                separators[cell - 1]
            };
            let high = separators.get(cell).copied().unwrap_or(f32::MAX);
            let (x0, x1) = (x0.max(low), x1.min(high));
            let slot = &mut cells[cell];
            *slot = match (*slot, has_text) {
                (Some((a, b)), _) => Some((a.min(x0), b.max(x1))),
                (None, true) => Some((x0, x1)),
                (None, false) => None,
            };
        }
        // 区切りの罫線が無くても、罫線の表どうしが字の無い広い空きで分かれるときは、そこで段を
        // 分ける（官報 0498。上下の段に表だけを組み、段の間の罫線を引かないページ）。
        let mut split_tables = false;
        let tiers = cells
            .into_iter()
            .flatten()
            .flat_map(|cell| {
                let tiers = split_between_tables(cell, &table_spans, &text_spans);
                split_tables |= tiers.len() > 1;
                tiers
            })
            .collect();
        return (tiers, split_tables);
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f32, f32, bool)> = Vec::new();
    for (x0, x1, has_text) in spans {
        match merged.last_mut() {
            Some(last) if x0 <= last.1 + MIN_TIER_GAP => {
                last.1 = last.1.max(x1);
                last.2 |= has_text;
            }
            _ => merged.push((x0, x1, has_text)),
        }
    }
    let tiers = merged
        .into_iter()
        .filter(|(_, _, has_text)| *has_text)
        .map(|(x0, x1, _)| (x0, x1))
        .collect();
    (tiers, false)
}

/// 区切りの罫線のうち、隣の帯の字がどれも罫線をまたいでいるものを除く。
///
/// 表の端の罫線より行の頭が少し外へ出ただけで、その帯に段は無い。`spans` は字・図形の左右の
/// 範囲と、字かどうか。
fn drop_straddled_edges(separators: &mut Vec<f32>, spans: &[(f32, f32, bool)]) {
    let texts = spans
        .iter()
        .filter(|(_, _, has_text)| *has_text)
        .map(|&(x0, x1, _)| (x0, x1))
        .collect::<Vec<_>>();
    let all = separators.clone();
    separators.retain(|&rule| {
        let cell = all.partition_point(|&other| other < rule);
        let low = cell.checked_sub(1).map_or(f32::MIN, |index| all[index]);
        let high = all.get(cell + 1).copied().unwrap_or(f32::MAX);
        let straddled = |(low, high): (f32, f32)| {
            let mut members = texts
                .iter()
                .filter(|(x0, x1)| (low..high).contains(&((x0 + x1) / 2.0)))
                .peekable();
            members.peek().is_some()
                && members.all(|&(x0, x1)| x0 < rule - CROSSING_PT && x1 > rule + CROSSING_PT)
        };
        !straddled((low, rule)) && !straddled((rule, high))
    });
}

/// 段の中で、罫線の表（図形）だけが両側にある、字の無い [`TABLE_TIER_GAP_PT`] 以上の空きで
/// 段を分ける。
fn split_between_tables(
    cell: (f32, f32),
    tables: &[(f32, f32)],
    texts: &[(f32, f32)],
) -> Vec<(f32, f32)> {
    let inside = |(x0, x1): (f32, f32)| x0 >= cell.0 - 0.5 && x1 <= cell.1 + 0.5;
    let mut covered = tables
        .iter()
        .copied()
        .chain(texts.iter().copied())
        .filter(|&span| inside(span))
        .collect::<Vec<_>>();
    covered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut groups: Vec<(f32, f32)> = Vec::new();
    for (x0, x1) in covered {
        match groups.last_mut() {
            Some(last) if x0 <= last.1 + TABLE_TIER_GAP_PT => last.1 = last.1.max(x1),
            _ => groups.push((x0, x1)),
        }
    }
    let has_table = |group: &(f32, f32)| {
        tables
            .iter()
            .any(|&(x0, x1)| inside((x0, x1)) && x0 >= group.0 - 0.5 && x1 <= group.1 + 0.5)
    };
    if groups.len() < 2 || !groups.iter().all(has_table) {
        return vec![cell];
    }
    let last = groups.len() - 1;
    groups
        .iter()
        .enumerate()
        .map(|(index, group)| {
            let x0 = if index == 0 { cell.0 } else { group.0 };
            let x1 = if index == last { cell.1 } else { group.1 };
            (x0, x1)
        })
        .collect()
}

/// 罫線の表どうしの間で段を分ける、字の無い空きの最小の幅（pt）。
const TABLE_TIER_GAP_PT: f32 = 10.0;

/// 段を区切る罫線（ページの幅いっぱいの細い横線。罫線用フォントの字で引いた線も含む）の、
/// 回した座標での位置。
fn separators(parsed: &ParsedDocument, page: usize, height: f32) -> Vec<f32> {
    // 行の頭の側の用紙の端まで（読み込みで用紙の端で切られて）続く線は、前のページから続く表
    // （新旧対照表）の行の罫線で、段を区切る罫線ではない。段を区切る罫線は、行の頭の側では余白の
    // 内側で終わる（行の終わりの側は用紙の端まで引くことがある。官報 0223）。
    let spans_tier = |bounds: ParsedBounds, span: f32| {
        bounds.x1 - bounds.x0 <= MAX_SEPARATOR_THICKNESS && bounds.y1 - bounds.y0 >= span * height
    };
    let reaches_line_head = |bounds: ParsedBounds| bounds.y1 >= height - PAGE_EDGE_PT;
    // 表の行の罫線（回した座標では段の高さいっぱいの縦の線）は、表の列の罫線が横切る。
    // 段を区切る罫線は、どの罫線にも横切られない。
    let crossed = |bounds: ParsedBounds| {
        #[cfg(test)]
        SEPARATOR_CROSSING_CHECKS.with(|count| count.set(count.get() + 1));
        let x = (bounds.x0 + bounds.x1) / 2.0;
        parsed
            .graphics
            .iter()
            .filter(|graphic| graphic.page == page)
            .map(|graphic| normalized_bounds(graphic.bounds))
            .any(|rule| {
                rule.y1 - rule.y0 <= MAX_SEPARATOR_THICKNESS
                    && rule.x0 < x - CROSSING_PT
                    && rule.x1 > x + CROSSING_PT
                    && rule.y0 >= bounds.y0
                    && rule.y1 <= bounds.y1
            })
    };
    // 区切りが見出しの囲みで分断されても、同じ位置の罫線はつないで測る。
    let pieces = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(|bounds| {
            bounds.x1 - bounds.x0 <= MAX_SEPARATOR_THICKNESS
                && bounds.y0.is_finite()
                && bounds.y1.is_finite()
        })
        .collect::<Vec<_>>();
    let mut result = Vec::new();
    let mut joined_candidates = Vec::new();
    let (mut first, mut last) = (f32::INFINITY, f32::NEG_INFINITY);
    for (bounds, longest) in join_separator_pieces(pieces) {
        let x = (bounds.x0 + bounds.x1) / 2.0;
        if reaches_line_head(bounds) {
            // 前のページから続く表は、列罫線が横切っていても最初と最後の行罫線が段の端になる。
            if spans_tier(bounds, SEPARATOR_SPAN) {
                first = first.min(x);
                last = last.max(x);
            }
            continue;
        }
        if longest >= SEPARATOR_SPAN * height {
            if spans_tier(bounds, SEPARATOR_SPAN) && !crossed(bounds) {
                result.push(x);
            }
        } else if bounds.y0 > PAGE_EDGE_PT
            && bounds.y1 - bounds.y0 > longest
            && spans_tier(bounds, JOINED_SEPARATOR_SPAN)
            && !crossed(bounds)
        {
            joined_candidates.push((x, bounds));
        }
    }
    result.extend(
        parsed
            .text_elements
            .iter()
            .filter(|text| text.page == page)
            .map(|text| text.bounds)
            .filter(|bounds| spans_tier(*bounds, SEPARATOR_SPAN) && !reaches_line_head(*bounds))
            .map(|bounds| (bounds.x0 + bounds.x1) / 2.0),
    );
    let frame = result.iter().copied().fold(None, |ends, x| {
        let (left, right): (f32, f32) = ends.unwrap_or((x, x));
        Some((left.min(x), right.max(x)))
    });
    result.extend(joined_candidates.iter().filter_map(|&(x, bounds)| {
        separates_parallel_rules(x, bounds, &joined_candidates, frame).then_some(x)
    }));
    if first < last {
        result.extend([first, last]);
    }
    // 前後のページへ続く表（新旧対照表）は、開いた辺の外側に破線を引く（官報 0759）。対になる
    // 破線とその間の罫線は表の辺と列の罫線で、段を区切る罫線ではない。
    // 欄の字が短い値（数や記号）の表は、行を欄ごとにそろえて組むので段に分けたまま残す
    // （官報 0682）。どの欄にも長い本文が続く表だけを一つの段に組む。
    let open_edges = continued_table_edges(parsed, page, height)
        .into_iter()
        .filter(|&(low, high)| {
            let mut edges = result
                .iter()
                .copied()
                .filter(|&x| x > low && x < high)
                .collect::<Vec<_>>();
            edges.sort_unstable_by(f32::total_cmp);
            edges.len() >= 2
                && edges.windows(2).all(|band| {
                    let mut counts = parsed
                        .text_elements
                        .iter()
                        .filter(|text| {
                            let center = (text.bounds.x0 + text.bounds.x1) / 2.0;
                            text.page == page && center > band[0] && center < band[1]
                        })
                        .map(char_count)
                        .filter(|&count| count > 0)
                        .collect::<Vec<_>>();
                    counts.sort_unstable();
                    counts
                        .get(counts.len() / 2)
                        .is_some_and(|&median| median >= MIN_CONTINUED_BAND_CHARS)
                })
        })
        .collect::<Vec<_>>();
    result.retain(|&x| {
        !open_edges
            .iter()
            .any(|&(low, high)| x >= low - OPEN_EDGE_SLACK_PT && x <= high + OPEN_EDGE_SLACK_PT)
    });
    result.sort_unstable_by(f32::total_cmp);
    result
}

/// 続く表の開いた辺の破線と同じ位置とみる差（pt）。
const OPEN_EDGE_SLACK_PT: f32 = 0.5;
/// 続く表の欄を一つの段に組むのに要る、欄の字の断片の字数の中央値。
const MIN_CONTINUED_BAND_CHARS: usize = 3;

/// 段の高さいっぱいの破線を、同じ範囲を持つ隣どうしの対にした表の開いた辺の範囲。
fn continued_table_edges(parsed: &ParsedDocument, page: usize, height: f32) -> Vec<(f32, f32)> {
    let mut dashed = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page && graphic.dashed)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(|bounds| {
            bounds.x1 - bounds.x0 <= MAX_SEPARATOR_THICKNESS
                && bounds.y1 - bounds.y0 >= SEPARATOR_SPAN * height
        })
        .collect::<Vec<_>>();
    dashed.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    if dashed.len() % 2 != 0 {
        return Vec::new();
    }
    dashed
        .chunks(2)
        .map(|pair| {
            let [low, high] = pair else { return None };
            ((low.y0 - high.y0).abs() <= CROSSING_PT && (low.y1 - high.y1).abs() <= CROSSING_PT)
                .then_some((low.x0, high.x1))
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

/// 同じ高さの罫線が三本以上並ぶとき、細かい表罫線を段として拾わない。
/// ページ枠の半分以上を占める範囲で、左右に等間隔の罫線がある位置を使う。
fn separates_parallel_rules(
    x: f32,
    bounds: ParsedBounds,
    candidates: &[(f32, ParsedBounds)],
    frame: Option<(f32, f32)>,
) -> bool {
    let Some((left, right)) = frame.filter(|(left, right)| left < right) else {
        return true;
    };
    let peers = || {
        candidates.iter().filter_map(|&(peer, other)| {
            ((other.y0 - bounds.y0).abs() <= CROSSING_PT
                && (other.y1 - bounds.y1).abs() <= CROSSING_PT)
                .then_some(peer)
        })
    };
    peers().take(3).count() < 3
        || peers()
            .filter(|&peer| x - peer >= (right - left) / 4.0)
            .any(|peer| peers().any(|other| (other - x - (x - peer)).abs() <= CROSSING_PT))
}

/// ほぼ同じ位置の切れ端を上下順につなぎ、結合前の最長の罫線も記録する。
fn join_separator_pieces(mut pieces: Vec<ParsedBounds>) -> Vec<(ParsedBounds, f32)> {
    pieces.sort_unstable_by(|a, b| a.x0.total_cmp(&b.x0));
    let mut remaining = pieces.as_mut_slice();
    let mut joined = Vec::<(ParsedBounds, f32)>::new();
    while let Some(first) = remaining.first() {
        let x = first.x0;
        let count = remaining.partition_point(|piece| piece.x0 <= x + 0.5);
        let (column, tail) = remaining.split_at_mut(count);
        remaining = tail;
        column.sort_unstable_by(|a, b| a.y0.total_cmp(&b.y0));
        let first_span = joined.len();
        for &piece in column.iter() {
            let length = piece.y1 - piece.y0;
            match joined[first_span..].last_mut() {
                Some((bounds, longest)) if piece.y0 <= bounds.y1 + CROSSING_PT => {
                    bounds.x0 = bounds.x0.min(piece.x0);
                    bounds.x1 = bounds.x1.max(piece.x1);
                    bounds.y1 = bounds.y1.max(piece.y1);
                    *longest = longest.max(length);
                }
                _ => joined.push((piece, length)),
            }
        }
    }
    joined
}

/// 括弧・約物だけの文字片か。
fn is_marks(text: &str) -> bool {
    let body = text.trim();
    !body.is_empty()
        && body.chars().all(|ch| {
            matches!(
                ch,
                '（' | '）' | '(' | ')' | '「' | '」' | '〔' | '〕' | '［' | '］' | '、' | '。'
            )
        })
}

/// 同じ行に並んだ横組みの文字片 `group`（`collapsed` の番号、左から順）を、間にほかの字の
/// ある所で分ける。
fn runs_without_text_between(
    parsed: &ParsedDocument,
    page: usize,
    collapsed: &[(usize, usize, f32)],
    group: &[usize],
    remove: &BTreeSet<usize>,
) -> Vec<Vec<usize>> {
    let members = group
        .iter()
        .map(|&member| collapsed[member].0)
        .collect::<Vec<_>>();
    let between = |left: ParsedBounds, right: ParsedBounds| {
        parsed
            .text_elements
            .iter()
            .enumerate()
            .any(|(index, text)| {
                let b = text.bounds;
                let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
                text.page == page
                    && char_count(text) > 0
                    && !remove.contains(&index)
                    && !members.contains(&index)
                    && x > left.x1
                    && x < right.x0
                    && y >= left.y0.min(right.y0)
                    && y <= left.y1.max(right.y1)
            })
    };
    let mut runs: Vec<Vec<usize>> = Vec::new();
    for &member in group {
        let bounds = parsed.text_elements[collapsed[member].0].bounds;
        match runs.last_mut() {
            Some(run)
                if !between(
                    parsed.text_elements[collapsed[run[run.len() - 1]].0].bounds,
                    bounds,
                ) =>
            {
                run.push(member);
            }
            _ => runs.push(vec![member]),
        }
    }
    runs
}

/// 縦書きのページの中の横組みの文字列（柱・題字の下の発行者など）を、1 行の縦の行にする。
///
/// 回した座標では横組みの文字列は縦に長い文字片になり、行の組み立てでは字の並ぶ長さ分の
/// 送りを空けてしまう。横組みの文字列に接する括弧を同じ文字列に入れ、字の並ぶ長さを
/// 行の長さに、元の文字列の中央を行の位置にする（Word の縦書きでは縦に並ぶ）。
fn collapse_horizontal_runs(parsed: &mut ParsedDocument, page: usize, tiers: &[(f32, f32)]) {
    let is_horizontal = |text: &ParsedTextElement| {
        let height = text.bounds.y1 - text.bounds.y0;
        let width = text.bounds.x1 - text.bounds.x0;
        char_count(text) >= 2 && height >= ASPECT * width
    };
    // 短いローマ数字は文字片が横長と言えない（「(xi)」の「xi」や、字ごとに分かれた「(xvi)」）が、
    // 左（回した座標の下）に始まりの括弧が接していれば横組みの番号の頭。
    let starts_numeral = |parsed: &ParsedDocument, text: &ParsedTextElement| {
        vertical_punctuation::is_roman(&text.text)
            && parsed.text_elements.iter().any(|open| {
                let gap = text.bounds.y0 - open.bounds.y1;
                open.page == page
                    && matches!(open.text.trim(), "(" | "（")
                    && gap.abs() < 0.25 * text.font_size.max(1.0)
                    && open.bounds.x1.min(text.bounds.x1) - open.bounds.x0.max(text.bounds.x0)
                        >= 0.5 * (text.bounds.x1 - text.bounds.x0)
            })
    };
    let mut remove = BTreeSet::new();
    let mut collapsed = Vec::new();
    for index in 0..parsed.text_elements.len() {
        if parsed.text_elements[index].page != page || remove.contains(&index) {
            continue;
        }
        let numeral = starts_numeral(parsed, &parsed.text_elements[index]);
        if !numeral && !is_horizontal(&parsed.text_elements[index]) {
            continue;
        }
        // 前後（回した座標の下・上）に接する括弧・横組みの文字片を取り込む。
        loop {
            let base = parsed.text_elements[index].clone();
            let size = base.font_size.max(1.0);
            // ローマ数字の字面は括弧より低い（「xx」は括弧の半分ほど）ので、字面の高さで比べる。
            let band = if vertical_punctuation::is_roman(&base.text) {
                size.min(base.bounds.x1 - base.bounds.x0)
            } else {
                size
            };
            let neighbor = (0..parsed.text_elements.len()).find(|&other| {
                let candidate = &parsed.text_elements[other];
                let overlap = candidate.bounds.x1.min(base.bounds.x1)
                    - candidate.bounds.x0.max(base.bounds.x0);
                other != index
                    && candidate.page == page
                    && !remove.contains(&other)
                    && (is_marks(&candidate.text)
                        || is_horizontal(candidate)
                        || numeral && vertical_punctuation::is_roman(&candidate.text))
                    && overlap >= 0.5 * (candidate.bounds.x1 - candidate.bounds.x0).min(band)
                    && (candidate.bounds.y0 - base.bounds.y1)
                        .max(base.bounds.y0 - candidate.bounds.y1)
                        < 0.5 * size
            });
            let Some(other) = neighbor else {
                break;
            };
            let candidate = parsed.text_elements[other].clone();
            let base = &mut parsed.text_elements[index];
            // 原本の左から右（回した座標の下から上）の順につなぐ。
            base.text = if candidate.bounds.y0 < base.bounds.y0 {
                format!("{}{}", candidate.text.trim(), base.text.trim())
            } else {
                format!("{}{}", base.text.trim(), candidate.text.trim())
            };
            base.bounds = ParsedBounds {
                x0: base.bounds.x0.min(candidate.bounds.x0),
                y0: base.bounds.y0.min(candidate.bounds.y0),
                x1: base.bounds.x1.max(candidate.bounds.x1),
                y1: base.bounds.y1.max(candidate.bounds.y1),
            };
            remove.insert(other);
        }
        let text = &mut parsed.text_elements[index];
        let size = text.font_size.max(1.0);
        let center = (text.bounds.y0 + text.bounds.y1) / 2.0;
        let tier = nearest_tier(tiers, text.bounds.x0, text.bounds.x1);
        // 縦の行の中の短い英数字（「MHz」「1135」）は縦中横で 1 字の枠に組む。
        if vertical_punctuation::is_tate_chu_yoko(&text.text) {
            text.text = vertical_punctuation::mark_tate_chu_yoko(text.text.trim());
        }
        let length = set_width(text);
        text.bounds.y0 = center - size / 2.0;
        text.bounds.y1 = center + size / 2.0;
        collapsed.push((index, tier, length));
    }
    // 原本で上下に重ねた横組みの行（題字の下の発行者の 2 行など）は、回した座標では同じ
    // 行に並ぶ。原本の上の行から順に続けて組み、段の終わりを越えるなら全体を段の中へ戻す
    // （越えると行が折り返し、その後の行がすべて送られる）。
    collapsed.sort_by(|a, b| {
        parsed.text_elements[a.0]
            .bounds
            .x0
            .total_cmp(&parsed.text_elements[b.0].bounds.x0)
    });
    let mut placed = vec![false; collapsed.len()];
    for first in 0..collapsed.len() {
        if placed[first] {
            continue;
        }
        let (index, tier, _) = collapsed[first];
        let row = parsed.text_elements[index].bounds;
        let group = (first..collapsed.len())
            .filter(|&other| {
                let bounds = parsed.text_elements[collapsed[other].0].bounds;
                let center = (bounds.y0 + bounds.y1) / 2.0;
                !placed[other] && collapsed[other].1 == tier && center >= row.y0 && center <= row.y1
            })
            .collect::<Vec<_>>();
        let (tier_start, tier_end) = tiers
            .get(tier)
            .copied()
            .unwrap_or((f32::NEG_INFINITY, f32::INFINITY));
        // 縦の行の中に組んだ横組み（縦中横の単位など）は、間に縦の字があるので続けて組まない。
        for run in runs_without_text_between(parsed, page, &collapsed, &group, &remove) {
            let first = parsed.text_elements[collapsed[run[0]].0].bounds;
            let total = run.iter().map(|&member| collapsed[member].2).sum::<f32>();
            let mut cursor = first.x0.min(tier_end - total).max(tier_start);
            for member in run {
                placed[member] = true;
                let (index, _, length) = collapsed[member];
                let bounds = &mut parsed.text_elements[index].bounds;
                bounds.x0 = cursor;
                bounds.x1 = cursor + length;
                cursor += length;
            }
        }
    }
    let mut index = 0;
    parsed.text_elements.retain(|_| {
        let keep = !remove.contains(&index);
        index += 1;
        keep
    });
}

/// 字送りを測る範囲（回した座標の行の位置の上下、pt）。
const PITCH_NEIGHBORHOOD_PT: f32 = 30.0;

/// 行ごとの字送り（縦組みは表のマスなどで字を詰めて組むことがあり、字の大きさより狭い）。
pub(crate) struct Pitches(Vec<(ParsedBounds, f32, f32)>);

impl Pitches {
    /// 両端に約物の無い全角の字の行から字送りを測る（範囲・字の大きさ・字送り）。
    fn measure(parsed: &ParsedDocument, page: usize) -> Self {
        let mut samples = Vec::new();
        for text in parsed.text_elements.iter().filter(|text| text.page == page) {
            let body = text.text.trim();
            let count = body.chars().count();
            let size = text.font_size;
            if count < 4
                || !(size.is_finite() && size > 0.0)
                || !body.chars().all(|ch| {
                    // 仮名・漢字・全角英数（括弧・約物は外接矩形が字の枠より狭いので除く）
                    u32::from(ch) >= 0x3041
                        && !CLOSING_MARKS.contains(&ch)
                        && !matches!(
                            ch,
                            '（' | '「' | '『' | '〔' | '［' | '【' | '〈' | '《' | '｛' | '・'
                        )
                })
            {
                continue;
            }
            let extent = text.bounds.x1 - text.bounds.x0;
            // 字の外接矩形は字の枠より少し狭い。最後の字の分を除いて字の間の数で割る。
            let pitch = (extent - 0.95 * size) / (count - 1) as f32;
            if pitch.is_finite() && (0.8 * size..=1.05 * size).contains(&pitch) {
                samples.push((text.bounds, size, pitch));
            }
        }
        Self(samples)
    }

    /// 文字片 `text` の字送り。近くの行（同じ横の範囲で上下 [`PITCH_NEIGHBORHOOD_PT`] 以内）の
    /// 同じ大きさの字送りの中央値。測れなければ字の大きさ。
    fn near(&self, text: &ParsedTextElement) -> f32 {
        let size = text.font_size.max(1.0);
        let center = (text.bounds.y0 + text.bounds.y1) / 2.0;
        let mut values = self
            .0
            .iter()
            .filter(|(bounds, sample, _)| {
                (sample - size).abs() < 0.25
                    && ((bounds.y0 + bounds.y1) / 2.0 - center).abs() <= PITCH_NEIGHBORHOOD_PT
                    && bounds.x1 > text.bounds.x0
                    && bounds.x0 < text.bounds.x1
            })
            .map(|(_, _, pitch)| *pitch)
            .collect::<Vec<_>>();
        values.sort_by(f32::total_cmp);
        values.get(values.len() / 2).copied().unwrap_or(size)
    }
}

/// 回した座標の同じ行で、同じ書体・大きさのまま字間を空けずに続く文字片を 1 つにする。
///
/// 縦組みの約物（句点・括弧など）は字の枠の隅に小さく置かれ、外接矩形の間が空いて見える。
/// そのままでは文字片の間に空白を補ってしまう。縦組みの字は全角の送りで並び、空きは全角の
/// 空白の字で組むので、半角より狭い間は字の間の空きではない。
fn join_line_fragments(
    parsed: &mut ParsedDocument,
    page: usize,
    tiers: &[(f32, f32)],
    pitches: &Pitches,
) {
    // 字の枠を戻しても、同じ行で後に続く文字片の始まりは越えない（句点の後に半角に詰めた
    // 括弧が続くと、句点の全角の枠が括弧を覆い、括弧が行の終わりへ回る）。
    let ends = (0..parsed.text_elements.len())
        .map(|index| {
            let bounds = parsed.text_elements[index].bounds;
            next_start_in_row(parsed, page, index)
                .map_or(f32::INFINITY, |start| start.max(bounds.x1))
        })
        .collect::<Vec<_>>();
    for (text, end) in parsed
        .text_elements
        .iter_mut()
        .zip(ends)
        .filter(|(text, _)| text.page == page)
    {
        let (tier_start, tier_end) = tiers
            .get(nearest_tier(tiers, text.bounds.x0, text.bounds.x1))
            .copied()
            .unwrap_or((f32::NEG_INFINITY, f32::INFINITY));
        let pitch = pitches.near(text);
        restore_em_extent(text, (tier_start, tier_end.min(end)), pitch);
    }
    let mut indices = (0..parsed.text_elements.len())
        .filter(|&index| parsed.text_elements[index].page == page)
        .collect::<Vec<_>>();
    indices.sort_by(|&a, &b| {
        let (a, b) = (
            &parsed.text_elements[a].bounds,
            &parsed.text_elements[b].bounds,
        );
        b.y1.total_cmp(&a.y1).then(a.x0.total_cmp(&b.x0))
    });
    let mut remove = BTreeSet::new();
    let mut continued = Vec::new();
    for position in 0..indices.len() {
        let current = indices[position];
        if remove.contains(&current) {
            continue;
        }
        let mut stacked = false;
        loop {
            let base = &parsed.text_elements[current];
            let size = base.font_size.max(1.0);
            // 次に続く字（行の幅の中に中心がある字のうち、最も近いもの）。約物の外接矩形は
            // 字の枠の隅に寄るので、行の幅の中に収まるかで同じ行とみなす。
            // `reach` は行の幅の外へ中心が出てよい量（字の大きさ比）。
            let near = |other: usize, reach: f32| {
                let candidate = &parsed.text_elements[other];
                let center = (candidate.bounds.y0 + candidate.bounds.y1) / 2.0;
                other != current
                    && !remove.contains(&other)
                    && (center - base.bounds.y0).min(base.bounds.y1 - center) >= -reach * size
                    && candidate.bounds.y1 - candidate.bounds.y0
                        <= base.bounds.y1 - base.bounds.y0 + 0.3 * size
                    // 約物や縦書きの長音記号の枠は、前の字の枠に重なることがある
                    && candidate.bounds.x0 >= base.bounds.x1 - 0.75 * size
                    && candidate.bounds.x1 > base.bounds.x1
                    && nearest_tier(tiers, candidate.bounds.x0, candidate.bounds.x1)
                        == nearest_tier(tiers, base.bounds.x0, base.bounds.x1)
            };
            let candidates = indices
                .iter()
                .copied()
                .filter(|&other| near(other, 0.1))
                .collect::<Vec<_>>();
            // 割注の片側の小さな字（長音記号など）は、中心が行の幅の外に出る。
            let around = indices
                .iter()
                .copied()
                .filter(|&other| near(other, 1.0))
                .collect::<Vec<_>>();
            let max_gap = JOIN_GAP_EM * pitches.near(base);
            let tier = nearest_tier(tiers, base.bounds.x0, base.bounds.x1);
            let pool = indices
                .iter()
                .copied()
                .filter(|&other| {
                    let candidate = &parsed.text_elements[other];
                    !remove.contains(&other)
                        && nearest_tier(tiers, candidate.bounds.x0, candidate.bounds.x1) == tier
                })
                .collect::<Vec<_>>();
            if let Some((note, line)) =
                half_line_offsets::leading_note(&parsed.text_elements, current, &pool, max_gap)
                    .map(|(note, follower)| (note, parsed.text_elements[follower].bounds))
                    .filter(|(note, line)| {
                        let end = note
                            .iter()
                            .map(|&index| parsed.text_elements[index].bounds.x1)
                            .fold(f32::NEG_INFINITY, f32::max);
                        !rule_between(parsed, page, (end, line.x0), (line.y0, line.y1))
                            && !rule_inside_note(parsed, page, note, (line.y0 + line.y1) / 2.0)
                    })
            {
                // 割注を行の中央の字として、行の字の幅に置く。前の「〇」や後の字はこの文字片に続く。
                let mut text = String::new();
                let mut bounds = ParsedBounds {
                    x0: f32::INFINITY,
                    x1: f32::NEG_INFINITY,
                    ..line
                };
                for &index in &note {
                    let piece = &parsed.text_elements[index];
                    text.push_str(piece.text.trim());
                    bounds.x0 = bounds.x0.min(piece.bounds.x0);
                    bounds.x1 = bounds.x1.max(piece.bounds.x1);
                    if index != current {
                        remove.insert(index);
                    }
                }
                let base = &mut parsed.text_elements[current];
                base.text = text;
                base.bounds = bounds;
                continue;
            }
            // 「〇」で始まる文字片は、これまでどおり半行ずれた字も近い方からつなぐ。告示の見出しの
            // 連名の省名は、右の省名の文字片から leading_note が先に読むのでここには来ない。来るのは
            // 表の数字（官報 0652・1240 の「〇七」と「一〇」）で、そのつなぎ方を変えない。
            let mark = base.text.trim_start().starts_with('〇');
            if let Some(note) = (!mark)
                .then(|| {
                    half_line_offsets::split_note(
                        &parsed.text_elements,
                        (base.bounds, base),
                        &around,
                        max_gap,
                    )
                })
                .flatten()
                .filter(|note| {
                    let start = parsed.text_elements[note[0]].bounds.x0;
                    !rule_between(
                        parsed,
                        page,
                        (base.bounds.x1, start),
                        (base.bounds.y0, base.bounds.y1),
                    ) && !rule_inside_note(
                        parsed,
                        page,
                        note,
                        (base.bounds.y0 + base.bounds.y1) / 2.0,
                    )
                })
            {
                let inner = note.len();
                let note = half_line_offsets::with_stacked_rows(
                    &parsed.text_elements,
                    (
                        parsed.text_elements[current].bounds,
                        &parsed.text_elements[current],
                    ),
                    note,
                    &pool,
                );
                stacked |= note.len() > inner;
                // 割注は行の幅を広げない。広げると、割注の前の行の字（「対内直接投資等に関する命令」）が
                // 行の高さの違いで割注を含む文字片を続きとみなくなる（官報 0787）。
                let mut text = parsed.text_elements[current].text.trim_end().to_string();
                let mut x1 = parsed.text_elements[current].bounds.x1;
                for &index in &note {
                    text.push_str(parsed.text_elements[index].text.trim());
                    x1 = x1.max(parsed.text_elements[index].bounds.x1);
                    remove.insert(index);
                }
                let base = &mut parsed.text_elements[current];
                base.text = text;
                base.bounds.x1 = x1;
                continue;
            }
            let next = candidates
                .into_iter()
                .filter(|&other| {
                    mark || !half_line_offsets::off_line(
                        &base.bounds,
                        &parsed.text_elements[other].bounds,
                        size,
                    )
                })
                .min_by(|&a, &b| {
                    parsed.text_elements[a]
                        .bounds
                        .x0
                        .total_cmp(&parsed.text_elements[b].bounds.x0)
                })
                .filter(|&other| {
                    let candidate = &parsed.text_elements[other];
                    candidate.font_name == base.font_name
                        && (candidate.font_size - base.font_size).abs() <= 0.25
                        && candidate.fill_color == base.fill_color
                        // 傍線を引いた字と引いていない字は、run を分けるためにつながない。
                        && candidate.underline == base.underline
                        && candidate.bounds.x0 - base.bounds.x1 < max_gap
                        // 表のマスの境の縦罫線を挟む文字片は別のマスの字。
                        && !rule_between(
                            parsed,
                            page,
                            (base.bounds.x1, candidate.bounds.x0),
                            (base.bounds.y0, base.bounds.y1),
                        )
                });
            let Some(next) = next else {
                break;
            };
            let (text, bounds) = {
                let next = &parsed.text_elements[next];
                (next.text.clone(), next.bounds)
            };
            let base = &mut parsed.text_elements[current];
            base.text = format!("{}{}", base.text.trim_end(), text.trim_start());
            base.bounds = ParsedBounds {
                x0: base.bounds.x0.min(bounds.x0),
                y0: base.bounds.y0.min(bounds.y0),
                x1: base.bounds.x1.max(bounds.x1),
                y1: base.bounds.y1.max(bounds.y1),
            };
            remove.insert(next);
        }
        if stacked {
            let tier = nearest_tier(
                tiers,
                parsed.text_elements[current].bounds.x0,
                parsed.text_elements[current].bounds.x1,
            );
            continued.extend(tiers.get(tier).and_then(|&span| {
                half_line_offsets::split_at_line_end(&mut parsed.text_elements[current], span)
            }));
        }
    }
    let mut index = 0;
    parsed.text_elements.retain(|_| {
        let keep = !remove.contains(&index);
        index += 1;
        keep
    });
    parsed.text_elements.extend(continued);
}

/// 回した座標の同じ行で、文字片 `index` の後に続く文字片の始まり（最も近いもの）。
///
/// 中心が文字片の行の幅の中にあり、終わりが文字片より先にある文字片を後に続く字とみなす。
fn next_start_in_row(parsed: &ParsedDocument, page: usize, index: usize) -> Option<f32> {
    let base = &parsed.text_elements[index];
    let size = base.font_size.max(1.0);
    parsed
        .text_elements
        .iter()
        .enumerate()
        .filter(|&(other, candidate)| {
            let center = (candidate.bounds.y0 + candidate.bounds.y1) / 2.0;
            other != index
                && candidate.page == page
                && (center - base.bounds.y0).min(base.bounds.y1 - center) >= -0.1 * size
                && candidate.bounds.x0 > base.bounds.x0
                && candidate.bounds.x1 > base.bounds.x1
        })
        .map(|(_, candidate)| candidate.bounds.x0)
        .min_by(f32::total_cmp)
}

/// 文字片の間 `(x0, x1)` を、行の高さ `(y0, y1)` で縦罫線（回した座標）が横切るか。
fn rule_between(
    parsed: &ParsedDocument,
    page: usize,
    (x0, x1): (f32, f32),
    (y0, y1): (f32, f32),
) -> bool {
    parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .any(|bounds| {
            bounds.x1 - bounds.x0 <= THIN_RULE_PT
                && bounds.x0 > x0
                && bounds.x1 < x1
                && bounds.y0 <= y0
                && bounds.y1 >= y1
        })
}

/// 割注の文字片 `note` の同じ側（回した座標の y が行の中央 `center` より大きい側と小さい側）で
/// 続く二つの字の間に、表のマスの境の縦罫線があるか（[`rule_between`]）。あれば別のマスの字。
fn rule_inside_note(parsed: &ParsedDocument, page: usize, note: &[usize], center: f32) -> bool {
    [true, false].into_iter().any(|upper| {
        let mut side = note
            .iter()
            .map(|&index| parsed.text_elements[index].bounds)
            .filter(|bounds| ((bounds.y0 + bounds.y1) / 2.0 > center) == upper)
            .collect::<Vec<_>>();
        side.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        side.windows(2).any(|pair| {
            rule_between(
                parsed,
                page,
                (pair[0].x1, pair[1].x0),
                (pair[0].y0, pair[0].y1),
            )
        })
    })
}

/// 文字片の間 `(x0, x1)` の行の高さ `(y0, y1)` の範囲に、罫線・塗り・地紋があるか。
///
/// 表のマスの境目の罫線や、見出しの囲みの地紋の切れ目は、表のマスを分ける根拠になる。
/// その間を空白で埋めると文字がマスをまたぐので、何か描かれている間は埋めない。小段の区切りの
/// 罫線 `separators`（[`sub_tier_separators`]）は除く。
fn graphics_between(
    parsed: &ParsedDocument,
    page: usize,
    separators: &[ParsedBounds],
    (x0, x1): (f32, f32),
    (y0, y1): (f32, f32),
) -> bool {
    parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        // 小段の区切りの罫線は表のマスの境目ではない。
        .filter(|bounds| !separators.contains(bounds))
        .chain(
            parsed
                .fills
                .iter()
                .filter(|fill| fill.page == page)
                .map(|fill| normalized_bounds(fill.bounds)),
        )
        .any(|bounds| bounds.x1 > x0 && bounds.x0 < x1 && bounds.y1 >= y0 && bounds.y0 <= y1)
}

/// 段の一部の行だけに引いた、段の中を上下の小段に分ける区切りの罫線（官報 0074 の上の段の
/// y=241、x 123〜549）。
///
/// 回した座標で縦の細い線で、原本の行の長さ（1 段の高さ）の [`SUB_TIER_SEPARATOR_SPAN`] 以上にわたり、
/// 同じ範囲に並ぶほかの縦の罫線（表の行の罫線）も、横切る罫線（表の列の罫線）も無い。回す前と
/// 回した後のどちらの座標でも求められる。
pub(crate) fn sub_tier_separators(parsed: &ParsedDocument, page: usize) -> Vec<ParsedBounds> {
    let Some(line_length) = parsed
        .pages
        .iter()
        .find(|parsed_page| parsed_page.page_number == page)
        .map(|parsed_page| {
            if is_vertical(parsed_page) {
                band_height(parsed_page)
            } else {
                parsed_page.width
            }
        })
    else {
        return Vec::new();
    };
    let rules = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .collect::<Vec<_>>();
    rules
        .iter()
        .filter(|rule| {
            rule.x1 - rule.x0 <= MAX_SEPARATOR_THICKNESS
                && rule.y1 - rule.y0 >= SUB_TIER_SEPARATOR_SPAN * line_length
        })
        .filter(|rule| {
            let x = (rule.x0 + rule.x1) / 2.0;
            !rules.iter().any(|other| {
                let parallel = other.x1 - other.x0 <= MAX_SEPARATOR_THICKNESS
                    && (other.x0 - rule.x0).abs() > CROSSING_PT
                    && (other.y0 - rule.y0).abs() <= CROSSING_PT
                    && (other.y1 - rule.y1).abs() <= CROSSING_PT;
                let crossing = other.y1 - other.y0 <= MAX_SEPARATOR_THICKNESS
                    && other.x0 < x - CROSSING_PT
                    && other.x1 > x + CROSSING_PT
                    && other.y0 > rule.y0
                    && other.y0 < rule.y1;
                parallel || crossing
            })
        })
        .copied()
        .collect()
}

/// 同じ行の離れた文字片（日付と署名、目次の項目とページ番号など）の間を、前の文字片に
/// 全角の空白を足して埋める。
///
/// 横組みの行の組み立ては、大きく離れた文字片を別の行にする。縦書きでは別の行は 1 行分の
/// 送りを増やし、段の行が収まらなくなる。縦組みは全角の送りで並ぶので、空きを全角の空白の
/// 字数にすれば、同じ行のまま原本の位置に置ける。罫線・地紋のある間（表のマスの境目）は
/// 埋めない。
fn pad_row_gaps(parsed: &mut ParsedDocument, page: usize, tiers: &[(f32, f32)], pitches: &Pitches) {
    // ルビは行の脇に組む字で、行の字の並びに入らない（官報 0632 の表のセルの 2 行目「合」の読み）。
    let ruby = ruby::ruby_indices(parsed, page);
    let mut indices = (0..parsed.text_elements.len())
        .filter(|&index| {
            let text = &parsed.text_elements[index];
            text.page == page && char_count(text) > 0 && !ruby.contains(&index)
        })
        .collect::<Vec<_>>();
    indices.sort_by(|&a, &b| {
        parsed.text_elements[a]
            .bounds
            .x0
            .total_cmp(&parsed.text_elements[b].bounds.x0)
    });
    let mut pads = Vec::new();
    let separators = sub_tier_separators(parsed, page);
    // 組んだときの文字片の始まり。原本の半角の括弧・中黒も全角で組まれるので、行の前の
    // 文字片からの送りで追い、空白の数はそこから次の文字片の位置までで決める。
    let mut set_start = vec![None::<f32>; parsed.text_elements.len()];
    for &current in &indices {
        let base = &parsed.text_elements[current];
        let set_end = set_start[current].unwrap_or(base.bounds.x0) + set_width(base);
        let size = base.font_size.max(1.0);
        let tier = nearest_tier(tiers, base.bounds.x0, base.bounds.x1);
        // 同じ行で次に続く文字片（終わりが先にある文字片のうち、始まりが最も近いもの）。
        // 中黒などの字形の外接矩形は低いので、どちらかの中心がもう一方の行に入れば同じ行。
        let in_row = |inner: &ParsedBounds, outer: &ParsedBounds| {
            let center = (inner.y0 + inner.y1) / 2.0;
            (center - outer.y0).min(outer.y1 - center) >= -0.1 * size
        };
        let next = indices
            .iter()
            .copied()
            .filter(|&other| {
                let candidate = &parsed.text_elements[other];
                other != current
                    && candidate.bounds.x1 > base.bounds.x1
                    && candidate.bounds.x0 >= base.bounds.x0
                    && (in_row(&candidate.bounds, &base.bounds)
                        || in_row(&base.bounds, &candidate.bounds))
            })
            .min_by(|&a, &b| {
                parsed.text_elements[a]
                    .bounds
                    .x0
                    .total_cmp(&parsed.text_elements[b].bounds.x0)
            });
        let Some(next) = next else {
            continue;
        };
        let candidate = &parsed.text_elements[next];
        let gap = candidate.bounds.x0 - base.bounds.x1;
        // 中黒・句読点の外接矩形は字の枠の中央・隅にあり、空白の無い所でも半角ほど空く。
        let pitch = pitches.near(base);
        // 空白の数は組んだ位置から原本の位置まで。行末まで届く字（目次のページ番号など）は
        // 半角の漢数字も全角で組まれるので、段の終わりを越えない数に減らす。
        let limit = tiers
            .get(tier)
            .map_or(f32::MAX, |&(_, end)| end.max(candidate.bounds.x1));
        // 始め括弧の字形は字の枠の後ろ半分にあり、字の枠は外接矩形より半字前から始まる。
        let opening = candidate
            .text
            .trim_start()
            .starts_with(['「', '（', '〔', '『', '【', '［', '｛', '〈', '《']);
        let target = candidate.bounds.x0
            - if opening {
                0.5 * candidate.font_size
            } else {
                0.0
            };
        let mut count = ((target - set_end) / size).round().max(0.0);
        while count > 0.0 && set_end + count * size + set_width(candidate) > limit {
            count -= 1.0;
        }
        let next_start = if gap < JOIN_GAP_EM * pitch {
            set_end
        } else {
            set_end + count.max(0.0) * size
        };
        // 全角で組んだ字は原本より前へは出ない（前の行の文字片を拾っても原本の位置より前に
        // しない）。
        let next_start = set_start[next]
            .map_or(next_start, |start| start.max(next_start))
            .max(candidate.bounds.x0);
        set_start[next] = Some(next_start);
        if gap < JOIN_GAP_EM * pitch
            || count < 1.0
            || (candidate.font_size - base.font_size).abs() > 0.3 * size
            || nearest_tier(tiers, candidate.bounds.x0, candidate.bounds.x1) != tier
            || graphics_between(
                parsed,
                page,
                &separators,
                (base.bounds.x1, candidate.bounds.x0),
                (base.bounds.y0, base.bounds.y1),
            )
            || center_crosses_cell_rule(
                parsed,
                page,
                &separators,
                &base.bounds,
                candidate.bounds.x0,
            )
        {
            continue;
        }
        pads.push((current, count as usize, candidate.bounds.x0));
    }
    for (index, count, end) in pads {
        let text = &mut parsed.text_elements[index];
        text.text = format!("{}{}", text.text.trim_end(), "\u{3000}".repeat(count));
        text.bounds.x1 = end;
    }
}

/// 文字片 `base` を次の文字片の始まり `end` まで空白で埋めると、文字片の中央が、間にある
/// 表のマスの境の罫線の先へ出るか。
///
/// 小段の区切りの罫線 `separators` のうち、端で横切る罫線に突き当たるもの（官報 0050 の改正後と
/// 改正前の境のように、表の枠の中に引いたもの）は表のマスの境でもある。表のセルは文字片の中央で
/// 選ぶので、罫線の手前の短い文字片（行の終わりの縦中横「MHz」）を罫線の先まで埋めると、隣の
/// マスの字になり、行から外れる。端が何にも突き当たらない小段の区切り（官報 0074・0153 の
/// 二つの公告の間）は、これまでどおり埋めて 1 行にする。
fn center_crosses_cell_rule(
    parsed: &ParsedDocument,
    page: usize,
    separators: &[ParsedBounds],
    base: &ParsedBounds,
    end: f32,
) -> bool {
    let center = (base.x0 + end) / 2.0;
    separators.iter().any(|separator| {
        let x = (separator.x0 + separator.x1) / 2.0;
        let crossed_at_end = || {
            parsed
                .graphics
                .iter()
                .filter(|graphic| graphic.page == page)
                .map(|graphic| normalized_bounds(graphic.bounds))
                .any(|rule| {
                    let y = (rule.y0 + rule.y1) / 2.0;
                    rule.y1 - rule.y0 <= MAX_SEPARATOR_THICKNESS
                        && rule.x0 < x - CROSSING_PT
                        && rule.x1 > x + CROSSING_PT
                        && ((y - separator.y0).abs() <= CROSSING_PT
                            || (y - separator.y1).abs() <= CROSSING_PT)
                })
        };
        x > base.x1
            && x < end
            && center > x
            && separator.y0 <= base.y1
            && separator.y1 >= base.y0
            && crossed_at_end()
    })
}

/// 文字片を組んだときの長さ（全角の字は 1 字、ほかの字は半角とみなす）。
fn set_width(text: &ParsedTextElement) -> f32 {
    vertical_punctuation::set_ems(text.text.trim()) * text.font_size.max(1.0)
}

/// 全角の字の間の半角空白を除く（縦組みの約物の外接矩形の間から補われた空白）。
fn without_spaces_between_wide_chars(text: &str) -> String {
    let chars = text.chars().collect::<Vec<_>>();
    let wide = |ch: Option<&char>| ch.is_some_and(|ch| u32::from(*ch) >= 0x3000);
    chars
        .iter()
        .enumerate()
        .filter(|(index, ch)| {
            !(**ch == ' '
                && index
                    .checked_sub(1)
                    .is_some_and(|previous| wide(chars.get(previous)))
                && wide(chars[index + 1..].iter().find(|next| **next != ' ')))
        })
        .map(|(_, ch)| *ch)
        .collect()
}

/// 縦組みで字の枠の始まりの側に寄る約物（句読点・終わり括弧）。
const CLOSING_MARKS: [char; 12] = [
    '、', '。', '）', '」', '』', '〕', '］', '】', '〉', '》', '｝', '，',
];

/// 全角の字だけの行の範囲を、字数分の全角の送りに戻す。
///
/// 縦組みの括弧・句読点の外接矩形は字の枠の半分ほどしかなく、行頭の始め括弧は行の始まりを
/// 遅く、行末の約物は行の終わりを早く見せる。字下げや行の長さを字の枠でそろえるため、
/// 始め括弧で始まる行は始まりを、1 字だけの字は中央を、それ以外は終わりを、字数分の全角の
/// 送り（続けて並ぶ約物は半角）の位置にする。
fn restore_em_extent(text: &mut ParsedTextElement, (tier_start, tier_end): (f32, f32), pitch: f32) {
    // 原本の文字列の端の半角空白（字間から補われたもの）は、行の中の空きを全角の空白で
    // 埋めるので落とす。
    let trimmed = without_spaces_between_wide_chars(text.text.trim());
    text.text = trimmed;
    let body = text.text.clone();
    let count = body.chars().count();
    let size = text.font_size;
    if count == 0
        || !(size.is_finite() && size > 0.0)
        || !body.chars().all(|ch| u32::from(ch) >= 0x3000)
    {
        return;
    }
    // 続けて並ぶ約物は半角に詰めて組まれる（[`vertical_punctuation`]）。
    let advance = pitch
        * (vertical_punctuation::set_ems(&body) - 0.5 * vertical_punctuation::halves(&body) as f32);
    let extent = text.bounds.x1 - text.bounds.x0;
    // 字送りの詰まった行（字の大きさより狭い送り）は戻さない。
    if extent >= advance - 0.25 * pitch || extent < advance - pitch {
        return;
    }
    if body.starts_with(['（', '「', '『', '〔', '［', '【', '〈', '《', '｛']) {
        text.bounds.x0 = (text.bounds.x1 - advance).max(tier_start);
    } else if count == 1 && !body.starts_with(CLOSING_MARKS) {
        // 「一」「・」など 1 字だけの字は字の枠の中央にある。
        let center = (text.bounds.x0 + text.bounds.x1) / 2.0;
        text.bounds.x0 = (center - size / 2.0).max(tier_start);
        text.bounds.x1 = (center + size / 2.0).min(tier_end);
    } else {
        text.bounds.x1 = (text.bounds.x0 + advance).min(tier_end);
    }
}

/// 段の区切りの罫線が一部の行にだけ引かれたページの、区切りの罫線の位置と、それが通る行の範囲
/// （回した座標）。その外の行は段にまたがる全高の範囲。
#[derive(Clone, Copy, Debug)]
pub(super) struct FullHeightRegion {
    /// 区切りの罫線の x。
    pub(super) rule_x: f32,
    /// 区切りの罫線が通る行の範囲（y）。
    pub(super) rows: (f32, f32),
    /// 全高の範囲を段より先に読むか（罫線の行より上、原本では右側にある）。
    pub(super) first: bool,
    /// 区切りの罫線の端を止めた、段をまたぐ表の枠の罫線（[`region_frame::spanning_frame`]）。
    pub(super) frame: Option<ParsedBounds>,
    /// 区切りの罫線を真ん中の行の罫線に持ち、上下の段を囲む表の枠（[`tier_frame::tier_frame`]）。
    pub(super) tier_frame: Option<tier_frame::TierFrame>,
}

impl FullHeightRegion {
    /// 全高の範囲を先に読むときに、段を帯の上端へ寄せる量（罫線の行の上の空き）。
    pub(super) fn leading_gap(&self, band: f32) -> f32 {
        if self.first {
            (band - self.rows.1 - REGION_SLACK_PT).max(0.0)
        } else {
            0.0
        }
    }

    /// 全高の範囲（区切りの罫線の行の範囲の外）にあるか。区切りの罫線の端を止めた枠の罫線は、
    /// 行の範囲の余裕の内側にあっても全高の範囲の表の枠。
    fn is_full_height(&self, bounds: &ParsedBounds) -> bool {
        let y = (bounds.y0 + bounds.y1) / 2.0;
        // 枠と同じ高さにある段の中の短い罫線は枠ではないので、枠そのもの（同じ位置と長さ）だけをみる。
        let frame = self.frame.is_some_and(|frame| {
            [
                bounds.x0 - frame.x0,
                bounds.y0 - frame.y0,
                bounds.x1 - frame.x1,
                bounds.y1 - frame.y1,
            ]
            .iter()
            .all(|gap| gap.abs() <= TOUCH_PT)
        });
        frame || y < self.rows.0 - REGION_SLACK_PT || y > self.rows.1 + REGION_SLACK_PT
    }
}

/// 区切りの罫線の無い全高の範囲（官報 0077）。ページの片側の行（原本の左半分）だけが字の無い
/// 帯で上下の段に分かれ、残りの行（原本の右半分の対照表）はその帯をまたいで全高に組まれる。
/// 段に分かれる行は段の高さの [`GAP_REGION_SPAN`] 以上を占め、帯の両側に
/// [`GAP_REGION_MIN_TEXTS`] 以上ずつ字片があり、全高の行は帯を [`MIN_REGION_CROSSINGS`] 以上
/// 横切る。
fn gap_region(
    parsed: &ParsedDocument,
    page: usize,
    width: f32,
    height: f32,
) -> Option<FullHeightRegion> {
    let texts = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page && char_count(text) > 0)
        .map(|text| normalized_bounds(text.bounds))
        .collect::<Vec<_>>();
    let rules = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(|b| b.y1 - b.y0 <= MAX_SEPARATOR_THICKNESS)
        .collect::<Vec<_>>();
    let center = |b: &ParsedBounds| (b.y0 + b.y1) / 2.0;
    let mut centers = texts.iter().map(center).collect::<Vec<_>>();
    centers.sort_by(f32::total_cmp);
    centers.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    let mut best: Option<(f32, usize, FullHeightRegion)> = None;
    for pair in centers.windows(2) {
        let split = (pair[0] + pair[1]) / 2.0;
        // 全高の行は段より先に読む側（原本の右側）だけ。
        for tiered_first in [true] {
            let (tiered, full): (Vec<&ParsedBounds>, Vec<&ParsedBounds>) = texts
                .iter()
                .partition(|b| (center(b) < split) == tiered_first);
            let (Some(rows0), Some(rows1)) = (
                tiered.iter().map(|b| b.y0).reduce(f32::min),
                tiered.iter().map(|b| b.y1).reduce(f32::max),
            ) else {
                continue;
            };
            if rows1 - rows0 < GAP_REGION_SPAN * height
                || full.iter().any(|b| {
                    let y = center(b);
                    y >= rows0 - REGION_SLACK_PT && y <= rows1 + REGION_SLACK_PT
                })
            {
                continue;
            }
            let (Some(full0), Some(full1)) = (
                full.iter().map(|b| b.y0).reduce(f32::min),
                full.iter().map(|b| b.y1).reduce(f32::max),
            ) else {
                continue;
            };
            if full1 - full0 < MIN_REGION_WIDTH_PT {
                continue;
            }
            let (Some(left0), Some(right1)) = (
                tiered.iter().map(|b| b.x0).reduce(f32::min),
                tiered.iter().map(|b| b.x1).reduce(f32::max),
            ) else {
                continue;
            };
            let mut spans = tiered.iter().map(|b| (b.x0, b.x1)).collect::<Vec<_>>();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut reach = f32::NEG_INFINITY;
            for (x0, x1) in spans {
                if reach.is_finite() && x0 - reach >= GAP_REGION_MIN_GAP_PT {
                    let x = (reach + x0) / 2.0;
                    let side = |left: bool| {
                        tiered
                            .iter()
                            .filter(|b| ((b.x0 + b.x1) / 2.0 < x) == left)
                            .count()
                    };
                    let crossings = full
                        .iter()
                        .filter(|b| b.x0 < x - CROSSING_PT && b.x1 > x + CROSSING_PT)
                        .count();
                    // 全高の行は、帯をまたぐ罫線を持つ表（原本の右半分の対照表）であること。
                    let crossing_rules = rules
                        .iter()
                        .filter(|b| {
                            b.x0 < x - CROSSING_PT
                                && b.x1 > x + CROSSING_PT
                                && b.y0 >= full0 - REGION_SLACK_PT
                                && b.y1 <= full1 + REGION_SLACK_PT
                        })
                        .collect::<Vec<_>>();
                    let ruled = crossing_rules.len();
                    // 全高の表の罫線は両側の段の中ほどまで届く。帯の片側の段の中で終わる罫線は、
                    // 帯が欄の間の空きになっている表（新旧対照表の改正前の別表など）の見出しの罫線。
                    let one_table = crossing_rules
                        .iter()
                        .any(|b| b.x0 > (left0 + x) / 2.0 || b.x1 < (x + right1) / 2.0);
                    if !one_table
                        && x > 0.1 * width
                        && x < 0.9 * width
                        && side(true) >= GAP_REGION_MIN_TEXTS
                        && side(false) >= GAP_REGION_MIN_TEXTS
                        && crossings >= MIN_REGION_CROSSINGS
                        && ruled >= GAP_REGION_MIN_RULES
                        && best.is_none_or(|(span, count, _)| {
                            (rows1 - rows0, crossings) > (span, count)
                        })
                    {
                        best = Some((
                            rows1 - rows0,
                            crossings,
                            FullHeightRegion {
                                rule_x: x,
                                rows: (rows0, rows1),
                                first: tiered_first,
                                frame: None,
                                tier_frame: None,
                            },
                        ));
                    }
                }
                reach = reach.max(x1);
            }
        }
    }
    best.map(|(_, _, region)| region)
}

/// 罫線の無い全高の範囲で、段に分かれる行が占める段の高さの割合の下限。
const GAP_REGION_SPAN: f32 = 0.4;
/// 罫線の無い全高の範囲で、段の間の字の無い帯の幅の下限（pt）。
const GAP_REGION_MIN_GAP_PT: f32 = 10.0;
/// 罫線の無い全高の範囲で、全高の行に要る、段の間の帯をまたぐ罫線の数。
const GAP_REGION_MIN_RULES: usize = 2;
/// 罫線の無い全高の範囲で、段の間の帯の両側に要る字片の数。
const GAP_REGION_MIN_TEXTS: usize = 10;

/// 全高の範囲を見つける。区切りの罫線は段の高さの [`REGION_RULE_SPAN`] 以上で、何にも横切られず、
/// その行の範囲の中の字は罫線をまたがない。範囲の外は段の後に読む側だけで、罫線の位置の両側に字が
/// [`MIN_REGION_CROSSINGS`] 以上ずつある。
///
/// `framed` のときは、区切りの罫線を真ん中の行の罫線に持ち上下の段を囲む表の枠
/// （[`tier_frame::tier_frame`]）の見出しの欄の罫線が区切りの罫線を横切ってもよい。
fn full_height_region(
    parsed: &ParsedDocument,
    page: usize,
    width: f32,
    height: f32,
    framed: bool,
) -> Option<FullHeightRegion> {
    let rules = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .collect::<Vec<_>>();
    let texts = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page && char_count(text) > 0)
        .map(|text| normalized_bounds(text.bounds))
        .collect::<Vec<_>>();
    // 段の区切りの罫線の端が、段をまたいで延びる表の枠の罫線（回した座標の横の線）の手前で
    // 止まるか。枠に接する罫線は、その表の中の行の罫線。
    let stopped_by_border = |rule: &ParsedBounds| {
        let x = (rule.x0 + rule.x1) / 2.0;
        let borders = rules.iter().filter(|border| {
            border.y1 - border.y0 <= MAX_SEPARATOR_THICKNESS
                && border.x0 < x - CROSSING_PT
                && border.x1 > x + CROSSING_PT
        });
        let gaps = borders
            .clone()
            .flat_map(|border| [rule.y0, rule.y1].map(|end| (border, (border.y0 - end).abs())));
        gaps.clone().all(|(_, gap)| gap > TOUCH_PT)
            && gaps.into_iter().any(|(border, gap)| {
                border.x1 - border.x0 >= SEPARATOR_SPAN * width && gap <= REGION_SLACK_PT
            })
    };
    rules
        .iter()
        .filter(|rule| {
            let span = rule.y1 - rule.y0;
            rule.x1 - rule.x0 <= MAX_SEPARATOR_THICKNESS
                && (span >= REGION_RULE_SPAN * height
                    || (span >= BORDERED_REGION_RULE_SPAN * height && stopped_by_border(rule)))
                && span < SEPARATOR_SPAN * height
                && rule.x0 > 0.1 * width
                && rule.x0 < 0.9 * width
        })
        .find_map(|rule| {
            let x = (rule.x0 + rule.x1) / 2.0;
            let crosses =
                |bounds: &ParsedBounds| bounds.x0 < x - CROSSING_PT && bounds.x1 > x + CROSSING_PT;
            let tier_frame = framed
                .then(|| tier_frame::tier_frame(&rules, &texts, rule))
                .flatten();
            let crossed = rules.iter().any(|other| {
                other.y1 - other.y0 <= MAX_SEPARATOR_THICKNESS
                    && crosses(other)
                    && other.y0 > rule.y0
                    && other.y0 < rule.y1
                    && !tier_frame.is_some_and(|frame| frame.spans(other))
            });
            let mut region = FullHeightRegion {
                rule_x: x,
                rows: (rule.y0, rule.y1),
                first: false,
                frame: region_frame::spanning_frame(&rules, rule, width),
                tier_frame,
            };
            // 表の行の罫線は、同じ範囲に並ぶほかの罫線がある（段の区切りの罫線は 1 本だけ）。
            let parallel = rules.iter().any(|other| {
                other.x1 - other.x0 <= MAX_SEPARATOR_THICKNESS
                    && (other.x0 - rule.x0).abs() > CROSSING_PT
                    && (other.y0 - rule.y0).abs() <= CROSSING_PT
                    && (other.y1 - rule.y1).abs() <= CROSSING_PT
            });
            let (mut before, mut after) = (false, false);
            let (mut bottom, mut top) = (f32::INFINITY, f32::NEG_INFINITY);
            let mut sides = [0; 2];
            for text in &texts {
                if region.is_full_height(text) {
                    let center = (text.y0 + text.y1) / 2.0;
                    before |= center < rule.y0 - REGION_SLACK_PT;
                    after |= center > rule.y1 + REGION_SLACK_PT;
                    bottom = bottom.min(text.y0);
                    top = top.max(text.y1);
                    sides[usize::from((text.x0 + text.x1) / 2.0 < x)] += 1;
                } else if crosses(text) {
                    return None;
                }
            }
            // 表の見出しのような細い帯を全高の範囲にしない。
            let outside_width = if after {
                top - rule.y1
            } else {
                rule.y0 - bottom
            };
            (!crossed
                // 全高の範囲は片側だけ。先に読む側は、表の行の罫線でないこと（多くの表は右から
                // 始まり、罫線の行の上に表の続きの行がある）。
                && before != after
                && !(after && parallel && tier_frame.is_none())
                && outside_width >= MIN_REGION_WIDTH_PT
                // 段を囲む枠が区切りの罫線を裏付けるので、全高の範囲の字は両側に一つずつあればよい。
                && sides.into_iter().all(|count| {
                    count >= if tier_frame.is_some() { 1 } else { MIN_REGION_CROSSINGS }
                }))
            .then(|| {
                region.first = after;
                region
            })
        })
}

/// 段に分ける行（区切りの罫線の行の範囲）の図形を、その範囲の中に切り詰める。段をまたぐ表は
/// clip で切って描かれ、見えない罫線の先が全高の範囲まで伸びる（官報 0756）。段の行の図形は
/// 区切りの罫線の行の外に出ない。
fn clip_tier_graphics(parsed: &mut ParsedDocument, page: usize, region: &FullHeightRegion) {
    if let Some(frame) = region.tier_frame {
        tier_frame::split_heading_rules(parsed, page, region, frame);
    }
    for graphic in parsed
        .graphics
        .iter_mut()
        .filter(|graphic| graphic.page == page)
    {
        let bounds = normalized_bounds(graphic.bounds);
        if region.is_full_height(&bounds) {
            continue;
        }
        graphic.bounds = ParsedBounds {
            y0: bounds.y0.max(region.rows.0),
            y1: bounds.y1.min(region.rows.1),
            ..bounds
        };
    }
}

/// 全高の範囲の字・図形・塗り・画像を x 方向に `dx` だけ動かす。
fn move_full_height(parsed: &mut ParsedDocument, page: usize, region: &FullHeightRegion, dx: f32) {
    let moved = |bounds: &mut ParsedBounds| {
        if region.is_full_height(&normalized_bounds(*bounds)) {
            bounds.x0 += dx;
            bounds.x1 += dx;
        }
    };
    for text in parsed
        .text_elements
        .iter_mut()
        .filter(|text| text.page == page)
    {
        moved(&mut text.bounds);
    }
    for graphic in parsed
        .graphics
        .iter_mut()
        .filter(|graphic| graphic.page == page)
    {
        moved(&mut graphic.bounds);
    }
    for fill in parsed.fills.iter_mut().filter(|fill| fill.page == page) {
        moved(&mut fill.bounds);
    }
    for image in parsed
        .image_elements
        .iter_mut()
        .filter(|image| image.page == page)
    {
        moved(&mut image.bounds);
    }
}

/// [`move_full_height`] で段の外へ寄せた字・図形・塗り・画像を元の位置へ戻す。
///
/// 寄せたものは寄せた先の位置で分かる。全高の範囲かどうかを選び直すと、位置で全高の範囲と
/// 分かる表の枠（[`FullHeightRegion::is_full_height`]）が寄せた先では枠と重ならず、戻らない。
fn unpark_full_height(parsed: &mut ParsedDocument, page: usize) {
    let back = |bounds: &mut ParsedBounds| {
        if bounds.x0.min(bounds.x1) >= REGION_OFFSET_PT / 2.0 {
            bounds.x0 -= REGION_OFFSET_PT;
            bounds.x1 -= REGION_OFFSET_PT;
        }
    };
    for text in parsed
        .text_elements
        .iter_mut()
        .filter(|text| text.page == page)
    {
        back(&mut text.bounds);
    }
    for graphic in parsed
        .graphics
        .iter_mut()
        .filter(|graphic| graphic.page == page)
    {
        back(&mut graphic.bounds);
    }
    for fill in parsed.fills.iter_mut().filter(|fill| fill.page == page) {
        back(&mut fill.bounds);
    }
    for image in parsed
        .image_elements
        .iter_mut()
        .filter(|image| image.page == page)
    {
        back(&mut image.bounds);
    }
}

/// 小段の区切りの罫線の、原本の行の長さに対する最小の長さ。
const SUB_TIER_SEPARATOR_SPAN: f32 = 0.35;
/// 全高の範囲を見つける区切りの罫線の、段の高さに対する最小の長さ。
const REGION_RULE_SPAN: f32 = 0.45;
/// 段をまたぐ表の枠の罫線で止まる区切りの罫線の、段の高さに対する最小の長さ。
const BORDERED_REGION_RULE_SPAN: f32 = 0.35;
/// 罫線の端が、直交する罫線に接するとみる距離（pt）。
const TOUCH_PT: f32 = 1.0;
/// 全高の範囲とみる、罫線の位置の両側それぞれにある字の最小の数。
const MIN_REGION_CROSSINGS: usize = 3;
/// 表の見出しの列と区別するために必要な、罫線の外の本文の最小幅（pt）。
const MIN_REGION_WIDTH_PT: f32 = 50.0;
/// 行の範囲の外とみる余裕（pt）。
const REGION_SLACK_PT: f32 = 4.0;
/// 全高の範囲を、段の処理の間だけ寄せておく距離（pt）。
const REGION_OFFSET_PT: f32 = 10_000.0;

/// 横の範囲 `(x0, x1)` の中央が属する段（範囲の外なら最も近い段）。
fn nearest_tier(tiers: &[(f32, f32)], x0: f32, x1: f32) -> usize {
    let center = (x0 + x1) / 2.0;
    tiers
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let distance = |tier: &(f32, f32)| (tier.0 - center).max(center - tier.1).max(0.0);
            distance(a).total_cmp(&distance(b))
        })
        .map_or(0, |(index, _)| index)
}

/// 縦書きでないページの文字片から、縦中横に組む印を外す（印は縦書きの section でだけ使う）。
pub(super) fn unmark_horizontal_pages(parsed: &mut ParsedDocument) {
    let horizontal = parsed
        .pages
        .iter()
        .filter(|page| !is_vertical(page))
        .map(|page| page.page_number)
        .collect::<BTreeSet<_>>();
    for text in parsed
        .text_elements
        .iter_mut()
        .filter(|text| horizontal.contains(&text.page))
    {
        vertical_punctuation::unmark(&mut text.text);
    }
}

/// 段の中で上下に分けて組んだ短い段（小段）の行を、長い方の小段の行にそろえる。
///
/// 官報は段の一部を上下 2 つの小段に分けて組むことがある（罫線は無い）。回した座標では
/// 上の小段と下の小段の行が同じ行に並ぶが、行送りが違うと行が交互に並び、段の行の数が
/// 倍になって段からあふれる。上下の小段の行を読む順にそろえて同じ行にすると、行の組み
/// 立てで 1 行につながり、原本と同じく 1 つの行の上と下に組まれる。
fn align_sub_tier_rows(parsed: &mut ParsedDocument, page: usize, tiers: &[(f32, f32)]) {
    for (tier_index, &(start, end)) in tiers.iter().enumerate() {
        let height = end - start;
        let mut members = (0..parsed.text_elements.len())
            .filter(|&index| {
                let text = &parsed.text_elements[index];
                text.page == page
                    && char_count(text) > 0
                    && nearest_tier(tiers, text.bounds.x0, text.bounds.x1) == tier_index
            })
            .collect::<Vec<_>>();
        let mut candidates = members
            .iter()
            .map(|&index| parsed.text_elements[index].bounds.x1)
            .filter(|x| *x > start + 0.3 * height && *x < start + 0.7 * height)
            .collect::<Vec<_>>();
        candidates.sort_by(f32::total_cmp);
        candidates.dedup_by(|a, b| (*a - *b).abs() < 3.0);
        if candidates.is_empty() {
            continue;
        }
        #[cfg(test)]
        SUB_TIER_SORTS.with(|sorts| sorts.set(sorts.get() + 1));
        members.sort_by(|&a, &b| {
            sub_tier_row_center(parsed, b).total_cmp(&sub_tier_row_center(parsed, a))
        });
        let best = candidates
            .into_iter()
            .filter_map(|gap| sub_tier_rows(parsed, page, (start, end), &members, gap + 0.5))
            .max_by_key(|(left, right)| left.len() + right.len());
        let Some((left, right)) = best else {
            continue;
        };
        // 行の多い方の行の位置に、少ない方の行を読む順（回した座標の上から）にそろえる。
        let (anchor, moved) = if left.len() >= right.len() {
            (left, right)
        } else {
            (right, left)
        };
        for (row, target) in moved.iter().zip(&anchor) {
            for &index in &row.1 {
                let bounds = &mut parsed.text_elements[index].bounds;
                let shift = target.0 - row.0;
                bounds.y0 += shift;
                bounds.y1 += shift;
            }
        }
    }
}

/// 回した座標での文字片の中心の高さ。
fn sub_tier_row_center(parsed: &ParsedDocument, index: usize) -> f32 {
    let bounds = parsed.text_elements[index].bounds;
    (bounds.y0 + bounds.y1) / 2.0
}

/// 上から並んだ文字片を横の位置 `gap` で分けた、左右の小段の行。
///
/// `gap` を横切る文字片のある行の無い高さの範囲で、左右どちらにも [`MIN_SUB_TIER_ROWS`] 行以上
/// あり、行の位置がそろっていない（そろっていれば行の組み立てでつながる）範囲を探す。`gap` の
/// 右の字がどれも区切りの罫線の先にあれば、罫線の行の範囲の外の行は小段の行ではない。
fn sub_tier_rows(
    parsed: &ParsedDocument,
    page: usize,
    (start, end): (f32, f32),
    ordered: &[usize],
    gap: f32,
) -> Option<(Vec<(f32, Vec<usize>)>, Vec<(f32, Vec<usize>)>)> {
    let separators = sub_tier_separators(parsed, page);
    // `gap` の右の字がどれも罫線の先にある、区切りの罫線。
    let separator = separators.iter().find(|rule| {
        rule.x0 >= gap - 1.0
            && ordered.iter().all(|&index| {
                let bounds = parsed.text_elements[index].bounds;
                let y = (bounds.y0 + bounds.y1) / 2.0;
                bounds.x1 <= gap + 1.0
                    || y < rule.y0
                    || y > rule.y1
                    || bounds.x0 >= rule.x0 - CROSSING_PT
            })
    });
    let crossing = |bounds: &ParsedBounds| bounds.x0 < gap - 1.0 && bounds.x1 > gap + 1.0;
    let crossing_pieces = ordered
        .iter()
        .map(|&index| &parsed.text_elements[index])
        .filter(|text| crossing(&text.bounds))
        .collect::<Vec<_>>();
    // 1 行が「・」などで文字片に切れていると、区切りをまたぐのはその一部だけ（官報 0677）。
    // 離れた文字片（表の見出しの行。官報 0526）は、中心がほぼ同じ高さなら同じ行。たまたま
    // 近い高さのもう片方の小段の行は含めない（官報 0268）。
    let outside = |index: usize| {
        let text = &parsed.text_elements[index];
        let y = sub_tier_row_center(parsed, index);
        let em = text.font_size.max(1.0);
        crossing_pieces.iter().any(|piece| {
            let (a, b) = (&text.bounds, &piece.bounds);
            let offset = ((b.y0 + b.y1) / 2.0 - y).abs();
            let adjoining = a.x0 < b.x1 + em && a.x1 > b.x0 - em;
            offset <= if adjoining { 0.4 * em } else { 0.1 * em }
        }) || separator
            .is_some_and(|rule| y < rule.y0 - REGION_SLACK_PT || y > rule.y1 + REGION_SLACK_PT)
    };
    let mut best: Option<(Vec<(f32, Vec<usize>)>, Vec<(f32, Vec<usize>)>)> = None;
    for run in ordered.split(|&index| outside(index)) {
        let rows = |left: bool| {
            let mut rows: Vec<(f32, Vec<usize>)> = Vec::new();
            for &index in run {
                let text = &parsed.text_elements[index];
                if (text.bounds.x1 <= gap + 1.0) != left {
                    continue;
                }
                let y = sub_tier_row_center(parsed, index);
                match rows.last_mut() {
                    Some((row_y, row)) if (*row_y - y).abs() <= 0.4 * text.font_size.max(1.0) => {
                        row.push(index)
                    }
                    _ => rows.push((y, vec![index])),
                }
            }
            rows
        };
        let (left, right) = (rows(true), rows(false));
        if left.len() < MIN_SUB_TIER_ROWS || right.len() < MIN_SUB_TIER_ROWS {
            continue;
        }
        let size = parsed.text_elements[run[0]].font_size.max(1.0);
        let aligned = right
            .iter()
            .filter(|(y, _)| {
                left.iter()
                    .any(|(other, _)| (other - y).abs() <= 0.3 * size)
            })
            .count();
        // 行の位置の大半がそろい、ずれた行も少なければ、行の組み立てでつながる。半分の行が
        // そろっても、残りの行が交互に並べば段からあふれる。
        let shorter = right.len().min(left.len());
        // もう片方の行の無い空きに置いた行は、行の並びに割り込まない。割り込む行が少なければ、
        // 原本の位置のまま組める（官報 0785 の、制定文の後に並ぶ大臣の連名）。
        let interleaved = |rows: &[(f32, Vec<usize>)], others: &[(f32, Vec<usize>)]| {
            rows.iter()
                .filter(|(y, _)| {
                    let near = others
                        .iter()
                        .map(|(other, _)| (other - y).abs())
                        .fold(f32::INFINITY, f32::min);
                    near > 0.3 * size && near < size
                })
                .count()
        };
        // 動かすのは行の少ない方（[`align_sub_tier_rows`]）。
        let moved = if left.len() >= right.len() {
            interleaved(&right, &left)
        } else {
            interleaved(&left, &right)
        };
        if moved < MIN_INTERLEAVED_ROWS {
            continue;
        }
        if aligned * 2 >= shorter && shorter.saturating_sub(aligned) < MIN_SUB_TIER_ROWS {
            continue;
        }
        // 罫線の通る範囲（罫線の無い表、囲み）は小段にしない。小段の区切りの罫線は除く。
        let (top, bottom) = run
            .iter()
            .fold((f32::MIN, f32::MAX), |(top, bottom), &index| {
                let bounds = parsed.text_elements[index].bounds;
                (top.max(bounds.y1), bottom.min(bounds.y0))
            });
        if parsed
            .graphics
            .iter()
            .filter(|graphic| graphic.page == page)
            .map(|graphic| normalized_bounds(graphic.bounds))
            .filter(|b| !separators.contains(b))
            .any(|b| b.x1 > start + 1.0 && b.x0 < end - 1.0 && b.y1 > bottom && b.y0 < top)
        {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(l, r)| l.len() + r.len() < left.len() + right.len())
        {
            best = Some((left, right));
        }
    }
    best
}

/// 小段とみなす、左右それぞれの行の数の下限。
const MIN_SUB_TIER_ROWS: usize = 4;

/// 小段の行をそろえる、もう片方の行と交互に並ぶ（少ない方の）行の数の下限。
const MIN_INTERLEAVED_ROWS: usize = 2;

/// 縦書きのページを時計回りに 90 度回し、段を上から下へ積んだ座標にして、ページに縦書きの
/// 印と段の数を付ける。
///
/// 回した座標では原本の上下の段が左右に並ぶ。段ごとに 1 段の高さずつ下へずらして積むと、
/// 行の組み立て・表の推定は段をまたがず、上から下への読み順が段の順になる。横の位置は
/// 原本のまま（段の左端が Word の段の左端に当たる）。
/// 横に倒して刷った横長のページ（ページを回して見るページ）の、左の余白に縦に組んだ柱を、
/// ページの上端近くの横組みの 1 行の座標に移す（横書きのページの柱と同じく、本文の先頭の行に
/// なる）。
///
/// 柱は、左端近くのページの高さの大半にわたる縦罫線（罫線用フォントの字で描いた枠の左の辺
/// `glyph_frames` を含む）より左にある文字片で、どれも縦長の 1 列のものとする。移さないと、
/// 柱の字が左の段の本文に混ざり、段の高さを狂わせる。header にすると、上の余白の無いページでは
/// 本文が header の高さだけ下がり、ページからあふれる。
///
/// 戻り値は移す前の柱の位置。梱包のとき、この行の字を原本の位置のテキストボックスへ移す
/// （[`crate::landscape_head_boxes`]）。
pub(super) fn place_landscape_running_heads(
    parsed: &mut ParsedDocument,
    glyph_frames: &glyph_frames::GlyphFrameEdges,
) -> crate::landscape_head_boxes::RunningHeads {
    let mut heads = crate::landscape_head_boxes::RunningHeads::default();
    let pages = parsed
        .pages
        .iter()
        .filter(|page| !is_vertical(page) && matches!(page.rotation.rem_euclid(360), 90 | 270))
        .map(|page| (page.page_number, parsed_page_display_size_points(page)))
        .collect::<Vec<_>>();
    for (page, (width, height)) in pages {
        let Some(rule) = parsed
            .graphics
            .iter()
            .filter(|graphic| graphic.page == page)
            .map(|graphic| normalized_bounds(graphic.bounds))
            .filter(|bounds| {
                bounds.x1 - bounds.x0 <= MAX_SEPARATOR_THICKNESS
                    && bounds.y1 - bounds.y0 >= LANDSCAPE_HEAD_RULE_SPAN * height
                    && bounds.x1 <= RUNNING_HEAD_ZONE * width
            })
            .map(|bounds| bounds.x0)
            .chain(glyph_frames.get(&page).copied())
            .reduce(f32::min)
        else {
            continue;
        };
        let head = |text: &ParsedTextElement| {
            text.page == page
                && !text.text.trim().is_empty()
                && normalized_bounds(text.bounds).x1 <= rule + 1.0
        };
        let texts = parsed
            .text_elements
            .iter()
            .filter(|text| head(text))
            .collect::<Vec<_>>();
        let size = texts
            .iter()
            .map(|text| text.font_size)
            .fold(0.0f32, f32::max);
        let (left, right) =
            texts
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(left, right), text| {
                    let bounds = normalized_bounds(text.bounds);
                    (left.min(bounds.x0), right.max(bounds.x1))
                });
        // 柱は 1・2 字ずつの文字片（「号)」など）か、縦長の文字片。
        let sideways = texts.iter().all(|text| {
            let bounds = normalized_bounds(text.bounds);
            char_count(text) <= 2 || bounds.y1 - bounds.y0 >= ASPECT * (bounds.x1 - bounds.x0)
        });
        if texts.len() < 2 || !sideways || size <= 0.0 || right - left > 2.0 * size {
            continue;
        }
        heads.record(page, height, &texts);
        // 下から上へ読む列を、左から右へ読む行にする。行は本文のどの段・表（上端の外まで
        // 縦罫線の続く表など）よりも前の行にし、上端はページの上端の上に置く（後の処理は上端の
        // 上の行を柱とみる）。本文の上の余白に行全体が収まれば、行の残りはページの中に下ろす（行全体を
        // 上端の上に置くと、本文の前の空きが柱の行の高さだけ広がる。官報 1059）。
        let content_top = parsed
            .text_elements
            .iter()
            .filter(|text| text.page == page && !head(text) && char_count(text) > 0)
            .map(|text| normalized_bounds(text.bounds).y1)
            .chain(
                parsed
                    .graphics
                    .iter()
                    .filter(|graphic| graphic.page == page)
                    .map(|graphic| normalized_bounds(graphic.bounds).y1),
            )
            .fold(f32::NEG_INFINITY, f32::max);
        // 字の上端は列の横の位置の差だけずれる。どの字の上端もページの上端の上に出す。
        let spread = texts
            .iter()
            .map(|text| normalized_bounds(text.bounds).x0 - left)
            .fold(0.0f32, f32::max);
        // 本文の前に柱の行と 1 行分の空きが残るときだけ下ろす（上端の印などに近づけない）。
        let line_top = if content_top + 2.0 * size + spread <= height {
            height + HEAD_ABOVE_PAGE_PT + spread
        } else {
            height + size
        };
        for text in parsed.text_elements.iter_mut().filter(|text| head(text)) {
            let bounds = normalized_bounds(text.bounds);
            let top = line_top - (bounds.x0 - left);
            text.bounds = ParsedBounds {
                x0: bounds.y0,
                y0: top - text.font_size,
                x1: bounds.y1,
                y1: top,
            };
            text.baseline_y = None;
        }
    }
    heads
}

/// 横長のページの柱の縦罫線とみなす、ページの高さに対する長さの割合。
const LANDSCAPE_HEAD_RULE_SPAN: f32 = 0.6;
/// 横長のページの柱の行の上端を、ページの上端より上に出す高さ（pt）。
const HEAD_ABOVE_PAGE_PT: f32 = 0.5;

/// 横書き表を原本座標で確保し、残る縦書き本文を横向きの解析座標へ回す。
pub(super) fn rotate(
    parsed: &mut ParsedDocument,
    spacing: Option<&SourceCharacterSpacing>,
) -> Restored {
    let mut mixed = BTreeMap::new();
    let mut tier_closures = BTreeMap::new();
    let mut tier_closings = BTreeMap::new();
    let mut gap_table_tiers = BTreeSet::new();
    let mut full_height_regions = BTreeMap::new();
    let pages = parsed
        .pages
        .iter()
        .filter(|page| !is_vertical(page))
        .filter_map(|page| {
            let size = parsed_page_display_size_points(page);
            let counts = writing_counts(parsed, page.page_number, |_| true);
            let (vertical, horizontal) = counts;
            if vertical < MIN_VERTICAL_CHARS || vertical <= 2 * horizontal {
                spacing?;
                let rule = vertical_mixed_layout::source_divider(parsed, page, size, counts)?;
                mixed.insert(page.page_number, rotate_bounds(rule, size.1));
            }
            Some((page.page_number, size))
        })
        .collect::<Vec<_>>();
    let drawings = spacing
        .map(|spacing| {
            upright_table_frames::extract(parsed, &pages, spacing, &mixed.keys().copied().collect())
        })
        .unwrap_or_default();
    for (page, (display_width, display_height)) in pages {
        if mixed.contains_key(&page) && !drawings.contains_key(&page) {
            mixed.remove(&page);
            continue;
        }
        take_running_head(parsed, page, (display_width, display_height));
        take_captions(parsed, page);
        // 横書きの囲み（決算公告の枠など）は回さずに、回した座標の同じ範囲へ戻す。
        let upright = vertical_blocks::upright_boxes(parsed, page);
        vertical_blocks::hide_upright(parsed, page, &upright);
        for text in parsed
            .text_elements
            .iter_mut()
            .filter(|text| text.page == page)
        {
            text.bounds = rotate_bounds(text.bounds, display_height);
            text.baseline_y = None;
        }
        for graphic in parsed
            .graphics
            .iter_mut()
            .filter(|graphic| graphic.page == page)
        {
            graphic.bounds = rotate_bounds(graphic.bounds, display_height);
        }
        for fill in parsed.fills.iter_mut().filter(|fill| fill.page == page) {
            fill.bounds = rotate_bounds(fill.bounds, display_height);
        }
        for image in parsed
            .image_elements
            .iter_mut()
            .filter(|image| image.page == page)
        {
            image.bounds = rotate_bounds(image.bounds, display_height);
        }
        // 段は字形の外接矩形で分け（字の枠に戻すと段の間の空きを埋めてしまう）、
        // 行の文字片はその段の中だけでつなぐ。
        let (mut tiers, split_tables) = detect_tiers(parsed, page, display_height, display_width);
        if split_tables {
            gap_table_tiers.insert(page);
        }
        // 段の区切りの罫線がページの一部の行にだけ引かれ、その外の行が段にまたがって組まれた
        // ページ（官報 0410）は、区切りの罫線の行だけを段に分け、外の行は段の後の全高の範囲に組む。
        let region = (tiers.len() == 1)
            .then(|| {
                full_height_region(parsed, page, display_height, display_width, false).or_else(
                    || {
                        gap_region(parsed, page, display_height, display_width).map(|gap| {
                            full_height_region(parsed, page, display_height, display_width, true)
                                .filter(|framed| tier_frame::cut_by(framed, &gap))
                                .unwrap_or(gap)
                        })
                    },
                )
            })
            .flatten();
        let region_tiers = region.map(|region| {
            let side = |left: bool| {
                parsed
                    .text_elements
                    .iter()
                    .filter(|text| text.page == page && char_count(text) > 0)
                    .map(|text| normalized_bounds(text.bounds))
                    .filter(|bounds| !region.is_full_height(bounds))
                    .filter(|bounds| ((bounds.x0 + bounds.x1) / 2.0 < region.rule_x) == left)
                    .fold((f32::INFINITY, f32::NEG_INFINITY), |(x0, x1), bounds| {
                        (x0.min(bounds.x0), x1.max(bounds.x1))
                    })
            };
            vec![side(true), side(false)]
        });
        // 区切りの罫線の行の両側に字がなければ（表や図だけの行）、段に分けない。
        let (region, region_tiers) = match region_tiers {
            Some(split) if split.iter().all(|(x0, x1)| x0.is_finite() && x1 > x0) => {
                (region, Some(split))
            }
            _ => (None, None),
        };
        if let (Some(region), Some(split)) = (region, &region_tiers) {
            full_height_regions.insert(page, region);
            clip_tier_graphics(parsed, page, &region);
            // 全高の範囲の字・図形を段の外へ一時的に寄せ、行の文字片を段の中だけでつなぐ処理に、
            // 別の段として渡す。
            move_full_height(parsed, page, &region, REGION_OFFSET_PT);
            let (x0, x1) = tiers.first().copied().unwrap_or((0.0, display_height));
            tiers = split.clone();
            tiers.push((x0 + REGION_OFFSET_PT, x1 + REGION_OFFSET_PT));
        }
        let pitches = Pitches::measure(parsed, page);
        // 段の一部の行を上下に分けた小段は、別の公告なので別々に行を組む（官報 0152・0288）。
        let sub_tiers = vertical_sub_tiers::find(parsed, page, &tiers);
        let mut row_tiers = tiers.clone();
        vertical_sub_tiers::park(parsed, page, &sub_tiers, &mut row_tiers);
        collapse_horizontal_runs(parsed, page, &row_tiers);
        align_sub_tier_rows(parsed, page, &row_tiers);
        vertical_box_quotes::center_on_boxes(parsed, page);
        join_line_fragments(parsed, page, &row_tiers, &pitches);
        pad_row_gaps(parsed, page, &row_tiers, &pitches);
        vertical_sub_tiers::unpark(parsed, page);
        vertical_blocks::restore_upright(parsed, page, &upright, |bounds| {
            rotate_bounds(bounds, display_height)
        });
        if region.is_some() {
            unpark_full_height(parsed, page);
        }
        let count = tiers.len().max(1);
        let split_tiers = region_tiers.clone();
        let shift = |bounds: &mut ParsedBounds| {
            // 全高の範囲は、区切りの罫線の行の段の後に置く。
            if let (Some(region), Some(split)) = (region, &split_tiers) {
                // 回した座標は上が大きいので、大きく下げた段ほど先に読む。全高の範囲は最後。
                let full = region.is_full_height(&normalized_bounds(*bounds));
                let dy = if region.first {
                    // 全高の範囲を先に読む。続く段は、その上端を帯の上端にそろえる。
                    if full {
                        display_width * split.len() as f32
                    } else {
                        let tier = nearest_tier(split, bounds.x0, bounds.x1);
                        display_width * (split.len() - 1 - tier.min(split.len() - 1)) as f32
                            + region.leading_gap(display_width)
                    }
                } else if full {
                    // 全高の範囲は段の後に続けて組むので、その上端を帯の上端にそろえ、前に空きを残さない。
                    display_width - region.rows.0
                } else {
                    let tier = nearest_tier(split, bounds.x0, bounds.x1);
                    display_width * (split.len() - tier.min(split.len() - 1)) as f32
                };
                bounds.y0 += dy;
                bounds.y1 += dy;
                return;
            }
            let tier = nearest_tier(&tiers, bounds.x0, bounds.x1);
            let dy = display_width * (count - 1 - tier.min(count - 1)) as f32;
            bounds.y0 += dy;
            bounds.y1 += dy;
        };
        for text in parsed
            .text_elements
            .iter_mut()
            .filter(|text| text.page == page)
        {
            shift(&mut text.bounds);
        }
        for graphic in parsed
            .graphics
            .iter_mut()
            .filter(|graphic| graphic.page == page)
        {
            shift(&mut graphic.bounds);
        }
        for fill in parsed.fills.iter_mut().filter(|fill| fill.page == page) {
            shift(&mut fill.bounds);
        }
        for image in parsed
            .image_elements
            .iter_mut()
            .filter(|image| image.page == page)
        {
            // 浮かせた図は段の番号から原本の位置へ戻す（[`floating_picture`]）。全高の範囲の図は
            // 最後の段（帯の下げ幅 0）とみなされるので、上端をそろえる下げ幅を足さない。
            if let Some(region) = region {
                let full = region.is_full_height(&normalized_bounds(image.bounds));
                if !region.first && full {
                    continue;
                }
                shift(&mut image.bounds);
                // 段の番号の下げ幅だけにする（帯の上端へ寄せた分を戻す）。
                if region.first && !full {
                    image.bounds.y0 -= region.leading_gap(display_width);
                    image.bounds.y1 -= region.leading_gap(display_width);
                }
                continue;
            }
            shift(&mut image.bounds);
        }
        if let (
            Some(
                region @ FullHeightRegion {
                    tier_frame: Some(_),
                    ..
                },
            ),
            Some(split),
        ) = (region, &split_tiers)
        {
            tier_frame::copy_separator(parsed, page, &region, split, display_width);
        }
        let drawn = parsed.graphics.len();
        let moved_closures = close_cut_tables(parsed, page, display_width, count);
        let closings = parsed.graphics[drawn..]
            .iter()
            .map(|graphic| graphic.bounds)
            .collect::<Vec<_>>();
        if !closings.is_empty() {
            tier_closings.insert(page, closings);
        }
        if !moved_closures.is_empty() {
            tier_closures.insert(page, moved_closures);
        }
        if let Some(parsed_page) = parsed
            .pages
            .iter_mut()
            .find(|parsed_page| parsed_page.page_number == page)
        {
            parsed_page.width = display_height;
            parsed_page.height = display_width * count as f32;
            parsed_page.rotation = MARK + 360 * i32::try_from(count).unwrap_or(1);
        }
    }
    Restored {
        drawings,
        mixed,
        tier_closures,
        tier_closings,
        gap_table_tiers,
        full_height_regions,
    }
}

/// 回転前の向きを保つ図形と、縦書きの本文を分ける原本罫線。
#[derive(Default)]
pub(super) struct Restored {
    /// 編集できる横書き表などの図形。
    pub(super) drawings: source_chart_package::Drawings,
    /// 罫線の回転後の位置（混在した本文と横書き表を復元したページだけ）。
    pub(super) mixed: BTreeMap<usize, ParsedBounds>,
    /// 縦書きの段の端から内側へ移した閉じ罫線。推定表の原本境界と照合する。
    tier_closures: BTreeMap<usize, Vec<TierClosure>>,
    /// 段の切り口で切れた表を閉じるために補った、原本に無い閉じ罫線（回した座標）。
    tier_closings: BTreeMap<usize, Vec<ParsedBounds>>,
    /// 罫線の無い段間の空きで、表の段を分けたページ。
    pub(super) gap_table_tiers: BTreeSet<usize>,
    /// 段と全高の範囲が一枚の用紙に並ぶページと、その原本境界。
    pub(super) full_height_regions: BTreeMap<usize, FullHeightRegion>,
}

/// 段の端で切れた原本罫線と、表を閉じるために移動した罫線。
struct TierClosure {
    /// 回した座標で補った閉じ罫線の範囲。
    bounds: ParsedBounds,
    /// 罫線を移動する前の切り口の位置。
    cut: f32,
}

impl Restored {
    /// 閉じ罫線が表の幅全体を横切るセル群だけに、行末の句読点の再折り返しを防ぐ。
    pub(super) fn mark_tier_closed_cells(&self, tables: &mut [PositionedTable]) {
        for table in tables {
            let Some(rules) = self.tier_closures.get(&table.page) else {
                continue;
            };
            let bounds = normalized_bounds(positioned_table_layout_bounds(table));
            let matches = |from: f32, to: f32| (from - to).abs() <= TIER_CUT_TOLERANCE_PT;
            for rule in rules.iter().filter(|rule| {
                matches(rule.bounds.x0, bounds.x0)
                    && matches(rule.bounds.x1, bounds.x1)
                    && (bounds.y0 - TIER_CUT_TOLERANCE_PT..=bounds.y1 + TIER_CUT_TOLERANCE_PT)
                        .contains(&rule.bounds.y0)
            }) {
                if matches(rule.bounds.y0, bounds.y0) && rule.cut < bounds.y0 {
                    table.tier_cut_edges[0] =
                        Some(table.tier_cut_edges[0].map_or(rule.cut, |edge| edge.min(rule.cut)));
                } else if matches(rule.bounds.y0, bounds.y1) && rule.cut > bounds.y1 {
                    table.tier_cut_edges[1] =
                        Some(table.tier_cut_edges[1].map_or(rule.cut, |edge| edge.max(rule.cut)));
                }
                for cell in table.native_cells.iter_mut().flatten().flatten() {
                    cell.closes_at_tier_edge = true;
                }
            }
            self.mark_tier_closed_cells(&mut table.nested_tables);
        }
    }

    /// 段の切り口で切れた表を閉じるために補った閉じ罫線を、表を推定した後の図形から外す。
    ///
    /// 閉じ罫線は原本に無く、切り口の手前の字の端や、字と段の端の中ほどに置くので、字のすぐ下に
    /// 来る。残すと、表の外の本文の行がその線を下線とみなす（官報 1323 の 37 ページ）。
    pub(super) fn release_tier_closures(&self, parsed: &mut ParsedDocument) {
        parsed.graphics.retain(|graphic| {
            !self
                .tier_closings
                .get(&graphic.page)
                .is_some_and(|closings| {
                    let bounds = normalized_bounds(graphic.bounds);
                    closings.iter().any(|closing| {
                        [
                            bounds.x0 - closing.x0,
                            bounds.y0 - closing.y0,
                            bounds.x1 - closing.x1,
                            bounds.y1 - closing.y1,
                        ]
                        .iter()
                        .all(|gap| gap.abs() <= SNAPPED_PT)
                    })
                })
        });
    }

    /// 段を囲む枠（[`tier_frame::tier_frame`]）の表の、原本で開いた辺の罫線を引かない。
    pub(super) fn open_tier_frame_sides(&self, tables: &mut [PositionedTable]) {
        for (page, region) in &self.full_height_regions {
            let start = tables.partition_point(|table| table.page < *page);
            let end = tables.partition_point(|table| table.page <= *page);
            tier_frame::open_sides(region, &mut tables[start..end]);
        }
    }

    /// 縦書きのページの表のセルに印を付ける（約物を詰めて組んだ行を字間で原本の長さに収める）。
    pub(super) fn mark_vertical_cells(parsed: &ParsedDocument, tables: &mut [PositionedTable]) {
        for table in tables {
            if parsed
                .pages
                .iter()
                .any(|page| page.page_number == table.page && is_vertical(page))
            {
                for cell in table.native_cells.iter_mut().flatten().flatten() {
                    cell.on_vertical_page = true;
                }
            }
            Self::mark_vertical_cells(parsed, &mut table.nested_tables);
        }
    }

    /// 横書きの図形を復元したページがあるか確認する。
    pub(super) fn is_empty(&self) -> bool {
        self.drawings.is_empty()
    }
}

/// 縦罫線とみなす太さの上限（pt）。
const THIN_RULE_PT: f32 = 1.0;

/// 表を推定する前に整数の座標へ丸めた罫線を、丸める前の閉じ罫線と同じとみなす距離（pt）。
const SNAPPED_PT: f32 = 0.5;

/// 段の境で終わる罫線とみなす距離（pt）。
const TIER_CUT_TOLERANCE_PT: f32 = 1.5;

/// 段の高さに対するこの割合以上の縦罫線は、表ではなくページの枠とみなす。
const FRAME_RULE_TIER_RATIO: f32 = 0.85;

/// 段の境やページの下端で切れた表（新旧対照表など）の切り口に、表の幅の罫線を引いて閉じる。
///
/// 原本で段やページをまたぐ表は、切れた側の罫線が無いまま終わる。同じ表の縦罫線（その間を
/// 渡る横罫線でつながるもの）が 2 本以上同じ高さで終わり、そこに横罫線が無く、表の幅の中で
/// それより先（段の中）に字が無いときは、その高さで閉じる（閉じないと罫線の表として扱えず、
/// 左右の欄の行が 1 行に混ざる）。段の高さのほとんどにわたる罫線（ページの枠）は扱わない。
fn close_cut_tables(
    parsed: &mut ParsedDocument,
    page: usize,
    tier_height: f32,
    count: usize,
) -> Vec<TierClosure> {
    let rules = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page && !graphic.dashed)
        .map(|graphic| (normalized_bounds(graphic.bounds), graphic.stroke_width))
        .collect::<Vec<_>>();
    let horizontal = |bounds: &ParsedBounds| bounds.y1 - bounds.y0 <= 0.5;
    let tier_range = |y: f32| {
        let tier = ((y / tier_height).floor().max(0.0) as usize).min(count.max(1) - 1);
        (tier as f32 * tier_height, (tier + 1) as f32 * tier_height)
    };
    let verticals = rules
        .iter()
        .filter(|(bounds, _)| {
            let length = bounds.y1 - bounds.y0;
            // ページの枠は用紙の端（段の端）まで届かない。届く長い線は、前後のページへ続く表の罫線。
            let (tier_low, tier_high) = tier_range((bounds.y0 + bounds.y1) / 2.0);
            let at_tier_edge = bounds.y0 <= tier_low + TIER_CUT_TOLERANCE_PT
                || bounds.y1 >= tier_high - TIER_CUT_TOLERANCE_PT;
            bounds.x1 - bounds.x0 <= 0.5
                && length > TIER_CUT_TOLERANCE_PT
                && (length < FRAME_RULE_TIER_RATIO * tier_height || at_tier_edge)
        })
        .collect::<Vec<_>>();
    // 字の範囲（行の上端・下端は、字形より広い字の大きさの枠でも測る）。
    let texts = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page && char_count(text) > 0)
        .map(|text| {
            let bounds = normalized_bounds(text.bounds);
            let size = text.font_size.max(0.0);
            ParsedBounds {
                y0: bounds.y0.min(bounds.y1 - size),
                y1: bounds.y1.max(bounds.y0 + size),
                ..bounds
            }
        })
        .collect::<Vec<_>>();
    // 各段の中での、ページの字の段の頭の側の端（段の端からの位置）。
    let page_text_end = texts
        .iter()
        .map(|text| text.y1 - tier_range((text.y0 + text.y1) / 2.0).0)
        .fold(f32::NEG_INFINITY, f32::max);
    let mut cuts = verticals
        .iter()
        .flat_map(|(bounds, _)| [(bounds.y0, true), (bounds.y1, false)])
        .collect::<Vec<_>>();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    cuts.dedup_by(|a, b| a.1 == b.1 && (a.0 - b.0).abs() <= TIER_CUT_TOLERANCE_PT);
    let mut closings = Vec::<ParsedGraphicElement>::new();
    // 閉じた所で切る列の罫線（位置、切り口、閉じた所）。
    let mut trims = Vec::<(f32, f32, f32)>::new();
    let mut moved_closures = Vec::new();
    // 各罫線を同じ位置の切れ端とつないだ範囲は、切り口や隣の罫線が変わっても同じ。
    let chains = (0..verticals.len())
        .map(|_| std::cell::OnceCell::new())
        .collect::<Vec<_>>();
    let chain = |index: usize| {
        *chains[index].get_or_init(|| {
            let rule = &verticals[index].0;
            let (mut low, mut high) = (rule.y0, rule.y1);
            loop {
                let mut grown = false;
                for (other, _) in &rules {
                    if other.x1 - other.x0 > 0.5 || (other.x0 - rule.x0).abs() > 0.5 {
                        continue;
                    }
                    if other.y0 < low - 0.1 && other.y1 >= low - TIER_CUT_TOLERANCE_PT {
                        low = other.y0;
                        grown = true;
                    }
                    if other.y1 > high + 0.1 && other.y0 <= high + TIER_CUT_TOLERANCE_PT {
                        high = other.y1;
                        grown = true;
                    }
                }
                if !grown {
                    break (low, high);
                }
            }
        })
    };
    for (cut, bottom) in cuts {
        let (tier_low, tier_high) = tier_range(if bottom { cut + 0.5 } else { cut - 0.5 });
        let mut ends = verticals
            .iter()
            .enumerate()
            .filter_map(|(index, (bounds, _))| {
                ((if bottom { bounds.y0 } else { bounds.y1 } - cut).abs() <= TIER_CUT_TOLERANCE_PT)
                    .then_some(index)
            })
            .collect::<Vec<_>>();
        ends.sort_by(|&a, &b| verticals[a].0.x0.total_cmp(&verticals[b].0.x0));
        // 横罫線でつながらなくても、同じ範囲に並ぶ 3 本以上の罫線が切り口で終わり（切れ端の継ぎ目
        // ではない）、その一方の端が段の端（用紙の端）にあるときは、両端の開いた表の行の罫線とみる
        // （前後のページへ続く新旧対照表の、行罫線だけの続き）。
        let parallel = |a, b| {
            let (a_low, a_high) = chain(a);
            let (b_low, b_high) = chain(b);
            let at_cut = (if bottom { a_low } else { a_high } - cut).abs() <= TIER_CUT_TOLERANCE_PT;
            let at_tier_edge = a_low <= tier_low + TIER_CUT_TOLERANCE_PT
                || a_high >= tier_high - TIER_CUT_TOLERANCE_PT;
            at_cut
                && at_tier_edge
                && (a_low - b_low).abs() <= TIER_CUT_TOLERANCE_PT
                && (a_high - b_high).abs() <= TIER_CUT_TOLERANCE_PT
        };
        let mut groups: Vec<(Vec<usize>, bool)> = Vec::new();
        for end in ends {
            let last = groups.last().and_then(|(group, _)| group.last()).copied();
            // 横罫線が両方の縦罫線を結ぶ場合は、切れ端をつなぎ直す必要がない。
            let joined = last.is_some_and(|last| {
                let a = &verticals[last].0;
                let b = &verticals[end].0;
                let (low, high) = (
                    a.y0.max(b.y0) - TIER_CUT_TOLERANCE_PT,
                    a.y1.min(b.y1) + TIER_CUT_TOLERANCE_PT,
                );
                rules.iter().any(|(bounds, _)| {
                    horizontal(bounds)
                        && bounds.y0 >= low
                        && bounds.y0 <= high
                        && bounds.x0 <= a.x0 + TIER_CUT_TOLERANCE_PT
                        && bounds.x1 >= b.x0 - TIER_CUT_TOLERANCE_PT
                })
            });
            match groups.last_mut() {
                Some((group, ruled)) if joined || last.is_some_and(|last| parallel(last, end)) => {
                    group.push(end);
                    *ruled |= joined;
                }
                _ => groups.push((vec![end], false)),
            }
        }
        for group in groups
            .into_iter()
            .filter(|(group, ruled)| group.len() >= if *ruled { 2 } else { 3 })
            .map(|(group, _)| group)
        {
            let x0 = verticals[group[0]].0.x0;
            let x1 = verticals[group[group.len() - 1]].0.x1;
            let closed = rules
                .iter()
                .map(|(bounds, _)| bounds)
                .chain(closings.iter().map(|closing| &closing.bounds))
                .any(|bounds| {
                    horizontal(bounds)
                        && (bounds.y0 - cut).abs() <= TIER_CUT_TOLERANCE_PT
                        && bounds.x0 <= x0 + TIER_CUT_TOLERANCE_PT
                        && bounds.x1 >= x1 - TIER_CUT_TOLERANCE_PT
                });
            // 表の幅の中で切り口より先（同じ段の中）に字があれば、切れた表ではない。
            let beyond = texts.iter().any(|text| {
                let x = (text.x0 + text.x1) / 2.0;
                let y = (text.y0 + text.y1) / 2.0;
                x > x0
                    && x < x1
                    && if bottom {
                        y < cut && y > tier_low
                    } else {
                        y > cut && y < tier_high
                    }
            });
            if !closed && !beyond {
                // 切り口の手前の行の字形が罫線の端より先へ出るときは、字の端で閉じる。
                let edge = texts
                    .iter()
                    .filter(|text| {
                        let x = (text.x0 + text.x1) / 2.0;
                        x > x0 && x < x1
                    })
                    .map(|text| if bottom { text.y0 } else { text.y1 })
                    .filter(|y| if bottom { *y < cut } else { *y > cut })
                    .fold(
                        cut,
                        |edge, y| if bottom { edge.min(y) } else { edge.max(y) },
                    );
                // 用紙の端（回した座標では段の端）で切れた表（次の段へ続く新旧対照表）は、段の端で
                // 閉じると前の行と合わせて段にぎりぎり入らないことがあるので、切り口に最も近い字との
                // 中ほどで閉じる（字の際で閉じると、原本より多く折り返す欄の字が隠れる）。
                let off_page = if bottom {
                    cut <= tier_low + TIER_CUT_TOLERANCE_PT
                } else {
                    cut >= tier_high - TIER_CUT_TOLERANCE_PT
                };
                let edge = if off_page {
                    texts
                        .iter()
                        .filter(|text| {
                            let x = (text.x0 + text.x1) / 2.0;
                            let y = (text.y0 + text.y1) / 2.0;
                            x > x0 && x < x1 && y > tier_low && y < tier_high
                        })
                        .map(|text| if bottom { text.y0 } else { text.y1 })
                        .reduce(if bottom { f32::min } else { f32::max })
                        .map_or(edge, |y| {
                            // 段の頭の側は、ページのどの段の字よりも用紙の端の側へは出さない（出すと
                            // section の余白が狭まり、その分の空きが最初の段の頭に足されて段から
                            // あふれる）。
                            let midway = (y + cut) / 2.0;
                            if bottom {
                                midway
                            } else {
                                midway.min(tier_low + page_text_end)
                            }
                        })
                } else {
                    edge
                };
                // 表の格子は整数の座標に丸めるので、字の外へ丸める。
                let edge = if edge == cut {
                    cut
                } else if bottom {
                    edge.floor()
                } else {
                    edge.ceil()
                };
                let bounds = ParsedBounds {
                    x0,
                    y0: edge,
                    x1,
                    y1: edge,
                };
                if off_page && edge != cut {
                    moved_closures.push(TierClosure { bounds, cut });
                    // 段の端で切れた表は、列の罫線も閉じた所で切る（段の端まで残すと、閉じた所から
                    // 段の端までが空の行になり、表が原本どおり段いっぱいを占めて段からあふれる）。
                    trims.extend(group.iter().map(|&rule| (verticals[rule].0.x0, cut, edge)));
                }
                closings.push(ParsedGraphicElement {
                    page,
                    bounds,
                    stroke_width: group
                        .iter()
                        .map(|&rule| verticals[rule].1)
                        .fold(0.0, f32::max),
                    dashed: false,
                });
            }
        }
    }
    for graphic in parsed
        .graphics
        .iter_mut()
        .filter(|graphic| graphic.page == page && !graphic.dashed)
    {
        let mut bounds = normalized_bounds(graphic.bounds);
        if bounds.x1 - bounds.x0 > 0.5 {
            continue;
        }
        for &(x, cut, edge) in &trims {
            if (bounds.x0 - x).abs() > 0.5 {
                continue;
            }
            if (bounds.y0 - cut).abs() <= TIER_CUT_TOLERANCE_PT && edge < bounds.y1 {
                bounds.y0 = edge;
            } else if (bounds.y1 - cut).abs() <= TIER_CUT_TOLERANCE_PT && edge > bounds.y0 {
                bounds.y1 = edge;
            }
        }
        graphic.bounds = bounds;
    }
    parsed.graphics.extend(closings);
    moved_closures
}

/// 段の字面からこの距離までは、段の原点を示す罫線として扱う（pt）。
const TIER_GRAPHIC_SLACK_PT: f32 = 20.0;

/// 縦書きのページの section の段の範囲と、すべての段の境に引いた区切りの罫線。
pub(crate) fn section_tiers(
    parsed: &ParsedDocument,
    page: &ParsedPage,
) -> tier_rules::SectionTiers {
    let text_tiers = text_tiers(parsed, page);
    let rules = tier_rules::boundary_rules(parsed, page, &text_tiers);
    let spans = spans_from(parsed, page, text_tiers);
    tier_rules::SectionTiers {
        rules: tier_rules::place(&spans, rules),
        spans,
    }
}

/// 縦書きのページの段ごとの字の左右の範囲（回した座標、pt。字の無い段は無限大の空の範囲）。
pub(crate) fn text_tiers(parsed: &ParsedDocument, page: &ParsedPage) -> Vec<(f32, f32)> {
    let mut tiers = vec![(f32::INFINITY, f32::NEG_INFINITY); tier_count(page)];
    for text in parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page.page_number && char_count(text) > 0)
    {
        let bounds = normalized_bounds(text.bounds);
        if !(bounds.x0.is_finite() && bounds.x1.is_finite()) {
            continue;
        }
        let tier = &mut tiers[tier_of(page, (bounds.y0 + bounds.y1) / 2.0)];
        tier.0 = tier.0.min(bounds.x0);
        tier.1 = tier.1.max(bounds.x1);
    }
    tiers
}

/// 縦書きのページの段の左右の範囲（回した座標、pt）。段に積んだ高さから求める。
pub(crate) fn tiers(parsed: &ParsedDocument, page: &ParsedPage) -> Vec<(f32, f32)> {
    section_tiers(parsed, page).spans
}

/// 段ごとの字の範囲 `text_tiers` を、段の中の罫線・塗りで広げた段の範囲。
fn spans_from(
    parsed: &ParsedDocument,
    page: &ParsedPage,
    text_tiers: Vec<(f32, f32)>,
) -> Vec<(f32, f32)> {
    let wide = 0.6 * page.width;
    // 段をまたぐ表の罫線が下の段の高さに入ると、下の段の始まりが上の段の中まで戻り、上の段の
    // 幅がほとんど無くなる（上の段の字がほとんど表示されない）。そうした罫線では段を広げない。
    let mut tiers = text_tiers.clone();
    let mut include = |bounds: ParsedBounds| {
        let bounds = normalized_bounds(bounds);
        if !(bounds.x0.is_finite() && bounds.x1.is_finite()) {
            return;
        }
        let index = tier_of(page, (bounds.y0 + bounds.y1) / 2.0);
        // 前の段の字の範囲の中から始まる罫線は、前の段にかかる（段をまたぐ表の罫線）。
        if index > 0
            && text_tiers[index - 1].1.is_finite()
            && text_tiers[index].0.is_finite()
            && bounds.x0 < text_tiers[index - 1].1 - TIER_GRAPHIC_SLACK_PT
            && bounds.x0 < text_tiers[index].0 - TIER_GRAPHIC_SLACK_PT
        {
            return;
        }
        let tier = &mut tiers[index];
        tier.0 = tier.0.min(bounds.x0);
        tier.1 = tier.1.max(bounds.x1);
    };
    for bounds in parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page.page_number)
        .map(|graphic| graphic.bounds)
        .chain(
            parsed
                .fills
                .iter()
                .filter(|fill| fill.page == page.page_number)
                .map(|fill| fill.bounds),
        )
        .filter(|bounds| (bounds.x1 - bounds.x0).abs() < wide)
    {
        include(bounds);
    }
    tiers
}

/// 回した座標の用紙寸法・余白（twips）を、原本の向きの縦書きの section の寸法・余白にする。
///
/// 回した座標の左は原本の上、上は原本の右、右は原本の下、下は原本の左に当たる。積んだ段の
/// 高さは 1 段分に戻す。
pub(crate) fn physical_layout(
    page: &ParsedPage,
    (width, height): (u32, u32),
    margin: PageMargin,
) -> ((u32, u32), PageMargin) {
    let count = u32::try_from(tier_count(page)).unwrap_or(1).max(1);
    let physical = PageMargin::new()
        .top(margin.left)
        .right(margin.top)
        .bottom(margin.right)
        .left(margin.bottom)
        .header(margin.header)
        .footer(margin.footer)
        .gutter(margin.gutter);
    ((height / count, width), physical)
}

/// 縦書きのページの画像を、原本の向きの用紙の位置に浮かせた図にする（行の送りを使わない）。
///
/// 回した座標の画像の範囲を、段に積む前の原本の位置（左上原点）に戻す。
pub(crate) fn floating_picture(
    mut image: ParsedImageElement,
    page: &ParsedPage,
    in_header: bool,
) -> Option<Pic> {
    let bounds = normalized_bounds(image.bounds);
    let band = band_height(page);
    let tier = tier_of(page, (bounds.y0 + bounds.y1) / 2.0);
    let shift = band * (tier_count(page) - 1 - tier) as f32;
    // 回した座標の y は原本の x、x は原本の上端からの距離。
    let (left, top) = (bounds.y0 - shift, bounds.x0);
    let (width, height) = (bounds.y1 - bounds.y0, bounds.x1 - bounds.x0);
    let mark = if in_header
        && image.first_page_paint
        && width >= PAGE_BACKGROUND_RATIO * band
        && height >= PAGE_BACKGROUND_RATIO * page.width
    {
        HEADER_BACKGROUND_MARK
    } else {
        FLOATING_PICTURE_MARK
    };
    let emu = |points: f32| {
        let value = (f64::from(points) * 12_700.0).round();
        (value.is_finite() && value >= 0.0 && value <= f64::from(i32::MAX)).then_some(value as i32)
    };
    let (width_emu, height_emu) = (emu(width)?, emu(height)?);
    let bytes = std::mem::take(&mut image.png_bytes);
    Some(
        Pic::new_with_dimensions(bytes, 1, 1)
            .size(
                u32::try_from(width_emu).ok()?.max(1),
                u32::try_from(height_emu).ok()?.max(1),
            )
            .floating()
            .offset_x(emu(left)?)
            .offset_y(emu(top)?)
            .relative_from_h(RelativeFromHType::Page)
            .relative_from_v(RelativeFromVType::Page)
            .relative_height(mark)
            .overlapping(),
    )
}

/// 縦書きのページの浮かせた図の印（`relativeHeight`）。梱包時に本文の背面へ回す。
pub(crate) const FLOATING_PICTURE_MARK: u32 = 190_517;

/// ヘッダーに置いた原本の全面背景だけを区別する梱包前の印。
pub(super) const HEADER_BACKGROUND_MARK: u32 = 190_518;

/// 縦書きの section の段間の上限（twips）。
pub(super) const MAX_COLUMN_SPACE_TWIPS: i64 = 40;

/// 縦書きの section の書字方向。
pub(crate) const TEXT_DIRECTION: &str = "tbRl";

/// ヘッダーに置いた全面背景を本文の背面へ回し、通常の浮動画像の重なり順へ戻す。
pub(super) fn place_header_background_behind_text(header: &mut Vec<u8>) {
    place_marked_pictures_behind_text(header, HEADER_BACKGROUND_MARK);
}

/// 指定の印で予約した浮動画像だけを背面に置き、本文の回り込みを避ける。
fn place_marked_pictures_behind_text(part: &mut Vec<u8>, mark: u32) {
    // 浮かせた図は本文の背面に置き、本文を回り込ませない（縦書きでは回り込みの範囲が
    // 回した向きで計られ、本文の行を途中で切ることがある）。横書きのページの背景の画像も同じ。
    let marked = format!(
        "allowOverlap=\"0\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"0\" relativeHeight=\"{mark}\""
    );
    if let Ok(text) = std::str::from_utf8(part)
        && text.contains(&marked)
    {
        let behind = format!(
            "allowOverlap=\"1\" behindDoc=\"1\" locked=\"0\" layoutInCell=\"0\" relativeHeight=\"{FLOATING_PICTURE_MARK}\""
        );
        *part = text.replace(&marked, &behind).into_bytes();
    }
}

/// 縦書きの section の `w:cols` を、段の範囲（回した座標、pt）に合わせた幅に書き換える。
///
/// 縦書きの section の本文の約物の連なりは、原本の組版のとおり詰める
/// （[`vertical_punctuation`]）。
///
/// `tiers` は本文 XML に現れる縦書きの section の順。段の幅は section の上余白（原本の向き）
/// から測り、最後の段は下余白までの残りを使う。
pub(crate) fn apply_columns(
    document: &mut Vec<u8>,
    tiers: &[tier_rules::SectionTiers],
    physical_table_sections: &mut BTreeSet<usize>,
) {
    place_marked_pictures_behind_text(document, FLOATING_PICTURE_MARK);
    if tiers.is_empty() {
        return;
    }
    let Ok(text) = std::str::from_utf8(document) else {
        return;
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut index = 0usize;
    let mut inserted_sections = 0;
    let mut shifted_physical_sections = BTreeSet::new();
    let mut next_tate_id = 1;
    while let Some(start) = rest.find("<w:sectPr") {
        let Some(length) = rest[start..].find("</w:sectPr>") else {
            break;
        };
        let end = start + length + "</w:sectPr>".len();
        let section = &rest[start..end];
        if section.contains(&format!("w:textDirection w:val=\"{TEXT_DIRECTION}\"")) {
            let body = vertical_punctuation::compress(&rest[..start], &mut next_tate_id);
            let physical = physical_table_sections.contains(&index);
            // 段ごとの行の長さ。段に分けない section は、上下の余白の間。
            let lengths = match tiers.get(index).filter(|tiers| tiers.spans.len() > 1) {
                Some(tiers) => tiers
                    .spans
                    .iter()
                    .map(|(x0, x1)| (x1 - x0) * 20.0)
                    .collect::<Vec<_>>(),
                None => attribute(section, "w:pgSz", "w:h")
                    .map(|height| {
                        ["w:top", "w:bottom"]
                            .iter()
                            .filter_map(|side| attribute(section, "w:pgMar", side))
                            .fold(height, |length, margin| length - margin)
                            as f32
                    })
                    .into_iter()
                    .collect(),
            };
            if physical {
                shifted_physical_sections.insert(index + inserted_sections);
            }
            match tiers
                .get(index)
                .filter(|_| !physical)
                .and_then(|tiers| region_sections(&body, section, &tiers.spans))
            {
                Some((body, last)) => {
                    out.push_str(&vertical_line_room::open_line_ends(&body, &lengths));
                    out.push_str(&last);
                    inserted_sections += 1;
                }
                None => {
                    match tiers.get(index).and_then(|tiers| {
                        // 物理用紙の向きに戻す section は横組みになり、境界線は縦の線になる。
                        let rules = if physical { &[][..] } else { &tiers.rules[..] };
                        section_with_columns(section, &tiers.spans, rules)
                    }) {
                        Some(rewritten) => {
                            let widths = rewritten
                                .match_indices("<w:col ")
                                .filter_map(|(start, _)| {
                                    attribute(&rewritten[start..], "w:col", "w:w")
                                })
                                .collect::<Vec<_>>();
                            let body = vertical_punctuation::fit_column_widths(body, &widths);
                            if physical {
                                out.push_str(&body);
                            } else {
                                out.push_str(&vertical_line_room::open_line_ends(&body, &lengths));
                            }
                            out.push_str(&rewritten);
                        }
                        None => {
                            out.push_str(&vertical_line_room::open_line_ends(&body, &lengths));
                            out.push_str(section);
                        }
                    }
                }
            }
            index += 1;
        } else {
            out.push_str(&rest[..start]);
            out.push_str(section);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    *document = out.into_bytes();
    *physical_table_sections = shifted_physical_sections;
}

/// 最初か最後の段がほかの段と重なる全高の範囲（[`FullHeightRegion`]）のページを、段に分けた section と、
/// 続けて組む 1 段の section に分ける。全高の範囲に入る改段を、段に分けた section の終わりにする。
fn region_sections(body: &str, section: &str, tiers: &[(f32, f32)]) -> Option<(String, String)> {
    // 全高の範囲の段は、ほかのすべての段に重なる。
    let overlaps = |tier: &(f32, f32), others: &[(f32, f32)]| {
        others
            .iter()
            .all(|other| other.0 < tier.1 && other.1 > tier.0)
    };
    if let [first, split @ ..] = tiers
        && split.len() >= 2
        && overlaps(first, split)
    {
        // 全高の範囲を先に読むページ: 最初の改段で 1 段の section を終え、段に分けた section を続ける。
        let marker = body.find("<w:br w:type=\"column\" />")?;
        let start = paragraph_start_before_break(&body[..marker])?;
        let end = marker + body[marker..].find("</w:p>")? + "</w:p>".len();
        let body = format!(
            "{}<w:p><w:pPr>{section}</w:pPr></w:p>{}",
            &body[..start],
            &body[end..]
        );
        let columns = section_with_columns(section, split, &[])?;
        return Some((body, continuous_section(&columns)?));
    }
    let [split @ .., last] = tiers else {
        return None;
    };
    if split.len() < 2 || !overlaps(last, split) {
        return None;
    }
    let columns = section_with_columns(section, split, &[])?;
    let marker = body.rfind("<w:br w:type=\"column\" />")?;
    let start = paragraph_start_before_break(&body[..marker])?;
    let end = marker + body[marker..].find("</w:p>")? + "</w:p>".len();
    let body = format!(
        "{}<w:p><w:pPr>{columns}</w:pPr></w:p>{}",
        &body[..start],
        &body[end..]
    );
    Some((body, continuous_section(section)?))
}

/// 改段の直前の段落開始位置を、属性の有無によらず返す。
fn paragraph_start_before_break(body: &str) -> Option<usize> {
    body.rfind("<w:p ").max(body.rfind("<w:p>"))
}

/// 同じ用紙に続ける section の改ページ種別を置き換える。
fn continuous_section(section: &str) -> Option<String> {
    let mut rewritten = section.to_owned();
    let continuous = r#"<w:type w:val="continuous" />"#;
    if let Some(start) = section.find("<w:type ") {
        let end = start + section[start..].find("/>")? + 2;
        rewritten.replace_range(start..end, continuous);
    } else {
        rewritten.insert_str(section.find("<w:pgSz")?, continuous);
    }
    Some(rewritten)
}

/// 要素 `tag` の属性 `name` の数値。
fn attribute(section: &str, tag: &str, name: &str) -> Option<i64> {
    let start = section.find(&format!("<{tag} "))?;
    let element = &section[start..start + section[start..].find('>')?];
    let key = format!(" {name}=\"");
    let value = &element[element.find(&key)? + key.len()..];
    value[..value.find('"')?].parse().ok()
}

/// section の `w:cols` を段の幅に書き換える（段が 1 つ、または寸法が合わなければ `None`）。
///
/// すべての段の境に区切りの罫線 `rules` があれば、段の境界線を引く。
fn section_with_columns(section: &str, tiers: &[(f32, f32)], rules: &[f32]) -> Option<String> {
    if tiers.len() < 2 || tiers.iter().any(|(x0, x1)| !(x0.is_finite() && x1 > x0)) {
        return None;
    }
    let height = attribute(section, "w:pgSz", "w:h")?;
    let top = attribute(section, "w:pgMar", "w:top")?;
    let bottom = attribute(section, "w:pgMar", "w:bottom")?;
    let available = height - top - bottom;
    let twips = |points: f32| (f64::from(points) * 20.0).round() as i64;
    // 各段の始まり（上余白から。最初の段は上余白の位置）。
    let starts = tiers
        .iter()
        .enumerate()
        .map(|(index, tier)| if index == 0 { 0 } else { twips(tier.0) - top })
        .collect::<Vec<_>>();
    if starts.windows(2).any(|pair| pair[1] <= pair[0]) || available <= starts[starts.len() - 1] {
        return None;
    }
    let mut columns = Vec::new();
    for (index, tier) in tiers.iter().enumerate() {
        let Some(next) = starts.get(index + 1) else {
            columns.push((available - starts[index], 0));
            break;
        };
        // 字の外接矩形は字送りより狭く、段の幅を字面の範囲にすると行末の字が折り返す。
        // 段間の大半を段の幅に回し、段間は [`MAX_COLUMN_SPACE_TWIPS`] までにする。
        let end = (twips(tier.1) - top).clamp(starts[index] + 1, *next);
        let space = (next - end).min(MAX_COLUMN_SPACE_TWIPS);
        columns.push((next - space - starts[index], space));
    }
    let cols_start = section.find("<w:cols")?;
    let cols_end = cols_start
        + if let Some(close) = section[cols_start..].find("</w:cols>") {
            close + "</w:cols>".len()
        } else {
            section[cols_start..].find("/>")? + 2
        };
    let mut cols = format!(
        "<w:cols w:num=\"{}\" w:space=\"{}\" w:equalWidth=\"0\">",
        columns.len(),
        columns[0].1
    );
    if rules.len() + 1 == tiers.len() {
        cols = tier_rules::with_separator(&cols);
    }
    for (width, space) in &columns {
        cols.push_str(&format!("<w:col w:w=\"{width}\" w:space=\"{space}\"/>"));
    }
    cols.push_str("</w:cols>");
    Some(format!(
        "{}{}{}",
        &section[..cols_start],
        cols,
        &section[cols_end..]
    ))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn spaced_vertical_line_fits_its_measured_column() {
        let line = "一".repeat(48);
        let wrapped = "二".repeat(54);
        let xml = format!(
            r#"<w:p><w:pPr><w:ind w:left="105" w:right="0" /></w:pPr><w:r><w:rPr><w:spacing w:val="-7" /><w:sz w:val="16" /></w:rPr><w:t>{line}</w:t></w:r></w:p><w:p><w:pPr><w:ind w:left="105" w:right="0" /></w:pPr><w:r><w:rPr><w:spacing w:val="-7" /><w:sz w:val="16" /></w:rPr><w:t>{wrapped}</w:t></w:r></w:p><w:p><w:r><w:br w:type="column" /></w:r></w:p><w:p><w:pPr><w:ind w:left="105" w:right="0" /></w:pPr><w:r><w:rPr><w:spacing w:val="-7" /><w:sz w:val="16" /></w:rPr><w:t>{line}</w:t></w:r></w:p><w:sectPr><w:pgSz w:h="16840" /><w:pgMar w:top="1140" w:bottom="0" /><w:cols /><w:textDirection w:val="tbRl" /></w:sectPr>"#
        );
        let mut output = xml.into_bytes();
        apply_columns(
            &mut output,
            &[vec![(57.0, 427.3), (429.3, 842.0)].into()],
            &mut BTreeSet::new(),
        );
        let output = String::from_utf8(output).unwrap();
        assert_eq!(output.matches(r#"<w:spacing w:val="-8" />"#).count(), 1);
        assert_eq!(output.matches(r#"<w:spacing w:val="-7" />"#).count(), 2);
    }

    /// すべての段の境に原本の区切りの罫線がある section は、段の境界線を引く（官報 0001 の座標）。
    /// 段の幅は変えない。
    #[test]
    fn ruled_tiers_draw_the_column_separator_at_the_rule() {
        let mut parsed = document(vec![
            text("上の段の行", 61.0, 900.0, 237.0, 910.0),
            text("下の段の行", 245.2, 300.0, 420.0, 310.0),
        ]);
        parsed.pages[0].width = 842.0;
        parsed.pages[0].height = 2.0 * 595.0;
        parsed.pages[0].rotation = MARK + 2 * 360;
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 241.0,
                y0: 595.0 + 46.0,
                x1: 241.0,
                y1: 595.0 + 549.0,
            },
            stroke_width: 0.36,
            dashed: false,
        });
        let tiers = section_tiers(&parsed, &parsed.pages[0]);
        assert_eq!(tiers.rules, vec![241.0]);
        let section = r#"<w:sectPr><w:pgSz w:w="11900" w:h="16840"/><w:pgMar w:top="1140" w:bottom="0"/><w:cols w:num="2"/><w:textDirection w:val="tbRl"/></w:sectPr>"#;
        let mut document = section.as_bytes().to_vec();
        apply_columns(&mut document, &[tiers], &mut BTreeSet::new());
        let xml = String::from_utf8(document).unwrap();
        // 段の幅は次の段の字の 2pt 手前まで（245.2 - 57 - 2 = 186.2pt）、段間 2pt。
        assert!(
            xml.contains(r#"<w:cols w:sep="1" w:num="2" w:space="40" w:equalWidth="0"><w:col w:w="3724" w:space="40"/>"#),
            "{xml}"
        );
    }

    /// 罫線の無い境がある section には境界線を引かない。
    #[test]
    fn unruled_tiers_have_no_column_separator() {
        let section = r#"<w:sectPr><w:pgSz w:w="11900" w:h="16840"/><w:pgMar w:top="1140" w:bottom="0"/><w:cols w:num="2"/><w:textDirection w:val="tbRl"/></w:sectPr>"#;
        let mut document = section.as_bytes().to_vec();
        apply_columns(
            &mut document,
            &[vec![(57.0, 237.0), (245.2, 420.0)].into()],
            &mut BTreeSet::new(),
        );
        assert!(!String::from_utf8(document).unwrap().contains("w:sep"));
    }

    /// テスト用の文字片。
    pub(crate) fn text(body: &str, x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// テスト用の解析結果（A4 縦 1 ページ）。
    pub(crate) fn document(text_elements: Vec<ParsedTextElement>) -> ParsedDocument {
        ParsedDocument {
            quality: QualityReport::default(),
            path: std::path::PathBuf::new(),
            byte_len: 0,
            header: "%PDF-1.4".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 4 },
            page_count: 1,
            pages: vec![ParsedPage {
                page_number: 0,
                width: 595.0,
                height: 842.0,
                rotation: 0,
            }],
            graphics: Vec::new(),
            fills: Vec::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            text_elements,
            source_diagonals: Vec::new(),
        }
    }

    /// 決算公告の枠が複数段に並ぶページで、表の上にある縦書き本文の段間罫を選ぶ。
    #[test]
    fn vertical_prose_divider_above_a_grid_of_horizontal_notices() {
        let prose = "縦書き".repeat(20);
        let notice = "横書き".repeat(12);
        let mut parsed = document(vec![
            text(&prose, 530., 610., 538., 781.),
            text(&prose, 510., 430., 518., 592.),
        ]);
        let rule = |x0, y0, x1, y1| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.5,
            dashed: false,
        };
        for y in [54., 238.] {
            for x in [48., 218., 388.] {
                let top = y + 174.;
                let right = x + 160.;
                parsed.graphics.extend([
                    rule(x, y, x, top),
                    rule(right, y, right, top),
                    rule(x, y, right, y),
                    rule(x, top, right, top),
                ]);
                parsed
                    .text_elements
                    .push(text(&notice, x + 10., y + 10., right - 10., y + 18.));
            }
        }
        let divider = rule(46., 601., 549., 601.);
        parsed.graphics.push(divider.clone());
        let selected = |parsed: &ParsedDocument| {
            vertical_mixed_layout::source_divider(
                parsed,
                &parsed.pages[0],
                (595., 842.),
                writing_counts(parsed, 0, |_| true),
            )
        };
        assert!(
            selected(&parsed).is_none(),
            "the grid needs its own boundary rule"
        );
        parsed.graphics.push(rule(46., 417., 549., 417.));
        assert_eq!(selected(&parsed).map(|b| b.y0), Some(divider.bounds.y0));
        parsed.graphics.push(rule(46., 650., 549., 650.));
        assert!(selected(&parsed).is_none(), "ambiguous prose dividers");
    }

    /// 決算公告の枠が下端に一行だけ並び、上の縦書き本文より字数が多いページ（官報 0285・0366）も、
    /// 枠のすぐ上の境界罫で本文と分ける。
    #[test]
    fn vertical_prose_above_one_row_of_horizontal_notices() {
        let prose = "縦書き".repeat(20);
        let mut parsed = document(vec![text(&prose, 530., 610., 538., 781.)]);
        let rule = |x0, y0, x1, y1| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.5,
            dashed: false,
        };
        for x in [48., 218., 388.] {
            let (right, top) = (x + 160., 228.);
            parsed.graphics.extend([
                rule(x, 54., x, top),
                rule(right, 54., right, top),
                rule(x, 54., right, 54.),
                rule(x, top, right, top),
            ]);
            let notice = "横書き".repeat(12);
            let notice = text(&notice, x + 10., 64., right - 10., 72.);
            parsed.text_elements.push(notice);
        }
        let selected = |parsed: &ParsedDocument| {
            vertical_mixed_layout::source_divider(
                parsed,
                &parsed.pages[0],
                (595., 842.),
                writing_counts(parsed, 0, |_| true),
            )
        };
        for y in [417., 601.] {
            parsed.graphics.push(rule(46., y, 549., y));
        }
        assert!(selected(&parsed).is_none(), "no rule above the notices");
        parsed.graphics.push(rule(46., 233., 549., 233.));
        assert_eq!(selected(&parsed).map(|b| b.y0), Some(233.));
    }

    /// 横長のページ（回して見るページ）の左の余白の縦罫線より左に縦に組んだ柱は、上端近くの
    /// 横の行にする（官報 0959 の座標）。本文の字はそのまま。
    #[test]
    fn a_landscape_page_running_head_becomes_a_line_at_the_top() {
        let mut parsed = document(vec![
            text("令和８年７月17日金曜日", 41.6, 87.5, 51.6, 230.0),
            text("官報", 39.3, 267.5, 51.3, 327.5),
            text("100", 41.6, 527.5, 51.6, 557.5),
            text("営業外収益", 73.0, 537.5, 113.0, 545.5),
        ]);
        parsed.pages[0] = ParsedPage {
            page_number: 0,
            width: 595.0,
            height: 842.0,
            rotation: 270,
        };
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 57.0,
                y0: 37.5,
                x1: 57.0,
                y1: 557.5,
            },
            stroke_width: 0.6,
            dashed: false,
        });
        let mut full = parsed.clone();
        place_landscape_running_heads(&mut parsed, &Default::default());
        let head = &parsed.text_elements[..3];
        // 下から上へ読む列は、左から右へ読む上端近くの行になる。
        let first = normalized_bounds(head[0].bounds);
        assert_eq!((first.x0, first.x1), (87.5, 230.0));
        // 本文の上の余白に収まるので、ページの上端（表示の高さは 595pt）から組む行
        // （官報 1059: 上端の上に置くと柱の行の高さだけ本文が下がり、ページからあふれる）。
        // 本文と罫線のどれよりも上にあり、どの字の上端もページの上端の上に出る（後の処理は
        // 上端の上の字を柱とみる）。
        assert!(head.iter().all(|text| {
            let bounds = normalized_bounds(text.bounds);
            bounds.y0 >= 557.5 && bounds.y1 > 595.0 && bounds.y1 <= 595.0 + 3.0
        }));
        // 本文がページの上端まで達するページでは、上端の上に置く。
        full.text_elements[3].bounds.y1 = 594.0;
        place_landscape_running_heads(&mut full, &Default::default());
        assert!(
            full.text_elements[..3]
                .iter()
                .all(|text| normalized_bounds(text.bounds).y0 >= 594.0 - 3.0)
        );
        let tops = head
            .iter()
            .map(|text| normalized_bounds(text.bounds).y1)
            .collect::<Vec<_>>();
        assert!(
            tops.iter().all(|top| (top - tops[0]).abs() <= 3.0),
            "{tops:?}"
        );
        // 本文の字は動かさない。
        assert_eq!(normalized_bounds(parsed.text_elements[3].bounds).x0, 73.0);
    }

    /// 枠を罫線用フォントの字で描いた横長のページ（官報 0029 の座標）でも、枠の左の辺より左に
    /// 縦に組んだ柱は、上端近くの横の行にする。枠の字は柱を探す前に除かれる。
    #[test]
    fn a_landscape_running_head_left_of_a_glyph_frame_becomes_a_line_at_the_top() {
        let mut parsed = document(vec![
            text("令和 ", 43.3, 87.9, 52.5, 106.7),
            text("年 ", 43.4, 122.5, 53.8, 132.5),
            text("官", 41.3, 267.5, 53.9, 279.5),
            text("報", 41.4, 315.5, 53.9, 327.5),
            text("号) ", 43.3, 463.0, 52.5, 475.4),
            text("◇高等学校の定時制教育", 64.9, 480.0, 233.0, 488.0),
        ]);
        parsed.pages[0].rotation = 270;
        let frame = (0..62).map(|step| {
            let y0 = 46.0 + 8.0 * step as f32;
            ParsedTextElement {
                font_name: Some("MFHSLine-W3".into()),
                ..text("\u{e0a8}", 54.0, y0, 61.0, y0 + 8.0)
            }
        });
        parsed.text_elements.extend(frame);
        let edges = glyph_frames::find(&parsed);
        assert_eq!(edges.get(&0), Some(&54.0));
        parsed.text_elements.retain(|text| !is_rule_font(text));
        place_landscape_running_heads(&mut parsed, &edges);
        let head = &parsed.text_elements[..5];
        assert!(
            head.iter()
                .all(|text| normalized_bounds(text.bounds).y1 > 595.0),
            "{head:?}"
        );
        let first = normalized_bounds(head[0].bounds);
        assert_eq!((first.x0, first.x1), (87.9, 106.7));
        // 本文の字は動かさない。
        assert_eq!(normalized_bounds(parsed.text_elements[5].bounds).x0, 64.9);
    }

    /// 回していないページや、余白に横組みの字があるページの左端の字は外さない。
    #[test]
    fn a_running_head_is_taken_only_from_sideways_landscape_pages() {
        let rule = ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 57.0,
                y0: 37.5,
                x1: 57.0,
                y1: 557.5,
            },
            stroke_width: 0.6,
            dashed: false,
        };
        let mut upright = document(vec![
            text("令和８年７月17日金曜日", 41.6, 87.5, 51.6, 230.0),
            text("官報", 39.3, 267.5, 51.3, 327.5),
        ]);
        upright.graphics.push(rule.clone());
        let before = upright.text_elements.clone();
        place_landscape_running_heads(&mut upright, &Default::default());
        assert_eq!(upright.text_elements, before);
        let mut across = document(vec![
            text("令和８年７月17日金曜日", 10.0, 87.5, 50.0, 95.5),
            text("官報", 10.0, 267.5, 26.0, 275.5),
        ]);
        across.pages[0].rotation = 270;
        across.graphics.push(rule);
        let before = across.text_elements.clone();
        place_landscape_running_heads(&mut across, &Default::default());
        assert_eq!(across.text_elements, before);
    }

    /// 縦の行のページは、右の行が上の横の行になるように回し、縦書きの印を付ける。
    #[test]
    fn vertical_columns_become_lines_read_from_the_right() {
        let body = "農業の担い手に対する経営安定のための交付金の交付に関する法律";
        let mut parsed = document(vec![
            text(body, 452.0, 400.0, 460.0, 780.0),
            text(body, 440.0, 400.0, 448.0, 780.0),
        ]);
        rotate(&mut parsed, None);
        assert!(is_vertical(&parsed.pages[0]));
        assert_eq!(
            parsed_page_display_size_points(&parsed.pages[0]),
            (842.0, 595.0)
        );
        let right = normalized_bounds(parsed.text_elements[0].bounds);
        let left = normalized_bounds(parsed.text_elements[1].bounds);
        // 原本の上端から 62pt の位置で始まる横の行になる。
        assert_eq!((right.x0, right.x1), (62.0, 442.0));
        // 右の縦の行は上の横の行になる。
        assert!(right.y0 > left.y1);
    }

    /// 用紙全面の画像（官報の背景）は浮かせた図になるので、縦書きの section の余白を決めない。
    /// 余白が 0 になると、柱（header）の高さの分だけ段が縮み、本文が次のページへあふれる。
    #[test]
    fn a_page_sized_picture_does_not_zero_the_vertical_margins() {
        let body = "農業の担い手に対する経営安定のための交付金の交付に関する法律";
        let mut parsed = document(vec![
            text(body, 452.0, 400.0, 460.0, 780.0),
            text(body, 440.0, 400.0, 448.0, 780.0),
        ]);
        parsed.image_elements.push(ParsedImageElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 0.0,
                y0: 0.0,
                x1: 595.0,
                y1: 842.0,
            },
            png_bytes: Vec::new(),
            width_px: 1,
            height_px: 1,
            floating: false,
            first_page_paint: true,
            rotation_degrees: 0,
        });
        rotate(&mut parsed, None);
        let docx = crate::build_structured_docx_from_parsed(&parsed, &None, &[]).unwrap();
        let margin = &docx.docx.document.section_property.page_margin;
        // 原本の上端から 62pt（1240 twips）で始まる行の上、右端から 135pt の行の右が余白。
        assert_eq!((margin.top, margin.right), (1240, 2700), "{margin:?}");
    }

    /// 三段に積んだ解析座標でも、先頭に描いた紙面全体の画像だけをヘッダーの背景とする。
    #[test]
    fn a_header_background_on_a_stacked_page_uses_the_paper_dimensions() {
        let mut parsed = document(Vec::new());
        let page = &mut parsed.pages[0];
        page.width = 842.0;
        page.height = 3.0 * 595.0;
        page.rotation = MARK + 3 * 360;
        let background = ParsedImageElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 0.0,
                y0: 595.0,
                x1: 842.0,
                y1: 2.0 * 595.0,
            },
            png_bytes: Vec::new(),
            width_px: 1,
            height_px: 1,
            floating: false,
            first_page_paint: true,
            rotation_degrees: 0,
        };
        let mut inset = background.clone();
        inset.bounds.x1 = 100.0;
        let mut later = background.clone();
        later.first_page_paint = false;
        for (image, expected) in [
            (background, HEADER_BACKGROUND_MARK),
            (inset, FLOATING_PICTURE_MARK),
            (later, FLOATING_PICTURE_MARK),
        ] {
            assert_eq!(
                floating_picture(image, page, true).unwrap().relative_height,
                expected
            );
        }
    }

    /// 続けて並ぶ約物（「（「」）を半角に詰めた行も、始め括弧の字の枠から始める（官報 0633 の
    /// 座標）。全角で数えると字送りの詰まった行とみなし、括弧の字形の分だけ遅く始まる。
    #[test]
    fn a_line_with_compressed_marks_starts_at_its_opening_bracket() {
        let mut line = text(
            "（ 「次のとおり」は、省略し、その関係書類を宮",
            254.74,
            322.7,
            420.65,
            330.5,
        );
        restore_em_extent(&mut line, (245.28, 420.65), 7.98);
        // 21.5 字分の送り（171.6pt）だけ行の終わりから戻る。
        assert!((line.bounds.x0 - 249.08).abs() < 0.01, "{:?}", line.bounds);
        assert_eq!(line.text, "（「次のとおり」は、省略し、その関係書類を宮");
    }

    /// 縦書きの長音記号だけの文字片は、字の枠が前の字に重なっても同じ行につなぐ。
    #[test]
    fn vertical_long_vowel_fragment_joins_its_line() {
        let body = "農業の担い手に対する経営安定のための交付金の交付に関する法律";
        let mut parsed = document(vec![
            text(body, 452.0, 400.0, 460.0, 780.0),
            text(body, 440.0, 400.0, 448.0, 780.0),
            text("）の場合において、スル", 141.5, 531.5, 149.2, 614.7),
            text("ー", 141.5, 523.4, 146.2, 530.2),
            text("プットがその最大値の九", 141.5, 435.4, 149.4, 522.8),
            // 隣の行から測る字送り（8.12pt）。
            text("受信設備の特性を定める", 153.7, 531.5, 161.3, 620.82),
        ]);
        rotate(&mut parsed, None);
        assert!(
            parsed
                .text_elements
                .iter()
                .any(|text| text.text == "）の場合において、スループットがその最大値の九"),
            "{:?}",
            parsed
                .text_elements
                .iter()
                .map(|text| text.text.as_str())
                .collect::<Vec<_>>()
        );
    }

    /// 表のマスの境の罫線を挟む同じ行の文字片はつながない（つなぐと別のマスの字が前のマスへ
    /// 寄る）。罫線が無ければつなぐ。
    #[test]
    fn fragments_on_either_side_of_a_rule_stay_apart() {
        let body = "農業の担い手に対する経営安定のための交付金の交付に関する法律";
        let fragments = || {
            vec![
                text(body, 452.0, 400.0, 460.0, 780.0),
                text(body, 440.0, 400.0, 448.0, 780.0),
                text("九上", 134.9, 600.0, 142.5, 617.6),
                text("〃", 134.9, 591.0, 140.5, 595.6),
                // 隣の行から測る字送り。
                text("受信設備の特性を定める", 153.7, 531.5, 161.3, 620.82),
            ]
        };
        let texts = |parsed: &ParsedDocument| {
            parsed
                .text_elements
                .iter()
                .map(|text| text.text.trim().to_string())
                .collect::<Vec<_>>()
        };
        let mut joined = document(fragments());
        rotate(&mut joined, None);
        assert!(
            texts(&joined).iter().any(|text| text.starts_with("九上〃")),
            "{:?}",
            texts(&joined)
        );
        let mut ruled = document(fragments());
        ruled.graphics = vec![ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 125.2,
                y0: 597.8,
                x1: 170.6,
                y1: 597.8,
            },
            stroke_width: 0.36,
            dashed: false,
        }];
        rotate(&mut ruled, None);
        let texts = texts(&ruled);
        assert!(
            texts
                .iter()
                .any(|text| text.starts_with("九上") && !text.contains('〃')),
            "{texts:?}"
        );
        assert!(texts.iter().any(|text| text == "〃"), "{texts:?}");
    }

    /// 段の境で切れた表は、上の段の下端と下の段の上端を閉じる。段を区切る 1 本の罫線と、
    /// 先に字が続く開いた枠は閉じない。
    #[test]
    fn tables_cut_at_a_tier_break_are_closed() {
        let rule = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut parsed = document(vec![text("本文の続き", 940.0, 40.0, 960.0, 80.0)]);
        parsed.graphics = vec![
            // 上の段の表（上端と見出しの行の罫線はあり、下端が段の境 595 で切れる）
            rule(69.5, 595.0, 69.5, 1000.5),
            rule(241.0, 595.0, 241.0, 1000.5),
            rule(412.5, 595.0, 412.5, 1000.5),
            rule(69.5, 1000.5, 412.5, 1000.5),
            rule(69.5, 981.4, 412.5, 981.4),
            // 下の段の続き（下端はあり、上端が段の境で切れる）
            rule(437.5, 484.0, 437.5, 595.0),
            rule(780.5, 484.0, 780.5, 595.0),
            rule(437.5, 484.0, 780.5, 484.0),
            // 段の境で終わる 1 本だけの罫線
            rule(900.0, 595.0, 900.0, 700.0),
            // 下が開いた枠の下に字が続く
            rule(920.0, 100.0, 920.0, 300.0),
            rule(1000.0, 100.0, 1000.0, 300.0),
            rule(920.0, 300.0, 1000.0, 300.0),
        ];
        close_cut_tables(&mut parsed, 0, 595.0, 2);
        let closings = parsed.graphics[12..]
            .iter()
            .map(|graphic| {
                let b = graphic.bounds;
                (b.x0, b.y0, b.x1, b.y1)
            })
            .collect::<Vec<_>>();
        assert_eq!(
            closings,
            vec![(437.5, 595.0, 780.5, 595.0), (69.5, 595.0, 412.5, 595.0)]
        );
    }

    /// 段の頭（用紙の端）で切れた表は、段の端ではなく切り口に最も近い字との中ほどで閉じる。
    /// 段の端で閉じると、前の本文と合わせて段にぎりぎり入らず、表が次の段へ送られる（官報 0636）。
    #[test]
    fn a_table_cut_at_the_tier_start_is_closed_midway_to_its_text() {
        let rule = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut parsed = document(vec![text("欄の字", 100.0, 640.0, 200.0, 650.0)]);
        parsed.graphics = vec![
            // 下の段の頭 595 から始まる表（上端と見出しの行の罫線はあり、段の頭の側は開く）
            rule(69.5, 595.0, 69.5, 870.0),
            rule(241.0, 595.0, 241.0, 870.0),
            rule(412.5, 595.0, 412.5, 870.0),
            rule(69.5, 870.0, 412.5, 870.0),
            rule(69.5, 850.0, 412.5, 850.0),
        ];
        close_cut_tables(&mut parsed, 0, 595.0, 2);
        let closings = parsed.graphics[5..]
            .iter()
            .map(|graphic| {
                let b = graphic.bounds;
                (b.x0, b.y0, b.x1, b.y1)
            })
            .collect::<Vec<_>>();
        assert_eq!(closings, vec![(69.5, 617.0, 412.5, 617.0)]);
    }

    /// 区切りの罫線の無い上下の段に表だけを組んだページ（官報 0498）は、表どうしの間の字の無い
    /// 広い空きで段を分ける。表の無い側がある空きや、狭い空きでは分けない。
    #[test]
    fn tables_separated_by_a_wide_blank_gap_split_the_tier() {
        let tables = [(70.0, 420.0), (440.0, 769.0)];
        let texts = [(80.0, 400.0), (450.0, 760.0)];
        assert_eq!(
            split_between_tables((61.0, 790.0), &tables, &texts),
            vec![(61.0, 420.0), (440.0, 790.0)]
        );
        // 下の段が字だけ（表が無い）なら分けない。
        assert_eq!(
            split_between_tables((61.0, 790.0), &tables[..1], &texts),
            vec![(61.0, 790.0)]
        );
        // 空きが狭ければ分けない。
        let close = [(70.0, 420.0), (426.0, 769.0)];
        assert_eq!(
            split_between_tables((61.0, 790.0), &close, &[]),
            vec![(61.0, 790.0)]
        );
    }

    /// 段の区切りの罫線が一部の行にだけ引かれ、その外の行が罫線の両側に組まれていれば、全高の
    /// 範囲とみる（官報 0410）。罫線の行の中の字が罫線をまたぐとき（表など）はみない。
    #[test]
    fn a_partial_separator_with_text_across_beyond_it_marks_a_full_height_region() {
        let rule = |x: f32, y0: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0,
                x1: x,
                y1,
            },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut texts = Vec::new();
        for row in 0..4 {
            let y = 60.0 + 20.0 * row as f32;
            texts.push(text("全高の行", 100.0, y, 380.0, y + 8.0));
            texts.push(text("全高の行", 440.0, y, 760.0, y + 8.0));
        }
        for row in 0..8 {
            let y = 200.0 + 20.0 * row as f32;
            texts.push(text("上の段", 440.0, y, 760.0, y + 8.0));
            texts.push(text("下の段", 100.0, y, 380.0, y + 8.0));
        }
        let mut parsed = document(texts);
        parsed.graphics = vec![rule(425.0, 167.0, 549.0)];
        let region = full_height_region(&parsed, 0, 842.0, 595.0, false).unwrap();
        assert_eq!((region.rule_x, region.rows), (425.0, (167.0, 549.0)));
        let mut narrow = parsed.clone();
        for text in &mut narrow.text_elements[..8] {
            text.bounds.y0 = 128.0;
            text.bounds.y1 = 136.0;
        }
        assert!(full_height_region(&narrow, 0, 842.0, 595.0, false).is_none());
        parsed
            .text_elements
            .push(text("罫線をまたぐ", 300.0, 300.0, 500.0, 308.0));
        assert!(full_height_region(&parsed, 0, 842.0, 595.0, false).is_none());
    }

    /// 段の区切りの罫線が、全高の表の枠の罫線の手前で止まるなら、段の高さの [`REGION_RULE_SPAN`]
    /// に届かなくても全高の範囲の区切りとみる（官報 0052 の右の新旧対照表の枠の 3pt 手前で止まる、
    /// ページの 44% の区切りの罫線）。枠の罫線が無いときや、罫線が枠に接するときはみない。
    #[test]
    fn a_short_separator_stopped_by_a_full_height_table_border_marks_a_region() {
        let rule = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut texts = Vec::new();
        for row in 0..4 {
            let y = 330.0 + 20.0 * row as f32;
            texts.push(text("全高の行", 100.0, y, 380.0, y + 8.0));
            texts.push(text("全高の行", 440.0, y, 760.0, y + 8.0));
        }
        for row in 0..8 {
            let y = 60.0 + 20.0 * row as f32;
            texts.push(text("上の段", 440.0, y, 760.0, y + 8.0));
            texts.push(text("下の段", 100.0, y, 380.0, y + 8.0));
        }
        let mut parsed = document(texts);
        parsed.graphics = vec![rule(425.0, 46.0, 425.0, 307.0)];
        assert!(full_height_region(&parsed, 0, 842.0, 595.0, false).is_none());
        // 枠に接する罫線は表の中の行の罫線（官報 1307 の新旧対照表の改正後と改正前の境）。
        let mut joined = parsed.clone();
        joined.graphics.push(rule(69.5, 307.0, 780.5, 307.0));
        assert!(full_height_region(&joined, 0, 842.0, 595.0, false).is_none());
        parsed.graphics.push(rule(69.5, 310.0, 780.5, 310.0));
        let region = full_height_region(&parsed, 0, 842.0, 595.0, false).unwrap();
        assert_eq!((region.rule_x, region.rows), (425.0, (46.0, 307.0)));
    }

    /// 区切りの罫線の端を止めた枠の罫線は、行の範囲の余裕（[`REGION_SLACK_PT`]）の内側にあっても
    /// 全高の範囲の表の枠として段の行に切り詰めず、全高の範囲と一緒に動かす。官報 0052 は対照表の
    /// 左の枠（原本 x 310）が区切りの罫線の端（x 307）の 3pt 先にあり、切り詰めで上下が逆の矩形に
    /// なって、両半分にまたがる備考の欄が表から落ちていた。
    #[test]
    fn the_frame_that_stops_the_separator_moves_with_the_full_height_region() {
        let rule = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut texts = Vec::new();
        for row in 0..4 {
            let y = 330.0 + 20.0 * row as f32;
            texts.push(text("全高の行", 100.0, y, 380.0, y + 8.0));
            texts.push(text("全高の行", 440.0, y, 760.0, y + 8.0));
        }
        for row in 0..8 {
            let y = 60.0 + 20.0 * row as f32;
            texts.push(text("上の段", 440.0, y, 760.0, y + 8.0));
            texts.push(text("下の段", 100.0, y, 380.0, y + 8.0));
        }
        let mut parsed = document(texts);
        parsed.graphics = vec![
            rule(425.0, 46.0, 425.0, 307.0),
            // 表の枠と、枠の 18.6pt 先から始まる改正後と改正前の境の罫線（備考の欄はまたぐ）。
            rule(69.5, 310.0, 780.5, 310.0),
            rule(425.0, 328.6, 425.0, 536.6),
            // 枠と同じ高さにある段の中の短い罫線は、枠ではない。
            rule(500.0, 310.0, 530.0, 310.0),
        ];
        let region = full_height_region(&parsed, 0, 842.0, 595.0, false).unwrap();
        clip_tier_graphics(&mut parsed, 0, &region);
        move_full_height(&mut parsed, 0, &region, 100.0);
        let frame = parsed.graphics[1].bounds;
        assert_eq!(
            (frame.x0, frame.y0, frame.x1, frame.y1),
            (169.5, 310.0, 880.5, 310.0)
        );
        assert_eq!(parsed.graphics[3].bounds.x0, 500.0);
    }

    /// 段の中へ補った閉じ罫線は、表を推定した後の図形から外れ、原本の罫線は残る。
    #[test]
    fn tier_closures_leave_the_graphics_after_the_tables() {
        let closure = ParsedBounds {
            x0: 83.25,
            y0: 639.0,
            x1: 411.25,
            y1: 639.0,
        };
        let drawn = ParsedBounds {
            x0: 69.5,
            y0: 562.1,
            x1: 780.5,
            y1: 562.1,
        };
        let mut parsed = document(Vec::new());
        // 表を推定する前に、閉じ罫線は整数の座標に丸められる。
        let snapped = ParsedBounds {
            x0: 83.0,
            x1: 411.0,
            ..closure
        };
        parsed.graphics = [snapped, drawn]
            .into_iter()
            .map(|bounds| ParsedGraphicElement {
                page: 0,
                bounds,
                stroke_width: 0.36,
                dashed: false,
            })
            .collect();
        let restored = Restored {
            tier_closings: BTreeMap::from([(0, vec![closure])]),
            ..Restored::default()
        };
        restored.release_tier_closures(&mut parsed);
        assert_eq!(
            parsed
                .graphics
                .iter()
                .map(|graphic| graphic.bounds)
                .collect::<Vec<_>>(),
            vec![drawn]
        );
    }

    /// 段の外へ寄せた全高の範囲の表の枠は、段の処理の後に元の位置へ戻る。枠は位置と長さで
    /// 全高の範囲と分かるので、寄せた後の位置で選び直すと戻らず、段をまたぐ線が段の中の字の
    /// 下に残って下線になっていた（官報 0499）。
    #[test]
    fn the_frame_parked_with_the_full_height_region_comes_back() {
        let rule = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut texts = Vec::new();
        for row in 0..4 {
            let y = 330.0 + 20.0 * row as f32;
            texts.push(text("全高の行", 100.0, y, 380.0, y + 8.0));
            texts.push(text("全高の行", 440.0, y, 760.0, y + 8.0));
        }
        for row in 0..8 {
            let y = 60.0 + 20.0 * row as f32;
            texts.push(text("上の段", 440.0, y, 760.0, y + 8.0));
            texts.push(text("下の段", 100.0, y, 380.0, y + 8.0));
        }
        let mut parsed = document(texts);
        parsed.graphics = vec![
            rule(425.0, 46.0, 425.0, 307.0),
            rule(69.5, 310.0, 780.5, 310.0),
            rule(425.0, 328.6, 425.0, 536.6),
        ];
        let region = full_height_region(&parsed, 0, 842.0, 595.0, false).unwrap();
        clip_tier_graphics(&mut parsed, 0, &region);
        move_full_height(&mut parsed, 0, &region, REGION_OFFSET_PT);
        assert_eq!(parsed.graphics[1].bounds.x0, 69.5 + REGION_OFFSET_PT);
        unpark_full_height(&mut parsed, 0);
        let frame = parsed.graphics[1].bounds;
        assert_eq!((frame.x0, frame.x1), (69.5, 780.5));
        assert!(
            parsed
                .text_elements
                .iter()
                .all(|text| text.bounds.x1 < REGION_OFFSET_PT / 2.0)
        );
    }

    /// 区切りの罫線が無くても、片側の行だけが字の無い帯で上下の段に分かれ、残りの行が罫線を持つ表で
    /// 帯をまたげば、全高の範囲とみる（官報 0077）。全高の行に表の罫線が無ければみない。
    #[test]
    fn a_gap_in_part_of_the_rows_marks_a_full_height_region() {
        let line = |x0: f32, x1: f32, y: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0: y,
                x1,
                y1: y,
            },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut texts = Vec::new();
        for row in 0..14 {
            let y = 45.0 + 20.0 * row as f32;
            texts.push(text("上の段", 100.0, y, 500.0, y + 8.0));
            texts.push(text("下の段", 545.0, y, 760.0, y + 8.0));
        }
        for row in 0..4 {
            let y = 320.0 + 50.0 * row as f32;
            texts.push(text("全高の表の行", 100.0, y, 760.0, y + 8.0));
        }
        let mut parsed = document(texts);
        let without_rules = parsed.clone();
        parsed.graphics = vec![line(69.0, 780.0, 330.0), line(69.0, 780.0, 470.0)];
        let region = gap_region(&parsed, 0, 842.0, 595.0).unwrap();
        assert!((region.rule_x - 522.5).abs() < 0.01, "{region:?}");
        assert_eq!(region.rows, (45.0, 313.0));
        assert!(region.first);
        assert!(gap_region(&without_rules, 0, 842.0, 595.0).is_none());
    }

    /// 帯をまたぐ全高の行の罫線が帯の片側の段の中で終わるなら（官報 0681 の改正前の別表の見出しの
    /// 罫線。帯は表の区分の欄と品名の欄の間の空き）、帯は一つの表の欄の間なので、全高の範囲とみない。
    #[test]
    fn a_rule_ending_inside_one_tier_blocks_a_gap_region() {
        let line = |x0: f32, x1: f32, y: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0: y,
                x1,
                y1: y,
            },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut texts = Vec::new();
        for row in 0..14 {
            let y = 45.0 + 20.0 * row as f32;
            texts.push(text("上の段", 100.0, y, 500.0, y + 8.0));
            texts.push(text("下の段", 545.0, y, 760.0, y + 8.0));
        }
        for row in 0..4 {
            let y = 320.0 + 50.0 * row as f32;
            texts.push(text("全高の表の行", 100.0, y, 760.0, y + 8.0));
        }
        let mut parsed = document(texts);
        parsed.graphics = vec![
            line(69.0, 780.0, 330.0),
            line(69.0, 780.0, 470.0),
            line(480.0, 780.0, 400.0),
        ];
        assert!(gap_region(&parsed, 0, 842.0, 595.0).is_none());
    }

    /// 最後の段が前の段に重なるページは、全高の範囲に入る改段で section を分け、後の section を
    /// 同じページに続けて組む。
    #[test]
    fn a_full_height_tier_starts_a_continuous_section() {
        let section = r#"<w:sectPr><w:pgSz w:w="11900" w:h="16840" /><w:pgMar w:top="1140" w:right="900" w:bottom="0" w:left="0" w:header="826" w:footer="0" w:gutter="0" /><w:cols w:space="425" w:num="1" /><w:textDirection w:val="tbRl" /></w:sectPr>"#;
        let body = r#"<w:p><w:r><w:t>上</w:t></w:r></w:p><w:p ><w:r><w:br w:type="column" /></w:r></w:p><w:p><w:r><w:t>下</w:t></w:r></w:p><w:p ><w:r><w:br w:type="column" /></w:r></w:p><w:p><w:r><w:t>全高</w:t></w:r></w:p>"#;
        let (body, last) = region_sections(
            body,
            section,
            &[(57.0, 420.0), (425.0, 793.0), (61.0, 765.0)],
        )
        .unwrap();
        assert_eq!(body.matches("<w:sectPr>").count(), 1);
        assert_eq!(body.matches(r#"<w:br w:type="column" />"#).count(), 1);
        assert!(body.contains(r#"w:num="2""#));
        assert!(last.contains(r#"<w:type w:val="continuous" />"#));
        assert!(
            region_sections(body.as_str(), section, &[(57.0, 420.0), (425.0, 793.0)]).is_none()
        );
        // 全高の範囲を先に読むページは、最初の改段で 1 段の section を終え、段に分けた section を続ける。
        let first = r#"<w:p><w:r><w:t>全高</w:t></w:r></w:p><w:p ><w:r><w:br w:type="column" /></w:r></w:p><w:p><w:r><w:t>上</w:t></w:r></w:p><w:p ><w:r><w:br w:type="column" /></w:r></w:p><w:p><w:r><w:t>下</w:t></w:r></w:p>"#;
        let (body, last) = region_sections(
            first,
            section,
            &[(61.0, 765.0), (57.0, 420.0), (425.0, 793.0)],
        )
        .unwrap();
        assert!(body.contains(r#"<w:pPr><w:sectPr>"#));
        assert!(!body.contains(r#"w:num="2""#));
        assert_eq!(body.matches(r#"<w:br w:type="column" />"#).count(), 1);
        assert!(last.contains(r#"w:num="2""#));
        assert!(last.contains(r#"<w:type w:val="continuous" />"#));
    }

    /// 全高の段が増えても、次のページを物理用紙の向きにする section はずれない。
    #[test]
    fn full_height_region_preserves_physical_section_mapping() {
        let body = r#"<w:p w14:paraId="00000001"><w:r><w:t>上</w:t></w:r></w:p><w:p><w:r><w:br w:type="column" /></w:r></w:p><w:p><w:r><w:t>下</w:t></w:r></w:p><w:p><w:r><w:br w:type="column" /></w:r></w:p><w:p><w:r><w:t>全高</w:t></w:r></w:p>"#;
        let section = r#"<w:sectPr><w:type w:val="nextPage" /><w:pgSz w:w="11900" w:h="16840" /><w:pgMar w:top="1140" w:right="900" w:bottom="0" w:left="0" /><w:cols w:space="425" w:num="1" /><w:textDirection w:val="tbRl" /></w:sectPr>"#;
        let tiers = vec![(57.0, 420.0), (425.0, 793.0), (61.0, 765.0)];
        let mut output = format!("{body}{section}{section}").into_bytes();
        let mut physical = BTreeSet::from([1]);
        apply_columns(
            &mut output,
            &[tiers.into(), vec![(57.0, 793.0)].into()],
            &mut physical,
        );
        crate::vertical_comparison_table::apply_section_directions(&mut output, &physical);
        let xml = String::from_utf8(output).unwrap();
        assert!(xml.contains(">上</w:t>"));
        let sections = xml.split_inclusive("</w:sectPr>").collect::<Vec<_>>();
        assert_eq!(sections.len(), 3);
        assert!(sections[0].contains(r#"w:textDirection w:val="tbRl""#));
        assert!(sections[1].contains(r#"w:textDirection w:val="tbRl""#));
        assert!(sections[2].contains(r#"w:textDirection w:val="lrTb""#));
    }

    /// 元から改ページ種別のある section を分けるとき、後ろの section の種別は一つにする。
    #[test]
    fn full_height_region_replaces_existing_section_type() {
        let body = r#"<w:p><w:r><w:br w:type="column" /></w:r></w:p><w:p><w:r><w:br w:type="column" /></w:r></w:p>"#;
        let section = r#"<w:sectPr><w:type w:val="nextPage" /><w:pgSz w:w="11900" w:h="16840" /><w:pgMar w:top="1140" w:bottom="0" /><w:cols w:num="1" /></w:sectPr>"#;
        for tiers in [
            vec![(57.0, 420.0), (425.0, 793.0), (61.0, 765.0)],
            vec![(61.0, 765.0), (57.0, 420.0), (425.0, 793.0)],
        ] {
            let (body, last) = region_sections(body, section, &tiers).unwrap();
            assert!(body.contains(r#"<w:type w:val="nextPage" />"#));
            assert_eq!(last.matches("<w:type ").count(), 1);
            assert!(last.contains(r#"<w:type w:val="continuous" />"#));
        }
    }

    /// 上下の段は、上の段を先に読むよう上から下へ積み、段ごとの範囲を返す。
    #[test]
    fn tiers_are_stacked_in_reading_order() {
        let body = "農業の担い手に対する経営安定のための交付金の交付に関する法律";
        let mut parsed = document(vec![
            // 下の段の右端の行
            text(body, 540.0, 60.0, 548.0, 400.0),
            // 上の段の右端と左端の行
            text(body, 540.0, 440.0, 548.0, 780.0),
            text(body, 60.0, 440.0, 68.0, 780.0),
        ]);
        rotate(&mut parsed, None);
        let page = &parsed.pages[0];
        assert_eq!(tier_count(page), 2);
        assert_eq!(parsed_page_display_size_points(page), (842.0, 1190.0));
        let tops = parsed
            .text_elements
            .iter()
            .map(|text| tier_of(page, normalized_bounds(text.bounds).y1))
            .collect::<Vec<_>>();
        assert_eq!(tops, vec![1, 0, 0]);
        assert_eq!(tiers(&parsed, page), vec![(62.0, 402.0), (442.0, 782.0)]);
        // 下の段の右端の行は、上の段の右端の行と同じ高さから 1 段分下。
        let lower = normalized_bounds(parsed.text_elements[0].bounds);
        let upper = normalized_bounds(parsed.text_elements[1].bounds);
        assert_eq!(upper.y1 - lower.y1, 595.0);
    }

    /// 上の段から始まり下の段の高さに入る表の罫線（官報 0547 の新旧対照表）で、下の段の始まりを
    /// 上の段の中まで戻さない（戻すと上の段の幅がほとんど無くなり、上の段の字が表示されない）。
    #[test]
    fn a_rule_reaching_from_the_upper_tier_does_not_move_the_lower_tier() {
        let body = "農業の担い手に対する経営安定のための交付金の交付に関する法律";
        let mut parsed = document(vec![
            text(body, 540.0, 60.0, 548.0, 400.0),
            text(body, 540.0, 440.0, 548.0, 780.0),
            text(body, 60.0, 440.0, 68.0, 780.0),
        ]);
        rotate(&mut parsed, None);
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 69.5,
                y0: 300.0,
                x1: 412.5,
                y1: 300.0,
            },
            stroke_width: 0.36,
            dashed: false,
        });
        let page = &parsed.pages[0];
        let measured_tiers = tiers(&parsed, page);
        assert_eq!(measured_tiers, vec![(62.0, 402.0), (442.0, 782.0)]);
        let section = r#"<w:sectPr><w:pgSz w:w="11900" w:h="16840"/><w:pgMar w:top="1240" w:bottom="0"/><w:cols w:num="2"/><w:textDirection w:val="tbRl"/></w:sectPr>"#;
        let mut document = section.as_bytes().to_vec();
        apply_columns(
            &mut document,
            &[measured_tiers.into()],
            &mut BTreeSet::new(),
        );
        let xml = String::from_utf8(document).unwrap();
        assert!(xml.contains(r#"<w:col w:w="7560" w:space="40"/>"#), "{xml}");
    }

    /// 段が重なっていても、同じ段の字のすぐ手前にある罫線は段の原点として残す。
    #[test]
    fn overlapping_tiers_keep_a_rule_just_before_the_lower_text() {
        let body = "農業の担い手に対する経営安定のための交付金の交付に関する法律";
        let mut parsed = document(vec![
            text(body, 540.0, 60.0, 548.0, 400.0),
            text(body, 540.0, 440.0, 548.0, 780.0),
            text(body, 60.0, 440.0, 68.0, 780.0),
        ]);
        rotate(&mut parsed, None);
        let page = &parsed.pages[0];
        let upper_text = parsed
            .text_elements
            .iter_mut()
            .find(|text| tier_of(page, (text.bounds.y0 + text.bounds.y1) / 2.0) == 0)
            .unwrap();
        upper_text.bounds.x1 = 480.0;
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 438.0,
                y0: 300.0,
                x1: 770.0,
                y1: 300.0,
            },
            stroke_width: 0.36,
            dashed: false,
        });
        assert_eq!(tiers(&parsed, page), vec![(62.0, 480.0), (438.0, 782.0)]);
    }

    /// 段の範囲に合わせて縦書きの section の段幅を書き換える。
    #[test]
    fn columns_follow_the_tiers() {
        let section = "<w:sectPr><w:pgSz w:w=\"11900\" w:h=\"16840\" /><w:pgMar w:top=\"1240\" w:right=\"0\" w:bottom=\"0\" w:left=\"0\" /><w:cols w:space=\"425\" w:num=\"2\" /><w:textDirection w:val=\"tbRl\" /></w:sectPr>";
        let mut document = section.as_bytes().to_vec();
        apply_columns(
            &mut document,
            &[vec![(62.0, 402.0), (442.0, 782.0)].into()],
            &mut BTreeSet::new(),
        );
        let document = String::from_utf8(document).unwrap();
        assert!(document.contains("<w:cols w:num=\"2\" w:space=\"40\" w:equalWidth=\"0\"><w:col w:w=\"7560\" w:space=\"40\"/><w:col w:w=\"8000\" w:space=\"0\"/></w:cols>"), "{document}");
    }

    /// 同じ文書を繰り返し組んでも縦中横の ID は変わらず、文書内の別の run とは重ならない。
    #[test]
    fn tate_chu_yoko_ids_are_stable_and_distinct_across_sections() {
        let section = r#"<w:sectPr><w:textDirection w:val="tbRl" /></w:sectPr>"#;
        let source = format!(
            "<w:body><w:p><w:r><w:t>{}</w:t></w:r></w:p>{section}<w:p><w:r><w:t>{}</w:t></w:r></w:p>{section}</w:body>",
            vertical_punctuation::mark_tate_chu_yoko("1086"),
            vertical_punctuation::mark_tate_chu_yoko("2097"),
        );
        let render = || {
            let mut output = source.as_bytes().to_vec();
            apply_columns(
                &mut output,
                &[vec![(0.0, 500.0)].into(), vec![(0.0, 500.0)].into()],
                &mut BTreeSet::new(),
            );
            String::from_utf8(output).unwrap()
        };
        let first = render();
        assert_eq!(first, render());
        assert!(
            first.contains("<w:eastAsianLayout w:id=\"1\" w:vert=\"1\""),
            "{first}"
        );
        assert!(
            first.contains("<w:eastAsianLayout w:id=\"2\" w:vert=\"1\""),
            "{first}"
        );
    }

    /// 回した座標の文字片（行の高さ 8pt）。
    fn piece(body: &str, x0: f32, x1: f32, y0: f32, y1: f32) -> ParsedTextElement {
        text(body, x0, y0, x1, y1)
    }

    /// 字の枠の隅にある約物の間は空けずにつなぎ、離れた日付と署名の間は全角の空白で埋める。
    #[test]
    fn row_fragments_join_and_gaps_become_ideographic_spaces() {
        let mut parsed = document(vec![
            piece("平均である〇", 0.0, 46.5, 100.0, 108.0),
            piece("・", 50.5, 54.2, 102.0, 105.7),
            piece("五九", 55.8, 71.6, 100.0, 108.0),
            piece("令和八年", 0.0, 32.0, 120.0, 128.0),
            piece("大臣", 72.0, 88.0, 120.0, 128.0),
        ]);
        let tiers = vec![(0.0, 200.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        pad_row_gaps(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            vec![
                "平均である〇・五九",
                "令和八年\u{3000}\u{3000}\u{3000}\u{3000}\u{3000}",
                "大臣"
            ]
        );
    }

    /// 傍線を引いた字（官報 1298「八千三百」）は、続く傍線の無い字とつながず別の文字片に残す。
    #[test]
    fn side_lined_fragment_does_not_join_unlined_text() {
        let mut lined = piece("八千三百", 0.0, 32.0, 100.0, 108.0);
        lined.underline = Some(TextUnderline::Single);
        let mut parsed = document(vec![
            lined,
            piece("を二十一で除した", 32.0, 96.0, 100.0, 108.0),
        ]);
        let tiers = vec![(0.0, 200.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| (text.text.as_str(), text.underline))
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            vec![
                ("八千三百", Some(TextUnderline::Single)),
                ("を二十一で除した", None)
            ]
        );
    }

    /// 行の中に 2 行で割って組んだ字（割注の「金融庁／農林水産省」、官報 1235）は、行の幅の半分ずつ
    /// 左右へずれて並ぶ。右の行（回した座標の y の大きい側）、左の行の順に行の字の後へつなぎ、
    /// 割注の後の行の字を割注の片側の字につながない。
    #[test]
    fn a_split_note_joins_the_line_right_half_first() {
        let mut parsed = document(vec![
            piece("農林中央金庫法（令和五年", 0.0, 96.0, 100.0, 108.0),
            piece("金融庁", 97.0, 136.0, 104.0, 112.0),
            piece("農林水産省", 97.0, 136.0, 96.0, 104.0),
            piece("告示第一号）", 137.0, 184.0, 100.0, 108.0),
        ]);
        let tiers = vec![(0.0, 300.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            vec!["農林中央金庫法（令和五年金融庁農林水産省告示第一号）"]
        );
    }

    /// 割注の片側だけに傍線を引いた字（「金融庁」）は、傍線の無い行の字につないで傍線を失わない。
    #[test]
    fn a_side_lined_split_note_keeps_its_side_line() {
        let mut lined = piece("金融庁", 97.0, 136.0, 104.0, 112.0);
        lined.underline = Some(TextUnderline::Single);
        let mut parsed = document(vec![
            piece("農林中央金庫法（令和五年", 0.0, 96.0, 100.0, 108.0),
            lined,
            piece("農林水産省", 97.0, 136.0, 96.0, 104.0),
            piece("告示第一号）", 137.0, 184.0, 100.0, 108.0),
        ]);
        let tiers = vec![(0.0, 300.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let lined = parsed
            .text_elements
            .iter()
            .filter(|text| text.underline == Some(TextUnderline::Single))
            .map(|text| text.text.as_str())
            .collect::<String>();
        assert_eq!(lined, "金融庁");
    }

    /// 割注の右の行と左の行は割注の始まりからそろって始まる。行の字の下に字の大きさの送りで続く行が
    /// 行の途中から始まり、その後に半行ずれた字が続いても、下の行を行の字の割注として読まない。
    #[test]
    fn a_solid_line_starting_later_under_a_line_is_not_a_leading_note() {
        let mut parsed = document(vec![
            piece("甲乙", 0.0, 16.0, 100.0, 108.0),
            piece("丙丁", 17.0, 33.0, 100.0, 108.0),
            piece("戊", 17.0, 25.0, 92.0, 100.0),
            piece("己", 34.0, 42.0, 96.0, 104.0),
        ]);
        let tiers = vec![(0.0, 300.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["甲乙丙丁", "戊", "己"]);
    }

    /// 割注の片側が別の書体・色の字なら割注ではない（行の字のつなぎと同じ）。書体名の前の
    /// subset の印（「ABCDEF+」）の違いは同じ書体。
    #[test]
    fn a_split_note_takes_only_pieces_of_the_line_typeface() {
        let join = |lower_font: &str| {
            let font = |mut piece: ParsedTextElement, name: &str| {
                piece.font_name = Some(name.to_string());
                piece
            };
            let mut parsed = document(vec![
                font(
                    piece("農林中央金庫法（令和五年", 0.0, 96.0, 100.0, 108.0),
                    "ABCDEF+Mincho",
                ),
                font(piece("金融庁", 97.0, 136.0, 104.0, 112.0), "ABCDEF+Mincho"),
                font(piece("農林水産省", 97.0, 136.0, 96.0, 104.0), lower_font),
                font(
                    piece("告示第一号）", 137.0, 184.0, 100.0, 108.0),
                    "ABCDEF+Mincho",
                ),
            ]);
            let tiers = vec![(0.0, 300.0)];
            let pitches = Pitches::measure(&parsed, 0);
            join_line_fragments(&mut parsed, 0, &tiers, &pitches);
            parsed
                .text_elements
                .iter()
                .map(|text| text.text.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            join("GHIJKL+Mincho"),
            vec!["農林中央金庫法（令和五年金融庁農林水産省告示第一号）"]
        );
        assert!(join("ABCDEF+Gothic").contains(&"農林水産省".to_string()));
    }

    /// 割注の同じ側で続く字の間に表のマスの境の罫線があれば、別のマスの字なので割注ではない。
    #[test]
    fn a_rule_between_pieces_of_one_side_breaks_a_split_note() {
        let mut parsed = document(vec![
            piece("金融庁", 97.0, 121.0, 104.0, 112.0),
            piece("農林", 97.0, 113.0, 96.0, 104.0),
            piece("水産省", 117.0, 141.0, 96.0, 104.0),
            piece("告示第一号）", 142.0, 189.0, 100.0, 108.0),
        ]);
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 115.0,
                y0: 90.0,
                x1: 115.0,
                y1: 106.0,
            },
            stroke_width: 0.5,
            dashed: false,
        });
        let tiers = vec![(0.0, 300.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        assert!(
            parsed
                .text_elements
                .iter()
                .all(|text| !(text.text.contains("農林") && text.text.contains("水産省")))
        );
    }

    /// 割注の片側の長音記号（「サイバー」の「ー」、官報 1320）は字の枠を占めず、行の中央の字と
    /// みなすと割注がそこで切れる。行の幅の外に中心があれば割注の字として読む。
    #[test]
    fn a_small_mark_in_a_split_note_stays_with_its_side() {
        let mut parsed = document(vec![
            piece("を", 0.0, 8.0, 100.0, 108.0),
            piece("「カジノ委員", 9.0, 57.0, 104.0, 112.0),
            piece("サイバ", 9.0, 33.0, 96.0, 104.0),
            piece("ー", 34.0, 40.0, 96.0, 100.6),
            piece("通信", 41.0, 57.0, 96.0, 104.0),
            piece("」に改める。", 58.0, 106.0, 100.0, 108.0),
        ]);
        let tiers = vec![(0.0, 300.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["を「カジノ委員サイバー通信」に改める。"]);
    }

    /// 割注の片側は、反対側の長さに合わせて字間を空けて組むことがある（「（昭和五十五年［厚　生　省、
    /// ／運　輸　省、］令第一号）」、官報 0785）。空けた字も割注の字として右の行から読む。
    #[test]
    fn a_spaced_half_of_a_split_note_is_read_with_its_side() {
        let mut parsed = document(vec![
            piece("（昭和五十五年", 0.0, 50.0, 100.0, 107.6),
            piece("運", 51.0, 58.0, 96.0, 103.8),
            piece("輸", 67.0, 74.0, 96.0, 103.8),
            piece("省、", 83.0, 98.0, 96.0, 103.8),
            piece("厚", 51.0, 58.3, 104.0, 111.7),
            piece("生", 67.0, 74.3, 104.0, 111.7),
            piece("省、", 83.0, 98.3, 104.0, 111.7),
            piece("令第一号）", 99.0, 138.0, 100.0, 107.6),
        ]);
        let tiers = vec![(0.0, 300.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["（昭和五十五年厚生省、運輸省、令第一号）"]);
    }

    /// 4 行に積んだ連名の省名は、割注の外側の行も右の行から順に読む（「（昭和五十五年［総理府、／
    /// 厚生省、／運輸省、／建設省］令第一号）」、官報 0785）。隣の本文の行は加えない。
    #[test]
    fn rows_stacked_outside_a_split_note_are_read_with_the_note() {
        let mut parsed = document(vec![
            piece("前の本文の行がここまで続く", 0.0, 104.0, 122.7, 130.5),
            piece("総理府、", 51.0, 82.0, 112.0, 119.8),
            piece("厚生省、", 51.0, 82.0, 104.0, 111.8),
            piece("（昭和五十五年", 0.0, 50.0, 100.0, 107.8),
            piece("令第一号）", 83.0, 122.0, 100.0, 107.8),
            piece("運輸省、", 51.0, 82.0, 96.0, 103.8),
            piece("建", 51.0, 58.8, 88.0, 95.8),
            piece("設", 59.0, 66.8, 88.0, 95.8),
            piece("省", 67.0, 74.8, 88.0, 95.8),
            piece("次の本文の行がここまで続く", 0.0, 104.0, 77.2, 85.0),
        ]);
        let tiers = vec![(0.0, 300.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            [
                "前の本文の行がここまで続く",
                "（昭和五十五年総理府、厚生省、運輸省、建設省令第一号）",
                "次の本文の行がここまで続く"
            ]
        );
    }

    /// 行の初めに割注があり、前に行の字が無いもの（官報 1321 の「五）／第二十五条の十五の三）」」の
    /// 後に「に、…」が続く行）も、右の行・左の行の順に読み、行の字へ続ける。
    #[test]
    fn a_split_note_at_the_start_of_a_line_joins_the_line() {
        let mut parsed = document(vec![
            piece("第二十五条の十五の三）", 429.2, 516.0, 202.4, 210.1),
            piece("」", 513.1, 520.0, 202.4, 210.1),
            piece("五）", 429.6, 444.0, 210.4, 218.1),
            piece("に、「第四十四条の三」を", 517.8, 604.3, 206.4, 214.1),
        ]);
        let tiers = vec![(0.0, 800.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            vec!["五）第二十五条の十五の三）」に、「第四十四条の三」を"]
        );
    }

    /// 告示の見出しの連名の省名（官報 0422 の「金融庁／総務省」）は、行の初めの割注と同じく右の行・
    /// 左の行の順に読み、「告示第一号」へ続ける。前に「〇」があっても同じ。
    #[test]
    fn stacked_ministry_names_read_right_name_first() {
        let mut parsed = document(vec![
            piece("〇", 61.4, 68.4, 537.0, 544.5),
            piece("総務省", 69.3, 92.5, 533.0, 540.7),
            piece("金融庁", 69.2, 92.6, 541.0, 548.7),
            piece("告示第一号", 93.3, 132.6, 537.0, 544.6),
            piece("総務省", 389.3, 412.6, 533.0, 540.7),
            piece("金融庁", 389.4, 412.6, 541.1, 548.6),
            piece("告示第一号（郵政民営化法）", 413.3, 520.0, 536.9, 544.7),
        ]);
        let tiers = vec![(0.0, 800.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            vec![
                "〇金融庁総務省告示第一号",
                "金融庁総務省告示第一号（郵政民営化法）"
            ]
        );
    }

    /// 行間を空けずに組んだ表のセルの行（官報 0067。送りは字の大きさ）は、隣のセルの行が半行
    /// ずれて続いても割注ではない。セルの行どうしも、隣のセルの行ともつながない。
    #[test]
    fn solid_cell_lines_beside_a_half_line_column_are_not_a_split_note() {
        let mut parsed = document(vec![
            piece("鹿児島県曽於市、", 73.0, 401.0, 54.2, 62.7),
            piece("佐賀県嬉野市、", 73.0, 401.0, 62.2, 70.6),
            piece("熊本県球磨村、", 405.0, 461.0, 62.2, 70.6),
            piece("島根県奥出雲町、", 73.0, 401.0, 70.2, 78.7),
            piece("佐賀県鹿島市、", 405.0, 461.0, 70.2, 78.7),
            piece("告示別表第一の", 464.5, 780.5, 74.2, 82.6),
            piece("０１９０２１３の項", 464.5, 776.5, 66.2, 74.9),
            piece("０１９０１８５の項", 464.5, 776.5, 58.2, 66.9),
        ]);
        let tiers = vec![(0.0, 800.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            vec![
                "鹿児島県曽於市、",
                "佐賀県嬉野市、熊本県球磨村、",
                "島根県奥出雲町、佐賀県鹿島市、",
                "告示別表第一の",
                "０１９０２１３の項",
                "０１９０１８５の項"
            ]
        );
    }

    /// 割注の後の字は割注の終わりの後に始まる。2 行の見出しのセル（官報 0551 の「道路の種類／
    /// 道路の区域」）の途中に始まる字があっても、見出しを割注として読まない。
    #[test]
    fn a_line_starting_inside_two_stacked_lines_does_not_follow_them() {
        let mut parsed = document(vec![
            piece("道路の種類", 100.0, 140.0, 108.0, 116.0),
            piece("道路の区域", 100.0, 140.0, 100.0, 108.0),
            piece("路", 120.0, 128.0, 104.0, 112.0),
        ]);
        let tiers = vec![(0.0, 800.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        assert_eq!(parsed.text_elements.len(), 3);
    }

    /// 2 行に組んだ見出し（官報 0551 の「変更前／後別」）の後に、字面の小さい全角の欧字（座標の
    /// 表の「Ｃ」）が半行ずれて続いても、行の中央の字とみない。
    #[test]
    fn a_small_latin_letter_does_not_follow_a_two_line_label() {
        let mut parsed = document(vec![
            piece("後別", 181.3, 196.6, 190.0, 197.7),
            piece("変更前", 181.3, 204.6, 198.1, 205.7),
            piece("Ｃ", 203.8, 210.0, 193.9, 200.4),
        ]);
        let tiers = vec![(0.0, 800.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        assert_eq!(parsed.text_elements.len(), 3);
    }

    /// 2 行にまたがる字（座標の表の「前」）は、上下の行の間に置かれる。その字に続く字を、上の行・
    /// 下の行のどちらからも取らない（官報 0551 の「前ＢＡＤ三〇・七〇〜」）。
    #[test]
    fn a_label_between_two_lines_takes_no_piece_of_either() {
        let mut parsed = document(vec![
            piece("前", 0.0, 7.6, 104.0, 111.6),
            piece("Ａ", 9.0, 16.0, 108.0, 115.6),
            piece("三〇", 17.0, 31.0, 108.0, 115.6),
            piece("Ｂ", 9.0, 15.5, 100.0, 107.6),
            piece("一五", 17.0, 31.0, 100.0, 107.6),
            // 「前」の行の幅の中に中心がある小さな記号（官報 0339 の点）は、割注の終わりにならない。
            piece("・", 32.0, 36.0, 105.0, 109.0),
        ]);
        let tiers = vec![(0.0, 300.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["前", "Ａ三〇", "Ｂ一五・"]);
    }

    /// 句点の後に半角に詰めた閉じ括弧が別の文字片で続く行は、括弧をその場でつなぐ（官報 0005 の
    /// 座標）。句点を全角に戻した字の枠が括弧の終わりを越えると、括弧が行の終わりへ回る。
    #[test]
    fn a_squeezed_closing_bracket_after_a_period_stays_in_place() {
        let mut parsed = document(vec![
            piece("防災庁令 （告示を含む。 ", 269.3, 352.0, 231.8, 239.4),
            piece("） ", 349.1, 356.0, 231.8, 239.4),
            piece("・", 356.2, 360.0, 231.8, 236.5),
            piece("主務省令」 に、 「内", 361.4, 420.6, 231.8, 239.4),
        ]);
        let tiers = vec![(0.0, 500.0)];
        let pitches = Pitches::measure(&parsed, 0);
        join_line_fragments(&mut parsed, 0, &tiers, &pitches);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["防災庁令（告示を含む。）・主務省令」に、「内"]);
    }

    /// ページの上端の横罫線より上の横組みの柱は本文から外し、語の間の広い空きは全角の空白で
    /// 埋める。縦の行の字が罫線の上にあるときは柱とみなさない。
    #[test]
    fn the_running_head_above_the_top_rule_is_taken_out_of_the_body() {
        let rule = ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 38.0,
                y0: 785.0,
                x1: 558.0,
                y1: 785.0,
            },
            stroke_width: 0.6,
            dashed: false,
        };
        let mut parsed = document(vec![
            text("令和八年", 88.0, 788.0, 120.0, 798.0),
            text("官報", 268.0, 788.0, 290.0, 798.0),
            text("本文の縦の行", 500.0, 600.0, 510.0, 700.0),
        ]);
        parsed.graphics.push(rule.clone());
        take_running_head(&mut parsed, 0, (595.0, 842.0));
        let head = running_head(&parsed, 0)
            .iter()
            .map(|text| text.text.clone())
            .collect::<Vec<_>>();
        // 「令和八年」の字の枠の終わり（120）から「官報」（268）まで 148pt、8pt の字で 19 字分。
        assert_eq!(
            head,
            [format!("令和八年{}", "\u{3000}".repeat(19)), "官報".into()]
        );
        assert_eq!(parsed.text_elements[2].page, 0);

        let mut upright = document(vec![
            text("令和八年", 88.0, 788.0, 120.0, 798.0),
            text("縦の見出し", 300.0, 788.0, 308.0, 830.0),
        ]);
        upright.graphics.push(rule);
        take_running_head(&mut upright, 0, (595.0, 842.0));
        assert!(upright.text_elements.iter().all(|text| text.page == 0));
    }

    /// 縦書きのページの柱は字の大きさの行の高さで組み、header を上余白（最初の段の上端）より
    /// 下へ伸ばさない（伸ばすと LibreOffice が本文を下げ、どの段も短くなる）。
    #[test]
    fn the_vertical_running_head_is_set_on_its_font_size() {
        let body = "農業の担い手に対する経営安定のための交付金の交付に関する法律";
        let mut parsed = document(vec![
            text("令和八年", 88.0, 788.0, 120.0, 798.0),
            text("官報", 268.0, 786.0, 292.0, 798.0),
            text(body, 452.0, 400.0, 460.0, 780.0),
            text(body, 440.0, 400.0, 448.0, 780.0),
        ]);
        parsed.text_elements[1].font_size = 12.0;
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 38.0,
                y0: 785.0,
                x1: 558.0,
                y1: 785.0,
            },
            stroke_width: 0.6,
            dashed: false,
        });
        rotate(&mut parsed, None);
        let docx = crate::build_structured_docx_from_parsed(&parsed, &None, &[]).unwrap();
        let (_, header) = docx.docx.document.section_property.header.clone().unwrap();
        let xml = String::from_utf8(docx_rs::BuildXML::build(&header)).unwrap();
        assert!(xml.contains("官報"), "{xml}");
        assert!(
            xml.contains("<w:spacing w:line=\"240\" w:lineRule=\"exact\" />"),
            "{xml}"
        );
    }

    /// 浮かせた図の直下の横組みの添え書きは、行ごとに上から外す。
    #[test]
    fn captions_under_a_floating_picture_are_taken_out_by_row() {
        let mut parsed = document(vec![
            text("発行", 480.0, 618.0, 496.0, 626.0),
            text("内閣府", 510.0, 618.0, 534.0, 626.0),
            text("（原稿作成）", 476.0, 608.0, 540.0, 615.0),
            text("本文の縦の行", 400.0, 500.0, 410.0, 700.0),
        ]);
        parsed.image_elements.push(ParsedImageElement {
            page: 0,
            first_page_paint: false,
            bounds: ParsedBounds {
                x0: 474.0,
                y0: 638.0,
                x1: 548.5,
                y1: 775.5,
            },
            png_bytes: Vec::new(),
            width_px: 1,
            height_px: 1,
            floating: true,
            rotation_degrees: 0,
        });
        take_captions(&mut parsed, 0);
        let rows = captions(&parsed, 0)
            .iter()
            .map(|row| {
                row.iter()
                    .map(|text| text.text.as_str())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        assert_eq!(rows, [vec!["発行", "内閣府"], vec!["（原稿作成）"]]);
        assert_eq!(parsed.text_elements[3].page, 0);
    }

    /// 段を区切る罫線があるページでは、段の下端のページ番号の帯は罫線までの段に入る。
    #[test]
    fn a_separator_rule_keeps_page_numbers_with_their_tier() {
        let mut parsed = document(vec![
            piece("目次の項目", 0.0, 180.0, 100.0, 108.0),
            piece("一〇", 190.0, 198.0, 100.0, 108.0),
            piece("本文の行", 206.0, 400.0, 100.0, 108.0),
        ]);
        assert_eq!(
            detect_tiers(&parsed, 0, 842.0, 500.0).0,
            vec![(0.0, 180.0), (190.0, 198.0), (206.0, 400.0)]
        );
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 202.0,
                y0: 10.0,
                x1: 202.0,
                y1: 490.0,
            },
            stroke_width: 0.5,
            dashed: true,
        });
        assert_eq!(
            detect_tiers(&parsed, 0, 842.0, 500.0).0,
            vec![(0.0, 198.0), (206.0, 400.0)]
        );
    }

    /// 段の端の外に、端の罫線をまたぐ字しか無ければ、その罫線は段を区切らない（官報 0530。
    /// 表の上端の罫線の外へ行の頭「則九」が半分出て、その 2 字だけの段ができた）。
    #[test]
    fn a_line_head_across_a_table_edge_is_not_a_tier() {
        let mut parsed = document(vec![
            piece("則九", 61.5, 76.4, 529.0, 537.0),
            piece("人事院は、一般職の職員", 69.6, 228.0, 541.0, 549.0),
            piece("下の段の本文", 430.0, 780.0, 541.0, 549.0),
        ]);
        for x in [57.0, 69.5, 425.0] {
            parsed.graphics.push(ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: x,
                    y0: 46.0,
                    x1: x,
                    y1: 549.0,
                },
                stroke_width: 0.36,
                dashed: false,
            });
        }
        assert_eq!(
            detect_tiers(&parsed, 0, 842.0, 595.0).0,
            vec![(61.5, 228.0), (430.0, 780.0)]
        );
        // 罫線の外にまるごと置いた字があれば、段の区切り。
        parsed
            .text_elements
            .push(piece("柱", 58.0, 66.0, 100.0, 108.0));
        assert_eq!(detect_tiers(&parsed, 0, 842.0, 595.0).0.len(), 3);
    }

    /// 原本の半角の括弧・漢数字も全角で組まれるので、行末のページ番号の前の空白は、
    /// 組んだ行が段の終わりを越えない数にする。
    #[test]
    fn line_end_numbers_are_padded_to_fit_the_tier() {
        let mut parsed = document(vec![
            piece("（中部六二）", 0.0, 44.0, 100.0, 108.0),
            piece("一〇", 92.0, 100.0, 100.0, 108.0),
        ]);
        let tiers = vec![(0.0, 100.0)];
        let pitches = Pitches::measure(&parsed, 0);
        pad_row_gaps(&mut parsed, 0, &tiers, &pitches);
        assert_eq!(
            parsed.text_elements[0].text,
            "（中部六二）\u{3000}\u{3000}\u{3000}\u{3000}"
        );
    }

    /// 原本で上下に重ねた横組みの 2 行は、上の行から続けて組み、段の終わりを越えない。
    #[test]
    fn stacked_horizontal_runs_follow_each_other_inside_the_tier() {
        let mut parsed = document(vec![
            piece("発行内閣府", 193.0, 202.0, 470.0, 515.0),
            piece("（原稿作成国立印刷局）", 205.0, 212.0, 455.0, 530.0),
        ]);
        collapse_horizontal_runs(&mut parsed, 0, &[(61.0, 238.0)]);
        let bounds = parsed
            .text_elements
            .iter()
            .map(|text| (text.bounds.x0, text.bounds.x1))
            .collect::<Vec<_>>();
        assert_eq!(bounds, vec![(110.0, 150.0), (150.0, 238.0)]);
    }

    /// 縦の行の中の括弧付きのローマ数字は、2 字の「(xi)」や字ごとに分かれた「(xvi)」でも 1 字の
    /// 枠に組む（官報 0775。文字片が横長と言えないので、縦の行の字とみなすと括弧だけが離れる）。
    #[test]
    fn a_short_roman_numeral_between_parentheses_takes_one_em() {
        let mut parsed = document(vec![
            text("とし、", 65.0, 443.5, 89.0, 451.5),
            text("(", 89.2, 435.8, 97.6, 439.8),
            text("xi", 89.9, 440.0, 95.8, 446.9),
            text(")", 89.2, 447.1, 97.6, 451.1),
            text("から", 98.0, 439.5, 114.0, 447.5),
            text("(", 117.2, 435.4, 125.6, 439.4),
            text("x", 117.9, 439.5, 125.8, 444.5),
            text("v", 117.9, 444.4, 125.8, 448.9),
            text("i", 117.9, 448.9, 125.8, 451.4),
            text(")", 117.2, 451.3, 125.6, 455.3),
            // 「xx」は括弧の半分より低い。
            text("(", 133.2, 440.4, 141.6, 444.4),
            text("xx", 136.0, 444.7, 139.8, 454.1),
            text(")", 133.2, 454.3, 141.6, 458.3),
        ]);
        collapse_horizontal_runs(&mut parsed, 0, &[(60.0, 780.0)]);
        let one_em = vertical_punctuation::mark_tate_chu_yoko;
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.clone())
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            [
                "とし、".to_string(),
                one_em("(xi)"),
                "から".into(),
                one_em("(xvi)"),
                one_em("(xx)")
            ]
        );
    }

    /// 縦の行の中に組んだ縦中横（「MHz」）は、間に縦の字があれば続けて組まずに、それぞれの
    /// 位置に置く（官報 0047 の座標。続けて組むと行が途中で切れる）。
    #[test]
    fn inline_horizontal_units_stay_in_place() {
        let mut parsed = document(vec![
            piece("MHz", 100.0, 106.0, 447.9, 466.1),
            piece("を超え一、二六〇", 108.0, 170.0, 453.0, 461.0),
            piece("MHz", 180.0, 186.0, 447.9, 466.1),
        ]);
        collapse_horizontal_runs(&mut parsed, 0, &[(61.0, 420.0)]);
        let starts = parsed
            .text_elements
            .iter()
            .map(|text| text.bounds.x0)
            .collect::<Vec<_>>();
        assert_eq!(starts, vec![100.0, 108.0, 180.0]);
    }

    /// 行の頭の側の用紙の端まで続く線は、前のページから続く新旧対照表の行の罫線で、段を区切る
    /// 罫線にしない（官報 0636。区切りにすると、改正後と改正前の欄が別々の段になる）。表の最初と
    /// 最後の罫線だけは、その段の両端にする（官報 0009）。
    #[test]
    fn rules_running_to_the_line_head_edge_do_not_separate_tiers() {
        let line = |x: f32, y0: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0,
                x1: x,
                y1,
            },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut parsed = document(Vec::new());
        parsed.graphics = vec![
            line(425.0, 46.0, 549.0),
            line(437.5, 46.0, 595.0),
            line(609.0, 46.0, 595.0),
            line(780.5, 46.0, 595.0),
        ];
        assert_eq!(separators(&parsed, 0, 595.0), vec![425.0, 437.5, 780.5]);
    }

    /// 区切りの罫線が題字の囲みで途切れて短くても、前のページから続く表の最初と最後の行の罫線
    /// （切れ端に分けて引かれ、題字の囲みが横切るもの）で段を分ける（官報 0009）。
    #[test]
    fn a_continued_table_bounds_its_tier_when_the_separator_is_short() {
        let line = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut parsed = document(Vec::new());
        parsed.graphics = vec![
            line(425.0, 46.0, 425.0, 439.0),
            line(437.5, 46.0, 437.5, 374.9),
            line(437.5, 374.9, 437.5, 595.0),
            line(780.5, 46.0, 780.5, 374.9),
            line(780.5, 374.9, 780.5, 595.0),
            // 両方の段にまたがる題字の囲み
            line(69.5, 482.6, 780.5, 482.6),
        ];
        assert_eq!(separators(&parsed, 0, 595.0), vec![437.5, 780.5]);
    }

    /// 前後のページへ続く新旧対照表の、行の罫線だけが並ぶ続きは、両端を閉じる。用紙の端の側は
    /// ページの字より先へ出さずに閉じ、行の罫線もそこで切る（官報 0636）。
    #[test]
    fn a_table_continued_from_both_pages_is_closed_at_both_ends() {
        let rule = |x: f32, y0: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0,
                x1: x,
                y1,
            },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut parsed = document(vec![
            text("改正後の欄", 500.0, 60.0, 508.0, 540.0),
            text("改正前の欄", 700.0, 60.0, 708.0, 300.0),
        ]);
        parsed.graphics = vec![
            rule(437.5, 46.0, 595.0),
            rule(609.0, 46.0, 595.0),
            rule(780.5, 46.0, 595.0),
        ];
        close_cut_tables(&mut parsed, 0, 595.0, 2);
        let bounds = parsed
            .graphics
            .iter()
            .map(|graphic| {
                let b = graphic.bounds;
                (b.x0, b.y0, b.x1, b.y1)
            })
            .collect::<Vec<_>>();
        assert_eq!(
            bounds,
            vec![
                (437.5, 46.0, 437.5, 540.0),
                (609.0, 46.0, 609.0, 540.0),
                (780.5, 46.0, 780.5, 540.0),
                (437.5, 46.0, 780.5, 46.0),
                (437.5, 540.0, 780.5, 540.0),
            ]
        );
    }

    /// 見出しの囲みの所で切れ端に分けて引いた区切りの罫線は、つないで測り、少し短くても段を
    /// 区切る（官報 0058。つなぐと 0.75、1 本だけなら 0.8 に満たない線は区切りにしない）。
    #[test]
    fn a_separator_drawn_in_pieces_is_joined() {
        let line = |x: f32, y0: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0,
                x1: x,
                y1,
            },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut parsed = document(Vec::new());
        parsed.graphics = vec![line(425.0, 101.0, 323.4), line(425.0, 323.4, 549.0)];
        assert_eq!(separators(&parsed, 0, 595.0), vec![425.0]);
        parsed.graphics = vec![line(425.0, 101.0, 549.0)];
        assert!(separators(&parsed, 0, 595.0).is_empty());
        parsed.graphics.push(line(425.0, 101.0, 549.0));
        assert!(separators(&parsed, 0, 595.0).is_empty());

        // ほぼ同じ位置で描かれた切れ端は、回転座標での上下順につなぐ。
        parsed.graphics = vec![line(425.0, 323.4, 549.0), line(425.2, 101.0, 323.4)];
        assert_eq!(separators(&parsed, 0, 595.0), vec![425.1]);

        // つないで初めて候補になる罫線が行末側で裁ち落とされているときは、表の行罫線を疑う。
        parsed.graphics = vec![
            line(241.0, 0.0, 322.571),
            line(241.0, 322.571, 549.0),
            line(425.0, 46.0, 549.0),
        ];
        assert_eq!(separators(&parsed, 0, 595.0), vec![425.0]);
    }

    /// 同じ高さに並ぶ細かい表罫線の中では、用紙の枠を広く等分する罫線だけを段の境にする。
    #[test]
    fn a_joined_rule_can_divide_a_parallel_group_into_page_bands() {
        let line = |x: f32, y0: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0,
                x1: x,
                y1,
            },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut parsed = document(Vec::new());
        parsed.graphics = vec![line(57.0, 37.5, 557.5), line(793.0, 37.5, 557.5)];
        for x in [
            69.5, 83.25, 155.25, 411.25, 425.0, 438.75, 510.75, 766.75, 780.5,
        ] {
            parsed
                .graphics
                .extend([line(x, 46.0, 283.46), line(x, 283.46, 549.0)]);
        }
        assert_eq!(separators(&parsed, 0, 595.0), vec![57.0, 425.0, 793.0]);
    }

    /// 段の高さいっぱいの表の行の罫線は、表の列の罫線が横切るので段を区切る罫線にしない
    /// （官報 0223 の回した座標。区切りにすると段が細く分かれ、表が組めない）。
    #[test]
    fn table_row_rules_crossed_by_column_rules_do_not_separate_tiers() {
        let line = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut parsed = document(Vec::new());
        parsed.graphics = vec![
            line(425.0, 46.0, 425.0, 549.0),
            line(189.0, 0.0, 189.0, 549.0),
            line(69.5, 0.0, 69.5, 549.0),
            line(69.5, 100.0, 412.5, 100.0),
        ];
        assert_eq!(separators(&parsed, 0, 595.0), vec![69.5, 425.0]);
    }

    /// 続く表（官報 0759）の開いた辺の破線の対の間の罫線は、表の列の罫線で段を区切らない。
    /// 欄の字が短い値の表（官報 0682）は、行を欄ごとにそろえるため段に分けたまま残す。
    #[test]
    fn rules_between_dashed_open_edges_of_a_continued_table_do_not_separate_tiers() {
        let line = |x: f32, dashed: bool| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0: 46.0,
                x1: x,
                y1: 549.0,
            },
            stroke_width: 0.36,
            dashed,
        };
        let rules = || {
            vec![
                line(69.5, false),
                line(81.25, true),
                line(83.25, false),
                line(307.25, false),
                line(411.25, false),
                line(413.25, true),
                line(425.0, false),
            ]
        };
        let mut parsed = document(vec![
            piece("北海道増毛町、北海道", 100.0, 108.0, 60.0, 300.0),
            piece("0040056の項、", 350.0, 358.0, 60.0, 200.0),
        ]);
        parsed.graphics = rules();
        assert_eq!(separators(&parsed, 0, 595.0), vec![69.5, 425.0]);

        let mut parsed = document(vec![
            piece("酸素濃度測定器", 100.0, 108.0, 60.0, 300.0),
            piece("一", 350.0, 358.0, 60.0, 68.0),
            piece("五", 350.0, 358.0, 80.0, 88.0),
        ]);
        parsed.graphics = rules();
        assert_eq!(
            separators(&parsed, 0, 595.0),
            vec![69.5, 81.25, 83.25, 307.25, 411.25, 413.25, 425.0]
        );
    }

    /// 短い罫線が多くても、ほぼ全幅を横切る図形についてだけ交差を調べる。
    #[test]
    fn only_full_span_graphics_need_a_separator_crossing_check() {
        let line = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut parsed = document(vec![piece("―", 30.0, 30.0, 0.0, 549.0)]);
        parsed.graphics = vec![
            line(425.0, 46.0, 425.0, 549.0),
            line(189.0, 0.0, 189.0, 549.0),
            line(69.5, 100.0, 412.5, 100.0),
        ];
        parsed
            .graphics
            .extend((0..1200).map(|_| line(500.0, 1.0, 500.0, 2.0)));
        SEPARATOR_CROSSING_CHECKS.with(|count| count.set(0));
        assert_eq!(separators(&parsed, 0, 595.0), vec![30.0, 425.0]);
        assert_eq!(SEPARATOR_CROSSING_CHECKS.with(|count| count.get()), 2);
    }

    /// 段に分けた行の表の罫線は、全高の範囲へ伸びていても段の側で切る。官報 0756 は段を
    /// またぐ表を clip で切って描き、上の段の罫線の見えない先が全高の範囲の見出しの下まで届く。
    /// 切らないと段の表がその長さで組まれ、全高の範囲を次のページへ送る。
    #[test]
    fn tier_rules_stop_at_the_full_height_region() {
        let line = |x: f32, y0: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0,
                x1: x,
                y1,
            },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut parsed = document(Vec::new());
        parsed.graphics = vec![
            line(70.0, 171.0, 372.0),
            line(90.0, 300.0, 400.0),
            line(120.0, 20.0, 180.0),
        ];
        let region = FullHeightRegion {
            rule_x: 300.0,
            rows: (222.0, 549.0),
            first: false,
            frame: None,
            tier_frame: None,
        };
        clip_tier_graphics(&mut parsed, 0, &region);
        let spans = parsed
            .graphics
            .iter()
            .map(|graphic| (graphic.bounds.y0, graphic.bounds.y1))
            .collect::<Vec<_>>();
        assert_eq!(spans, [(222.0, 372.0), (300.0, 400.0), (20.0, 180.0)]);
    }

    /// 罫線の無い上下の小段の行は、行の多い方の行の位置にそろえる（官報 0156。行送りの違う
    /// 小段の行が交互に並ぶと、段の行の数が倍になる）。
    #[test]
    fn sub_tier_rows_are_aligned_to_the_longer_side() {
        let mut texts = Vec::new();
        for row in 0..5 {
            let y = 500.0 - 14.0 * row as f32;
            texts.push(piece("上の小段の行", 0.0, 170.0, y - 4.0, y + 4.0));
        }
        for row in 0..6 {
            let y = 507.0 - 12.0 * row as f32;
            texts.push(piece("下の小段の行", 180.0, 350.0, y - 4.0, y + 4.0));
        }
        let mut parsed = document(texts);
        align_sub_tier_rows(&mut parsed, 0, &[(0.0, 360.0)]);
        let upper = parsed.text_elements[..5]
            .iter()
            .map(|text| (text.bounds.y0 + text.bounds.y1) / 2.0)
            .collect::<Vec<_>>();
        assert_eq!(upper, [507.0, 495.0, 483.0, 471.0, 459.0]);
        // 小段の範囲に罫線が通れば（罫線の無い表でない表）、変えない。
        let mut ruled = document(parsed.text_elements.clone());
        for text in &mut ruled.text_elements[..5] {
            text.bounds.y0 -= 6.0;
            text.bounds.y1 -= 6.0;
        }
        ruled.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 175.0,
                y0: 440.0,
                x1: 175.0,
                y1: 520.0,
            },
            stroke_width: 0.5,
            dashed: false,
        });
        let before = ruled.text_elements.clone();
        align_sub_tier_rows(&mut ruled, 0, &[(0.0, 360.0)]);
        assert_eq!(ruled.text_elements, before);
    }

    /// 半分以上の行の位置がそろっても、ずれた行が多ければ小段の行をそろえる（官報 0655 で、
    /// ずれた行が交互に並んで段の行の数が増え、末尾の字が描画されない）。
    #[test]
    fn sub_tiers_with_many_offset_rows_are_aligned() {
        let upper_rows = (0..4)
            .map(|row| 500.0 - 12.0 * row as f32)
            .chain((1..9).map(|row| 452.0 - 14.0 * row as f32))
            .collect::<Vec<_>>();
        let mut texts = upper_rows
            .iter()
            .map(|y| piece("上の小段の行", 0.0, 170.0, y - 4.0, y + 4.0))
            .collect::<Vec<_>>();
        for row in 0..13 {
            let y = 500.0 - 12.0 * row as f32;
            texts.push(piece("下の小段の行", 180.0, 350.0, y - 4.0, y + 4.0));
        }
        let mut parsed = document(texts);
        align_sub_tier_rows(&mut parsed, 0, &[(0.0, 360.0)]);
        let upper = parsed.text_elements[..12]
            .iter()
            .map(|text| (text.bounds.y0 + text.bounds.y1) / 2.0)
            .collect::<Vec<_>>();
        let lower = (0..12)
            .map(|row| 500.0 - 12.0 * row as f32)
            .collect::<Vec<_>>();
        assert_eq!(upper, lower);
    }

    /// もう片方の小段の行の無い空きに置いた行（制定文の後に並ぶ大臣の連名、官報 0785）は、
    /// 行の番号が違っても動かさない。
    #[test]
    fn rows_beside_blank_rows_of_the_other_side_stay_in_place() {
        let mut texts = [500.0, 489.0, 478.0, 380.0, 369.0, 358.0, 347.0, 336.0]
            .iter()
            .map(|y| piece("本文の行", 0.0, 170.0, y - 4.0, y + 4.0))
            .collect::<Vec<_>>();
        for row in 0..7 {
            let y = 478.0 - 10.7 * row as f32;
            texts.push(piece("総務大臣", 280.0, 350.0, y - 4.0, y + 4.0));
        }
        let mut parsed = document(texts);
        let before = parsed.text_elements.clone();
        align_sub_tier_rows(&mut parsed, 0, &[(0.0, 360.0)]);
        assert_eq!(parsed.text_elements, before);
    }

    /// 幅の異なる行で区切り位置の候補が複数あっても、段の行順は一度だけ求める。
    #[test]
    fn sub_tier_candidates_share_a_single_row_sort() {
        let mut texts = Vec::new();
        for row in 0..5 {
            let y = 500.0 - 14.0 * row as f32;
            texts.push(piece(
                "上の小段の行",
                0.0,
                145.0 + 5.0 * row as f32,
                y - 4.0,
                y + 4.0,
            ));
        }
        for row in 0..6 {
            let y = 507.0 - 12.0 * row as f32;
            texts.push(piece("下の小段の行", 180.0, 350.0, y - 4.0, y + 4.0));
        }
        let mut parsed = document(texts);
        SUB_TIER_SORTS.with(|sorts| sorts.set(0));
        align_sub_tier_rows(&mut parsed, 0, &[(0.0, 360.0)]);
        let upper = parsed.text_elements[..5]
            .iter()
            .map(|text| (text.bounds.y0 + text.bounds.y1) / 2.0)
            .collect::<Vec<_>>();
        assert_eq!(upper, [507.0, 495.0, 483.0, 471.0, 459.0]);
        assert_eq!(SUB_TIER_SORTS.with(|sorts| sorts.get()), 1);
    }

    /// テスト用の、回した座標で縦の細い罫線。
    fn vertical_rule(x: f32, y0: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0,
                x1: x,
                y1,
            },
            stroke_width: 0.5,
            dashed: false,
        }
    }

    /// 段の一部の行だけに引いた区切りの罫線（官報 0074 の上の段の y=241、x 123〜549）で上下に
    /// 分けた小段も、行の多い方の行にそろえる。
    #[test]
    fn sub_tiers_split_by_a_partial_separator_rule_are_aligned() {
        let mut texts = Vec::new();
        for row in 0..5 {
            let y = 500.0 - 14.0 * row as f32;
            texts.push(piece("上の小段の行", 0.0, 170.0, y - 4.0, y + 4.0));
        }
        for row in 0..6 {
            let y = 507.0 - 12.0 * row as f32;
            texts.push(piece("下の小段の行", 180.0, 350.0, y - 4.0, y + 4.0));
        }
        let mut parsed = document(texts);
        parsed.graphics.push(vertical_rule(175.0, 123.0, 549.0));
        align_sub_tier_rows(&mut parsed, 0, &[(0.0, 360.0)]);
        let upper = parsed.text_elements[..5]
            .iter()
            .map(|text| (text.bounds.y0 + text.bounds.y1) / 2.0)
            .collect::<Vec<_>>();
        assert_eq!(upper, [507.0, 495.0, 483.0, 471.0, 459.0]);
    }

    /// 小段の行のそろえは、区切りの罫線の行の範囲で止め、区切りをまたぐ文字片のある行も
    /// 含めない（官報 0677。区切りの罫線の先の「〇国土交通省告示…」と、「・」で文字片の切れた
    /// 「独立行政法人…保有」「・債務返済機構に…」の行が、下の小段の行の位置へ動いて重なった）。
    #[test]
    fn rows_past_the_partial_separator_rule_are_not_sub_tier_rows() {
        let mut texts = Vec::new();
        for row in 0..5 {
            let y = 500.0 - 14.0 * row as f32;
            texts.push(piece("上の小段の行", 0.0, 170.0, y - 4.0, y + 4.0));
        }
        texts.push(piece("〇国土交通省告示", 0.0, 100.0, 416.0, 424.0));
        texts.push(piece("独立行政法人の保有", 0.0, 110.0, 402.0, 410.0));
        texts.push(piece("・債務返済機構において", 110.0, 350.0, 402.0, 410.0));
        for row in 0..6 {
            let y = 507.0 - 12.0 * row as f32;
            texts.push(piece("下の小段の行", 180.0, 350.0, y - 4.0, y + 4.0));
        }
        let mut parsed = document(texts.clone());
        parsed.graphics.push(vertical_rule(175.0, 430.0, 700.0));
        align_sub_tier_rows(&mut parsed, 0, &[(0.0, 360.0)]);
        let center = |text: &ParsedTextElement| (text.bounds.y0 + text.bounds.y1) / 2.0;
        let upper = parsed.text_elements[..5]
            .iter()
            .map(center)
            .collect::<Vec<_>>();
        assert_eq!(upper, [507.0, 495.0, 483.0, 471.0, 459.0]);
        let below = parsed.text_elements[5..8]
            .iter()
            .map(center)
            .collect::<Vec<_>>();
        assert_eq!(below, [420.0, 406.0, 406.0]);
    }

    /// 縦の行の中の横組みの番号「(xvii)」は、小段の行をそろえる前に括弧とつなぐ。括弧は番号の
    /// 右と左にあって行の中心がずれているので、先にそろえると別の行として動き、番号から離れる
    /// （官報 0775）。
    #[test]
    fn upright_numbers_join_their_brackets_before_rows_are_aligned() {
        let mut texts = vec![piece("段の全高の行の本文", 556.0, 564.0, 420.0, 780.0)];
        for x in [500.0, 480.0, 460.0, 415.0, 395.0] {
            texts.push(piece(
                "上の小段の行の本文です",
                x - 4.0,
                x + 4.0,
                630.0,
                780.0,
            ));
        }
        for row in 0..9 {
            let x = 507.0 - 20.0 * row as f32;
            texts.push(piece(
                "下の小段の行の本文です",
                x - 4.0,
                x + 4.0,
                420.0,
                590.0,
            ));
        }
        for (body, x0, x1) in [
            ("(", 427.0, 431.0),
            ("xvii", 431.0, 449.0),
            (")", 449.0, 453.0),
        ] {
            texts.push(piece(body, x0, x1, 612.0, 618.0));
        }
        let mut parsed = document(texts);
        rotate(&mut parsed, None);
        assert!(is_vertical(&parsed.pages[0]));
        let number = parsed
            .text_elements
            .iter()
            .find(|text| text.text.contains("xvii"))
            .unwrap();
        let mut body = number.text.clone();
        vertical_punctuation::unmark(&mut body);
        assert!(body.starts_with("(xvii)"), "{body}");
    }

    /// 小段の区切りの罫線をまたぐ同じ行の文字片の間は、全角の空白で埋めて 1 行にする（官報
    /// 0074）。同じ長さの罫線が並ぶ表の行の罫線の間は埋めない。
    #[test]
    fn gaps_across_a_partial_separator_rule_are_padded() {
        let pieces = || {
            vec![
                piece("北緯二八度", 0.0, 40.0, 500.0, 508.0),
                piece("在しないこと", 120.0, 168.0, 500.0, 508.0),
            ]
        };
        let tiers = vec![(0.0, 360.0)];
        let mut parsed = document(pieces());
        parsed.graphics.push(vertical_rule(80.0, 123.0, 549.0));
        let pitches = Pitches::measure(&parsed, 0);
        pad_row_gaps(&mut parsed, 0, &tiers, &pitches);
        assert_eq!(
            parsed.text_elements[0].text,
            format!("北緯二八度{}", "\u{3000}".repeat(10))
        );
        let mut table = document(pieces());
        table.graphics.push(vertical_rule(80.0, 123.0, 549.0));
        table.graphics.push(vertical_rule(100.0, 123.0, 549.0));
        let pitches = Pitches::measure(&table, 0);
        pad_row_gaps(&mut table, 0, &tiers, &pitches);
        assert_eq!(table.text_elements[0].text, "北緯二八度");
    }

    /// 表の枠の中の区切りの罫線の手前の短い文字片（官報 0050 の行の終わりの縦中横「MHz」）は、
    /// 埋めると文字片の中央が罫線の先へ出て、表の隣のマスの字になる。埋めずに原本の位置に残す。
    #[test]
    fn a_short_piece_before_a_cell_rule_is_not_padded_past_it() {
        let mut parsed = document(vec![
            piece("以上二、四八三・五", 0.0, 70.3, 500.0, 508.0),
            piece("\u{fdd0}MHz\u{fdd1}", 72.3, 80.3, 500.0, 508.0),
            piece("十九条の十四", 131.1, 179.1, 500.0, 508.0),
        ]);
        parsed.graphics.push(vertical_rule(85.0, 123.0, 549.0));
        let mut open = parsed.clone();
        // 表の枠の内の線（区切りの罫線の端を横切る）。
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 0.0,
                y0: 123.0,
                x1: 360.0,
                y1: 123.0,
            },
            stroke_width: 0.5,
            dashed: false,
        });
        let tiers = vec![(0.0, 360.0)];
        let pitches = Pitches::measure(&parsed, 0);
        pad_row_gaps(&mut parsed, 0, &tiers, &pitches);
        let unit = &parsed.text_elements[1];
        assert_eq!(unit.text, "\u{fdd0}MHz\u{fdd1}");
        assert_eq!(unit.bounds.x1, 80.3);
        // 端の開いた小段の区切り（二つの公告の間）は埋めて 1 行にする。
        pad_row_gaps(&mut open, 0, &tiers, &pitches);
        assert!(open.text_elements[1].text.ends_with('\u{3000}'));
    }

    /// 段の半分に満たない行だけを分ける区切りの罫線（官報 0062 の上の段の y=241、x 299〜549）も
    /// 小段の区切り。
    #[test]
    fn a_separator_over_less_than_half_the_lines_is_a_sub_tier_separator() {
        let mut parsed = document(Vec::new());
        parsed.graphics.push(vertical_rule(241.0, 299.0, 549.0));
        assert_eq!(sub_tier_separators(&parsed, 0).len(), 1);
    }

    /// 次の文字片の手前にその文字片のルビがあっても、ルビを越えて間を埋める（官報 0632 の表の
    /// 最後の行の「四日」と、2 行目に送った「合」）。
    #[test]
    fn ruby_before_the_next_fragment_does_not_stop_padding() {
        let mut ruby = piece("ごう", 504.4, 512.4, 54.5, 58.5);
        ruby.font_size = 4.0;
        let mut parsed = document(vec![
            piece("四日", 436.0, 451.9, 51.0, 59.0),
            ruby,
            piece("合", 507.9, 515.9, 46.5, 54.5),
        ]);
        let tiers = vec![(429.0, 800.0)];
        let pitches = Pitches::measure(&parsed, 0);
        pad_row_gaps(&mut parsed, 0, &tiers, &pitches);
        assert!(parsed.text_elements[0].text.starts_with("四日\u{3000}"));
    }

    /// 表のマスの境目の罫線をまたいで空白で埋めない。
    #[test]
    fn gaps_across_a_cell_rule_stay_apart() {
        let mut parsed = document(vec![
            piece("改正後", 0.0, 24.0, 100.0, 108.0),
            piece("改正前", 72.0, 96.0, 100.0, 108.0),
        ]);
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 50.0,
                y0: 90.0,
                x1: 50.0,
                y1: 120.0,
            },
            stroke_width: 0.5,
            dashed: false,
        });
        let tiers = vec![(0.0, 200.0)];
        let pitches = Pitches::measure(&parsed, 0);
        pad_row_gaps(&mut parsed, 0, &tiers, &pitches);
        assert_eq!(parsed.text_elements[0].text, "改正後");
    }

    /// 横組みのページは回さない。
    #[test]
    fn horizontal_pages_stay_as_they_are() {
        let body = "農業の担い手に対する経営安定のための交付金の交付に関する法律";
        let mut parsed = document(vec![
            text(body, 60.0, 700.0, 440.0, 708.0),
            text(body, 60.0, 688.0, 440.0, 696.0),
        ]);
        rotate(&mut parsed, None);
        assert!(!is_vertical(&parsed.pages[0]));
        assert_eq!(parsed.text_elements[0].bounds.x0, 60.0);
    }

    /// 回した座標の余白は、原本の向きの余白に戻す。
    #[test]
    fn physical_layout_maps_margins_back_to_the_portrait_page() {
        let page = ParsedPage {
            page_number: 0,
            width: 842.0,
            height: 1190.0,
            rotation: MARK + 720,
        };
        let margin = PageMargin::new().top(100).left(200).right(0).bottom(0);
        let ((width, height), physical) = physical_layout(&page, (16840, 23800), margin);
        assert_eq!((width, height), (11900, 16840));
        assert_eq!(
            (physical.top, physical.right, physical.bottom, physical.left),
            (200, 100, 0, 0)
        );
    }
}
