//! SDKが原本の文字片を細かく分け、別の順に読んだ範囲で、原本の片の本文を保つ。
//!
//! 官報の柱は「令和8年9月25日金曜日」「(号外第」「212」「号)」を一つの文字片の中で字間を空けて
//! 描き、その空きに大きな「官報」を後から描く。SDKは「(号外第」の後に「官報」を読むので、読順の字を
//! 原本の片へ順に割り当てると「(号外第官報212」「号)」になる。SDKの字の片はどれも原本のどれか一つの
//! 片の中にあり、片ごとに並べ直せば原本の本文と同じになるので、原本の本文を保ってよい。
use super::{ParsedTextElement, nonspace_count};
use std::ops::Range;

/// SDKの文字の範囲 `window` の片が、どれも原本の文字片 `run` のどれか一つの中にあり、
/// 原本の片ごとに読み順（横は左から、縦は上から）に並べるとその片の本文になるか。
pub(super) fn rebuilds<'a>(
    run: &[ParsedTextElement],
    natives: impl Iterator<Item = &'a ParsedTextElement>,
    window: Range<usize>,
) -> bool {
    let spans = run
        .iter()
        .filter(|element| nonspace_count(&element.text) > 0)
        .collect::<Vec<_>>();
    // 原本の片ごとの、中にあるSDKの片。
    let mut owned = vec![Vec::new(); spans.len()];
    let mut offset = 0;
    for native in natives {
        let length = nonspace_count(&native.text);
        if length == 0 {
            continue;
        }
        let range = offset..offset + length;
        offset += length;
        if range.end <= window.start || range.start >= window.end {
            continue;
        }
        if range.start < window.start || range.end > window.end {
            return false;
        }
        let Some(owner) = owner(&spans, native) else {
            return false;
        };
        owned[owner].push(native);
    }
    spans.iter().zip(&mut owned).all(|(span, parts)| {
        let horizontal = width(span) >= height(span);
        parts.sort_by(|a, b| {
            if horizontal {
                a.bounds.x0.total_cmp(&b.bounds.x0)
            } else {
                b.bounds.y1.total_cmp(&a.bounds.y1)
            }
        });
        let rebuilt = parts.iter().flat_map(|part| nonspace(&part.text));
        nonspace(&span.text).eq(rebuilt)
    })
}

/// SDKの片を囲む（各辺が字の大きさの半分以内の）原本の片のうち、最も小さいもの。
fn owner(spans: &[&ParsedTextElement], native: &ParsedTextElement) -> Option<usize> {
    let (b, size) = (native.bounds, native.font_size);
    spans
        .iter()
        .enumerate()
        .filter(|(_, span)| {
            let tolerance = 0.5 * span.font_size.min(size);
            let a = span.bounds;
            b.x0 >= a.x0 - tolerance
                && b.x1 <= a.x1 + tolerance
                && b.y0 >= a.y0 - tolerance
                && b.y1 <= a.y1 + tolerance
        })
        .min_by(|(_, a), (_, b)| (width(a) * height(a)).total_cmp(&(width(b) * height(b))))
        .map(|(index, _)| index)
}

/// 文字片の幅。
fn width(element: &ParsedTextElement) -> f32 {
    element.bounds.x1 - element.bounds.x0
}

/// 文字片の高さ。
fn height(element: &ParsedTextElement) -> f32 {
    element.bounds.y1 - element.bounds.y0
}

/// 空白を除いた文字。
fn nonspace(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().filter(|ch| !ch.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::super::reconcile;
    use crate::{ParsedBounds, ParsedTextElement, decode::DecodeBudget};

    /// 位置と大きさを持つ横書きの文字片。
    fn span(text: &str, x0: f32, x1: f32, y0: f32, y1: f32, size: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            text: text.into(),
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            font_size: size,
            font_name: Some("Mincho".into()),
            font_weight: None,
            fill_color: None,
            baseline_y: Some(y0 + 2.),
        }
    }

    /// 官報 0435 の柱。原本の片の字間の空きに描いた「官報」をSDKが「(号外第」の後に読んでも、
    /// 柱の本文は原本の片どおりに保つ。
    #[test]
    fn running_head_keeps_its_text_when_the_sdk_reads_a_title_inside_a_spaced_span() {
        let source = vec![
            span(
                "令和8年9月25日金曜日(号外第212号)",
                87.5,
                477.5,
                790.4,
                800.4,
                10.,
            ),
            span("官報", 267.5, 327.5, 790.7, 802.7, 12.),
            span("8", 527.5, 537.5, 790.4, 800.4, 10.),
        ];
        let native = [
            ("令和 ", 87.9, 106.7),
            ("8 ", 110.0, 120.0),
            ("年 ", 122.5, 132.5),
            ("9 ", 135.0, 145.0),
            ("月 ", 147.5, 157.5),
            ("25 ", 161.0, 179.1),
            ("日 ", 182.5, 192.5),
            ("金", 202.5, 212.5),
            ("曜", 212.5, 222.5),
            ("日 ", 222.5, 232.5),
            ("(", 392.5, 397.5),
            ("号", 397.5, 407.5),
            ("外", 407.5, 417.5),
            ("第 ", 417.5, 427.5),
            ("官", 267.5, 279.5),
            ("報 ", 315.5, 327.5),
            ("212 ", 431.0, 459.0),
            ("号) ", 463.0, 475.4),
            ("8", 527.5, 537.5),
        ]
        .map(|(text, x0, x1)| span(text, x0, x1, 788.2, 798.7, 10.))
        .to_vec();
        let actual = reconcile(
            &DecodeBudget::default(),
            &source,
            &native,
            &Default::default(),
        )
        .unwrap();
        let texts = actual
            .iter()
            .map(|part| part.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, ["令和8年9月25日金曜日(号外第212号)", "官報", "8"]);
    }
}
