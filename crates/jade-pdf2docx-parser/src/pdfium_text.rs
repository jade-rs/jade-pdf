//! native通常抽出の文字indexと結果保存を予算付きで扱う。
use crate::{ParseError, ParsedBounds, ParsedTextElement, decode::DecodeBudget};
use pdfium_render::prelude::*;

#[path = "pdfium_font_weight_index.rs"]
mod font_weights;

#[cfg(test)]
#[path = "pdfium_text_budget_tests.rs"]
pub(crate) mod budget_tests;

#[cfg(test)]
#[path = "pdfium_segment_recovery_tests.rs"]
mod segment_recovery_tests;

/// i32文字indexの全要求容量を予約してから、共有するページ配列を取得する。
pub(crate) fn characters<'a>(
    budget: &DecodeBudget,
    page_text: &'a PdfPageText<'_>,
) -> Result<PdfPageTextChars<'a>, ParseError> {
    crate::metadata_workspace::ensure_active(budget)?;
    let count = u64::try_from(page_text.len()).map_err(|_| {
        ParseError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "negative native character count",
        ))
    })?;
    budget.charge_metadata_workspace_bytes(count * std::mem::size_of::<i32>() as u64);
    budget.check()?;
    crate::metadata_workspace::ensure_active(budget)?;
    Ok(page_text.chars())
}

/// segment本文と先頭文字の幾何/styleを、共有indexと予算付き保存でIRへ変換する。
#[cfg(test)]
pub(crate) fn extract(
    budget: &DecodeBudget,
    path: &std::path::Path,
    page_number: usize,
    page_text: &PdfPageText<'_>,
    characters: &PdfPageTextChars<'_>,
) -> Result<Vec<ParsedTextElement>, ParseError> {
    extract_tagged(
        budget,
        path,
        page_number,
        page_text,
        characters,
        &crate::pdfium_font_tags::Tagged::default(),
    )
}

/// 通常のsegment抽出を保ち、確認済みのsource名と一様なweightだけを追加する。
pub(crate) fn extract_tagged(
    budget: &DecodeBudget,
    path: &std::path::Path,
    page_number: usize,
    page_text: &PdfPageText<'_>,
    characters: &PdfPageTextChars<'_>,
    tags: &crate::pdfium_font_tags::Tagged,
) -> Result<Vec<ParsedTextElement>, ParseError> {
    crate::metadata_workspace::ensure_active(budget)?;
    let weights = font_weights::Index::new(budget, characters, tags)?;
    let mut elements = Vec::new();
    for segment in page_text.segments().iter() {
        crate::metadata_workspace::ensure_active(budget)?;
        // API内部の一時Stringは現APIで確保前の正確な容量取得ができない。
        let mut raw = segment.text();
        crate::pdfium_printed_hyphens::segment(
            budget,
            path,
            &mut raw,
            characters,
            segment.bounds(),
        )?;
        // 描画された空白を単語境界として保持し、SDKの端の改行だけを除く。
        let content = raw.trim_matches(|ch| matches!(ch, '\r' | '\n'));
        if content.is_empty() {
            continue;
        }
        let bounds = parsed_bounds_from_pdf_rect(segment.bounds());
        let mut font_size = bounds.y1 - bounds.y0;
        let mut font_name = None;
        let mut fill_color = None;
        let mut baseline_y = None;
        if let Some(first) = first_in_rect(characters, segment.bounds()) {
            font_size = effective_font_size(&first);
            baseline_y = horizontal_baseline(&first);
            let name = first.font_name();
            font_name = copy(budget, tags.original_name(&name))?;
            let color = first.fill_color().ok().map(|color| color.to_hex());
            fill_color = copy(budget, color.as_deref())?;
        }
        let text = copy(budget, Some(content))?.unwrap_or_default();
        crate::metadata_workspace::push(
            budget,
            &mut elements,
            ParsedTextElement {
                source_background: None,
                fill_stroke_width: None,
                font_weight: weights.weight(budget, segment.bounds())?,
                baseline_y,
                page: page_number,
                bounds,
                font_size,
                font_name,
                fill_color,
                text,
            },
        )?;
    }
    Ok(elements)
}

