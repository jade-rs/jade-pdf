//! 外部OCRへ渡すページ画像を、本文抽出と同じPdfiumで描画する。
use crate::{ParseError, ParseLimits, decode::DecodeBudget};
use pdfium_render::prelude::*;
use std::path::Path;

/// 0始まりのページを、白地の指定画素数のPNGへ描画する。
///
/// 暗号化された文書のコピーの許可は調べない。先に[`crate::parse_pdf_with_options`]などで解析し、
/// 拒否されなかった文書だけを渡すこと。
pub fn render_pdf_page_png(
    path: impl AsRef<Path>,
    page: usize,
    width_px: u32,
    height_px: u32,
    limits: &ParseLimits,
) -> Result<Vec<u8>, ParseError> {
    let path = path.as_ref();
    let failure = |message: String| ParseError::Pdfium {
        path: path.into(),
        message,
    };
    let count = u64::from(width_px) * u64::from(height_px);
    crate::limits::check_limit("image pixels", count, limits.max_image_pixels)?;
    let (Ok(page), Ok(width), Ok(height)) = (
        u16::try_from(page),
        i32::try_from(width_px),
        i32::try_from(height_px),
    ) else {
        return Err(failure("page or image size is out of range".into()));
    };
    let library = crate::pdfium_backend::bind(path)?;
    let document = library
        .load_pdf_from_file(path, None)
        .map_err(|error| failure(error.to_string()))?;
    let page = document
        .pages()
        .get(page)
        .map_err(|error| failure(error.to_string()))?;
    let config = PdfRenderConfig::new()
        .set_target_size(width, height)
        .set_format(PdfBitmapFormat::BGRA)
        .set_clear_color(PdfColor::WHITE);
    let pixels = page
        .render_with_config(&config)
        .map_err(|error| failure(error.to_string()))?
        .as_rgba_bytes();
    let budget = DecodeBudget::new(limits);
    let png = crate::parser::encode_rgba8_png(&budget, width_px, height_px, &pixels);
    budget.check()?;
    png.ok_or_else(|| failure("page image encoding failed".into()))
}
