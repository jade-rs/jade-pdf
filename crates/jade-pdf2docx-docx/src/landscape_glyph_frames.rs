//! 横長のページ（回して見るページ）の、罫線用フォントの字を縦に積んで描いた枠の左の辺を見つける。
//!
//! 官報の「本号で公布された法令のあらまし」のページ（官報 0029・0796 など）は、本文を囲む飾りの枠を
//! 罫線用フォント（MFHSLine）の 1 字ずつの字で描き、左の余白の縦の柱はその枠の左の辺より左にある。
//! 枠の字は罫線の graphics にならず、字として除かれる（`map_known_private_use_glyphs`）ので、除く前に
//! 辺の位置を記録し、柱を見分ける縦罫線の代わりに使う（[`super::place_landscape_running_heads`]）。
use super::*;

/// 横長のページごとの、罫線用フォントの字で描いた枠の左の辺の左端の x（表示座標）。
pub(crate) type GlyphFrameEdges = BTreeMap<usize, f32>;

/// 罫線用フォントの字を縦に積んだ列のうち、ページの左の余白（表示の幅の
/// [`RUNNING_HEAD_ZONE`] 以内）にあり、ページの高さの [`LANDSCAPE_HEAD_RULE_SPAN`] 以上を
/// 覆う列の左端を、横長のページごとに返す。
///
/// 列は左端の x（1pt 単位に丸める）が同じ字の集まりとし、覆う高さは字の高さの和で測る。字は
/// 1 字ずつの字（幅が字の大きさ以下）に限る（長い罫線の字は [`super::keep_divider_glyphs`] が扱う）。
pub(crate) fn find(parsed: &ParsedDocument) -> GlyphFrameEdges {
    let mut edges = GlyphFrameEdges::new();
    for page in parsed
        .pages
        .iter()
        .filter(|page| !is_vertical(page) && matches!(page.rotation.rem_euclid(360), 90 | 270))
    {
        let (width, height) = parsed_page_display_size_points(page);
        // 左端の x（丸めた値）→（左端の x、覆う高さ）。
        let mut columns = BTreeMap::<i32, (f32, f32)>::new();
        for text in parsed.text_elements.iter().filter(|text| {
            text.page == page.page_number && is_rule_font(text) && !text.text.trim().is_empty()
        }) {
            let bounds = normalized_bounds(text.bounds);
            if bounds.x1 > RUNNING_HEAD_ZONE * width || bounds.x1 - bounds.x0 > text.font_size {
                continue;
            }
            let column = columns
                .entry(bounds.x0.round() as i32)
                .or_insert((bounds.x0, 0.0));
            column.0 = column.0.min(bounds.x0);
            column.1 += bounds.y1 - bounds.y0;
        }
        if let Some(x) = columns
            .into_values()
            .filter(|(_, covered)| *covered >= LANDSCAPE_HEAD_RULE_SPAN * height)
            .map(|(x, _)| x)
            .reduce(f32::min)
        {
            edges.insert(page.page_number, x);
        }
    }
    edges
}
