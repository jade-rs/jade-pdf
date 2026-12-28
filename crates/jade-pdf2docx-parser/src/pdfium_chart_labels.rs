//! SDKが一つに結合したグラフラベルを、原本文字と位置が一致する場合だけ分け直す。
use crate::{ParseError, ParsedTextElement, decode::DecodeBudget, metadata_workspace, pdfium_text};
use std::ops::Range;

/// 同じ基線の候補を十分な精度で照合する。
const BASELINE_TOLERANCE: f32 = 0.1;
/// 位置が密集して一意性の弱い行では、照合に使う候補数を抑える。
const MAX_CANDIDATES: usize = 32;

/// 原本の一つのTJが作ったラベル列。
struct Group<'a> {
    /// 文字と位置を保存したラベル。
    labels: &'a [ParsedTextElement],
    /// 型付き表示座標の基線。
    baseline: f32,
    /// 同じ文字と位置を持つSDK spanの数。
    matches: usize,
}

/// ページ単位の照合に渡す前に、独立ラベルを含む単一SDK spanを復元する。
pub(super) fn restore(
    budget: &DecodeBudget,
    source: &[ParsedTextElement],
    ranges: &[Range<usize>],
    native: Vec<ParsedTextElement>,
) -> Result<Vec<ParsedTextElement>, ParseError> {
    if ranges.is_empty() {
        return Ok(native);
    }

    let mut groups = metadata_workspace::vector(budget, ranges.len())?;
    for range in ranges {
        if let Some(labels) = source.get(range.clone())
            && labels.len() > 1
            && let Some(baseline) = labels[0].baseline_y.filter(|y| y.is_finite())
        {
            groups.push(Group {
                labels,
                baseline,
                matches: 0,
            });
        }
    }
    groups.sort_unstable_by(|a, b| {
        a.labels[0]
            .page
            .cmp(&b.labels[0].page)
            .then(a.baseline.total_cmp(&b.baseline))
    });

    let mut matches = Vec::new();
    for (index, span) in native.iter().enumerate() {
        if let Some(group) = find_match(&groups, span) {
            groups[group].matches += 1;
            metadata_workspace::push(budget, &mut matches, (index, group))?;
        }
    }
    matches.retain(|&(_, group)| groups[group].matches == 1);
    if matches.is_empty() {
        return Ok(native);
    }

    let extra = matches
        .iter()
        .map(|&(_, i)| groups[i].labels.len() - 1)
        .sum::<usize>();
    let mut output = metadata_workspace::vector(budget, native.len().saturating_add(extra))?;
    let mut replacements = matches.into_iter().peekable();
    for (index, span) in native.into_iter().enumerate() {
        if let Some((_, group)) = replacements.next_if(|&(at, _)| at == index) {
            for label in groups[group].labels {
                output.push(ParsedTextElement {
                    horizontal_scale: None,
                    underline: None,
                    source_background: span.source_background,
                    fill_stroke_width: span.fill_stroke_width,
                    font_weight: span.font_weight,
                    baseline_y: label.baseline_y,
                    page: span.page,
                    bounds: label.bounds,
                    font_size: span.font_size,
                    font_name: pdfium_text::copy(budget, span.font_name.as_deref())?,
                    fill_color: pdfium_text::copy(budget, span.fill_color.as_deref())?,
                    text: pdfium_text::copy(budget, Some(label.text.trim()))?.unwrap_or_default(),
                });
            }
        } else {
            output.push(span);
        }
    }
    Ok(output)
}

/// 文字・基線・左右端を照合し、対応する原本spanが一つに決まる場合だけ返す。
fn find_match(groups: &[Group<'_>], span: &ParsedTextElement) -> Option<usize> {
    let baseline = span.baseline_y.filter(|value| value.is_finite())?;
    if !(4. ..=24.).contains(&span.font_size) {
        return None;
    }
    let lo = groups.partition_point(|group| {
        group.labels[0].page < span.page
            || (group.labels[0].page == span.page && group.baseline < baseline - BASELINE_TOLERANCE)
    });
    let hi = groups.partition_point(|group| {
        group.labels[0].page < span.page
            || (group.labels[0].page == span.page
                && group.baseline <= baseline + BASELINE_TOLERANCE)
    });
    if hi - lo > MAX_CANDIDATES {
        return None;
    }
    let mut matched = groups[lo..hi].iter().enumerate().filter(|(_, group)| {
        let first = &group.labels[0];
        let last = group.labels.last().unwrap();
        let tolerance = span.font_size.min(first.font_size) * 0.5;
        (span.font_size - first.font_size).abs() <= 0.05
            && (span.bounds.x0 - first.bounds.x0).abs() <= tolerance
            && (span.bounds.x1 - last.bounds.x1).abs() <= tolerance
            && group
                .labels
                .iter()
                .flat_map(|label| label.text.split_whitespace())
                .eq(span.text.split_whitespace())
    });
    let (index, _) = matched.next()?;
    matched.next().is_none().then_some(lo + index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ParsedBounds;

    /// 同じ基線で文字間を独立に記録した、所有のsource spanを作る。
    fn span(text: &str, left: f32, right: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            font_weight: Some(700),
            baseline_y: Some(641.),
            page: 1,
            bounds: ParsedBounds {
                x0: left,
                x1: right,
                y0: 641.,
                y1: 649.,
            },
            font_size: 8.,
            font_name: Some("OwnedFont".into()),
            fill_color: Some("AB1234".into()),
            text: text.into(),
        }
    }

    /// SDKが一つに結合した場合も、文字と位置を照合して編集可能な独立spanに戻す。
    #[test]
    fn splits_only_a_unique_sdk_match() {
        let source = [span("春 α", 312., 335.), span("夏 β", 450., 472.)];
        let mut combined = span("春 α   夏 β", 312.5, 471.4);
        combined.font_name = Some("NativeFace".into());
        let budget = DecodeBudget::default();
        let ranges = std::iter::once(0..2).collect::<Vec<_>>();
        let result = restore(&budget, &source, &ranges, vec![combined.clone()]).unwrap();
        assert_eq!(result.len(), 2);
        for (native, label) in result.iter().zip(&source) {
            assert_eq!(native.text, label.text);
            assert_eq!(native.bounds, label.bounds);
            assert_eq!(native.font_name, combined.font_name);
        }
        let wrong_text = span("春 α 夏 δ", 312., 472.);
        let wrong_position = span("春 α 夏 β", 312., 518.);
        for skipped in [
            vec![wrong_text],
            vec![wrong_position],
            vec![combined.clone(), combined],
        ] {
            assert_eq!(
                restore(&budget, &source, &ranges, skipped.clone()).unwrap(),
                skipped
            );
        }
    }
}
