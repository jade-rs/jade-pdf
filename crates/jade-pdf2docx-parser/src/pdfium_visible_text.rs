//! 不可視文字を含むnativeページを文字index順で抽出し、幾何検索の重複を避ける。
use crate::{ParseError, ParsedTextElement, decode::DecodeBudget};
use pdfium_render::prelude::*;

#[path = "pdfium_recovery_spans.rs"]
mod recovery_spans;

/// Pdfiumの不可視描画・clipだけの描画・完全透明なpaintを判定する。
fn hidden(character: &PdfPageTextChar<'_>, tags: &crate::pdfium_font_tags::Tagged) -> bool {
    hidden_paint(
        character.render_mode().ok(),
        || tags.type3_uses_pdf1_visibility(&character.font_name()),
        || character.fill_color().is_ok_and(|color| color.alpha() == 0),
        || {
            character
                .stroke_color()
                .is_ok_and(|color| color.alpha() == 0)
        },
    )
}

/// nativeの文字・text objectで同じ描画モードとalpha判定を使う。
fn hidden_paint(
    mode: Option<PdfPageTextRenderMode>,
    type3: impl FnOnce() -> bool,
    fill_hidden: impl FnOnce() -> bool,
    stroke_hidden: impl FnOnce() -> bool,
) -> bool {
    if matches!(mode, Some(PdfPageTextRenderMode::Invisible)) {
        return true;
    }
    let hidden = match mode {
        Some(PdfPageTextRenderMode::InvisibleClipping) => true,
        Some(
            PdfPageTextRenderMode::FilledUnstroked | PdfPageTextRenderMode::FilledUnstrokedClipping,
        ) => fill_hidden(),
        Some(
            PdfPageTextRenderMode::StrokedUnfilled | PdfPageTextRenderMode::StrokedUnfilledClipping,
        ) => stroke_hidden(),
        Some(
            PdfPageTextRenderMode::FilledThenStroked
            | PdfPageTextRenderMode::FilledThenStrokedClipping,
        ) => fill_hidden() && stroke_hidden(),
        _ => false,
    };
    // Type3のglyph内部での状態変更はunsupported診断へ委ねる。通常の可視文字ではFont名を確保しない。
    hidden && !type3()
}

/// object単位の不可視paintを判定し、clip検査でも同じ例外を適用する。
pub(crate) fn hidden_object(
    text: &PdfPageTextObject<'_>,
    tags: &crate::pdfium_font_tags::Tagged,
) -> bool {
    hidden_paint(
        Some(text.render_mode()),
        || tags.type3_uses_pdf1_visibility(&text.font().name()),
        || text.fill_color().is_ok_and(|color| color.alpha() == 0),
        || text.stroke_color().is_ok_and(|color| color.alpha() == 0),
    )
}

/// 重なる不可視文字で可視glyphが重複排除される前に、native専用objectの本文を空白へ置換する。
/// Formも予算内で巡回し、元PDFとpure Rust IRには変更を加えない。
pub(crate) fn suppress_hidden<'a>(
    budget: &DecodeBudget,
    path: &std::path::Path,
    objects: &'a impl PdfPageObjectsCommon<'a>,
    tags: &crate::pdfium_font_tags::Tagged,
    depth: usize,
) -> Result<(), ParseError> {
    suppress_clipped(
        budget,
        path,
        objects,
        tags,
        depth,
        None,
        [1., 0., 0., 1., 0., 0.],
    )
}

