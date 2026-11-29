//! 罫線表の外で、本文と基線を共有する積み分数を編集可能な「分子/分母」へ戻す。
use super::{
    ParsedBounds, ParsedEmbeddedFont, ParsedGraphicElement, ParsedTextElement, native_baseline,
};
use std::collections::{BTreeMap, BTreeSet};

/// 描画が密集した帯では候補の照合を打ち切る。
const MAX_NEARBY_TEXTS: usize = 256;
/// 短い分数線の上下を調べる最大幅（pt）。
const BASELINE_WINDOW: f32 = 24.;

/// 罫線の片側に接して並んだ、分子または分母の文字片。
struct Number {
    /// 基線順の本文配列内の番号。画面左から右の順に並ぶ。
    indices: Vec<usize>,
    /// 数値全体の原本範囲。
    bounds: ParsedBounds,
    /// 文字片間に空白を補わない数値。
    value: String,
}

/// 数字の並びを検証し、分かれて描画された一つの値を復元する。
fn number(mut parts: Vec<(usize, &ParsedTextElement)>, rule: ParsedBounds) -> Option<Number> {
    parts.sort_unstable_by(|a, b| a.1.bounds.x0.total_cmp(&b.1.bounds.x0));
    let first = parts.first()?.1;
    let size = first.font_size;
    let baseline = first.baseline_y?;
    let mut bounds = first.bounds;
    let mut value = first.text.trim().to_owned();
    for &(_, part) in &parts[1..] {
        if (part.baseline_y? - baseline).abs() > 0.25
            || (part.font_size - size).abs() > 0.5
            || !(-0.15 * size..0.2 * size).contains(&(part.bounds.x0 - bounds.x1))
        {
            return None;
        }
        bounds.x1 = bounds.x1.max(part.bounds.x1);
        bounds.y0 = bounds.y0.min(part.bounds.y0);
        bounds.y1 = bounds.y1.max(part.bounds.y1);
        value.push_str(part.text.trim());
    }
    let center_delta = ((bounds.x0 - rule.x0) - (rule.x1 - bounds.x1)).abs() * 0.5;
    (center_delta <= size * 0.3 && value.bytes().any(|b| b.is_ascii_digit())).then(|| Number {
        indices: parts.into_iter().map(|(index, _)| index).collect(),
        bounds,
        value,
    })
}

