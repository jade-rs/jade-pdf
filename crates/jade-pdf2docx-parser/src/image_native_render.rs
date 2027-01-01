//! 独自の復号で読めない画像だけを、小さなPDFへ抜き出してPdfiumに描かせる。
use super::{
    DecodeBudget, encode_rgb8_png, encode_rgba8_png, extract_stream_for_object, image_stencil,
    object_body_for_number,
};
use pdfium_render::prelude::*;
use std::{borrow::Cow, collections::BTreeSet, io::Write};

/// 画像が参照する色空間・mask・関数を辿る最大object数。
const MAX_OBJECTS: usize = 256;

/// 解析中に一度だけ読み込むPdfium。
#[derive(Default)]
pub(super) struct NativeRenderer {
    /// 読み込み済みのlibrary。失敗後は再試行しない。
    library: Option<Option<Pdfium>>,
}

impl NativeRenderer {
    /// 元の画素数で描いたPNGを返す。stencilは黒とalphaにし、何も描かれない画像は扱わない。
    pub(super) fn render(
        &mut self,
        budget: &DecodeBudget,
        pdf: &[u8],
        number: u32,
        width: u32,
        height: u32,
    ) -> Option<Vec<u8>> {
        let (dictionary, _) = extract_stream_for_object(budget, pdf, number)?;
        let stencil = image_stencil::is_mask(budget, pdf, dictionary)?;
        let document = isolated_document(budget, pdf, number)?;
        let library = self
            .library
            .get_or_insert_with(|| {
                crate::pdfium_backend::bind(std::path::Path::new("embedded image")).ok()
            })
            .as_ref()?;
        let count = usize::try_from(u64::from(width) * u64::from(height)).ok()?;
        budget.charge_image_storage(count.checked_mul(4)? as u64)?;
        let document = library.load_pdf_from_byte_slice(&document, None).ok()?;
        let page = document.pages().first().ok()?;
        let config = PdfRenderConfig::new()
            .set_target_size(i32::try_from(width).ok()?, i32::try_from(height).ok()?)
            .set_format(PdfBitmapFormat::BGRA)
            .set_clear_color(PdfColor::new(0, 0, 0, 0))
            .render_form_data(false);
        let pixels = page.render_with_config(&config).ok()?.as_rgba_bytes();
        if budget.is_stopped()
            || pixels.len() != count.checked_mul(4)?
            || pixels.chunks_exact(4).all(|pixel| pixel[3] == 0)
        {
            return None;
        }
        // stencilは既定の黒で描かれるので、後から塗り色を適用できるalphaを残す。
        if stencil || pixels.chunks_exact(4).any(|pixel| pixel[3] != 255) {
            return encode_rgba8_png(budget, width, height, &pixels);
        }
        let mut rgb = budget.image_vector(count.checked_mul(3)?)?;
        rgb.extend(pixels.chunks_exact(4).flat_map(|pixel| &pixel[..3]));
        encode_rgb8_png(budget, width, height, &rgb)
    }
}

/// 画像と、そこから参照されるobjectだけを1ページに載せたPDFを組み立てる。
fn isolated_document(budget: &DecodeBudget, pdf: &[u8], image: u32) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    let mut offsets = Vec::new();
    let mut seen = BTreeSet::from([image]);
    let mut pending = vec![image];
    output.extend_from_slice(b"%PDF-1.7\n");
    while let Some(number) = pending.pop() {
        if budget.is_stopped() || seen.len() > MAX_OBJECTS {
            return None;
        }
        let stream = extract_stream_for_object(budget, pdf, number);
        let body = match stream {
            Some((dictionary, _)) => Cow::Borrowed(dictionary),
            // 参照先のないobjectはPDFの規則どおりnullとして扱う。
            None => match object_body_for_number(budget, pdf, number) {
                Some(body) => Cow::Owned(body.to_vec()),
                None => continue,
            },
        };
        pending.extend(references(&body).filter(|number| seen.insert(*number)));
        let data = stream.map_or(&[][..], |(_, data)| data);
        budget.charge_form_bytes(body.len().checked_add(data.len())?)?;
        offsets.push((number, output.len()));
        writeln!(output, "{number} 0 obj").ok()?;
        output.extend_from_slice(&body);
        if stream.is_some() {
            output.extend_from_slice(b"\nstream\n");
            output.extend_from_slice(data);
            output.extend_from_slice(b"\nendstream");
        }
        output.extend_from_slice(b"\nendobj\n");
    }
    let content = seen.last()?.checked_add(4)?;
    let (catalog, pages, page) = (content - 3, content - 2, content - 1);
    let paint = "1000 0 0 1000 0 0 cm /I Do";
    for (number, body) in [
        (catalog, format!("<< /Type /Catalog /Pages {pages} 0 R >>")),
        (
            pages,
            format!("<< /Type /Pages /Count 1 /Kids [{page} 0 R] >>"),
        ),
        (
            page,
            format!(
                "<< /Type /Page /Parent {pages} 0 R /MediaBox [0 0 1000 1000] /Contents {content} 0 R /Resources << /XObject << /I {image} 0 R >> >> >>"
            ),
        ),
        (
            content,
            format!("<< /Length {} >>\nstream\n{paint}\nendstream", paint.len()),
        ),
    ] {
        offsets.push((number, output.len()));
        write!(output, "{number} 0 obj\n{body}\nendobj\n").ok()?;
    }
    let start = output.len();
    output.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \n");
    for (number, offset) in offsets {
        write!(output, "{number} 1\n{offset:010} 00000 n \n").ok()?;
    }
    let size = content.checked_add(1)?;
    write!(
        output,
        "trailer\n<< /Size {size} /Root {catalog} 0 R >>\nstartxref\n{start}\n%%EOF\n"
    )
    .ok()?;
    Some(output)
}

/// 本文中の `番号 世代 R` を集める。文字列内の一致は余分なobjectを含めるだけで害はない。
fn references(body: &[u8]) -> impl Iterator<Item = u32> + '_ {
    let mut previous = [None, None];
    body.split(|byte| byte.is_ascii_whitespace() || b"[]<>()/".contains(byte))
        .filter(|word| !word.is_empty())
        .filter_map(move |word| {
            let number = std::str::from_utf8(word)
                .ok()
                .and_then(|word| word.parse::<u32>().ok());
            let found = (word == b"R" && previous[1].is_some())
                .then_some(previous[0])
                .flatten();
            previous = [previous[1], number];
            found
        })
}

#[cfg(test)]
#[path = "image_native_render_tests.rs"]
mod tests;
