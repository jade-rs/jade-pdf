//! 横長の様式画像と短い注記を、同じ原本座標に固定する。
use super::*;
use docx_rs::BuildXML;

/// 横長の様式の注記用に予約したDrawingML IDの先頭。
const CAPTION_DRAWING_ID: u32 = 1_130_000_000;

/// 注記をすべて配置できる場合にだけ、画像と注記を本文の組版から分離する。
pub(super) fn extract(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    drawings: &mut source_chart_package::Drawings,
) -> bool {
    if drawings.contains_key(&page) || !image_anchor::verified_rotated_form_page(source, page) {
        return false;
    }
    let Some(geometry) = source
        .pages
        .iter()
        .find(|source| source.page_number == page)
    else {
        return false;
    };
    let size = parsed_page_display_size_points(geometry);
    let Some(xml) = captions(source, spacing, page, size) else {
        return false;
    };
    source.text_elements.retain(|text| {
        // 横長ページの柱は変換済みの本文に残す。
        text.page != page || normalized_bounds(text.bounds).y1 > size.1
    });
    for image in source
        .image_elements
        .iter_mut()
        .filter(|image| image.page == page)
    {
        image.floating = true;
    }
    drawings.insert(page, xml);
    true
}

/// 原本の短い本文行を再利用し、文字片が消えたり重複した場合は変換前へ戻る。
fn captions(
    source: &ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    (width, height): (f32, f32),
) -> Option<String> {
    let pages = text_lines_with_source_layout(source, &[], true, None, spacing, |id| id == page);
    let [layout] = pages.as_slice() else {
        return None;
    };
    let lines = layout
        .lines
        .iter()
        .filter(|line| line.top_y <= height)
        .collect::<Vec<_>>();
    if !(1..=16).contains(&lines.len()) {
        return None;
    }
    let mut original = source
        .text_elements
        .iter()
        .filter(|text| text.page == page && normalized_bounds(text.bounds).y1 <= height)
        .flat_map(|text| text.text.chars())
        .filter(|c| !c.is_whitespace())
        .collect::<Vec<_>>();
    let mut restored = lines
        .iter()
        .flat_map(|line| line.text.chars())
        .filter(|c| !c.is_whitespace())
        .collect::<Vec<_>>();
    original.sort_unstable();
    restored.sort_unstable();
    if original != restored {
        return None;
    }
    let id = u32::try_from(page)
        .ok()?
        .checked_mul(16)?
        .checked_add(CAPTION_DRAWING_ID)?;
    id.checked_add(15)?;
    let mut xml = String::new();
    for (index, line) in lines.into_iter().enumerate() {
        xml.push_str(&drawing(line, (width, height), id + index as u32)?);
    }
    Some(xml)
}

/// 行を編集可能なテキストボックスにし、横長画像の上に回り込みなしで置く。
fn drawing(line: &StructuredTextLine, (width, height): (f32, f32), id: u32) -> Option<String> {
    let size = structured_line_max_font_size(line);
    let top = height - line.top_y;
    let text_width = line.right_x - line.left_x;
    if line.left_x < 0. || text_width <= 0. || line.right_x > width || top < 0. || size <= 0. {
        return None;
    }
    let x = pdf_points_to_emu(line.left_x)?;
    let y = pdf_points_to_emu(top)?;
    let w = pdf_points_to_emu((width - line.left_x).min(text_width * 1.5 + size * 2.))?;
    let h = pdf_points_to_emu((height - top).min(size * 1.6))?;
    if w <= 0 || h <= 0 {
        return None;
    }
    let pitch = i32::try_from(pdf_font_size_to_half_points(size)?.checked_mul(10)?).ok()?;
    let paragraph =
        structured_line_runs(line).line_spacing(native_line_pitch::spacing_twips(pitch, 0, 0)?);
    let content = paragraph.build();
    let clear =
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln>"#;
    Some(upright_table_frames::anchored_box(
        id,
        [x, y],
        [w, h],
        [0; 3],
        clear,
        std::str::from_utf8(&content).ok()?,
    ))
}