/// 全ページSDK本文と非空白文字の順序・件数を照合し、矩形の重複読取りを検出する。
/// 字面の一致だけで反復を消さず、停止済み予算からも再開しない。
pub(crate) fn matches_preview(
    budget: &DecodeBudget,
    elements: &[ParsedTextElement],
    preview: &str,
) -> Result<bool, ParseError> {
    crate::metadata_workspace::ensure_active(budget)?;
    let mut expected = preview.chars().filter(|ch| !ch.is_whitespace());
    for element in elements {
        for ch in element.text.chars() {
            budget.check()?;
            if !ch.is_whitespace() && expected.next() != Some(ch) {
                return Ok(false);
            }
        }
    }
    Ok(expected.next().is_none())
}

/// SDKが実描画glyphを制御文字へ誤対応したページでは、文字index経路の空白除去を採用しない。
/// 生成された改行と、別途確認した印刷hyphenだけを制御文字の例外とする。
pub(crate) fn index_preserves_controls(
    budget: &DecodeBudget,
    path: &std::path::Path,
    characters: &PdfPageTextChars<'_>,
) -> Result<bool, ParseError> {
    crate::metadata_workspace::ensure_active(budget)?;
    for character in characters.iter() {
        budget.check()?;
        let value = character.unicode_value();
        if value > 31 && !(127..=159).contains(&value) {
            continue;
        }
        if crate::pdfium_printed_hyphens::is_printed(budget, path, &character)? {
            continue;
        }
        if !character
            .is_generated()
            .map_err(|error| ParseError::Pdfium {
                path: path.to_path_buf(),
                message: error.to_string(),
            })?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// segment.charsと同じ端点・許容幅で検索し、範囲の先頭だけを無確保で取得する。
/// 両端が見つかる場合は依存先のinclusive範囲（end+1）と同じ空判定を行う。
fn first_in_rect<'a>(
    characters: &'a PdfPageTextChars<'_>,
    rect: PdfRect,
) -> Option<PdfPageTextChar<'a>> {
    let tolerance_x = rect.width() / 2.0;
    let tolerance_y = rect.height() / 2.0;
    let center = rect.bottom() + tolerance_y;
    let start = characters.get_char_near_point(rect.left(), tolerance_x, center, tolerance_y);
    let end = characters.get_char_near_point(rect.right(), tolerance_x, center, tolerance_y);
    match (start, end) {
        (Some(start), Some(end)) if start.index() <= end.index().saturating_add(1) => Some(start),
        (Some(_), Some(_)) => None,
        (Some(start), None) => Some(start),
        (None, Some(end)) => Some(end),
        (None, None) => None,
    }
}

/// 本文・属性の保存コピーを予約し、容量不足を公開エラーへ伝播する。
pub(crate) fn copy(
    budget: &DecodeBudget,
    source: Option<&str>,
) -> Result<Option<String>, ParseError> {
    crate::metadata_workspace::ensure_active(budget)?;
    let result = crate::text_result_storage::copy(budget, source);
    budget.check()?;
    result.ok_or_else(|| ParseError::Io(std::io::Error::other("native text storage stopped")))
}

/// Pdfiumの矩形をparser IRのboundsへ変換する。
fn parsed_bounds_from_pdf_rect(rect: PdfRect) -> ParsedBounds {
    ParsedBounds {
        x0: rect.left().value,
        y0: rect.bottom().value,
        x1: rect.right().value,
        y1: rect.top().value,
    }
}

/// 文字行列の縦ベクトルの長さから回転に依存しない有効フォントサイズを求める。
pub(crate) fn effective_font_size(character: &PdfPageTextChar<'_>) -> f32 {
    let scale = character
        .matrix()
        .ok()
        .map(|matrix| matrix.c().hypot(matrix.d()))
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .unwrap_or(1.0);
    character.unscaled_font_size().value * scale
}

/// 回転のない水平glyphでSDKが返す有限の原点だけを、字面矩形と区別して保持する。
pub(crate) fn horizontal_baseline(character: &PdfPageTextChar<'_>) -> Option<f32> {
    let angle = character.angle_degrees().ok()?;
    if !angle.is_finite() || angle.rem_euclid(360.0) != 0.0 {
        return None;
    }
    let y = character.origin_y().ok()?.value;
    y.is_finite().then_some(y)
}
