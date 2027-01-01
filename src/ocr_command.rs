//! 利用者が指定した外部プログラムで、画像ページの文字を認識する。
use crate::{
    cli::{OcrCommand, Request},
    ocr_response::{self, Line},
};
use jade_pdf2docx_docx::{
    ConvertError, MinimumPdfToDocxRequest, OcrPageContent, PageOcrLimits, ParseOptions,
    PositionedOcrLine, QualityReport, render_pdf_page_png,
};
use std::{
    collections::BTreeMap,
    io::Read,
    path::Path,
    process::{Command, Stdio},
};

/// 1ページ分の認識結果JSONの最大byte数。
const MAX_RESPONSE_BYTES: u64 = 16 * 1024 * 1024;

/// OCRが必要なページだけを描画し、外部プログラムの結果で本文を補う。
pub(crate) fn convert(
    command: &OcrCommand,
    request: &Request,
    conversion: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
) -> Result<QualityReport, ConvertError> {
    let directory = tempfile::Builder::new()
        .prefix("jade-pdf2docx-ocr-")
        .tempdir()?;
    let input = directory.path().join("input.pdf");
    crate::page_input::snapshot(
        &conversion.input_pdf_path,
        &input,
        options.limits.max_input_bytes,
    )?;
    let mut conversion = conversion.clone();
    conversion.input_pdf_path = input.clone();
    let limits = page_limits(command.dpi, request.limit_scale, options.limits.max_pages);
    // 一ページに複数の画像があっても、描画と認識は一度だけ行う。
    let mut recognized = BTreeMap::new();
    crate::page_input::recognize(request.to, &conversion, options, &limits, |raster| {
        let lines = match recognized.entry(raster.page) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let page = tempfile::Builder::new()
                    .prefix("page-")
                    .tempdir_in(directory.path())
                    .map_err(|error| error.to_string())?;
                let png = render_pdf_page_png(
                    &input,
                    raster.page,
                    raster.width_px,
                    raster.height_px,
                    &options.limits,
                )
                .map_err(|error| error.to_string())?;
                let image = page.path().join("page.png");
                std::fs::write(&image, png).map_err(|error| error.to_string())?;
                entry.insert(run(&command.program, &image)?)
            }
        };
        let page = [0, 0, raster.width_px as usize, raster.height_px as usize];
        let lines = within(lines, raster.region.unwrap_or(page));
        Ok(if lines.is_empty() {
            OcrPageContent::NoText
        } else {
            OcrPageContent::PositionedText(lines)
        })
    })
}

/// 1ページずつ描画して捨てるので、合計の画素数はページ数の上限まで許す。
fn page_limits(dpi: u32, scale: u32, max_pages: usize) -> PageOcrLimits {
    let limits = PageOcrLimits {
        dpi,
        ..Default::default()
    }
    .scaled(scale);
    PageOcrLimits {
        max_total_pixels: limits.max_page_pixels.saturating_mul(max_pages as u64),
        ..limits
    }
}

/// ページ画像を渡して起動し、正常終了したときだけ結果を採用する。
fn run(program: &Path, image: &Path) -> Result<Vec<Line>, String> {
    let mut child = Command::new(program)
        .arg(image)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| format!("cannot start OCR command: {error}"))?;
    let mut output = Vec::new();
    let read = child
        .stdout
        .take()
        .expect("stdout is piped")
        .take(MAX_RESPONSE_BYTES + 1)
        .read_to_end(&mut output);
    if read.is_err() || output.len() as u64 > MAX_RESPONSE_BYTES {
        // 読み残しで書込みを待つ子を終わらせてから回収する。
        let _ = child.kill();
        let _ = child.wait();
        return Err("OCR command output is unreadable or too large".into());
    }
    let status = child.wait().map_err(|error| error.to_string())?;
    if !status.success() {
        return Err(format!("OCR command failed: {status}"));
    }
    ocr_response::parse(&output)
}

/// 中心が領域に入る行だけを、領域内へ切り詰めて返す。空白だけの行は除く。
fn within(lines: &[Line], region: [usize; 4]) -> Vec<PositionedOcrLine> {
    let [left, top, right, bottom] = region.map(|value| value as f64);
    lines
        .iter()
        .filter(|line| !line.text.trim().is_empty())
        .filter_map(|line| {
            let [x0, y0, x1, y1] = line.bounds;
            let center = [(x0 + x1) / 2., (y0 + y1) / 2.];
            let inside = (left..right).contains(&center[0]) && (top..bottom).contains(&center[1]);
            let bounds = [
                x0.max(left).floor() as usize,
                y0.max(top).floor() as usize,
                x1.min(right).ceil() as usize,
                y1.min(bottom).ceil() as usize,
            ];
            (inside && bounds[0] < bounds[2] && bounds[1] < bounds[3]).then(|| PositionedOcrLine {
                text: line.text.clone(),
                bounds,
            })
        })
        .collect()
}

#[cfg(all(test, unix))]
#[path = "ocr_command_tests.rs"]
mod tests;
