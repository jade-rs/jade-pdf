//! OCRが必要なページだけを認識本文へ置換するファイル変換。
use super::*;
use jade_pdf2docx_parser::{
    PageRecognition, QualityIssue, RecognitionState, RecognizedLine, SavedDocument,
};

/// OCRが必要な画像ページだけを補い、nativeページの本文・表・画像を保持する。
/// callbackには0始まりのページ番号を渡す。行の空白と順序を変更しない。
/// 呼出元は同じPDFを認識し、callback内の資源・時間上限を適用すること。
/// strictではOCR以外の品質欠落を先に拒否する。失敗時は既存出力を保持する。
/// 全体置換用の`ocr_text_lines`と`ocr_table`の併用は拒否する。
/// 同じページにnative文字がある場合は領域OCR用APIを使うこと。ページ全体置換は拒否する。
pub fn convert_minimum_pdf_to_docx_with_page_ocr(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
    mut recognize: impl FnMut(usize) -> Result<Vec<String>, String>,
) -> Result<MinimumConversionReport, ConvertError> {
    convert(request, options, None, false, false, |raster| {
        recognize(raster.page).map(OcrPageContent::Text)
    })
}

/// 全OCRページの描画容量を検査し、本文容量を累積検査する。
/// callbackは検査済み寸法を描画上限として使い、超過したPNGを本文認識へ渡さないこと。
/// callbackは残り本文容量も認識エンジンへ渡すこと。返却行を保持する前にも再検査する。
/// 画素上限はnative codec・モデル・DOCXを含むプロセス総RSSの上限ではない。
pub fn convert_minimum_pdf_to_docx_with_bounded_page_ocr(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
    limits: &PageOcrLimits,
    mut recognize: impl FnMut(PageOcrRaster) -> Result<Vec<String>, String>,
) -> Result<MinimumConversionReport, ConvertError> {
    convert(request, options, Some(limits), false, false, |raster| {
        recognize(raster).map(OcrPageContent::Text)
    })
}

/// 画素・本文上限を適用し、検証済み白紙を本文容量を消費せず保持する。
/// callbackは同じPDFの該当ページ全体を描画して白紙を証明すること。
/// 描画寸法と認識本文の残量は従来の制限付きAPIと同様に適用すること。
/// 空の認識本文は白紙として扱わず、失敗時は既存出力を保持する。
pub fn convert_minimum_pdf_to_docx_with_bounded_page_ocr_content(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
    limits: &PageOcrLimits,
    recognize: impl FnMut(PageOcrRaster) -> Result<OcrPageContent, String>,
) -> Result<MinimumConversionReport, ConvertError> {
    convert(request, options, Some(limits), true, false, recognize)
}

/// 画像領域を認識して、元のnative本文と組み合わせる。
/// callbackはページ全体を予算内で描画し、`region`があればその領域だけを認識すること。
/// 白紙の証明も同じ領域に適用する。重なる画像は曖昧なため認識前に拒否する。
/// 画像に重なるnative文字は座標付きOCRとの一致を検査し、曖昧な重複を拒否する。
/// 領域ごとのページ描画容量と文書全体の本文容量を検査し、失敗時は既存出力を保持する。
pub fn convert_minimum_pdf_to_docx_with_bounded_region_ocr_content(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
    limits: &PageOcrLimits,
    recognize: impl FnMut(PageOcrRaster) -> Result<OcrPageContent, String>,
) -> Result<MinimumConversionReport, ConvertError> {
    convert(request, options, Some(limits), true, true, recognize)
}

/// 解析と全ページの検査を終えてから認識し、成功時だけ出力を公開する。
fn convert(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
    limits: Option<&PageOcrLimits>,
    allow_blank: bool,
    allow_regions: bool,
    recognize: impl FnMut(PageOcrRaster) -> Result<OcrPageContent, String>,
) -> Result<MinimumConversionReport, ConvertError> {
    conversion_control::check(options)?;
    output::validate_distinct_paths(&request.input_pdf_path, &request.output_docx_path)?;
    if request.ocr_text_lines.is_some() || request.ocr_table.is_some() {
        return Err(ConvertError::Ocr(
            "page OCR cannot be combined with global OCR content".into(),
        ));
    }
    let source = recognize_source(
        &request.input_pdf_path,
        options,
        limits,
        allow_blank,
        allow_regions,
        recognize,
    )?;
    build(
        request,
        options,
        source.parsed,
        source.character_spacing,
        source.applied,
    )
}

