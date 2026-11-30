//! 同じbaseline上の和文断片を、原本の横位置を持つ編集可能なタブで組む。
use super::*;
#[path = "unaffected_layout_font.rs"]
mod unaffected_layout_font;

/// 和文断片の合成空白を、元の字間を復元するために保持する。
pub(super) fn has_source_fragment_spacing(run: &StructuredTextRun) -> bool {
    run.style.synthetic_separator
        && run
            .text
            .strip_prefix(' ')
            .and_then(|text| text.chars().next())
            .is_some_and(is_fullwidth_cjk)
}

/// 原本の字幅と次のタブまでの余裕を確認した左揃えの本文行を組む。
pub(super) fn paragraph(
    line: &StructuredTextLine,
    origin_twips: f64,
    end_twips: f64,
    fonts: &[ParsedEmbeddedFont],
) -> Option<Paragraph> {
    if line.alignment != ParagraphAlignment::Left || line.runs.len() < 2 {
        return None;
    }
    if !line.runs.iter().any(has_source_fragment_spacing) {
        return None;
    }
    let baseline = line.runs.first()?.style.source_bounds?.y0;
    let mut cursor = origin_twips;
    let mut previous_end = origin_twips;
    let mut stops = Vec::new();
    for (index, run) in line.runs.iter().enumerate() {
        let style = &run.style;
        let bounds = style.source_bounds?;
        let start = f64::from(bounds.x0) * 20.;
        let end = f64::from(bounds.x1) * 20.;
        if !start.is_finite()
            || !end.is_finite()
            || start + 0.5 < previous_end
            || end <= start
            || end > end_twips
            || (bounds.y0 - baseline).abs() > 0.001
            || style.ruby.is_some()
            || style.baseline_offset.is_some()
            || style.placement.is_some()
            || style.source_stretch.is_some()
        {
            return None;
        }
        let text = if style.synthetic_separator {
            let position = (start - origin_twips).round();
            let target = origin_twips + position;
            if position <= 0. || position > f64::from(i32::MAX) || cursor + 1. >= target {
                return None;
            }
            stops.push((index, position as usize));
            cursor = target;
            run.text.strip_prefix(' ')?
        } else {
            // 段落の左インデントもtwip単位に丸められる。
            if index == 0 {
                cursor += (start - origin_twips).round().max(0.);
            }
            &run.text
        };
        let isolated = (index == 0 || style.synthetic_separator)
            && line
                .runs
                .get(index + 1)
                .is_none_or(|next| next.style.synthetic_separator);
        cursor = (cursor + advance_twips(text, style, bounds, fonts, isolated)?).max(end);
        if cursor > end_twips {
            return None;
        }
        previous_end = end;
    }
    let mut paragraph = Paragraph::new();
    let mut stops = stops.into_iter().peekable();
    for (index, run) in line.runs.iter().enumerate() {
        if stops.peek().is_some_and(|(next, _)| *next == index) {
            let (_, position) = stops.next()?;
            paragraph =
                source_cell_tab_stops::add_tab(paragraph, position, docx_rs::TabValueType::Left);
            let mut trimmed = run.clone();
            trimmed.text.remove(0);
            trimmed.style.synthetic_separator = false;
            paragraph = paragraph.add_run(docx_run_from_structured_run(&trimmed));
        } else {
            paragraph = paragraph.add_run(docx_run_from_structured_run(run));
        }
    }
    Some(paragraph)
}

/// 実測した一字一emの原本字幅を確認し、Wordで必要な幅をtwipで見積もる。
fn advance_twips(
    text: &str,
    style: &StructuredTextStyle,
    bounds: ParsedBounds,
    fonts: &[ParsedEmbeddedFont],
    isolated: bool,
) -> Option<f64> {
    let glyphs = text.chars().count();
    if glyphs == 0 || !text.chars().all(is_fullwidth_cjk) {
        return None;
    }
    let spacing = f64::from(style.source_spacing.unwrap_or(0));
    let em = f64::from(style.font_size) * 20.;
    let source_width = f64::from(bounds.x1 - bounds.x0) * 20.;
    let expected = em * glyphs as f64 + spacing * (glyphs - 1) as f64;
    if (source_width - expected).abs() > 1. {
        return None;
    }
    let mut word_ems = glyphs as f64;
    if style.font_embedded {
        let font = fonts
            .iter()
            .find(|font| Some(font.font_name.as_str()) == style.font_name.as_deref())?;
        let measured = source_cell_tab_stops::simple_advance(&font.bytes, text).or_else(|| {
            isolated
                .then(|| unaffected_layout_font::advance(&font.bytes, text))
                .flatten()
        })?;
        word_ems = word_ems.max(measured);
    }
    let word_em = pdf_font_size_to_half_points(style.font_size)? as f64 * 10.;
    // Wordが末尾にも正の字間を適用する場合を含めて、次のstopまでの余裕を確認する。
    Some(word_em * word_ems + spacing.max(0.) * glyphs as f64)
}

/// 原本とWordで一字ずつ対応する全角の和文文字を選ぶ。
fn is_fullwidth_cjk(ch: char) -> bool {
    matches!(
        ch,
        '\u{3001}'..='\u{3003}'
            | '\u{3005}'..='\u{301f}'
            | '\u{3041}'..='\u{3096}'
            | '\u{30a1}'..='\u{30fa}'
            | '\u{30fc}'
            | '\u{3400}'..='\u{4dbf}'
            | '\u{4e00}'..='\u{9fff}'
            | '\u{ff01}'..='\u{ff60}'
    )
}

#[cfg(test)]
#[path = "unaffected_body_font_tests.rs"]
mod tests;
