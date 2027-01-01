//! 文字も画像も取り出せないのに白紙ではないページを、描画結果の画像で補う。
use super::library;
use crate::{
    ParseError, ParseLimits, ParsedBounds, ParsedDocument, ParsedImageElement, QualityIssue,
    decode::DecodeBudget,
};
use pdfium_render::prelude::*;
use std::{collections::BTreeSet, path::Path};

/// 図形の縁が読み取れる描画密度。
const PIXELS_PER_POINT: f32 = 150.0 / 72.0;

/// 補う必要のあるページだけを描画し、描かれた範囲を画像として加える。
pub(super) fn append(
    path: &Path,
    bytes: &[u8],
    limits: &ParseLimits,
    budget: &DecodeBudget,
    parsed: &mut ParsedDocument,
) -> Result<(), ParseError> {
    let pages = empty_pages(parsed);
    if pages.is_empty() {
        return Ok(());
    }
    let library = library::bind(path)?;
    // 本文の解析は済んでいるので、描画用に開けない壊れたPDFでは補わない。
    let Ok(document) = library.load_pdf_from_byte_slice(bytes, None) else {
        return Ok(());
    };
    for number in pages {
        budget.check()?;
        let Some(page) = u16::try_from(number)
            .ok()
            .and_then(|number| document.pages().get(number).ok())
        else {
            continue;
        };
        let image = budget.attempt(|| render(limits, budget, number, &page));
        budget.check()?;
        if let Some(image) = image {
            crate::metadata_workspace::push(budget, &mut parsed.image_elements, image)?;
            for issue in [
                QualityIssue::PageRenderedAsImage { page: number },
                QualityIssue::OcrRequired { page: number },
            ] {
                if !parsed.quality.issues.contains(&issue) {
                    crate::metadata_workspace::push(budget, &mut parsed.quality.issues, issue)?;
                }
            }
        }
    }
    Ok(())
}

/// 文字も画像も、表として組める枠もないページを返す。
fn empty_pages(parsed: &ParsedDocument) -> Vec<usize> {
    let mut filled: BTreeSet<_> = parsed
        .text_elements
        .iter()
        .filter(|element| !element.text.trim().is_empty())
        .map(|element| element.page)
        .collect();
    filled.extend(parsed.image_elements.iter().map(|image| image.page));
    parsed
        .pages
        .iter()
        .map(|page| page.page_number)
        .filter(|page| !filled.contains(page) && !has_frame(parsed, *page))
        .collect()
}

/// 両端が縦線に届く横線が2本以上あり、表の枠になるか。
fn has_frame(parsed: &ParsedDocument, page: usize) -> bool {
    let (horizontal, vertical): (Vec<_>, Vec<_>) = parsed
        .graphics
        .iter()
        .filter(|rule| rule.page == page)
        .map(|rule| rule.bounds)
        .take(MAX_FRAME_RULES)
        .partition(|bounds| (bounds.x1 - bounds.x0).abs() > (bounds.y1 - bounds.y0).abs());
    let near = |left: f32, right: f32| (left - right).abs() <= 2.0;
    let joined = |x: f32, y: f32| {
        vertical.iter().any(|rule| {
            near(rule.x0, x) && y >= rule.y0.min(rule.y1) - 2.0 && y <= rule.y0.max(rule.y1) + 2.0
        })
    };
    let mut ends = horizontal
        .iter()
        .filter(|rule| joined(rule.x0, rule.y0) && joined(rule.x1, rule.y0))
        .map(|rule| rule.y0);
    ends.next()
        .is_some_and(|first| ends.any(|other| !near(first, other)))
}

/// 枠を探すときに見る罫線の上限。
const MAX_FRAME_RULES: usize = 512;