/// 認識を終えた原本。
pub(super) struct RecognizedSource {
    /// 画像を除く前の解析結果。
    pub(super) parsed: ParsedDocument,
    /// Wordの配置に使う、原本の字間や描画の根拠。
    pub(super) character_spacing: SourceCharacterSpacing,
    /// 認識した順の結果。
    pub(super) recognition: Vec<PageRecognition>,
    /// 解析時の警告。Wordの用紙寸法の診断は含まない。
    pub(super) source_quality: QualityReport,
    /// 本文へ反映した結果。
    applied: Applied,
}

impl RecognizedSource {
    /// 認識で解決した分を除く警告を返す。
    pub(super) fn quality(&self) -> QualityReport {
        self.applied.quality(&self.parsed)
    }
}

/// 認識が必要な全ての範囲を計画してから、一つずつ認識して反映する。
pub(super) fn recognize_source(
    input: &std::path::Path,
    options: &ParseOptions,
    limits: Option<&PageOcrLimits>,
    allow_blank: bool,
    allow_regions: bool,
    mut recognize: impl FnMut(PageOcrRaster) -> Result<OcrPageContent, String>,
) -> Result<RecognizedSource, ConvertError> {
    let mut parsing = options.clone();
    parsing.strict = false;
    let (mut parsed, character_spacing) = parse_pdf_for_word_with_spacing(input, &parsing)?;
    let source_quality = parsed.quality.clone();
    word_page_fit::assess(&mut parsed, false)?;
    reject_unresolved(&parsed, options)?;
    let targets = region_ocr::plan(&parsed, &ocr_pages(&parsed), limits, allow_regions)?;
    let mut applied = Applied::default();
    let mut recognition = Vec::new();
    let mut text_budget = jade_pdf2docx_ocr::OcrTextBudget::new(
        limits.map_or(jade_pdf2docx_ocr::OcrTextLimits::unlimited(), |limits| {
            limits.text
        }),
    );
    for target in targets {
        let page = target.raster.page;
        let failure = |error: String| ConvertError::Ocr(format!("page {}: {error}", page + 1));
        conversion_control::check(options)?;
        if !allow_blank {
            text_budget
                .check_line_bytes(1)
                .map_err(|error| failure(error.to_string()))?;
        }
        let mut raster = target.raster;
        raster.text = text_budget.remaining();
        let content = recognize(raster).map_err(failure)?;
        conversion_control::check(options)?;
        let (state, lines) = match content {
            OcrPageContent::Blank(_) => (RecognitionState::Blank, Vec::new()),
            OcrPageContent::NoText => (RecognitionState::NoText, Vec::new()),
            OcrPageContent::Text(lines) => {
                let line = |text| RecognizedLine { text, bounds: None };
                (
                    RecognitionState::Text,
                    lines.into_iter().map(line).collect(),
                )
            }
            OcrPageContent::PositionedText(lines) => {
                let limits = limits.ok_or_else(|| {
                    ConvertError::Ocr("positioned OCR requires bounded raster dimensions".into())
                })?;
                let geometry = page_geometry(&parsed, page)?;
                let lines = lines
                    .into_iter()
                    .map(|line| {
                        let bounds =
                            positioned_ocr::pdf_bounds(geometry, raster, limits.dpi, line.bounds)?;
                        Ok(RecognizedLine {
                            text: line.text,
                            bounds: Some(bounds),
                        })
                    })
                    .collect::<Result<_, ConvertError>>()?;
                (RecognitionState::Text, lines)
            }
        };
        for line in &lines {
            text_budget
                .reserve_line(&line.text)
                .map_err(|error| failure(error.to_string()))?;
        }
        let entry = PageRecognition {
            page,
            image: target.image,
            state,
            lines,
        };
        applied.add(&parsed, &entry)?;
        recognition.push(entry);
    }
    Ok(RecognizedSource {
        parsed,
        character_spacing,
        recognition,
        source_quality,
        applied,
    })
}

