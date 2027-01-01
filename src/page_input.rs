//! 解析とページ描画が共有する入力の固定と、認識を伴う変換の実行。
use crate::cli::JsonFormat;
use jade_pdf2docx_docx::{
    ConvertError, MinimumPdfToDocxRequest, OcrPageContent, PageOcrLimits, PageOcrRaster,
    ParseOptions, QualityReport, convert_minimum_pdf_to_docx_with_bounded_region_ocr_content,
    export_pdf_to_document_json_with_bounded_region_ocr_content,
    export_pdf_to_extract_json_with_bounded_region_ocr_content,
};

/// 認識結果を反映したDOCXか、認識結果を含むJSONを出力する。
pub(crate) fn recognize(
    to: Option<JsonFormat>,
    conversion: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
    limits: &PageOcrLimits,
    callback: impl FnMut(PageOcrRaster) -> Result<OcrPageContent, String>,
) -> Result<QualityReport, ConvertError> {
    let (input, output) = (&conversion.input_pdf_path, &conversion.output_docx_path);
    match to {
        Some(JsonFormat::Document) => {
            return export_pdf_to_document_json_with_bounded_region_ocr_content(
                input, output, options, limits, callback,
            );
        }
        Some(JsonFormat::Extract) => {
            return export_pdf_to_extract_json_with_bounded_region_ocr_content(
                input, output, options, limits, callback,
            );
        }
        None => (),
    }
    convert_minimum_pdf_to_docx_with_bounded_region_ocr_content(
        conversion, options, limits, callback,
    )
    .map(|report| report.quality)
}

/// 最大入力長+1byteだけ読み、解析と描画が共有する入力を専用領域へ固定する。
pub(crate) fn snapshot(
    source: &std::path::Path,
    destination: &std::path::Path,
    limit: u64,
) -> std::io::Result<()> {
    use std::{
        fs::{File, OpenOptions},
        io::{self, Read},
    };
    let source = File::open(source)?;
    if !source.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "OCR input must be a regular file",
        ));
    }
    let mut destination = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let count = io::copy(&mut source.take(limit.saturating_add(1)), &mut destination)?;
    if count > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "OCR input bytes exceed parser limit",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// inclusive境界を保持し、超過コピーはlimit+1で止める。
    #[test]
    fn snapshot_bounds_and_original_are_preserved() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.pdf");
        std::fs::write(&source, b"12345").unwrap();
        let exact = directory.path().join("exact.pdf");
        snapshot(&source, &exact, 5).unwrap();
        assert_eq!(std::fs::read(exact).unwrap(), b"12345");
        let over = directory.path().join("over.pdf");
        assert!(snapshot(&source, &over, 3).is_err());
        assert_eq!(std::fs::read(over).unwrap(), b"1234");
        assert_eq!(std::fs::read(source).unwrap(), b"12345");
    }
}
