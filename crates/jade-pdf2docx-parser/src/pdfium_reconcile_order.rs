//! PDFの描画順とSDKの読順が異なる場合に、位置と本文の一致から文字片の所有を確認する。
use super::{DecodeBudget, Map, Page, ParsedTextElement};

/// 並び順の判定が必要な一ページの、原本とSDKの非空白文字片。
struct Candidate<'a> {
    /// 文書のページ索引内での位置。
    slot: usize,
    /// PDFから得た位置と本文。
    source: Vec<&'a ParsedTextElement>,
    /// SDKから得た位置と本文。
    native: Vec<&'a ParsedTextElement>,
}

/// 件数が一致する順序不一致ページだけに作業領域を確保し、位置ごとの文字片を照合する。
pub(super) fn confirm(
    budget: &DecodeBudget,
    source: &[ParsedTextElement],
    native: &[ParsedTextElement],
    index: &Map<usize, usize>,
    pages: &mut [Page],
) -> Option<()> {
    let mut candidates = Vec::new();
    for (slot, page) in pages.iter().enumerate() {
        if page.compatible
            && !page.unicode_agrees
            && !page.form_page
            && !page.generated_font
            && !page.preserve_variations
            && page.pure_spans > 1
            && page.pure_spans <= page.native_spans
        {
            crate::metadata_workspace::try_push(
                budget,
                &mut candidates,
                Candidate {
                    slot,
                    source: budget.metadata_vector(page.pure_spans)?,
                    native: budget.metadata_vector(page.native_spans)?,
                },
            )?;
        }
    }
    if candidates.is_empty() {
        return Some(());
    }
    for (elements, from_source) in [(source, true), (native, false)] {
        for element in elements {
            if budget.is_stopped() {
                return None;
            }
            let Some(&slot) = index.get(&element.page) else {
                continue;
            };
            let Ok(position) = candidates.binary_search_by_key(&slot, |entry| entry.slot) else {
                continue;
            };
            if !element.text.trim().is_empty() {
                let candidate = &mut candidates[position];
                if from_source {
                    candidate.source.push(element);
                } else {
                    candidate.native.push(element);
                }
            }
        }
    }
    for mut candidate in candidates {
        pages[candidate.slot].source_order_confirmed =
            if candidate.source.len() == candidate.native.len() {
                matching_spans(&mut candidate.source, &mut candidate.native, false)
                    || same_characters_without_baselines(&candidate.source, &candidate.native)
            } else {
                same_characters_without_baselines(&candidate.source, &candidate.native)
            };
    }
    Some(())
}

/// 原本の片にbaselineが無い（回したページや縦書き）ため片ごとの位置を照合できない場合は、両方がページ全体で同じ文字を持つときだけ描画順を保持する。
/// SDKの読順の文字を原本の片へ順に割り当てると、読順の違う分だけ後ろの片の字がずれる
/// （「手形貸付2,669,298」「521」）。
fn same_characters_without_baselines(
    source: &[&ParsedTextElement],
    native: &[&ParsedTextElement],
) -> bool {
    if source.iter().any(|element| element.baseline_y.is_some()) {
        return false;
    }
    let characters = |elements: &[&ParsedTextElement]| {
        let mut characters = elements
            .iter()
            .flat_map(|element| element.text.chars().filter(|ch| !ch.is_whitespace()))
            .collect::<Vec<_>>();
        characters.sort_unstable();
        characters
    };
    characters(source) == characters(native)
}

/// 座標をそろえた各片の文字・baseline・左右端が一致する場合だけ、描画順を保持する。
pub(super) fn matching_spans<'a>(
    source: &mut [&'a ParsedTextElement],
    native: &mut [&'a ParsedTextElement],
    combine_marks: bool,
) -> bool {
    if source.len() != native.len() {
        return false;
    }
    for entries in [&mut *source, &mut *native] {
        if !entries.iter().all(|element| {
            element.baseline_y.is_some_and(f32::is_finite)
                && [element.bounds.x0, element.bounds.x1, element.font_size]
                    .iter()
                    .all(|v| v.is_finite())
                && (element.bounds.x0 < element.bounds.x1
                    || combine_marks
                        && element.bounds.x0 == element.bounds.x1
                        && combining_mark(element))
                && element.font_size > 0.
        }) {
            return false;
        }
        entries.sort_unstable_by(|a, b| {
            baseline_key(b)
                .total_cmp(&baseline_key(a))
                .then(a.bounds.x0.total_cmp(&b.bounds.x0))
        });
        if entries.windows(2).any(|pair| {
            baseline_key(pair[0]) == baseline_key(pair[1])
                && pair[0].bounds.x1 > pair[1].bounds.x0 + 0.1
                && !(combine_marks && overlaps_base(pair[0], pair[1]))
        }) {
            return false;
        }
    }
    source.iter().zip(native).all(|(source, native)| {
        // 字送り矩形とSDKのink boundsでは左右端が異なる。半em以内の差だけを許す。
        let tolerance = source.font_size.min(native.font_size) * 0.5;
        source.text.trim() == native.text.trim()
            && (source.baseline_y.unwrap() - native.baseline_y.unwrap()).abs() <= 0.1
            && (source.bounds.x0 - native.bounds.x0).abs() <= tolerance
            && (source.bounds.x1 - native.bounds.x1).abs() <= tolerance
    })
}

/// 同一baseline近傍の文字片を左から右へ比較するための座標。
fn baseline_key(element: &ParsedTextElement) -> f64 {
    (f64::from(element.baseline_y.unwrap()) * 2.).round()
}

/// 原本が単独で描画した結合アクセントは幅0でもよい。
pub(super) fn combining_mark(element: &ParsedTextElement) -> bool {
    let mut characters = element.text.trim().chars();
    matches!(characters.next(), Some('̀'..='ͯ')) && characters.next().is_none()
}

/// SDKのアクセントのink boundsは、その直前の基底文字と重なり得る。
fn overlaps_base(base: &ParsedTextElement, mark: &ParsedTextElement) -> bool {
    combining_mark(mark)
        && base.text.trim().chars().count() == 1
        && !combining_mark(base)
        && mark.bounds.x1 <= base.bounds.x1 + base.font_size * 0.5
}