/// 保存済みの認識結果を、認識した直後と同じ手順で本文へ反映する。
pub(super) fn convert_recognized(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
    saved: SavedDocument,
) -> Result<MinimumConversionReport, ConvertError> {
    let mut parsed = saved.document;
    word_page_fit::assess(&mut parsed, false)?;
    reject_unresolved(&parsed, options)?;
    let mut applied = Applied::default();
    for entry in &saved.recognition {
        applied.add(&parsed, entry)?;
    }
    let known: BTreeSet<_> = saved.recognition.iter().map(|entry| entry.page).collect();
    applied
        .unverified
        .extend(ocr_pages(&parsed).difference(&known));
    build(request, options, parsed, saved.layout, applied)
}

/// 認識が必要と診断されたページを返す。
fn ocr_pages(parsed: &ParsedDocument) -> BTreeSet<usize> {
    parsed
        .quality
        .issues
        .iter()
        .filter_map(|issue| match issue {
            QualityIssue::OcrRequired { page } => Some(*page),
            _ => None,
        })
        .collect()
}

/// 認識しても解決しない警告があれば、strictでは認識前に拒否する。
fn reject_unresolved(parsed: &ParsedDocument, options: &ParseOptions) -> Result<(), ConvertError> {
    reject(parsed, &Applied::default().quality(parsed), options)
}

/// strictで警告が残る変換を拒否する。
pub(super) fn reject(
    parsed: &ParsedDocument,
    report: &QualityReport,
    options: &ParseOptions,
) -> Result<(), ConvertError> {
    if options.strict && !report.issues.is_empty() {
        return Err(ParseError::QualityRejected {
            path: parsed.path.clone(),
            report: report.clone(),
        }
        .into());
    }
    Ok(())
}

/// 指定ページの寸法を返す。
fn page_geometry(parsed: &ParsedDocument, page: usize) -> Result<&ParsedPage, ConvertError> {
    parsed
        .pages
        .iter()
        .find(|geometry| geometry.page_number == page)
        .ok_or_else(|| ConvertError::Ocr(format!("page {}: missing page geometry", page + 1)))
}

/// 本文へ反映する認識結果。
#[derive(Default)]
struct Applied {
    /// 文字も白紙も確認できなかったページ。
    unverified: BTreeSet<usize>,
    /// 認識した本文へ置き換える画像の位置。
    removed_images: BTreeSet<usize>,
    /// ページ全体を置き換える本文。
    recognized: BTreeMap<usize, whole_page_ocr::Lines>,
    /// 元の本文に加える、画像領域の本文。
    region_lines: BTreeMap<usize, Vec<StructuredTextLine>>,
}

impl Applied {
    /// 一つの認識結果を検査して加える。
    fn add(
        &mut self,
        parsed: &ParsedDocument,
        entry: &PageRecognition,
    ) -> Result<(), ConvertError> {
        let page = entry.page;
        if entry.state == RecognitionState::NoText {
            self.unverified.insert(page);
            return Ok(());
        }
        let text: Vec<_> = entry.lines.iter().map(|line| line.text.clone()).collect();
        if (entry.state == RecognitionState::Text) == text.is_empty()
            || text.iter().any(|line| line.trim().is_empty())
        {
            return Err(ConvertError::Ocr(format!(
                "page {}: empty recognized text",
                page + 1
            )));
        }
        let positions = entry
            .lines
            .iter()
            .map(|line| line.bounds)
            .collect::<Option<Vec<_>>>()
            .filter(|positions| !positions.is_empty());
        if let Some(index) = entry.image {
            let geometry = page_geometry(parsed, page)?;
            let bounds = region_ocr::clipped(parsed.image_elements[index].bounds, geometry);
            let lines = ocr_reconcile::reconcile(parsed, page, bounds, text, positions)?;
            self.region_lines.entry(page).or_default().extend(lines);
            self.removed_images.insert(index);
        } else {
            let lines = match positions {
                Some(positions) => whole_page_ocr::Lines::positioned(
                    text,
                    positions,
                    page_geometry(parsed, page)?,
                )?,
                None => whole_page_ocr::Lines::unpositioned(text),
            };
            self.recognized.insert(page, lines);
        }
        Ok(())
    }

