//! 数式行の前後で文字位置を固定し、行内では文字片の原本座標を個別に照合する。
use std::ops::Range;

use super::{DecodeBudget, Map, Page, ParsedTextElement, nonspace_count, order};

/// 一致しないページに絞り、連番と非空白文字位置で原本とSDKの手順行を対応付ける。
pub(super) fn confirm(
    budget: &DecodeBudget,
    source: &[ParsedTextElement],
    native: &[ParsedTextElement],
    index: &Map<usize, usize>,
    pages: &mut [Page],
) -> Option<()> {
    let eligible = |page: &Page| {
        page.compatible
            && !page.unicode_agrees
            && !page.source_order_confirmed
            && !page.form_page
            && !page.generated_font
            && !page.preserve_variations
    };
    if !pages.iter().any(eligible)
        || !source.is_sorted_by_key(|element| element.page)
        || !native.is_sorted_by_key(|element| element.page)
    {
        return Some(());
    }
    let mut native_pages = native.chunk_by(|a, b| a.page == b.page).peekable();
    for source in source.chunk_by(|a, b| a.page == b.page) {
        if budget.is_stopped() {
            return None;
        }
        let page = source[0].page;
        let Some(&slot) = index.get(&page) else {
            continue;
        };
        if !eligible(&pages[slot]) || !source.iter().any(|element| element.text.trim() == "▷") {
            continue;
        }
        while native_pages
            .peek()
            .is_some_and(|native| native[0].page < page)
        {
            native_pages.next();
        }
        let Some(native) = native_pages.next_if(|native| native[0].page == page) else {
            continue;
        };
        let mut native_rows = numbered_rows(native).peekable();
        for (source_row, offset) in numbered_rows(source) {
            while native_rows
                .peek()
                .is_some_and(|(_, range)| range.start < offset.start)
            {
                native_rows.next();
            }
            let Some((native_row, _)) = native_rows.next_if(|(_, range)| *range == offset) else {
                continue;
            };
            if formula_row_matches(budget, source_row, native_row)? {
                crate::metadata_workspace::try_push(
                    budget,
                    &mut pages[slot].confirmed_rows,
                    offset,
                )?;
            }
        }
    }
    Some(())
}

/// 各行の最初と次の連番の位置を使い、前後が対応した範囲だけを生成する。
fn numbered_rows(
    elements: &[ParsedTextElement],
) -> impl Iterator<Item = (&[ParsedTextElement], Range<usize>)> {
    let mut starts = elements
        .iter()
        .enumerate()
        .scan(0, |offset, (position, element)| {
            let start = *offset;
            *offset += nonspace_count(&element.text);
            Some(step_number(element).map(|number| (position, start, number)))
        })
        .flatten();
    let mut previous = starts.next();
    starts.filter_map(move |next| {
        let (position, offset, number) = previous.replace(next)?;
        let (end_position, end_offset, next_number) = next;
        (next_number == number + 1)
            .then_some((&elements[position..end_position], offset..end_offset))
    })
}

/// 本文との区別のため、独立した数字とコロンの文字片だけを行の起点にする。
fn step_number(element: &ParsedTextElement) -> Option<u16> {
    let digits = element.text.trim().strip_suffix(':')?;
    if !(1..=3).contains(&digits.len()) || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|number| *number > 0)
}

/// 注記と結合アクセントのある同一行に限り、空白以外の文字片を座標で照合する。
fn formula_row_matches(
    budget: &DecodeBudget,
    source: &[ParsedTextElement],
    native: &[ParsedTextElement],
) -> Option<bool> {
    if source.len().max(native.len()) > 96
        || !source.iter().any(order::combining_mark)
        || !source.iter().any(|element| element.text.trim() == "▷")
        || !single_baseline_band(source)
        || !single_baseline_band(native)
    {
        return Some(false);
    }
    let nonblank = |element: &&ParsedTextElement| !element.text.trim().is_empty();
    let source_spans = source.iter().filter(nonblank);
    let native_spans = native.iter().filter(nonblank);
    let count = source_spans.clone().count();
    if count != native_spans.clone().count()
        || source_spans
            .clone()
            .map(|element| element.text.trim())
            .eq(native_spans.clone().map(|element| element.text.trim()))
    {
        return Some(false);
    }
    let mut source = budget.metadata_vector(count)?;
    source.extend(source_spans);
    let mut native = budget.metadata_vector(count)?;
    native.extend(native_spans);
    Some(order::matching_spans(&mut source, &mut native, true))
}

/// 小さな添字を認め、折り返した別の行を同じ照合範囲には含めない。
fn single_baseline_band(elements: &[ParsedTextElement]) -> bool {
    let start = &elements[0];
    let Some(baseline) = start.baseline_y else {
        return false;
    };
    elements.iter().all(|element| {
        element.text.trim().is_empty()
            || element
                .baseline_y
                .is_some_and(|y| (y - baseline).abs() <= start.font_size * 0.35)
    })
}
