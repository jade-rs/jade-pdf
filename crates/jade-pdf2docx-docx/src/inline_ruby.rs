//! 原本の描画順と座標で確認できる本文のルビを親文字へ結び付ける。
use super::{
    ParsedEmbeddedFont, ParsedTextElement, Run, StructuredTextRun, StructuredTextStyle,
    docx_run_from_structured_run, embedded_face, pdf_font_size_to_half_points,
};
use std::collections::{HashMap, HashSet};

#[cfg(test)]
#[path = "ruby_source_style_tests.rs"]
mod source_style_tests;

/// 梱包前の読みrunを識別する予約済みのstyle名。
pub(super) const MARKER: &str = "JadeSourceRuby_";

/// 親文字の要素をキーに、原本で確認した読みを保存する。
pub(super) type Guides = HashMap<*const ParsedTextElement, Box<Run>>;

/// 原本の描画順を一度走査し、本文側に残る一対だけをルビとして回収する。
pub(super) fn recover(
    source: &[&ParsedTextElement],
    body: &mut Vec<&ParsedTextElement>,
    embedded_fonts: &[ParsedEmbeddedFont],
) -> Guides {
    let candidates = source
        .windows(4)
        .filter_map(|window| {
            let [before, base, reading, after] = window else {
                return None;
            };
            guide(before, base, reading, after, embedded_fonts).map(|guide| {
                (
                    std::ptr::from_ref(*base),
                    std::ptr::from_ref(*reading),
                    guide,
                )
            })
        })
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        return Guides::new();
    }
    let body_elements: HashSet<_> = body.iter().map(|text| std::ptr::from_ref(*text)).collect();
    let mut consumed = HashSet::new();
    let mut guides = Guides::new();
    for (base, reading, guide) in candidates {
        if body_elements.contains(&base) && body_elements.contains(&reading) {
            guides.insert(base, Box::new(guide));
            consumed.insert(reading);
        }
    }
    body.retain(|text| !consumed.contains(&std::ptr::from_ref(*text)));
    guides
}

/// 左右の本文・原本基線・font・字種が揃う小さい注記だけをルビにする。
fn guide(
    before: &ParsedTextElement,
    base: &ParsedTextElement,
    reading: &ParsedTextElement,
    after: &ParsedTextElement,
    embedded_fonts: &[ParsedEmbeddedFont],
) -> Option<Run> {
    let base_y = base.baseline_y?;
    let raise = reading.baseline_y? - base_y;
    if !((before.baseline_y? - base_y).abs() < 0.5
        && (after.baseline_y? - base_y).abs() < 0.5
        && (0.39..=0.70).contains(&(reading.font_size / base.font_size))
        && (0.8..=1.6).contains(&(raise / base.font_size)))
    {
        return None;
    }
    // 読みの方が広いときも、ルビ全体が前後の本文の間に収まる。
    let left = base.bounds.x0.min(reading.bounds.x0);
    let right = base.bounds.x1.max(reading.bounds.x1);
    let adjacent_gap = -0.5..=0.5 * base.font_size;
    let center = (reading.bounds.x0 + reading.bounds.x1) / 2.0;
    let slack = 0.25 * base.font_size;
    if !(adjacent_gap.contains(&(left - before.bounds.x1))
        && adjacent_gap.contains(&(after.bounds.x0 - right))
        && (base.bounds.x0 - slack..=base.bounds.x1 + slack).contains(&center))
    {
        return None;
    }
    let font = reading.font_name.as_deref()?;
    if family(base.font_name.as_deref()?) != family(font) || base.fill_color != reading.fill_color {
        return None;
    }
    let reading_text = reading.text.trim();
    let language = language(&base.text, reading_text)?;
    let align = if (reading.bounds.x0 - base.bounds.x0).abs() <= 0.35 {
        "left"
    } else if (reading.bounds.x1 - base.bounds.x1).abs() <= 0.35 {
        "right"
    } else {
        "center"
    };
    let size = pdf_font_size_to_half_points(reading.font_size)?;
    let base_size = pdf_font_size_to_half_points(base.font_size)?;
    let raise = pdf_font_size_to_half_points(raise)?;
    let style = format!("{MARKER}{align}_{size}_{raise}_{base_size}_{language}");
    let embedded = embedded_fonts
        .iter()
        .find(|source| source.font_name == font);
    let run = docx_run_from_structured_run(&StructuredTextRun {
        text: reading_text.into(),
        style: StructuredTextStyle {
            font_size: reading.font_size,
            font_name: reading.font_name.clone(),
            font_weight: reading.font_weight,
            fill_stroke_width: reading.fill_stroke_width,
            fill_color: reading.fill_color.clone(),
            font_embedded: embedded.is_some(),
            embedded_face: embedded.and_then(|source| embedded_face::Face::read(&source.bytes)),
            ..Default::default()
        },
    });
    Some(run.style(&style))
}

/// PDFのsubset名を取り除き、親文字と読みの元のフォントを照合する。
fn family(name: &str) -> &str {
    match name.split_once('+') {
        Some((prefix, family))
            if prefix.len() == 6 && prefix.bytes().all(|byte| byte.is_ascii_uppercase()) =>
        {
            family
        }
        _ => name,
    }
}

/// 漢字と仮名、または英字同士を候補にし、数式・番号・脚注記号の組を除く。
fn language(base: &str, reading: &str) -> Option<&'static str> {
    if base.is_empty() || reading.is_empty() {
        return None;
    }
    let kanji = |ch: char| matches!(ch, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '々');
    let kana = |ch: char| matches!(ch, '\u{3041}'..='\u{309e}' | '\u{30a1}'..='\u{30fa}' | 'ー');
    if base.chars().all(kanji) && reading.chars().all(kana) {
        Some("ja-JP")
    } else if base.bytes().all(|byte| byte.is_ascii_alphabetic())
        && reading.bytes().all(|byte| byte.is_ascii_alphabetic())
    {
        Some("en-US")
    } else {
        None
    }
}