    /// 認識で解決した警告を除き、確認できなかったページの警告を残す。
    fn quality(&self, parsed: &ParsedDocument) -> QualityReport {
        let resolved = parsed
            .quality
            .issues
            .iter()
            .filter(|issue| !matches!(issue, QualityIssue::OcrRequired { .. }))
            .cloned();
        let unverified = self
            .unverified
            .iter()
            .map(|&page| QualityIssue::OcrRequired { page });
        QualityReport {
            issues: resolved.chain(unverified).collect(),
        }
    }
}

/// 認識結果を反映したDOCXを作り、成功時だけ出力を公開する。
fn build(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
    mut parsed: ParsedDocument,
    character_spacing: SourceCharacterSpacing,
    applied: Applied,
) -> Result<MinimumConversionReport, ConvertError> {
    parsed.quality = applied.quality(&parsed);
    reject(&parsed, &parsed.quality, options)?;
    let Applied {
        removed_images,
        recognized,
        region_lines,
        ..
    } = applied;
    let mut index = 0;
    parsed.image_elements.retain(|_| {
        let keep = !removed_images.contains(&index);
        index += 1;
        keep
    });
    // 認識した本文へ置き換えるページには、元の図形を重ねない。
    let keeps = |page: usize| !recognized.contains_key(&page);
    let mut covering = filled_boxes::covering(&parsed);
    let mut overlay_texts = overlays::take(&mut parsed, &character_spacing);
    overlay_texts.retain(|text| keeps(text.page));
    let tables = infer_positioned_tables_from_pdf_graphics(&parsed);
    let mut filled_boxes = filled_boxes::plan(&parsed, &tables, &character_spacing);
    filled_boxes.append(&mut covering);
    filled_boxes.retain(|filled| keeps(filled.page));
    conversion_control::check(options)?;
    let mut docx = build_structured_docx_with_page_ocr(
        &parsed,
        &None,
        &tables,
        &recognized,
        &region_lines,
        &character_spacing,
    )?
    .with_overlay_texts(overlay_texts)
    .with_filled_boxes(filled_boxes);
    if !request.clean_output {
        docx.docx = docx.docx.add_paragraph(
            Paragraph::new().add_run(text_run(format!("source: {}", parsed.path.display()))),
        );
    }
    conversion_control::check(options)?;
    let version = format!("{}.{}", parsed.version.major, parsed.version.minor);
    let mut preview = Vec::new();
    let mut preview_pages = text_lines_by_page_from_pdf_text_elements(&parsed, &tables);
    region_ocr::merge_lines(&mut preview_pages, &region_lines);
    for page in preview_pages {
        if let Some(lines) = recognized.get(&page.page) {
            preview.extend(lines.text.iter().cloned());
        } else {
            preview.extend(page.lines.into_iter().map(|line| line.text));
        }
    }
    let preview = preview.join("\n");
    let bytes = pack_docx_to_bytes(docx, &parsed.embedded_fonts)?;
    conversion_control::check(options)?;
    output::write_atomic(&request.output_docx_path, &bytes, &mut |_| {
        conversion_control::check(options)
    })?;
    Ok(MinimumConversionReport {
        quality: parsed.quality,
        source_pdf_path: parsed.path,
        source_pdf_byte_len: parsed.byte_len,
        source_pdf_header: parsed.header,
        source_pdf_version: version,
        source_text_preview: preview,
        output_docx_path: request.output_docx_path.clone(),
    })
}

/// 認識済み行を再正規化せず、1行1段落として追加する。
pub(super) fn add_lines<C: StructuredPageContainer>(
    container: C,
    lines: &whole_page_ocr::Lines,
) -> C {
    lines.add_to(container)
}
