//! SDKが原本の文字片の一部を別の順に読んだ範囲で、原本の文字片の本文を保つ。
use super::{Page, ParsedTextElement, nonspace_count};

/// 原本の `start` 番目から続く、SDKの読順の文字と本文が食い違う文字片の終わり（排他）。
///
/// 食い違う文字片の範囲が、同じ位置に同じ本文を持つSDKの文字片の並べ替えだけでできている
/// とき（縦書きの段落の行をSDKが別の順に読んだ場合など）か、SDKの片がどれも原本の片の中にあり
/// 片ごとに並べ直すと原本の本文になるとき（[`super::cover::rebuilds`]）に、その範囲の終わりを返す。原本の
/// 本文はSDKと同じ字なので、読順の字を順に割り当てずに原本の本文を保てる。並べ替えでなければ
/// `start` を返す。
pub(super) fn kept_run_end(
    source: &[ParsedTextElement],
    native: &[ParsedTextElement],
    start: usize,
    page: &Page,
) -> usize {
    let Some(first) = source.get(start) else {
        return start;
    };
    let mut offset = page.offset;
    let mut end = start;
    while let Some(element) = source.get(end) {
        if element.page != first.page || super::generated_font(element) {
            break;
        }
        let length = nonspace_count(&element.text);
        let Some(mapped) = page.characters.get(offset..offset + length) else {
            break;
        };
        if nonspace(&element.text).eq(mapped.iter().copied()) {
            break;
        }
        offset += length;
        end += 1;
    }
    let natives = native
        .get(page.native_range.clone())
        .unwrap_or_default()
        .iter()
        .filter(|element| element.page == first.page);
    let window = page.offset..offset;
    if end > start
        && (permutes(&source[start..end], natives.clone(), window.clone())
            || super::cover::rebuilds(&source[start..end], natives, window))
    {
        end
    } else {
        start
    }
}

/// SDKの文字の範囲 `window` が、原本の文字片 `run` と同じ本文・同じ位置のSDKの文字片だけで
/// できているか。
fn permutes<'a>(
    run: &[ParsedTextElement],
    natives: impl Iterator<Item = &'a ParsedTextElement> + Clone,
    window: std::ops::Range<usize>,
) -> bool {
    // SDKの文字片と、その文字の範囲。
    let ranges = natives
        .filter(|element| nonspace_count(&element.text) > 0)
        .scan(0, |offset, element| {
            let start = *offset;
            *offset += nonspace_count(&element.text);
            Some((element, start..*offset))
        });
    // 範囲の端をまたぐ片があれば並べ替えではない。
    let straddles = ranges.clone().any(|(_, range)| {
        range.start < window.end
            && range.end > window.start
            && !(range.start >= window.start && range.end <= window.end)
    });
    let inside = ranges
        .filter(|(_, range)| range.start >= window.start && range.end <= window.end)
        .map(|(element, _)| element);
    let spans = run
        .iter()
        .filter(|element| nonspace_count(&element.text) > 0);
    !straddles
        && spans.clone().count() == inside.clone().count()
        && spans
            .clone()
            .all(|source| inside.clone().any(|native| same_place(source, native)))
        && inside
            .clone()
            .all(|native| spans.clone().any(|source| same_place(source, native)))
}

/// 本文が同じで、外接矩形の各辺が字の大きさの半分以内でそろうか。
fn same_place(source: &ParsedTextElement, native: &ParsedTextElement) -> bool {
    let tolerance = 0.5 * source.font_size.min(native.font_size);
    let (a, b) = (source.bounds, native.bounds);
    nonspace(&source.text).eq(nonspace(&native.text))
        && [(a.x0, b.x0), (a.x1, b.x1), (a.y0, b.y0), (a.y1, b.y1)]
            .iter()
            .all(|(p, q)| (p - q).abs() <= tolerance)
}

/// 空白を除いた文字。
fn nonspace(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().filter(|ch| !ch.is_whitespace())
}