/// ページを描画し、白でない範囲だけを切り出す。白紙ならNoneを返す。
fn render(
    limits: &ParseLimits,
    budget: &DecodeBudget,
    number: usize,
    page: &PdfPage<'_>,
) -> Option<ParsedImageElement> {
    let (width, height) = (page.width().value, page.height().value);
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return None;
    }
    // 大きな用紙では、画素数の上限に収まる密度まで下げる。
    let largest = (limits.max_image_pixels as f32 / (width * height)).sqrt() * 0.99;
    let scale = PIXELS_PER_POINT.min(largest);
    let size = |points: f32| (points * scale).ceil().max(1.0) as i32;
    let config = PdfRenderConfig::new()
        .set_target_size(size(width), size(height))
        .set_format(PdfBitmapFormat::BGRA)
        .set_clear_color(PdfColor::WHITE);
    let bitmap = page.render_with_config(&config).ok()?;
    let (columns, rows) = (bitmap.width() as usize, bitmap.height() as usize);
    let pixels = bitmap.as_rgba_bytes();
    let [left, top, right, bottom] = painted_area(&pixels, columns)?;
    let (image_width, image_height) = (right - left, bottom - top);
    // 切り出した画素はPNGにした後で捨てるので、保存する画像の累積上限へは数えない。
    let mut cropped = Vec::new();
    cropped
        .try_reserve_exact(image_width * image_height * 4)
        .ok()?;
    for row in pixels.chunks_exact(columns * 4).take(bottom).skip(top) {
        cropped.extend_from_slice(&row[left * 4..right * 4]);
    }
    let png_bytes =
        crate::parser::encode_rgba8_png(budget, image_width as u32, image_height as u32, &cropped)?;
    let x = |column: usize| width * column as f32 / columns as f32;
    let y = |row: usize| height * (1.0 - row as f32 / rows as f32);
    let bounds = ParsedBounds {
        x0: x(left),
        y0: y(bottom),
        x1: x(right),
        y1: y(top),
    };
    let display = |points: f32| (points * 96.0 / 72.0).round().max(1.0) as u32;
    Some(ParsedImageElement {
        page: number,
        bounds,
        png_bytes,
        width_px: display(bounds.x1 - bounds.x0),
        height_px: display(bounds.y1 - bounds.y0),
        floating: true,
        first_page_paint: false,
        rotation_degrees: 0,
    })
}

/// 白以外の画素を囲む範囲を、左・上・右・下の順に返す。右と下は含まない。
fn painted_area(pixels: &[u8], columns: usize) -> Option<[usize; 4]> {
    let mut area: Option<[usize; 4]> = None;
    for (index, pixel) in pixels.chunks_exact(4).enumerate() {
        if pixel[..3].iter().all(|channel| *channel >= 250) {
            continue;
        }
        let (x, y) = (index % columns, index / columns);
        area = Some(area.map_or([x, y, x + 1, y + 1], |area| {
            [
                area[0].min(x),
                area[1].min(y),
                area[2].max(x + 1),
                area[3].max(y + 1),
            ]
        }));
    }
    area
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 縦線に両端が届く横線が2本あるときだけ、表の枠とみなす。
    #[test]
    fn a_frame_needs_two_joined_horizontal_rules() {
        let page = |content: &str| {
            let mut objects = crate::page_attribute_fixture::pages("/MediaBox [0 0 100 100]");
            objects[4] = crate::page_attribute_fixture::stream(content);
            crate::parse_pdf_bytes("page.pdf", &crate::page_attribute_fixture::pdf(&objects))
                .unwrap()
        };
        let sides = "10 10 m 10 60 l S 90 10 m 90 60 l S";
        assert!(has_frame(
            &page(&format!("{sides} 10 10 m 90 10 l S 10 60 m 90 60 l S")),
            0
        ));
        assert!(!has_frame(&page(&format!("{sides} 10 10 m 90 10 l S")), 0));
        assert!(!has_frame(&page("10 10 m 90 10 l S 10 60 m 90 60 l S"), 0));
    }

    /// 白でない画素を過不足なく囲み、白紙では範囲を返さない。
    #[test]
    fn painted_area_encloses_only_visible_pixels() {
        let mut pixels = vec![255; 5 * 4 * 4];
        assert_eq!(painted_area(&pixels, 5), None);
        for (x, y) in [(1, 1), (3, 2)] {
            pixels[(y * 5 + x) * 4] = 0;
        }
        assert_eq!(painted_area(&pixels, 5), Some([1, 1, 4, 3]));
    }
}