/// 罫線を挟む左右の本文と、その範囲内に収まる上下の数値に限って一組を復元する。
fn replacement(
    texts: &[&ParsedTextElement],
    start: usize,
    end: usize,
    rule: ParsedBounds,
    fonts: &[ParsedEmbeddedFont],
) -> Option<(Vec<usize>, ParsedTextElement)> {
    let y = rule.y0;
    let nearby = &texts[start..end];
    let anchor = |left: bool| {
        nearby
            .iter()
            .copied()
            .filter_map(|text| {
                let baseline = text.baseline_y.filter(|y| y.is_finite())?;
                let gap = if left {
                    rule.x0 - text.bounds.x1
                } else {
                    text.bounds.x0 - rule.x1
                };
                ((-0.5..=text.font_size).contains(&gap)
                    && (0.25..=0.7 * text.font_size).contains(&(y - baseline))
                    && text.bounds.y1 >= y - 0.5)
                    .then_some((gap, text))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, text)| text)
    };
    let left = anchor(true)?;
    let right = anchor(false)?;
    let baseline = left.baseline_y?;
    let size = left.font_size;
    if (right.baseline_y? - baseline).abs() > 0.25
        || (right.font_size - size).abs() > 0.5
        || !left
            .text
            .chars()
            .chain(right.text.chars())
            .any(char::is_alphabetic)
    {
        return None;
    }

    let mut top = Vec::new();
    let mut bottom = Vec::new();
    for (offset, &text) in nearby.iter().enumerate() {
        let Some(text_y) = text.baseline_y.filter(|value| value.is_finite()) else {
            continue;
        };
        let bounds = text.bounds;
        if bounds.x0 >= rule.x1 - 0.75
            || bounds.x1 <= rule.x0 + 0.75
            || !(baseline - size * 0.65..=baseline + size * 0.8).contains(&text_y)
        {
            continue;
        }
        if (text_y - baseline).abs() <= 0.25 {
            return None;
        }
        let parts = if text_y > y && bounds.y0 >= y - 0.5 {
            &mut top
        } else if text_y < y && bounds.y1 <= y + 0.5 {
            &mut bottom
        } else {
            continue;
        };
        if !(0.5..=0.85).contains(&(text.font_size / size))
            || bounds.x0 < rule.x0 - 0.75
            || bounds.x1 > rule.x1 + 0.75
            || bounds.x1 <= bounds.x0
            || !text
                .text
                .trim()
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
        {
            return None;
        }
        parts.push((start + offset, text));
    }

    let top = number(top, rule)?;
    let bottom = number(bottom, rule)?;
    let top_size = texts[top.indices[0]].font_size;
    let bottom_size = texts[bottom.indices[0]].font_size;
    let widest = (top.bounds.x1 - top.bounds.x0).max(bottom.bounds.x1 - bottom.bounds.x0);
    if (top_size - bottom_size).abs() > 0.5 || rule.x1 - rule.x0 > widest + top_size {
        return None;
    }

    let mut fraction = left.clone();
    fraction.text = format!("{}/{}", top.value, bottom.value);
    fraction.bounds.x0 = top.bounds.x0.min(bottom.bounds.x0);
    fraction.bounds.x1 = top.bounds.x1.max(bottom.bounds.x1);
    fraction.source_background = None;
    // サブセットfontに新しいスラッシュ等が無い場合はWordの既定字体で表示する。
    if let Some(font) = fonts
        .iter()
        .find(|font| fraction.font_name.as_deref() == Some(font.font_name.as_str()))
        && !ttf_parser::Face::parse(&font.bytes, 0).is_ok_and(|face| {
            fraction
                .text
                .chars()
                .all(|scalar| face.glyph_index(scalar).is_some_and(|glyph| glyph.0 != 0))
        })
    {
        fraction.font_name = None;
    }
    let mut indices = top.indices;
    indices.extend(bottom.indices);
    Some((indices, fraction))
}

/// 基線降順の本文から確実な分数だけを回収し、同じ数字に複数の罫線が対応する場合は保持する。
pub(super) fn recover(
    texts: &mut Vec<&ParsedTextElement>,
    rules: &mut Vec<ParsedGraphicElement>,
    fonts: &[ParsedEmbeddedFont],
) -> Vec<ParsedTextElement> {
    if texts.len() < 4 {
        return Vec::new();
    }
    let mut replacements = Vec::new();
    let mut uses = BTreeMap::<usize, usize>::new();
    for (rule_index, rule) in rules.iter().enumerate() {
        let b = rule.bounds;
        if rule.dashed || b.y0 != b.y1 || !(2.0..=60.0).contains(&(b.x1 - b.x0)) {
            continue;
        }
        let start = texts.partition_point(|text| {
            native_baseline::line_y(text)
                .total_cmp(&(b.y0 + BASELINE_WINDOW))
                .is_gt()
        });
        let end = texts.partition_point(|text| {
            native_baseline::line_y(text)
                .total_cmp(&(b.y0 - BASELINE_WINDOW))
                .is_ge()
        });
        if end - start > MAX_NEARBY_TEXTS {
            continue;
        }
        if let Some((indices, fraction)) = replacement(texts, start, end, b, fonts) {
            for &index in &indices {
                *uses.entry(index).or_default() += 1;
            }
            replacements.push((rule_index, indices, fraction));
        }
    }

    let mut replaced = BTreeSet::new();
    let mut consumed_rules = BTreeSet::new();
    let fractions = replacements
        .into_iter()
        .filter_map(|(rule_index, indices, fraction)| {
            if indices.iter().any(|index| uses[index] != 1) {
                return None;
            }
            replaced.extend(indices);
            consumed_rules.insert(rule_index);
            Some(fraction)
        })
        .collect();
    if !replaced.is_empty() {
        let mut index = 0;
        texts.retain(|_| {
            let keep = !replaced.contains(&index);
            index += 1;
            keep
        });
        // 分数線を本文の下線として二重に描かない。
        let mut index = 0;
        rules.retain(|_| {
            let keep = !consumed_rules.contains(&index);
            index += 1;
            keep
        });
    }
    fractions
}