/// 親FormのclipとCTMを引き継いでnative専用の非表示objectを取り除く。
fn suppress_clipped<'a>(
    budget: &DecodeBudget,
    path: &std::path::Path,
    objects: &'a impl PdfPageObjectsCommon<'a>,
    tags: &crate::pdfium_font_tags::Tagged,
    depth: usize,
    inherited: Option<&crate::form_clip::Clip>,
    matrix: [f32; 6],
) -> Result<(), ParseError> {
    let _ = budget.check_form_depth(depth);
    budget.check()?;
    for mut object in objects.iter() {
        budget.check()?;
        if object.as_text_object().is_none() && object.as_x_object_form_object().is_none() {
            continue;
        }
        let clip = crate::pdfium_clip::object_clip(budget, &object, inherited, matrix);
        budget.check()?;
        let region = clip.as_ref().or(inherited);
        let outside = crate::pdfium_clip::outside(budget, &object, region, matrix);
        budget.check()?;
        if let Some(text) = object.as_text_object_mut() {
            if outside || hidden_object(text, tags) {
                text.set_text("").map_err(|error| ParseError::Pdfium {
                    path: path.to_path_buf(),
                    message: error.to_string(),
                })?;
            }
        } else if let Some(form) = object.as_x_object_form_object()
            && let Some(matrix) = crate::pdfium_clip::form_matrix(&object, matrix)
        {
            suppress_clipped(budget, path, form, tags, depth + 1, region, matrix)?;
        }
    }
    Ok(())
}

/// 描画モードによる除外が必要なページだけを追加抽出へ渡す。
pub(crate) fn has_hidden(
    characters: &PdfPageTextChars<'_>,
    tags: &crate::pdfium_font_tags::Tagged,
) -> bool {
    characters.iter().any(|character| hidden(&character, tags))
}

/// 復元したType3罫線と、元Font・原点・字形矩形が同じnative文字を除外する。
pub(crate) fn exclude_type3_rules(
    budget: &DecodeBudget,
    page: usize,
    characters: &PdfPageTextChars<'_>,
    tags: &crate::pdfium_font_tags::Tagged,
    rules: &[crate::parser::type3_rules::Recovered],
    excluded: &mut Vec<bool>,
) -> Result<(), ParseError> {
    let start = rules.partition_point(|rule| rule.graphic.page < page);
    let end = rules.partition_point(|rule| rule.graphic.page <= page);
    if start == end {
        return Ok(());
    }
    let rules = &rules[start..end];
    for character in characters.iter() {
        budget.check()?;
        let Ok(x) = character.origin_x() else {
            continue;
        };
        if !x.value.is_finite() {
            continue;
        }
        let lower = rules.partition_point(|rule| rule.origin[0] < x.value - 0.01);
        let upper = rules.partition_point(|rule| rule.origin[0] <= x.value + 0.01);
        if lower == upper {
            continue;
        }
        let Some(font) = tags.type3_object(&character.font_name()) else {
            continue;
        };
        let Ok(y) = character.origin_y() else {
            continue;
        };
        let origin = [x.value, y.value];
        let Ok(rect) = character.tight_bounds() else {
            continue;
        };
        let ink = crate::ParsedBounds {
            x0: rect.left().value,
            y0: rect.bottom().value,
            x1: rect.right().value,
            y1: rect.top().value,
        };
        if rules[lower..upper]
            .iter()
            .any(|rule| rule.matches(font, origin, ink))
        {
            if excluded.is_empty() {
                let count = characters.len();
                *excluded = budget.metadata_vector(count).ok_or_else(|| {
                    ParseError::Io(std::io::Error::other("native Type3 rule index stopped"))
                })?;
                excluded.resize(count, false);
            }
            if let Some(flag) = excluded.get_mut(character.index()) {
                *flag = true;
            }
        }
    }
    Ok(())
}

/// 座標が重なる文字もindexで識別し、paintする文字だけを予算付きで保存する。
pub(crate) fn extract(
    budget: &DecodeBudget,
    path: &std::path::Path,
    page: usize,
    characters: &PdfPageTextChars<'_>,
    tags: &crate::pdfium_font_tags::Tagged,
    excluded: &[bool],
) -> Result<(String, Vec<ParsedTextElement>), ParseError> {
    extract_mode(budget, path, page, characters, tags, excluded, None)
}

/// 通常ページの矩形重複回復では、同じsource objectの水平連続文字をまとめる。
pub(crate) fn extract_recovery_spans(
    budget: &DecodeBudget,
    path: &std::path::Path,
    page: usize,
    characters: &PdfPageTextChars<'_>,
    tags: &crate::pdfium_font_tags::Tagged,
    original: &[ParsedTextElement],
) -> Result<(String, Vec<ParsedTextElement>), ParseError> {
    extract_mode(budget, path, page, characters, tags, &[], Some(original))
}

