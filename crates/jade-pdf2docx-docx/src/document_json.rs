//! 解析結果をJSONで受け渡し、PDFの解析とDOCXの生成を別々に実行する。
use crate::{
    ConvertError, MinimumConversionReport, MinimumPdfToDocxRequest, OcrPageContent, PageOcrLimits,
    PageOcrRaster, build_docx_from_source, conversion_control, output, page_ocr,
};
use jade_pdf2docx_parser::{
    ParseOptions, QualityReport, SavedDocument, parse_pdf_for_word_with_spacing,
    read_document_json, read_pdf_properties, write_document_json,
};
use std::{
    fs::File,
    io::{BufWriter, Seek},
    path::{Path, PathBuf},
};

/// PDFを解析し、文書属性・文字・画像・罫線とWord配置の根拠を一つのJSONへ保存する。
/// JSONには元ファイルの場所を残さず、ファイル名だけを書く。
pub fn export_pdf_to_document_json(
    input: &Path,
    output: &Path,
    options: &ParseOptions,
) -> Result<QualityReport, ConvertError> {
    conversion_control::check(options)?;
    output::validate_distinct_paths(input, output)?;
    let (document, layout) = parse_pdf_for_word_with_spacing(input, options)?;
    let quality = document.quality.clone();
    let saved = SavedDocument {
        document,
        layout,
        recognition: Vec::new(),
    };
    save(input, output, options, saved)?;
    Ok(quality)
}

/// OCRが必要な範囲を認識し、結果も合わせてJSONへ保存する。
/// 認識の条件とcallbackの責任は、DOCXへ直接変換する関数と同じにする。
pub fn export_pdf_to_document_json_with_bounded_region_ocr_content(
    input: &Path,
    output: &Path,
    options: &ParseOptions,
    limits: &PageOcrLimits,
    recognize: impl FnMut(PageOcrRaster) -> Result<OcrPageContent, String>,
) -> Result<QualityReport, ConvertError> {
    conversion_control::check(options)?;
    output::validate_distinct_paths(input, output)?;
    let mut source =
        page_ocr::recognize_source(input, options, Some(limits), true, true, recognize)?;
    let quality = source.quality();
    page_ocr::reject(&source.parsed, &quality, options)?;
    source.parsed.quality = source.source_quality;
    let saved = SavedDocument {
        document: source.parsed,
        layout: source.character_spacing,
        recognition: source.recognition,
    };
    save(input, output, options, saved)?;
    Ok(quality)
}

/// 元ファイルの場所を除き、書き終えたJSONだけを公開する。
fn save(
    input: &Path,
    output: &Path,
    options: &ParseOptions,
    mut saved: SavedDocument,
) -> Result<(), ConvertError> {
    use conversion_control::Stage;
    conversion_control::check(options)?;
    saved.document.path = input.file_name().map(PathBuf::from).unwrap_or_default();
    let properties = read_pdf_properties(input, options)?;
    let mut file = tempfile::tempfile()?;
    write_document_json(Some(&properties), &saved, BufWriter::new(&mut file))
        .map_err(ConvertError::DocumentJson)?;
    file.rewind()?;
    output::write_atomic_from_reader(output, file, |_: Stage| conversion_control::check(options))?;
    Ok(())
}

/// JSONへ保存した解析結果から、PDFを直接変換したときと同じDOCXを作る。
/// `input_pdf_path` にはJSONのパスを指定する。
pub fn convert_document_json_to_docx(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
) -> Result<MinimumConversionReport, ConvertError> {
    conversion_control::check(options)?;
    output::validate_distinct_paths(&request.input_pdf_path, &request.output_docx_path)?;
    let saved = read_document_json(File::open(&request.input_pdf_path)?, &options.limits)
        .map_err(ConvertError::DocumentJson)?;
    if !saved.recognition.is_empty() {
        return page_ocr::convert_recognized(request, options, saved);
    }
    page_ocr::reject(&saved.document, &saved.document.quality, options)?;
    build_docx_from_source(request, options, (saved.document, saved.layout), |_| {
        conversion_control::check(options)
    })
}