/// 不可視・clip経路の文字単位抽出を保ち、通常の回復時だけ連続spanを保持する。
fn extract_mode(
    budget: &DecodeBudget,
    path: &std::path::Path,
    page: usize,
    characters: &PdfPageTextChars<'_>,
    tags: &crate::pdfium_font_tags::Tagged,
    excluded: &[bool],
    original: Option<&[ParsedTextElement]>,
) -> Result<(String, Vec<ParsedTextElement>), ParseError> {
    crate::metadata_workspace::ensure_active(budget)?;
    let mut preview = String::new();
    let mut elements: Vec<ParsedTextElement> = Vec::new();
    let mut previous_key = None;
    let mut keys = Vec::new();
    let mut characters = characters.iter().peekable();
    while let Some(character) = characters.next() {
        if excluded.get(character.index()).copied().unwrap_or(false) || hidden(&character, tags) {
            previous_key = None;
            continue;
        }
        let value = if crate::pdfium_printed_hyphens::is_printed(budget, path, &character)? {
            u32::from('-')
        } else {
            character.unicode_value()
        };
        let ch = if let Some(ch) = char::from_u32(value) {
            ch
        } else if (0xd800..=0xdbff).contains(&value)
            && characters.peek().is_some_and(|next| {
                !excluded.get(next.index()).copied().unwrap_or(false)
                    && !hidden(next, tags)
                    && (0xdc00..=0xdfff).contains(&next.unicode_value())
            })
        {
            let low = characters.next().unwrap().unicode_value();
            char::from_u32(0x10000 + ((value - 0xd800) << 10) + low - 0xdc00).unwrap()
        } else {
            previous_key = None;
            continue;
        };
        let mut utf8 = [0; 4];
        let text = ch.encode_utf8(&mut utf8);
        crate::text_result_storage::extend(budget, &mut preview, text);
        budget.check()?;
        if ch.is_whitespace() {
            if matches!(ch, '\r' | '\n') {
                previous_key = None;
            }
            if !matches!(ch, '\r' | '\n')
                && let Some(previous) = elements.last_mut()
            {
                crate::text_result_storage::extend(budget, &mut previous.text, text);
                budget.check()?;
            }
            continue;
        }
        let rect = character
            .loose_bounds()
            .map_err(|error| ParseError::Pdfium {
                path: path.to_path_buf(),
                message: error.to_string(),
            })?;
        let name = character.font_name();
        let color = character
            .fill_color()
            .ok()
            .map(crate::pdfium_text::printed_color);
        let Some(font_name) = crate::text_result_storage::copy(budget, tags.original_name(&name))
        else {
            budget.check()?;
            break;
        };
        let Some(fill_color) = crate::text_result_storage::copy(budget, color.as_deref()) else {
            budget.check()?;
            break;
        };
        let Some(Some(text)) = crate::text_result_storage::copy(budget, Some(text)) else {
            budget.check()?;
            break;
        };
        let element = ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            font_weight: tags.weight(&name),
            baseline_y: crate::pdfium_text::horizontal_baseline(&character),
            page,
            bounds: crate::ParsedBounds {
                x0: rect.left().value,
                y0: rect.bottom().value,
                x1: rect.right().value,
                y1: rect.top().value,
            },
            font_size: crate::pdfium_text::effective_font_size(&character),
            font_name,
            fill_color,
            text,
        };
        if original.is_some() {
            let key = recovery_spans::key(&character);
            crate::metadata_workspace::push(
                budget,
                &mut keys,
                (key, key.is_some() && key == previous_key),
            )?;
            previous_key = key;
        }
        crate::metadata_workspace::push(budget, &mut elements, element)?;
    }
    let elements = if let Some(original) = original {
        recovery_spans::retain(budget, elements, &keys, original)?
    } else {
        elements
    };
    Ok((preview, elements))
}
