#[cfg(test)]
use std::fs;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::{Display, Formatter},
    path::PathBuf,
};

use docx_rs::{
    AlignmentType, BorderType, BreakType, Docx, Footer, Header, HeightRule, LineSpacing,
    PageMargin, PageOrientationType, PageSize, Paragraph, ParagraphChild, Pic, Run, RunFonts,
    Section, SectionProperty, SectionType, Tab, TabValueType, Table, TableAlignmentType, TableCell,
    TableCellBorder, TableCellBorderPosition, TableCellBorders, TableCellMargins, TableLayoutType,
    TableRow, VAlignType, VMergeType, WidthType,
};
use jade_pdf2docx_parser::{
    ParsedBounds, ParsedDocument, ParsedEmbeddedFont, ParsedGraphicElement, ParsedImageElement,
    ParsedPage, ParsedTextElement, SourceCharacterSpacing, SourceWidgetAlignment,
    SourceWidgetAnchor, TextUnderline, parse_pdf_bytes_for_word_with_spacing,
    parse_pdf_for_word_with_spacing, parse_pdf_with_options,
};

pub use jade_pdf2docx_ocr::{
    OcrCellSpan, OcrPageContent, OcrTable, OcrTextLimits, PositionedOcrLine, VerifiedBlankPage,
};
#[cfg(not(target_arch = "wasm32"))]
pub use jade_pdf2docx_parser::render_pdf_page_png;
pub use jade_pdf2docx_parser::{
    ParseCancellation, ParseError, ParseLimits, ParseOptions, QualityReport,
};

mod adjacent_tables;
mod at_least_row_margins;
mod cell_underline;
mod column_divider_rules;
mod column_flow;
mod column_frame;
#[cfg(test)]
mod conversion_cancellation_tests;
mod conversion_control;
mod divider_reach;
#[cfg(not(target_arch = "wasm32"))]
mod document_json;
#[cfg(not(target_arch = "wasm32"))]
mod extract_json;
#[cfg(not(target_arch = "wasm32"))]
pub use document_json::{
    convert_document_json_to_docx, export_pdf_to_document_json,
    export_pdf_to_document_json_with_bounded_region_ocr_content,
};
#[cfg(not(target_arch = "wasm32"))]
pub use extract_json::{
    convert_extract_json_to_docx, export_pdf_to_extract_json,
    export_pdf_to_extract_json_with_bounded_region_ocr_content,
};
mod half_em_digits;
mod half_line_offsets;
mod hatched_bands;
mod illustrated_forms;
mod inner_text_gaps;
mod inner_wide_gaps;
mod joined_rules;
#[cfg(test)]
mod joined_rules_tests;
mod mf_roman;
mod number_row_draws;
mod numeric_row_tabs;
mod open_frame_rules;
mod open_side_headings;
mod prepared_docx;
mod rotated_body_digit;
mod rotated_text_fallback;
#[cfg(test)]
mod ruled_band_borders_tests;
mod ruled_bands;
#[cfg(test)]
mod ruled_bands_tests;
mod shared_left_edges;
mod signed_amount_tab;
mod source_cell_background;
mod source_cell_diagonals;
mod source_cell_rule_widths;
mod source_cell_tab_stops;
mod source_chart_labels;
mod source_chart_package;
mod source_widget_tabs;
mod spaced_separator;
mod spread_labels;
mod text_column_crossings;
mod upright_table_frames;
mod vertical_prose;
mod visible_source_content;
use prepared_docx::PreparedDocx;
mod accounting_text_grid;
mod adjacent_source_tables;
mod algorithm_comment_tabs;
mod body_fragment_tabs;
mod body_prose_alignment;
mod body_tab_font_width;
mod body_table_rules;
mod cell_line_fit;
mod dotted_double_rules;
mod double_table_rules;
mod embedded_face;
#[cfg(test)]
mod embedded_style_tests;
mod errata_tables;
mod glyph_metrics;
mod graphic_table_cells;
mod graphic_table_free_ends;
#[cfg(test)]
mod graphic_table_merge_tests;
mod graphic_table_outer_edges;
mod graphic_table_ownership;
mod horizontal_rule_table;
mod identifier_description_tables;
#[cfg(test)]
mod landscape_band_gap_tests;
mod layout_space;
mod long_text_lists;
#[cfg(test)]
mod minus_sign_tests;
mod normal_weight_package;
mod notice_frames;
mod notice_panel_rows;
#[cfg(test)]
mod overlap_carry_tests;
mod partially_ruled_amount_table;
mod positioned_type1;
mod record_tables;
#[cfg(test)]
mod right_aligned_slack_tests;
mod roman_fallback;
#[cfg(test)]
mod roman_fallback_tests;
mod side_by_side_tables;
mod source_font_weight;
mod source_grid_selection;
#[cfg(test)]
mod source_grid_selection_tests;
#[cfg(test)]
mod source_table_pagination_tests;
#[cfg(test)]
mod source_typography_tests;
mod split_body_row_tabs;
#[cfg(test)]
mod split_crossings_tests;
mod statement_tables;
mod table_opening;
mod text_grid_cell_styles;
#[cfg(test)]
mod verified_source_grid_height_tests;
mod verified_source_grid_heights;

mod bare_column_frame;
mod bare_page_footers;
mod block_after_spacing;
mod cell_line_rounding;
mod column_ruled_frame;
mod fractional_table_rules;
mod fragment_gaps;
mod html_table;
mod image_anchor;
mod image_side_labels;
mod inline_baseline;
mod inline_fractions;
mod inline_ruby;
mod inline_script_rows;
mod joined_source_lines;
mod leading_table_paragraphs;
mod native_baseline;
mod native_line_pitch;
mod native_numeric_alignment;
mod native_spacing;
mod native_table_rows;
mod native_table_text;
mod nested_table_ownership;
mod nested_table_row_heights;
mod numbered_page_footers;
mod numeric_word_gap;
mod ocr_reconcile;
mod open_side_table_grid;
mod output;
mod package;
mod page_chrome;
mod page_chrome_anchor;
mod page_cut_frame;
mod page_frame_rule_package;
mod page_frame_rules;
mod paragraph_anchor;
mod raster_text_runs;
mod repeated_body_fields;
mod running_head_draws;
mod running_head_tabs;
mod section_chrome_package;
mod separated_box_table;
mod source_column_tabs;
mod source_image_rows;
mod source_line;
mod source_prose_columns;
mod table_monospace_spacing;
mod table_rule_topology;
mod terminal_body_gap;
mod text_column_gutter;
mod text_grid_limits;
mod text_grid_ownership;
mod text_row_segments;
mod tier_cut_boxes;
#[cfg(not(target_arch = "wasm32"))]
pub use output::validate_distinct_paths;
use package::pack_docx_to_bytes;
mod open_bottom_rows;
#[cfg(test)]
mod page_body_layout_tests;
#[cfg(test)]
mod page_column_isolation_tests;
mod page_end;
mod page_ocr;
mod page_ocr_budget;
mod page_table_bottom;
mod page_top_lines;
mod positioned_ocr;
mod region_ocr;
mod ruby_frames;
mod ruby_package;
mod whole_page_ocr;
mod word_page_fit;
mod word_property_order;
pub use page_ocr::{
    convert_minimum_pdf_to_docx_with_bounded_page_ocr,
    convert_minimum_pdf_to_docx_with_bounded_page_ocr_content,
    convert_minimum_pdf_to_docx_with_bounded_region_ocr_content,
    convert_minimum_pdf_to_docx_with_page_ocr,
};
pub use page_ocr_budget::{PageOcrLimits, PageOcrRaster};
pub use word_page_fit::docx_quality_report;
#[cfg(not(target_arch = "wasm32"))]
mod output_path;
#[cfg(not(target_arch = "wasm32"))]
pub use output_path::resolve_output_parent;
mod column_bands;
mod crossed_boundaries;
mod filled_boxes;
mod glyph_underlines;
mod landscape_clipped_grids;
mod landscape_column_form;
mod landscape_forms;
mod landscape_head_boxes;
mod landscape_parallel_tables;
mod landscape_positioned_page;
mod landscape_prose_bands;
mod landscape_regulatory_columns;
mod landscape_ruled_prose;
mod landscape_stacked_tables;
mod landscape_table_quotes;
mod object_column_gutters;
mod overlays;
mod raw_cid_glyphs;
mod ruby;
mod rule_glyphs;
mod ruled_notice_strips;
mod sideways_units;
mod spaced_labels;
mod stacked_vertical_pieces;
#[cfg(not(target_arch = "wasm32"))]
mod staged_output;
mod stepped_table_grid;
mod stretched_braces;
mod table_cell_text;
mod table_grid;
mod tate_chu_yoko_extent;
mod vertical_band_rules;
mod vertical_blocks;
mod vertical_box_bands;
mod vertical_box_quotes;
mod vertical_comparison_table;
mod vertical_forms;
mod vertical_labels;
mod vertical_line_room;
mod vertical_mixed_layout;
mod vertical_notice_cells;
mod vertical_pages;
mod vertical_punctuation;
mod vertical_region_top;
mod vertical_row_pieces;
mod vertical_shared_rows;
mod vertical_side_prose;
mod vertical_sub_tiers;
mod vertical_table_lanes;
mod vertical_table_pairs;
mod vertical_table_prose;
#[cfg(test)]
mod vertical_table_prose_tests;
mod wavy_hatching;
#[cfg(not(target_arch = "wasm32"))]
pub use staged_output::StagedDocxOutput;

pub use html_table::{HtmlTableParseError, ocr_table_from_html};

/// 自動 OCR を起動する本文文字数の既定下限。
pub const DEFAULT_AUTO_OCR_MIN_TEXT_CHARS_PER_PAGE: usize = 8;

/// PDF 表罫線の交点に生じる微小な隙間を同一境界として扱う許容幅。
const TABLE_RULE_JOIN_TOLERANCE_PT: i32 = 3;
/// 緩い罫線成分へ結合する隙間の上限（pt）。
const GRAPHIC_COMPONENT_JOIN_TOLERANCE_PT: f32 = 2.0;

/// 1 列でも本文幅の罫線ボックスとして表扱いする最小幅。
const WIDE_SINGLE_COLUMN_TABLE_MIN_WIDTH_PT: f32 = 180.0;

/// 位置付き PDF 表で左右のセル余白に用いる既定値（twips）。
const POSITIONED_TABLE_CELL_HORIZONTAL_MARGIN_TWIPS: usize = 108;
/// ページで分けない表の行の高さの上限（twips）。
const MAX_UNSPLIT_ROW_TWIPS: f32 = 4000.0;

/// MS PGothic を代替する位置付き PDF 表の左右セル余白（twips）。
const MS_PGOTHIC_TABLE_CELL_HORIZONTAL_MARGIN_TWIPS: usize = 104;

/// 明朝系fontの通常表でbaselineを補う上セル余白（twips）。
const MINCHO_TABLE_CELL_TOP_MARGIN_TWIPS: usize = 60;

/// 高い1セル表で中央配置した明朝系fontのascentを補う上セル余白（twips）。
const CENTERED_MINCHO_CONTAINER_TOP_MARGIN_TWIPS: usize = 270;

/// DOCX の既定font size（half-points）。
const DEFAULT_DOCX_FONT_SIZE_HALF_POINTS: usize = 22;

/// docx-rs が均等段組へ使う既定の段間隔（twips）。
const DEFAULT_DOCX_COLUMN_SPACE_TWIPS: f32 = 425.0;

/// 同じ text row と段組前後を判定する PDF y 座標許容差（pt）。
const TEXT_ROW_Y_TOLERANCE_PT: f32 = 4.0;

/// PDF 自動 OCR 判定の方針を表す。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoOcrPolicy {
    /// この文字数未満のページを「テキストレイヤ不足」とみなす。
    pub min_text_chars_per_page: usize,
    /// `true` のとき、画像があるページだけを OCR 対象にする。
    pub require_page_image: bool,
}

impl Default for AutoOcrPolicy {
    fn default() -> Self {
        Self {
            min_text_chars_per_page: DEFAULT_AUTO_OCR_MIN_TEXT_CHARS_PER_PAGE,
            require_page_image: true,
        }
    }
}

/// 既定方針で PDF 解析結果から OCR 対象ページ番号を返す。
///
/// ページ番号は 0 始まり。テキスト情報を十分に持つ PDF ページ内の画像は
/// OCR 対象にしない。
pub fn automatic_ocr_pdf_page_indices(parsed: &ParsedDocument) -> Vec<usize> {
    automatic_ocr_pdf_page_indices_with_policy(parsed, AutoOcrPolicy::default())
}

/// 指定方針で PDF 解析結果から OCR 対象ページ番号を返す。
///
/// ページ番号は 0 始まり。`require_page_image` が `true` の場合、画像があり、
/// 座標付きテキストが閾値未満のページだけをスキャンページとみなす。
pub fn automatic_ocr_pdf_page_indices_with_policy(
    parsed: &ParsedDocument,
    policy: AutoOcrPolicy,
) -> Vec<usize> {
    if parsed.page_count == 0 {
        return Vec::new();
    }
    if policy.require_page_image && parsed.image_elements.is_empty() {
        return Vec::new();
    }
    let mut text_chars_by_page = vec![0usize; parsed.page_count];
    for element in &parsed.text_elements {
        if element.page < parsed.page_count {
            text_chars_by_page[element.page] += meaningful_char_count(&element.text);
        }
    }
    let mut has_image_by_page = vec![false; parsed.page_count];
    for image in &parsed.image_elements {
        if image.page < parsed.page_count {
            has_image_by_page[image.page] = true;
        }
    }
    has_image_by_page
        .into_iter()
        .zip(text_chars_by_page)
        .enumerate()
        .filter_map(|(page, (has_image, text_chars))| {
            let image_ok = !policy.require_page_image || has_image;
            (image_ok && text_chars < policy.min_text_chars_per_page).then_some(page)
        })
        .collect()
}

/// 空白を除いた意味のある文字数を数える。
fn meaningful_char_count(text: &str) -> usize {
    text.chars().filter(|ch| !ch.is_whitespace()).count()
}

/// 最小変換に必要な入力パラメータを表す。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinimumPdfToDocxRequest {
    /// 変換元 PDF ファイルパス。
    pub input_pdf_path: PathBuf,
    /// 変換先 DOCX ファイルパス。
    pub output_docx_path: PathBuf,
    /// OCR で得た行テキスト（任意）。
    ///
    /// 空行・空白行は無視する。CJK OCR が文中で分割した行は段落化前に連結する。
    /// 値がある場合は parser の `text_preview` より優先して使用する。
    pub ocr_text_lines: Option<Vec<String>>,
    /// OCR で得た表（セル格子）を DOCX の表として出力する場合に指定する。
    ///
    /// `validate()` に通る矩形表のみ受け付ける。`None` のときは表を出力しない。
    pub ocr_table: Option<OcrTable>,
    /// `true` のとき、デバッグ用メタ段落を省略し、抽出本文・表・画像を DOCX に書く。
    /// 本文が空のときもメタ情報は追加しない。
    pub clean_output: bool,
}

/// 最小変換結果のメタ情報を表す。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinimumConversionReport {
    /// 元画像の白置換など、変換で検出した品質欠落。
    pub quality: QualityReport,
    /// 変換元 PDF の絶対/相対パス。
    pub source_pdf_path: PathBuf,
    /// 変換元 PDF のバイト長。
    pub source_pdf_byte_len: usize,
    /// 変換元 PDF のヘッダ文字列（先頭 8 文字）。
    pub source_pdf_header: String,
    /// 変換元 PDF のバージョン文字列（例: `1.7`）。
    pub source_pdf_version: String,
    /// 変換元 PDF から抽出した最小テキストプレビュー。
    pub source_text_preview: String,
    /// 生成した DOCX の出力先パス。
    pub output_docx_path: PathBuf,
}

/// DOCX に貼り込むレンダリング済み PDF ページ画像を表す。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedPageImage {
    /// PNG 形式の画像バイト列。
    pub png_bytes: Vec<u8>,
    /// 画像幅（px）。
    pub width_px: u32,
    /// 画像高さ（px）。
    pub height_px: u32,
}

impl RenderedPageImage {
    /// PNG バイト列と寸法からページ画像を構築する。
    pub fn new(png_bytes: Vec<u8>, width_px: u32, height_px: u32) -> Self {
        Self {
            png_bytes,
            width_px,
            height_px,
        }
    }
}

/// PDF から DOCX への最小変換で発生するエラーを表す。
#[derive(Debug)]
pub enum ConvertError {
    /// ファイル読み書き失敗。
    Io(std::io::Error),
    /// PDF 解析失敗。
    Parse(jade_pdf2docx_parser::ParseError),
    /// DOCX パッキング失敗。
    Pack(String),
    /// 出力先が変換元 PDF と同じファイルを指している。
    OutputAliasesInput,
    /// OCR 表 IR が不正。
    InvalidOcrTable(jade_pdf2docx_ocr::OcrTableError),
    /// HTML 表の解析に失敗。
    HtmlTableParse(HtmlTableParseError),
    /// レンダリング済みページ画像が DOCX 埋め込みに使えない。
    InvalidRenderedPage(String),
    /// ページ単位のOCRが失敗した。
    Ocr(String),
    /// 解析結果のJSONを読み書きできない。
    DocumentJson(jade_pdf2docx_parser::DocumentJsonError),
}

impl Display for ConvertError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ConvertError::Io(err) => write!(f, "io error: {err}"),
            ConvertError::Parse(err) => write!(f, "parse error: {err}"),
            ConvertError::OutputAliasesInput => write!(f, "output path refers to the input PDF"),
            ConvertError::Pack(err) => write!(f, "docx pack error: {err}"),
            ConvertError::InvalidOcrTable(err) => write!(f, "invalid ocr table: {err}"),
            ConvertError::HtmlTableParse(err) => write!(f, "html table parse error: {err}"),
            ConvertError::InvalidRenderedPage(err) => write!(f, "invalid rendered page: {err}"),
            ConvertError::Ocr(err) => write!(f, "OCR failed: {err}"),
            ConvertError::DocumentJson(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for ConvertError {}

impl From<std::io::Error> for ConvertError {
    fn from(value: std::io::Error) -> Self {
        ConvertError::Io(value)
    }
}

impl From<jade_pdf2docx_parser::ParseError> for ConvertError {
    fn from(value: jade_pdf2docx_parser::ParseError) -> Self {
        ConvertError::Parse(value)
    }
}

impl From<HtmlTableParseError> for ConvertError {
    fn from(value: HtmlTableParseError) -> Self {
        ConvertError::HtmlTableParse(value)
    }
}

/// 最小要件の PDF -> DOCX 変換を行う。
///
/// `clean_output` のときは本文・表・画像を出力し、それ以外はデバッグ情報を追加する。
/// 検出した画像置換は report へ返す。品質欠落を拒否する場合は options API を使う。
pub fn convert_minimum_pdf_to_docx(
    request: &MinimumPdfToDocxRequest,
) -> Result<MinimumConversionReport, ConvertError> {
    convert_minimum_pdf_to_docx_with_limits(request, &ParseLimits::default())
}

/// 指定された解析予算を適用し、資源超過時は既存出力を変更せずに返す。
pub fn convert_minimum_pdf_to_docx_with_limits(
    request: &MinimumPdfToDocxRequest,
    limits: &ParseLimits,
) -> Result<MinimumConversionReport, ConvertError> {
    convert_minimum_pdf_to_docx_with_options(
        request,
        &ParseOptions {
            limits: limits.clone(),
            strict: false,
            ..Default::default()
        },
    )
}

/// 品質方針・資源上限・協調キャンセルを適用し、拒否時は既存出力を保持する。
/// 最後の停止確認後に置換が完了した場合は成功を返す。
pub fn convert_minimum_pdf_to_docx_with_options(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
) -> Result<MinimumConversionReport, ConvertError> {
    convert_pdf_file_with_check(request, options, |_| conversion_control::check(options))
}

/// 変換段階で共通の停止確認を呼び出し、ファイル変換を進める。
fn convert_pdf_file_with_check(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
    mut check: impl FnMut(conversion_control::Stage) -> Result<(), ConvertError>,
) -> Result<MinimumConversionReport, ConvertError> {
    use conversion_control::Stage;
    check(Stage::Start)?;
    output::validate_distinct_paths(&request.input_pdf_path, &request.output_docx_path)?;
    let source = if request.clean_output {
        parse_pdf_for_word_with_spacing(&request.input_pdf_path, options)?
    } else {
        (
            parse_pdf_with_options(&request.input_pdf_path, options)?,
            SourceCharacterSpacing::default(),
        )
    };
    build_docx_from_source(request, options, source, check)
}

/// 解析済みの文書と配置の根拠からDOCXを組み立て、出力先を置き換える。
fn build_docx_from_source(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
    (mut parsed, mut character_spacing): (ParsedDocument, SourceCharacterSpacing),
    mut check: impl FnMut(conversion_control::Stage) -> Result<(), ConvertError>,
) -> Result<MinimumConversionReport, ConvertError> {
    use conversion_control::Stage;
    let source_content_removed =
        request.clean_output && visible_source_content::retain(&mut parsed);
    word_page_fit::assess(&mut parsed, options.strict)?;
    check(Stage::Parsed)?;
    rule_glyphs::convert_to_graphics(&mut parsed);
    // 罫線用フォントの字で描いた枠は字として除かれるので、除く前に横長のページの枠の辺を記録する。
    let glyph_frames = vertical_pages::glyph_frames::find(&parsed);
    let dotted_rules = dotted_double_rules::find(&parsed);
    let wavy_hatching = wavy_hatching::find(&parsed);
    let braces = stretched_braces::find(&parsed);
    vertical_pages::keep_separator_glyphs(&mut parsed, &dotted_rules);
    vertical_pages::keep_divider_glyphs(&mut parsed);
    let hatched_bands = hatched_bands::take(&mut parsed);
    // 字の置き換え（私用領域の字の展開など）で字数が変わる前に、描画の始まりで罫線ごとに分ける。
    split_text_at_draw_starts(&mut parsed, &character_spacing);
    // 字で引いた下線・傍線は、線の字が除かれる前に添えた字の下線にする。
    glyph_underlines::attach(&mut parsed, &character_spacing);
    map_known_private_use_glyphs(&mut parsed);
    drop_rule_glyphs(&mut parsed);
    recover_decimal_points(&mut parsed);
    recover_angle_marks(&mut parsed);
    let preserve_frames =
        request.clean_output && request.ocr_text_lines.is_none() && request.ocr_table.is_none();
    // 縦書きのページを回す前の、表示の座標の罫線から選ぶ。
    let page_frame_rules = page_frame_rules::plan(
        &parsed,
        &hatched_bands,
        &dotted_rules,
        &wavy_hatching,
        &braces,
    );
    let covering_boxes = if request.clean_output && request.ocr_text_lines.is_none() {
        filled_boxes::covering(&parsed)
    } else {
        Vec::new()
    };
    let overlay_texts = if request.clean_output {
        overlays::take(&mut parsed, &character_spacing)
    } else {
        Vec::new()
    };
    let mut frame_drawings =
        vertical_pages::rotate(&mut parsed, preserve_frames.then_some(&character_spacing));
    vertical_pages::unmark_horizontal_pages(&mut parsed);
    sideways_units::lay_flat(&mut parsed);
    let running_heads = vertical_pages::place_landscape_running_heads(&mut parsed, &glyph_frames);
    inner_wide_gaps::insert_beside_rules(
        &mut parsed.text_elements,
        &parsed.graphics,
        &mut character_spacing,
    );
    let notice_tables = vertical_notice_cells::extract(
        &mut parsed,
        &character_spacing,
        preserve_frames.then_some(&mut frame_drawings.drawings),
    );
    vertical_blocks::transpose(&mut parsed);
    ruby::attach(&mut parsed);
    split_text_at_vertical_rules(&mut parsed, &character_spacing);
    inner_wide_gaps::insert(&mut parsed.text_elements, &mut character_spacing);
    move_trailing_minus_signs(&mut parsed);
    vertical_labels::merge(&mut parsed);
    stacked_vertical_pieces::join(&mut parsed);

    let version = format!("{}.{}", parsed.version.major, parsed.version.minor);
    let normalized_text_preview =
        resolve_text_preview(&parsed.text_preview, &request.ocr_text_lines);
    let normalized_text_preview = if normalized_text_preview.trim().is_empty() {
        "(no text extracted)".to_string()
    } else {
        normalized_text_preview
    };

    let positioned_tables = if request.ocr_table.is_none() {
        let mut tables = infer_positioned_tables_from_pdf_graphics_with_spacing(
            &parsed,
            Some(&character_spacing),
        );
        frame_drawings.mark_tier_closed_cells(&mut tables);
        frame_drawings.open_tier_frame_sides(&mut tables);
        hatched_bands::open_frames(&hatched_bands, &parsed, &mut tables);
        vertical_pages::Restored::mark_vertical_cells(&parsed, &mut tables);
        notice_tables.extend_tables(&mut tables, &parsed, &character_spacing);
        tables
    } else {
        Vec::new()
    };
    frame_drawings.release_tier_closures(&mut parsed);
    let inferred_table = request
        .ocr_table
        .clone()
        .or_else(|| positioned_tables.first().map(|table| table.table.clone()));

    let mut filled_boxes = if request.clean_output && request.ocr_text_lines.is_none() {
        filled_boxes::plan(&parsed, &positioned_tables, &character_spacing)
    } else {
        Vec::new()
    };
    filled_boxes.extend(covering_boxes);
    check(Stage::Layout)?;
    let docx = if request.clean_output
        && request.ocr_text_lines.is_none()
        && (source_content_removed
            || !frame_drawings.is_empty()
            || has_structured_pdf_content(&parsed, &positioned_tables))
    {
        build_structured_docx_with_drawings(
            &mut parsed,
            &inferred_table,
            &positioned_tables,
            &character_spacing,
            frame_drawings,
        )?
        .with_page_frame_rules(
            &page_frame_rules
                .fit_to_page_layouts(&parsed)
                .without_table_rules(&parsed, &positioned_tables),
            parsed.page_count,
        )
        .with_running_heads(running_heads)
        .with_overlay_texts(overlay_texts)
        .with_filled_boxes(filled_boxes)
    } else if !(overlay_texts.is_empty() && filled_boxes.is_empty()) {
        PreparedDocx::from(overlays::blank_pages(&parsed))
            .with_overlay_texts(overlay_texts)
            .with_filled_boxes(filled_boxes)
    } else if request.clean_output && has_body_content(&request.ocr_text_lines, &inferred_table) {
        build_body_docx(&request.ocr_text_lines, &inferred_table)?.into()
    } else if request.clean_output {
        Docx::new()
            .add_paragraph(Paragraph::new().add_run(text_run("(no extractable content)")))
            .into()
    } else {
        let docx = Docx::new()
            .add_paragraph(Paragraph::new().add_run(text_run("minimum pdf to docx conversion")))
            .add_paragraph(Paragraph::new().add_run(text_run(format!(
                "source: {}",
                request.input_pdf_path.display()
            ))))
            .add_paragraph(Paragraph::new().add_run(text_run(format!("pdf version: {version}"))))
            .add_paragraph(
                Paragraph::new().add_run(text_run(format!("byte length: {}", parsed.byte_len))),
            );
        let mut docx = add_text_preview_paragraphs(docx, &normalized_text_preview);

        if let Some(ref table) = inferred_table {
            table.validate().map_err(ConvertError::InvalidOcrTable)?;
            docx = docx.add_table(docx_table_from_ocr_table(table));
        }
        docx.into()
    };

    check(Stage::Built)?;
    // DOCXが画像を所有した後は解析側のコピーを解放し、ZIP生成と重複保持しない。
    parsed.image_elements.clear();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let file = package::pack_docx_to_file(docx, &parsed.embedded_fonts)?;
        check(Stage::Packed)?;
        output::write_atomic_from_reader(&request.output_docx_path, file, &mut check)?;
    }
    #[cfg(target_arch = "wasm32")]
    {
        let bytes = pack_docx_to_bytes(docx, &parsed.embedded_fonts)?;
        check(Stage::Packed)?;
        output::write_atomic(&request.output_docx_path, &bytes, &mut check)?;
    }

    Ok(MinimumConversionReport {
        quality: parsed.quality,
        source_pdf_path: parsed.path,
        source_pdf_byte_len: parsed.byte_len,
        source_pdf_header: parsed.header,
        source_pdf_version: version,
        source_text_preview: normalized_text_preview,
        output_docx_path: request.output_docx_path.clone(),
    })
}

/// PDF バイト列から最小 DOCX バイト列を生成する。
pub fn convert_minimum_pdf_bytes_to_docx_bytes(
    source_name: impl Into<PathBuf>,
    pdf_bytes: &[u8],
) -> Result<Vec<u8>, ConvertError> {
    convert_minimum_pdf_bytes_to_docx_bytes_with_options(
        source_name,
        pdf_bytes,
        &ParseOptions::default(),
    )
}

/// bytes 変換にも file 変換と同じ資源上限・strict 品質拒否・協調キャンセルを適用する。
pub fn convert_minimum_pdf_bytes_to_docx_bytes_with_options(
    source_name: impl Into<PathBuf>,
    pdf_bytes: &[u8],
    options: &ParseOptions,
) -> Result<Vec<u8>, ConvertError> {
    convert_pdf_bytes_with_check(source_name.into(), pdf_bytes, options, |_| {
        conversion_control::check(options)
    })
}

/// 段階ごとの停止確認を共有してDOCX bytesを構築する。
fn convert_pdf_bytes_with_check(
    source_name: PathBuf,
    pdf_bytes: &[u8],
    options: &ParseOptions,
    mut check: impl FnMut(conversion_control::Stage) -> Result<(), ConvertError>,
) -> Result<Vec<u8>, ConvertError> {
    use conversion_control::Stage;
    check(Stage::Start)?;
    let (mut parsed, mut character_spacing) =
        parse_pdf_bytes_for_word_with_spacing(source_name.clone(), pdf_bytes, options)?;
    let source_content_removed = visible_source_content::retain(&mut parsed);
    word_page_fit::assess(&mut parsed, options.strict)?;
    check(Stage::Parsed)?;
    rule_glyphs::convert_to_graphics(&mut parsed);
    // 罫線用フォントの字で描いた枠は字として除かれるので、除く前に横長のページの枠の辺を記録する。
    let glyph_frames = vertical_pages::glyph_frames::find(&parsed);
    let dotted_rules = dotted_double_rules::find(&parsed);
    let wavy_hatching = wavy_hatching::find(&parsed);
    let braces = stretched_braces::find(&parsed);
    vertical_pages::keep_separator_glyphs(&mut parsed, &dotted_rules);
    vertical_pages::keep_divider_glyphs(&mut parsed);
    let hatched_bands = hatched_bands::take(&mut parsed);
    // 字の置き換え（私用領域の字の展開など）で字数が変わる前に、描画の始まりで罫線ごとに分ける。
    split_text_at_draw_starts(&mut parsed, &character_spacing);
    // 字で引いた下線・傍線は、線の字が除かれる前に添えた字の下線にする。
    glyph_underlines::attach(&mut parsed, &character_spacing);
    map_known_private_use_glyphs(&mut parsed);
    drop_rule_glyphs(&mut parsed);
    recover_decimal_points(&mut parsed);
    recover_angle_marks(&mut parsed);
    // 縦書きのページを回す前の、表示の座標の罫線から選ぶ。
    let page_frame_rules = page_frame_rules::plan(
        &parsed,
        &hatched_bands,
        &dotted_rules,
        &wavy_hatching,
        &braces,
    );
    let covering_boxes = filled_boxes::covering(&parsed);
    let overlay_texts = overlays::take(&mut parsed, &character_spacing);
    let mut frame_drawings = vertical_pages::rotate(&mut parsed, Some(&character_spacing));
    vertical_pages::unmark_horizontal_pages(&mut parsed);
    sideways_units::lay_flat(&mut parsed);
    let running_heads = vertical_pages::place_landscape_running_heads(&mut parsed, &glyph_frames);
    inner_wide_gaps::insert_beside_rules(
        &mut parsed.text_elements,
        &parsed.graphics,
        &mut character_spacing,
    );
    let notice_tables = vertical_notice_cells::extract(
        &mut parsed,
        &character_spacing,
        Some(&mut frame_drawings.drawings),
    );
    vertical_blocks::transpose(&mut parsed);
    ruby::attach(&mut parsed);
    split_text_at_vertical_rules(&mut parsed, &character_spacing);
    inner_wide_gaps::insert(&mut parsed.text_elements, &mut character_spacing);
    move_trailing_minus_signs(&mut parsed);
    vertical_labels::merge(&mut parsed);
    stacked_vertical_pieces::join(&mut parsed);
    let mut positioned_tables =
        infer_positioned_tables_from_pdf_graphics_with_spacing(&parsed, Some(&character_spacing));
    frame_drawings.mark_tier_closed_cells(&mut positioned_tables);
    frame_drawings.open_tier_frame_sides(&mut positioned_tables);
    hatched_bands::open_frames(&hatched_bands, &parsed, &mut positioned_tables);
    vertical_pages::Restored::mark_vertical_cells(&parsed, &mut positioned_tables);
    notice_tables.extend_tables(&mut positioned_tables, &parsed, &character_spacing);
    frame_drawings.release_tier_closures(&mut parsed);
    let inferred_table = positioned_tables.first().map(|table| table.table.clone());
    let mut request = MinimumPdfToDocxBytesRequest {
        source_pdf_path: source_name,
        parsed,
        ocr_text_lines: None,
        ocr_table: inferred_table,
        positioned_tables,
        clean_output: true,
    };
    let mut filled_boxes = filled_boxes::plan(
        &request.parsed,
        &request.positioned_tables,
        &character_spacing,
    );
    filled_boxes.extend(covering_boxes);
    check(Stage::Layout)?;
    let docx = if source_content_removed
        || !frame_drawings.is_empty()
        || has_structured_pdf_content(&request.parsed, &request.positioned_tables)
    {
        build_structured_docx_with_drawings(
            &mut request.parsed,
            &request.ocr_table,
            &request.positioned_tables,
            &character_spacing,
            frame_drawings,
        )?
        .with_page_frame_rules(
            &page_frame_rules
                .fit_to_page_layouts(&request.parsed)
                .without_table_rules(&request.parsed, &request.positioned_tables),
            request.parsed.page_count,
        )
        .with_running_heads(running_heads)
        .with_overlay_texts(overlay_texts)
        .with_filled_boxes(filled_boxes)
    } else if !(overlay_texts.is_empty() && filled_boxes.is_empty()) {
        PreparedDocx::from(overlays::blank_pages(&request.parsed))
            .with_overlay_texts(overlay_texts)
            .with_filled_boxes(filled_boxes)
    } else {
        build_minimum_docx(&request)?
    };
    check(Stage::Built)?;
    // ファイル変換と同様に、ZIP生成前に解析側の画像コピーを解放する。
    request.parsed.image_elements.clear();
    let bytes = pack_docx_to_bytes(docx, &request.parsed.embedded_fonts)?;
    check(Stage::Packed)?;
    Ok(bytes)
}

/// レンダリング済み PNG ページ列から DOCX バイト列を生成する。
pub fn convert_rendered_png_pages_to_docx_bytes(
    pages: &[RenderedPageImage],
) -> Result<Vec<u8>, ConvertError> {
    validate_rendered_pages(pages)?;
    let mut docx = Docx::new();
    for (index, page) in pages.iter().enumerate() {
        let run = Run::new().add_image(Pic::new_with_dimensions(
            page.png_bytes.clone(),
            page.width_px,
            page.height_px,
        ));
        let (page_width_twips, page_height_twips) = rendered_page_size_twips(page);
        let paragraph = rendered_page_paragraph(run).section_property(
            SectionProperty::new()
                .page_size(PageSize::new().size(page_width_twips, page_height_twips))
                .page_margin(rendered_page_margin()),
        );
        docx = docx.add_paragraph(paragraph);
        if index + 1 < pages.len() {
            docx = docx.add_paragraph(rendered_page_paragraph(
                Run::new().add_break(BreakType::Page),
            ));
        }
    }
    pack_docx_to_bytes(docx, &[])
}

/// レンダリング済みページ画像が DOCX へ埋め込める状態か検証する。
fn validate_rendered_pages(pages: &[RenderedPageImage]) -> Result<(), ConvertError> {
    if pages.is_empty() {
        return Err(ConvertError::InvalidRenderedPage(
            "at least one rendered page is required".to_string(),
        ));
    }
    for (index, page) in pages.iter().enumerate() {
        if page.width_px == 0 || page.height_px == 0 {
            return Err(ConvertError::InvalidRenderedPage(format!(
                "page {index} has zero dimensions"
            )));
        }
        if page.png_bytes.is_empty() {
            return Err(ConvertError::InvalidRenderedPage(format!(
                "page {index} has empty PNG bytes"
            )));
        }
        if !looks_like_png(&page.png_bytes) {
            return Err(ConvertError::InvalidRenderedPage(format!(
                "page {index} is not a PNG image"
            )));
        }
    }
    Ok(())
}

/// PNG signature を持つかを最小確認する。
fn looks_like_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// DOCX XML に書き込める文字だけを残す。
fn sanitize_docx_text(text: &str) -> String {
    text.chars().filter(|ch| is_valid_xml_char(*ch)).collect()
}

/// XML 1.0 text node に出せる文字か判定する。
fn is_valid_xml_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x09 | 0x0a | 0x0d | 0x20..=0xd7ff | 0xe000..=0xfffd | 0x10000..=0x10ffff
    )
}

/// XML 不正文字を除去した DOCX run を作る。
fn text_run(text: impl AsRef<str>) -> Run {
    Run::new().add_text(sanitize_docx_text(text.as_ref()))
}

/// レンダリング済みページ用の余白なしページ設定を返す。
fn rendered_page_margin() -> PageMargin {
    PageMargin::new()
        .top(0)
        .right(0)
        .bottom(0)
        .left(0)
        .header(0)
        .footer(0)
        .gutter(0)
}

/// Word のページサイズ（twips）を表示画像サイズから計算する。
fn rendered_page_size_twips(page: &RenderedPageImage) -> (u32, u32) {
    (
        page.width_px.saturating_mul(15),
        page.height_px.saturating_mul(15),
    )
}

/// レンダリングページ画像用の段落を作る。
fn rendered_page_paragraph(run: Run) -> Paragraph {
    Paragraph::new()
        .line_spacing(LineSpacing::new().before(0).after(0))
        .add_run(run)
}

/// 連続する表を分ける、原本の表の間の空き `gap_twips` の高さの空き段落を返す。
fn table_gap_paragraph(gap_twips: u32) -> Paragraph {
    vertical_table_lanes::gap(gap_twips)
}

/// バイト列変換に必要な入力パラメータを表す。
struct MinimumPdfToDocxBytesRequest {
    /// 変換元 PDF の表示用パス。
    source_pdf_path: PathBuf,
    /// 解析済み PDF。
    parsed: ParsedDocument,
    /// OCR で得た行テキスト（任意）。
    ocr_text_lines: Option<Vec<String>>,
    /// OCR で得た表（セル格子）。
    ocr_table: Option<OcrTable>,
    /// PDF 座標上の位置を保持した推定表。
    positioned_tables: Vec<PositionedTable>,
    /// デバッグ用メタ段落を省略するか。
    clean_output: bool,
}

/// OCR 由来の本文（行または表）が `clean_output` に使えるか判定する。
fn has_body_content(ocr_text_lines: &Option<Vec<String>>, table: &Option<OcrTable>) -> bool {
    let lines_ok = ocr_text_lines
        .as_ref()
        .is_some_and(|lines| lines.iter().any(|line| !line.trim().is_empty()));
    lines_ok || table.is_some()
}

/// 構造化 DOCX 出力に回す PDF 由来要素があるか判定する。
fn has_structured_pdf_content(
    parsed: &ParsedDocument,
    positioned_tables: &[PositionedTable],
) -> bool {
    !parsed.text_elements.is_empty()
        || !parsed.image_elements.is_empty()
        || !positioned_tables.is_empty()
}

/// 最小 DOCX の本文・表・画像を組み立てる。
fn build_minimum_docx(
    request: &MinimumPdfToDocxBytesRequest,
) -> Result<PreparedDocx, ConvertError> {
    let version = format!(
        "{}.{}",
        request.parsed.version.major, request.parsed.version.minor
    );
    let normalized_text_preview =
        resolve_text_preview(&request.parsed.text_preview, &request.ocr_text_lines);
    let normalized_text_preview = if normalized_text_preview.trim().is_empty() {
        "(no text extracted)".to_string()
    } else {
        normalized_text_preview
    };

    let docx = if request.clean_output {
        if request.ocr_text_lines.is_none()
            && has_structured_pdf_content(&request.parsed, &request.positioned_tables)
        {
            build_structured_docx_from_parsed(
                &request.parsed,
                &request.ocr_table,
                &request.positioned_tables,
            )?
        } else {
            let body_lines = request
                .ocr_text_lines
                .clone()
                .or_else(|| text_preview_to_body_lines(&normalized_text_preview));
            if has_body_content(&body_lines, &request.ocr_table) {
                build_body_docx(&body_lines, &request.ocr_table)?.into()
            } else {
                Docx::new()
                    .add_paragraph(Paragraph::new().add_run(text_run("(no extractable content)")))
                    .into()
            }
        }
    } else {
        let docx = Docx::new()
            .add_paragraph(Paragraph::new().add_run(text_run("minimum pdf to docx conversion")))
            .add_paragraph(Paragraph::new().add_run(text_run(format!(
                "source: {}",
                request.source_pdf_path.display()
            ))))
            .add_paragraph(Paragraph::new().add_run(text_run(format!("pdf version: {version}"))))
            .add_paragraph(Paragraph::new().add_run(text_run(format!(
                "byte length: {}",
                request.parsed.byte_len
            ))));
        let mut docx = add_text_preview_paragraphs(docx, &normalized_text_preview);

        if let Some(ref table) = request.ocr_table {
            table.validate().map_err(ConvertError::InvalidOcrTable)?;
            docx = docx.add_table(docx_table_from_ocr_table(table));
        }
        docx.into()
    };

    Ok(docx)
}

/// 解析済み PDF の座標付き要素から structured DOCX を組み立てる。
fn build_structured_docx_from_parsed(
    parsed: &ParsedDocument,
    ocr_table: &Option<OcrTable>,
    positioned_tables: &[PositionedTable],
) -> Result<PreparedDocx, ConvertError> {
    build_structured_docx_with_page_ocr(
        parsed,
        ocr_table,
        positioned_tables,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &SourceCharacterSpacing::default(),
    )
}

/// 所有する解析画像を移し、構築後の解析結果にPNGのコピーを残さない。
#[cfg(test)]
fn build_structured_docx_from_owned_images(
    parsed: &mut ParsedDocument,
    ocr_table: &Option<OcrTable>,
    positioned_tables: &[PositionedTable],
    character_spacing: &SourceCharacterSpacing,
) -> Result<PreparedDocx, ConvertError> {
    build_structured_docx_with_drawings(
        parsed,
        ocr_table,
        positioned_tables,
        character_spacing,
        Default::default(),
    )
}

/// 解析画像を移し、確定済みの本文の図形を対応するページへ渡す。
fn build_structured_docx_with_drawings(
    parsed: &mut ParsedDocument,
    ocr_table: &Option<OcrTable>,
    positioned_tables: &[PositionedTable],
    character_spacing: &SourceCharacterSpacing,
    frame_drawings: vertical_pages::Restored,
) -> Result<PreparedDocx, ConvertError> {
    // 白いだけのページ全体の画像は、組む間も中身を確かめられるよう解析結果にも残す
    // （[`column_bands::inked_background`]。移した画像の空のバイト列は、描いた画像とみなす）。
    let blank_backgrounds = parsed
        .image_elements
        .iter()
        .map(|image| {
            is_page_sized_image(parsed, image)
                && jade_pdf2docx_parser::png_is_blank_white(&image.png_bytes)
        })
        .collect::<Vec<_>>();
    let mut images = Some(
        parsed
            .image_elements
            .iter_mut()
            .zip(blank_backgrounds)
            .map(|(image, blank)| {
                if blank {
                    image.png_bytes.clone()
                } else {
                    std::mem::take(&mut image.png_bytes)
                }
            })
            .collect::<Vec<_>>(),
    );
    build_structured_docx_with_image_payloads(
        parsed,
        ocr_table,
        positioned_tables,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &mut images,
        character_spacing,
        frame_drawings,
    )
}

/// 罫線用フォントで描いた細長い、または同じ字をつないだ私用領域の字（傍線・罫）を本文から除く。
///
/// 官報などは傍線を罫線用フォントの字で組み、私用領域の文字として抽出される。
/// 文字のまま残すと代替フォントで豆腐になり、セル内の行の判定も乱す。線として
/// graphics へ移すと表の行境界と取り違えるため、細長い字だけを取り除く。
/// 点のような小さい字（小数点など）は文字のまま残す。
fn drop_rule_glyphs(parsed: &mut ParsedDocument) {
    let is_private_use = |ch: char| ('\u{E000}'..='\u{F8FF}').contains(&ch);
    parsed.text_elements.retain(|text| {
        let body = text.text.trim();
        if body.is_empty() || !body.chars().all(is_private_use) {
            return true;
        }
        let bounds = normalized_bounds(text.bounds);
        let (width, height) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
        // 引き伸ばした括弧の線（厚さ 2pt 前後で長さが厚さの何倍もある字）も線とみなす。
        let thin = |thickness: f32, length: f32| {
            (thickness <= 1.5 && length >= 3.0) || (thickness <= 2.5 && length >= 8.0 * thickness)
        };
        let line_like = thin(height, width) || thin(width, height);
        // 同じ字を 3 つ以上つないだだけの文字片も、罫線を字で組んだものとみなす。
        let mut chars = body.chars();
        let first = chars.next();
        let repeated = body.chars().count() >= 3 && chars.all(|ch| Some(ch) == first);
        !(line_like || repeated)
    });
}

/// 官報で使われる DynaFont（フォント名に `DFHS` を含む）の、ToUnicode のない字形が
/// Pdfium で割り当てられる私用領域の符号位置と、その字。
///
/// 縦書きの見出しの数字・財務表の負の印・座標の度分秒・小数点・項目記号など。
/// 字形を目視で確認したものだけを載せる。
/// モリサワの欧文フォント（MFRoman）の私用領域の字（ページの描画で確かめたもの）。欧文の
/// アクセントは、前の字に付く結合文字にする。
const MF_ROMAN_PRIVATE_USE_GLYPHS: &[(char, &str)] = &[
    ('\u{E200}', "’"),
    ('\u{E203}', "í"),
    ('\u{E21B}', "\u{0301}"),
    ('\u{E21D}', "ʿ"),
    ('\u{E21F}', "ʿ"),
    ('\u{E222}', "\u{0308}"),
    ('\u{E226}', "ß"),
];

const DYNAFONT_PRIVATE_USE_GLYPHS: &[(char, &str)] = &[
    ('\u{E741}', "（注）"),
    ('\u{E888}', "△"),
    ('\u{E88A}', "0"),
    ('\u{E88B}', "1"),
    ('\u{E88C}', "2"),
    ('\u{E88D}', "3"),
    ('\u{E88E}', "4"),
    ('\u{E88F}', "5"),
    ('\u{E890}', "6"),
    ('\u{E891}', "7"),
    ('\u{E892}', "8"),
    ('\u{E893}', "9"),
    ('\u{EA6D}', "′"),
    ('\u{EA6E}', "″"),
    ('\u{EA6F}', "°"),
    ('\u{EA74}', "."),
    ('\u{EA75}', ","),
    ('\u{E712}', "□"),
    ('\u{E61C}', "－"),
    ('\u{E68C}', "㎠"),
    ('\u{E68D}', "㎡"),
    ('\u{E690}', "㎥"),
    // 欄の見出しの括弧付きの英字（原本の字形で確かめた）。
    ('\u{E94F}', "(A)"),
    ('\u{E950}', "(B)"),
    ('\u{E951}', "(C)"),
    // 数式の斜体のギリシア文字（ρair など）。
    ('\u{E254}', "ρ"),
    // 2 行にわたる大きな括弧の四隅の、別の大きさの組（左上・左下・右上・右下）。
    ('\u{EAE9}', "（"),
    ('\u{EAEA}', ""),
    ('\u{EAEB}', ""),
    ('\u{EAEC}', "）"),
    // 横に引き伸ばした波括弧の部品と、点線を字で組んだもの。
    ('\u{EA55}', ""),
    ('\u{EB29}', ""),
    ('\u{EB2E}', ""),
    // 斜体のマイクロ（0.3μm）、括弧付きの漢数字、1 字で組んだローマ数字。
    ('\u{E24F}', "μ"),
    ('\u{E859}', "㈡"),
    // ページの描画で確かめた字（㈠ ㈢、(D)～(G)、㎢、△、地名・人名の異体字、組の括弧の線）。
    ('\u{E858}', "㈠"),
    ('\u{E85A}', "㈢"),
    ('\u{E952}', "(D)"),
    ('\u{E953}', "(E)"),
    ('\u{E954}', "(F)"),
    ('\u{E955}', "(G)"),
    ('\u{E68E}', "㎢"),
    ('\u{E6F0}', "△"),
    ('\u{E40D}', "逢"),
    ('\u{E40E}', "芦"),
    ('\u{E41F}', "葛"),
    ('\u{E42E}', "櫛"),
    ('\u{E43F}', "榊"),
    ('\u{E440}', "薩"),
    ('\u{E457}', "箭"),
    ('\u{E459}', "噌"),
    ('\u{E475}', "禰"),
    ('\u{E47F}', "樋"),
    ('\u{EB33}', ""),
    // 字を囲む楕円（字は別にある）と、字の下の傍線。
    ('\u{E623}', ""),
    ('\u{E66B}', ""),
    ('\u{EAF7}', ""),
    ('\u{EAF8}', ""),
    ('\u{EAF9}', ""),
    ('\u{EAFA}', ""),
    ('\u{EAFB}', ""),
    ('\u{EAFC}', ""),
    ('\u{E81D}', "XIII"),
    ('\u{EA56}', ""),
    ('\u{EA0F}', ""),
    ('\u{E467}', "辻"),
    ('\u{E469}', "鄭"),
    // kanpo-parser が字形（CFF）で確かめた引用符。
    ('\u{E20A}', "“"),
    ('\u{E209}', "”"),
    // 2 行にわたる大きな括弧の四隅（左上・左下・右上・右下）。2 行の本文を 1 組の括弧で囲む。
    ('\u{EAED}', "（"),
    ('\u{EAEE}', ""),
    ('\u{EAEF}', ""),
    ('\u{EAF0}', "）"),
    // 何行にもわたって引き伸ばした括弧の線の部品（厚さ 2pt 前後の平たい字だけで現れる）。
    ('\u{E7A0}', ""),
    ('\u{E7A1}', ""),
    ('\u{E7A2}', ""),
    ('\u{E7A3}', ""),
    ('\u{EB27}', ""),
    ('\u{EB2C}', ""),
    // 引き伸ばした波括弧の上・下・中の部品（「年月日から／年月日まで」や 2 行の欄を束ねる）。
    ('\u{E7A4}', ""),
    ('\u{E7A5}', ""),
    ('\u{E7A6}', ""),
    ('\u{E7A7}', ""),
    ('\u{EB24}', ""),
    ('\u{EB31}', ""),
    ('\u{EB36}', ""),
];

/// 丸囲みの 2 桁の番号を左右の字で重ねて組んだものの、左の十の位の字（2〜4）。
/// kanpo-parser が㉑を、原本の字形で㉖・㉗・㉜・㊵・㊻を確かめた。
fn circled_tens(ch: char) -> Option<u32> {
    match ch {
        '\u{EAD6}' => Some(2),
        '\u{EAD7}' => Some(3),
        '\u{EAD8}' => Some(4),
        _ => None,
    }
}

/// 重ねて組んだ丸囲みの番号の、右の一の位の字（EADF〜EAE7 が 1〜9、EAE8 が 0）。
fn circled_unit(ch: char) -> Option<u32> {
    match ch as u32 {
        code @ 0xEADF..=0xEAE7 => Some(code - 0xEADF + 1),
        0xEAE8 => Some(0),
        _ => None,
    }
}

/// 丸囲みの番号 20〜49 の字。
fn circled_number(number: u32) -> Option<char> {
    match number {
        20 => Some('⑳'),
        21..=35 => char::from_u32(0x3251 + number - 21),
        36..=50 => char::from_u32(0x32B1 + number - 36),
        _ => None,
    }
}

/// 丸囲みの 2 桁の番号と括弧付きの 2 桁の番号の左右の字が別の文字片で重なるとき（右の字だけの
/// 文字片が、左の字で終わる文字片と同じ所で終わる）、左の文字片へ右の字を寄せる（丸囲みの
/// 番号は [`join_circled_twenties`] で 1 字にし、括弧付きの番号は 1 字の枠に組む番号にする）。
fn join_overlaid_halves(elements: &mut Vec<ParsedTextElement>) {
    let mut taken = vec![false; elements.len()];
    for index in 0..elements.len() {
        let base = &elements[index];
        // 左の字が丸囲みの十の位なら一の位、括弧付き番号の左の半分なら右の半分を探す。
        let Some(last) = base.text.trim_end().chars().last() else {
            continue;
        };
        let pairs: fn(char) -> bool = if circled_tens(last).is_some() {
            |ch| circled_unit(ch).is_some()
        } else if ordinal_left_digit(last).is_some() {
            |ch| ordinal_right_digit(ch).is_some()
        } else {
            continue;
        };
        let a = normalized_bounds(base.bounds);
        let em = base.font_size.max(1.0);
        // 縦の行では、右の字の文字片は左の文字片の最後の 1 字の枠の上端から始まる（字面の上端は
        // 枠より少し下がる）。
        let in_vertical_line = |b: &ParsedBounds| {
            (a.x0 - b.x0).abs() <= 1.0
                && (a.x1 - b.x1).abs() <= 1.0
                && (b.y1 - (a.y0 + em)).abs() <= 0.25 * em
        };
        // 右の字は、左の字の 1 字分の枠に重なる文字片の頭にある（右の字だけの文字片か、
        // 続く字と 1 つの文字片になる）。
        let partner = elements.iter().enumerate().position(|(other, text)| {
            let b = normalized_bounds(text.bounds);
            other != index
                && !taken[other]
                && text.page == base.page
                && text.text.trim_start().chars().next().is_some_and(pairs)
                && ((a.y0 - b.y0).abs() <= 1.0
                    && ((a.x1 - b.x1).abs() <= 1.0 && b.x0 >= a.x0 - 1.0
                        || (b.x0 - (a.x1 - em)).abs() <= 1.0)
                    || in_vertical_line(&b))
        });
        if let Some(other) = partner {
            let rest = elements[other].text.trim_start().to_string();
            let mut chars = rest.chars();
            let unit = chars.next().expect("partner starts with the right half");
            let remainder = chars.as_str().to_string();
            if remainder.trim().is_empty() {
                taken[other] = true;
            } else {
                let partner = &mut elements[other];
                partner.text = remainder;
                if in_vertical_line(&normalized_bounds(partner.bounds)) {
                    partner.bounds.y1 = partner.bounds.y1.min(a.y0);
                } else {
                    partner.bounds.x0 = partner.bounds.x0.max(a.x1);
                }
            }
            let base = &mut elements[index];
            let mut joined = base.text.trim_end().to_string();
            // 括弧付き番号の左右の半分は、重ねた 1 字の枠に組む 1 つの番号にする。
            if let Some((tens, ones)) = ordinal_left_digit(last).zip(ordinal_right_digit(unit)) {
                joined.pop();
                joined.push_str(&vertical_punctuation::mark_tate_chu_yoko(&format!(
                    "({tens}{ones})"
                )));
            } else {
                joined.push(unit);
            }
            base.text = joined;
        }
    }
    let mut index = 0;
    elements.retain(|_| {
        let keep = !taken[index];
        index += 1;
        keep
    });
}

/// 重ねて組んだ丸囲みの 2 桁の番号（⑳〜㊾）を 1 字に戻す。
fn join_circled_twenties(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if let Some(tens) = circled_tens(ch)
            && let Some(unit) = chars.peek().copied().and_then(circled_unit)
            && let Some(circled) = circled_number(tens * 10 + unit)
        {
            out.push(circled);
            chars.next();
        } else {
            out.push(ch);
        }
    }
    out
}

/// 2 桁の括弧付き番号の左の半分（「（１」〜「（９」）が並ぶ私用領域の先頭と個数。kanpo-parser が
/// １・２を、原本の字形で３・８を確かめ、その間も連番で並ぶ。
const DYNAFONT_ORDINAL_LEFT_HALVES: (u32, u32) = (0xEAC1, 9);

/// 括弧付きのかな（「（ア）」から五十音順）が並ぶ私用領域の先頭と、並ぶかな。（ア）〜（キ）・
/// （チ）・（ニ）・（ハ）を原本の字形で確かめた。
const DYNAFONT_PARENTHESIZED_KANA: (u32, &str) = (
    0xE9E5,
    "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリ",
);

/// 2 桁の括弧付き番号の右の半分（「１）」〜「９）」「０）」）が並ぶ私用領域の先頭と個数。
/// kanpo-parser が１・２・６〜９・０を確かめ、その間も連番で並ぶ。
const DYNAFONT_ORDINAL_RIGHT_HALVES: (u32, u32) = (0xEACB, 10);

/// 連番で並ぶ DynaFont の項目記号（先頭の私用領域の符号位置, 対応する Unicode の先頭, 個数）。
///
/// ⑴〜⑽・⑪〜⑳・①〜⑩ が 10 字ずつ並ぶ（⑴⑵⑶⑷・⑪⑭⑳・①②④ を目視で確かめた。⑪ は
/// kanpo-parser も確かめた。以前は ⑴ から 20 字とみなし、⑪〜⑳ を ⑾〜⒇ にしていた）。
const DYNAFONT_PRIVATE_USE_RUNS: &[(u32, u32, u32)] = &[
    (0xE7B2, 0x2474, 10),
    (0xE7BC, 0x246A, 10),
    (0xE7D1, 0x2460, 10),
];

/// 括弧付きのローマ数字（先頭の私用領域の符号位置, ローマ数字の先頭, 個数）。kanpo-parser が
/// 原本の字形で確かめた（Ⅰ）〜（Ⅸ）・（ⅰ）〜（ⅹ）の範囲。
const DYNAFONT_PARENTHESIZED_ROMAN_RUNS: &[(u32, u32, u32)] =
    &[(0xE82F, 0x2160, 9), (0xE839, 0x2170, 10)];

/// DynaFont の私用領域の字に対応する文字列を返す。
///
/// 括弧付きの番号・かな・ローマ数字は、原本では 1 字の枠の字形なので、括弧と数字を半角にして
/// 1 字の枠に組む印を付ける（全角で展開すると 1 字が 2〜3 字分になり、行が延びて折り返す）。
fn dynafont_private_use_glyph(ch: char) -> Option<String> {
    if let Some((_, value)) = DYNAFONT_PRIVATE_USE_GLYPHS
        .iter()
        .find(|(glyph, _)| *glyph == ch)
    {
        return Some((*value).to_string());
    }
    let one_em = |text: String| vertical_punctuation::mark_tate_chu_yoko(&text);
    let code = ch as u32;
    if let Some(digit) = ordinal_left_digit(ch) {
        return Some(one_em(format!("({digit}")));
    }
    let (kana_start, kana) = DYNAFONT_PARENTHESIZED_KANA;
    if let Some(kana) = code
        .checked_sub(kana_start)
        .and_then(|offset| kana.chars().nth(offset as usize))
    {
        return Some(one_em(format!("({kana})")));
    }
    if let Some(digit) = ordinal_right_digit(ch) {
        return Some(one_em(format!("{digit})")));
    }
    if let Some((start, roman, _)) = DYNAFONT_PARENTHESIZED_ROMAN_RUNS
        .iter()
        .find(|(start, _, count)| (*start..*start + *count).contains(&code))
    {
        return char::from_u32(roman + code - start).map(|numeral| one_em(format!("({numeral})")));
    }
    DYNAFONT_PRIVATE_USE_RUNS
        .iter()
        .find(|(start, _, count)| (*start..*start + *count).contains(&code))
        .and_then(|(start, unicode, _)| char::from_u32(unicode + code - start))
        .map(String::from)
}

/// 縦書き用の約物を横組みの字へ戻し、既知のフォントの私用領域の字・Unicode の対応が無い字を
/// Unicode の字へ置き換え、罫線用フォントの字は除く。
fn map_known_private_use_glyphs(parsed: &mut ParsedDocument) {
    join_overlaid_halves(&mut parsed.text_elements);
    let is_private_use = |ch: char| ('\u{E000}'..='\u{F8FF}').contains(&ch);
    parsed.text_elements.retain_mut(|text| {
        if let Some(normalized) = vertical_forms::normalize(&text.text) {
            text.text = normalized;
        }
        if text
            .text
            .chars()
            .any(|ch| raw_cid_glyphs::raw_cid(ch).is_some())
        {
            text.text = raw_cid_glyphs::restore(&text.text, text.font_name.as_deref());
            if text.text.trim().is_empty() {
                return false;
            }
        }
        let Some(font) = text.font_name.as_deref() else {
            return true;
        };
        if !text.text.chars().any(is_private_use) {
            return true;
        }
        // 罫線用フォント（MFHSLine など）の私用領域の字は、線を字で組んだもの。
        if font.contains("Line") {
            text.text = text
                .text
                .chars()
                .filter(|ch| !is_private_use(*ch))
                .collect();
            return !text.text.trim().is_empty();
        }
        // 官報の DynaFont（DFHS）とモリサワ系（MF）の本文用フォント。
        if font.contains("DFHS") || font.contains("MF") {
            let mut mapped = String::with_capacity(text.text.len());
            let roman = font.contains("MFRoman");
            for ch in join_circled_twenties(&text.text).chars() {
                let roman_glyph = roman
                    .then(|| {
                        MF_ROMAN_PRIVATE_USE_GLYPHS
                            .iter()
                            .find(|(glyph, _)| *glyph == ch)
                    })
                    .flatten()
                    .map(|(_, value)| (*value).to_string());
                match roman_glyph.or_else(|| dynafont_private_use_glyph(ch)) {
                    Some(value) => mapped.push_str(&value),
                    None => mapped.push(ch),
                }
            }
            text.text = mapped;
            return !text.text.trim().is_empty();
        }
        true
    });
}

/// 2 桁の括弧付き番号の左の半分の字なら、その十の位の数字。
fn ordinal_left_digit(ch: char) -> Option<char> {
    if let Some(digit) = raw_cid_glyphs::ordinal_left_digit(ch) {
        return Some(digit);
    }
    let (start, count) = DYNAFONT_ORDINAL_LEFT_HALVES;
    let code = (ch as u32)
        .checked_sub(start)
        .filter(|offset| *offset < count)?;
    char::from_digit(code + 1, 10)
}

/// 2 桁の括弧付き番号の右の半分の字なら、その一の位の数字。
fn ordinal_right_digit(ch: char) -> Option<char> {
    if let Some(digit) = raw_cid_glyphs::ordinal_right_digit(ch) {
        return Some(digit);
    }
    let (start, count) = DYNAFONT_ORDINAL_RIGHT_HALVES;
    let code = (ch as u32)
        .checked_sub(start)
        .filter(|offset| *offset < count)?;
    char::from_digit((code + 1) % 10, 10)
}

/// 数字に挟まれた、Unicode の分からない小さな点の字を小数点（`.`）に戻す。
///
/// 官報の数値は小数点だけを ToUnicode のない別フォントで組むことがあり、私用領域の
/// 文字として抽出される。同じ行で左右にすき間なく数字が続き、字の大きさが文字サイズの
/// 3 割以下でベースライン付近にある 1 文字だけを小数点とみなす。
fn recover_decimal_points(parsed: &mut ParsedDocument) {
    let is_private_use = |ch: char| ('\u{E000}'..='\u{F8FF}').contains(&ch);
    let candidates = parsed
        .text_elements
        .iter()
        .enumerate()
        .filter(|(_, text)| {
            let mut chars = text.text.trim().chars();
            matches!((chars.next(), chars.next()), (Some(ch), None) if is_private_use(ch))
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    for index in candidates {
        let dot = normalized_bounds(parsed.text_elements[index].bounds);
        let page = parsed.text_elements[index].page;
        let size = (dot.x1 - dot.x0).max(dot.y1 - dot.y0);
        let neighbour = |want_left: bool| {
            parsed.text_elements.iter().find(|text| {
                let bounds = normalized_bounds(text.bounds);
                let em = text.font_size.max(bounds.y1 - bounds.y0).max(1.0);
                let digit = if want_left {
                    text.text.trim_end().chars().last()
                } else {
                    text.text.trim_start().chars().next()
                }
                .is_some_and(|ch| ch.is_ascii_digit() || ('０'..='９').contains(&ch));
                let touching = if want_left {
                    (dot.x0 - bounds.x1).abs() <= 0.25 * em
                } else {
                    (bounds.x0 - dot.x1).abs() <= 0.25 * em
                };
                // 点がその数字の行の下側（ベースライン付近）にあること。
                let low = dot.y0 >= bounds.y0 - 0.2 * em && dot.y1 <= bounds.y0 + 0.4 * em;
                text.page == page && digit && touching && low && size <= 0.3 * em
            })
        };
        if neighbour(true).is_some() && neighbour(false).is_some() {
            parsed.text_elements[index].text = ".".to_string();
        }
    }
}

/// 度分秒の記号を Unicode の分からない私用領域の字で組んだ座標から、記号を復元する。
///
/// 同じ行で続く文字片をつないだ文字列に「数字 P 数字 Q 数字（小数可）R」（P・Q・R は互いに
/// 異なる私用領域の字）が現れたら、P を `°`、Q を `′`、R を `″` と学習し、矛盾がなければ
/// 文書中の同じ字を置き換える。
fn recover_angle_marks(parsed: &mut ParsedDocument) {
    let mut votes = BTreeMap::<char, BTreeMap<char, usize>>::new();
    let pages = parsed
        .text_elements
        .iter()
        .map(|text| text.page)
        .collect::<BTreeSet<_>>();
    for page in pages {
        let mut texts = parsed
            .text_elements
            .iter()
            .filter(|text| text.page == page && !text.text.trim().is_empty())
            .collect::<Vec<_>>();
        texts.sort_by(|a, b| {
            let (a, b) = (normalized_bounds(a.bounds), normalized_bounds(b.bounds));
            b.y1.total_cmp(&a.y1).then(a.x0.total_cmp(&b.x0))
        });
        // 行ごとに x 順へ並べ、1.5 em 以内で続く文字片をつなぐ。
        let mut lines: Vec<Vec<&ParsedTextElement>> = Vec::new();
        for text in texts {
            let bounds = normalized_bounds(text.bounds);
            // 上付きの小さな記号も同じ行に入るよう、高さ方向に重なれば同じ行とみなす。
            match lines.iter_mut().find(|line| {
                let first = normalized_bounds(line[0].bounds);
                bounds.y0 < first.y1 && bounds.y1 > first.y0
            }) {
                Some(line) => line.push(text),
                None => lines.push(vec![text]),
            }
        }
        for mut line in lines {
            line.sort_by(|a, b| {
                a.bounds
                    .x0
                    .min(a.bounds.x1)
                    .total_cmp(&b.bounds.x0.min(b.bounds.x1))
            });
            let mut chain = String::new();
            let mut previous: Option<ParsedBounds> = None;
            for text in line {
                let bounds = normalized_bounds(text.bounds);
                let em = text.font_size.max(bounds.y1 - bounds.y0).max(1.0);
                if previous.is_some_and(|previous| bounds.x0 - previous.x1 > 1.5 * em) {
                    collect_angle_mark_votes(&chain, &mut votes);
                    chain.clear();
                }
                chain.extend(text.text.chars().filter(|ch| !ch.is_whitespace()));
                previous = Some(bounds);
            }
            collect_angle_mark_votes(&chain, &mut votes);
        }
    }
    // 1 つの字の 8 割以上が同じ記号に学習され、記号どうしも重ならない場合だけ置き換える。
    let mut mapping = BTreeMap::new();
    for (glyph, marks) in &votes {
        let total = marks.values().sum::<usize>();
        if let Some((&mark, &count)) = marks.iter().max_by_key(|(_, count)| **count)
            && count * 5 >= total * 4
        {
            mapping.insert(*glyph, mark);
        }
    }
    let marks = mapping.values().collect::<Vec<_>>();
    if marks.iter().collect::<BTreeSet<_>>().len() != marks.len() {
        return;
    }
    if mapping.is_empty() {
        return;
    }
    for text in &mut parsed.text_elements {
        if text.text.chars().any(|ch| mapping.contains_key(&ch)) {
            text.text = text
                .text
                .chars()
                .map(|ch| mapping.get(&ch).copied().unwrap_or(ch))
                .collect();
        }
    }
}

/// つないだ文字列から「数字 P 数字 Q 数字 R」を探し、P・Q・R の記号を投票する。
fn collect_angle_mark_votes(chain: &str, votes: &mut BTreeMap<char, BTreeMap<char, usize>>) {
    let is_private_use = |ch: char| ('\u{E000}'..='\u{F8FF}').contains(&ch);
    let is_digit = |ch: char| ch.is_ascii_digit() || ('０'..='９').contains(&ch);
    let chars = chain.chars().collect::<Vec<_>>();
    let digits_from = |mut index: usize, decimal: bool| {
        let start = index;
        while index < chars.len() && is_digit(chars[index]) {
            index += 1;
        }
        if decimal
            && index > start
            && index + 1 < chars.len()
            && chars[index] == '.'
            && is_digit(chars[index + 1])
        {
            index += 1;
            while index < chars.len() && is_digit(chars[index]) {
                index += 1;
            }
        }
        (index > start).then_some(index)
    };
    for start in 0..chars.len() {
        if !is_digit(chars[start]) || (start > 0 && is_digit(chars[start - 1])) {
            continue;
        }
        let Some(p) = digits_from(start, false) else {
            continue;
        };
        let Some(&degree) = chars.get(p).filter(|ch| is_private_use(**ch)) else {
            continue;
        };
        let Some(q) = digits_from(p + 1, false) else {
            continue;
        };
        let Some(&minute) = chars.get(q).filter(|ch| is_private_use(**ch)) else {
            continue;
        };
        let Some(r) = digits_from(q + 1, true) else {
            continue;
        };
        let Some(&second) = chars.get(r).filter(|ch| is_private_use(**ch)) else {
            continue;
        };
        if degree == minute || minute == second || degree == second {
            continue;
        }
        for (glyph, mark) in [(degree, '°'), (minute, '′'), (second, '″')] {
            *votes.entry(glyph).or_default().entry(mark).or_default() += 1;
        }
    }
}

/// 縦罫線をまたいで 1 つにまとめられた文字片を、罫線の位置で分ける。
///
/// Pdfium は同じ高さに並ぶ文字を、間に罫線があっても 1 つの文字片にまとめることがある
/// （横に並んだ 2 つの表の行など）。表ごとの割り当てより前にページ全体で分けておく。
/// 描画ごとの始まりが分かる文字片を、罫線ごとにその後ろで始まる最初の描画の前で分ける。
/// 罫線ごとに別の描画の境が無ければ `None`（字数から推定する従来の分け方を使う）。
/// 欄の始まりの減の印が罫線より手前から描かれる幅の上限（pt）。
const SIGN_OVERHANG_PT: f32 = 3.0;

/// 金額の前に付ける減の印（DynaFont の私用領域の △ を含む）。
fn is_minus_sign(ch: char) -> bool {
    matches!(ch, '△' | '▲' | '\u{E888}')
}

/// 数字（DynaFont の私用領域の数字を含む）。
fn is_amount_digit(ch: char) -> bool {
    ch.is_ascii_digit() || ('\u{E88A}'..='\u{E893}').contains(&ch)
}

/// 字片の末尾の減の印を、同じ基線ですぐ右に続く金額の字片の前へ移す。官報の金額は印を前に
/// 付け、次の欄の印は罫線の手前から描かれて前の字片の描画に含まれることがある（官報 0324 の
/// 「2,228,367,390△｜839,236,580」）。
fn move_trailing_minus_signs(parsed: &mut ParsedDocument) {
    let count = parsed.text_elements.len();
    for index in 0..count {
        let text = &parsed.text_elements[index];
        let trimmed = text.text.trim_end();
        let Some(mark) = trimmed.chars().next_back().filter(|&ch| is_minus_sign(ch)) else {
            continue;
        };
        let body = trimmed[..trimmed.len() - mark.len_utf8()].trim_end();
        // 金額の無い欄の「－」の後の印は、次の欄の右に寄せた短い金額まで離れることがある（官報 0712 の
        // 「－△｜297」）。
        let reach = match body.chars().next_back() {
            Some(ch) if is_amount_digit(ch) => 2.0,
            Some('－') => 3.0,
            _ => continue,
        };
        let bounds = normalized_bounds(text.bounds);
        let (page, size) = (text.page, text.font_size);
        let Some(next) = (0..count)
            .filter(|&other| other != index)
            .filter(|&other| {
                let other_text = &parsed.text_elements[other];
                let b = normalized_bounds(other_text.bounds);
                other_text.page == page
                    && (b.y0 - bounds.y0).abs() <= 1.0
                    && b.x0 >= bounds.x1 - size
                    && b.x0 <= bounds.x1 + reach * size
                    && other_text
                        .text
                        .trim_start()
                        .chars()
                        .next()
                        .is_some_and(is_amount_digit)
            })
            .min_by(|&a, &b| {
                normalized_bounds(parsed.text_elements[a].bounds)
                    .x0
                    .total_cmp(&normalized_bounds(parsed.text_elements[b].bounds).x0)
            })
        else {
            continue;
        };
        let body = body.to_owned();
        parsed.text_elements[index].text = body;
        // 範囲は変えない（広げると前の金額の字片に重なり、一つの欄にまとめられる）。
        let next_text = &mut parsed.text_elements[next];
        next_text.text = format!("{mark}{}", next_text.text.trim_start());
    }
}

/// 罫線の手前で分けた字片の最後の描画が半 em の数字だけなら、その数字の終わりの x。罫線の手前で
/// 終わる金額（官報 1038 の「17,966,236,336,976」）の幅を、罫線までの幅でなく字面の幅にする。
fn digits_end(chars: &[char], starts: &[(u32, f32)], end: usize, font_size: f32) -> Option<f32> {
    let (from, x) = starts[end.checked_sub(1)?];
    let to = usize::try_from(starts[end].0).ok()?;
    let digits = chars.get(usize::try_from(from).ok()?..to)?;
    (!digits.is_empty() && digits.iter().all(char::is_ascii_digit))
        .then(|| x + 0.5 * font_size * digits.len() as f32)
}

/// 罫線の手前で分けた字片の最後の描画が空白で終わるとき、空白の前の字の終わりの x（全角の字
/// だけの描画は字の大きさの送りで測る）。原本の罫線は字の後の空白の中を通る（官報 1120 の
/// 「道路の延長 普通態容補正」）。字片の右端を罫線まで広げると、分けた二つの字片の間の原本の空きが
/// 消え、同じ行に組み直したときに語の間の空白を置けない。
fn spaced_end(chars: &[char], starts: &[(u32, f32)], end: usize, font_size: f32) -> Option<f32> {
    let (from, x) = starts[end.checked_sub(1)?];
    let to = usize::try_from(starts[end].0).ok()?;
    let drawn = chars.get(usize::try_from(from).ok()?..to)?;
    if !drawn.last()?.is_whitespace() {
        return None;
    }
    let Some(ink) = drawn.iter().rposition(|ch| !ch.is_whitespace()) else {
        // 空白だけの描画は、その始まりが前の字の終わり。
        return Some(x);
    };
    drawn[..=ink]
        .iter()
        .all(|ch| matches!(ch, '\u{3001}'..='\u{9fff}' | '\u{ff01}'..='\u{ffef}'))
        .then(|| x + font_size * (ink + 1) as f32)
}

/// 罫線の手前で分けた字片が、桁区切りの無い番号と空白だけを一度に描いたものなら、その番号の終わりの x。
/// 罫線は番号の後の空白を通る（官報 1137 の座標の表の「108 36°…」）。右端を罫線まで広げると、欄の
/// 中央の番号が右寄せになる。
fn lone_number_end(
    chars: &[char],
    starts: &[(u32, f32)],
    first: usize,
    end: usize,
    font_size: f32,
) -> Option<f32> {
    let (from, x) = starts[first];
    let to = usize::try_from(starts[end].0).ok()?;
    let drawn = chars.get(usize::try_from(from).ok()?..to)?;
    let digits = drawn.iter().take_while(|ch| ch.is_ascii_digit()).count();
    let spaced = digits < drawn.len() && drawn[digits..].iter().all(|ch| ch.is_whitespace());
    (first + 1 == end && digits > 0 && spaced).then_some(x + 0.5 * font_size * digits as f32)
}

fn split_at_draw_starts(
    text: &ParsedTextElement,
    starts: &[(u32, f32)],
    crossing: &[f32],
) -> Option<Vec<ParsedTextElement>> {
    if starts.is_empty() {
        return None;
    }
    let chars = text.text.chars().collect::<Vec<_>>();
    let mut cuts: Vec<usize> = Vec::with_capacity(crossing.len());
    let mut rules: Vec<f32> = Vec::with_capacity(crossing.len());
    for &rule in crossing {
        // 罫線の後ろで始まる描画が無ければ、最後の描画の後ろ（末尾の印だけを調べる）。
        let mut next = (1..starts.len())
            .find(|&k| starts[k].1 >= rule - 1.0)
            .unwrap_or(starts.len());
        // 欄の始まりの減の印（△）は、罫線の少し手前から描くことがある（官報 0324。罫線の
        // 1.5pt 手前）。印は罫線の後の金額に付けるので、印の手前で分ける。印が字片の最初の
        // 描画なら、この罫線では分けない。字片の最後の描画がその印のこともある。
        let sign_before = starts[next - 1].1 >= rule - SIGN_OVERHANG_PT
            && usize::try_from(starts[next - 1].0)
                .ok()
                .and_then(|at| chars.get(at))
                .is_some_and(|&ch| is_minus_sign(ch));
        if sign_before {
            if next == 1 {
                continue;
            }
            next -= 1;
        } else if next == starts.len() {
            return None;
        }
        // 前の罫線と同じ描画が続く罫線（間の欄に字の無い、字下げの欄の罫線など）は分けない。
        if cuts.last() == Some(&next) {
            continue;
        }
        // 金額の桁区切りの位置を通る罫線（「585,｜995」）では分けない。隣り合う別の金額の間
        // （「3,016,865｜350,955,645」）は分ける。
        let digit = |ch: Option<&char>| ch.is_some_and(char::is_ascii_digit);
        let comma = |ch: Option<&char>| ch.is_some_and(|ch| matches!(ch, ',' | '\u{EA75}'));
        let at = usize::try_from(starts[next].0).ok()?;
        let (before, after) = (chars.get(at.wrapping_sub(1)), chars.get(at));
        if comma(before) && digit(after) || digit(before) && comma(after) {
            continue;
        }
        // 罫線の手前で始まる描画が罫線をまたいでいないこと（前の描画の始まりは罫線の前）。
        if starts[next - 1].1 >= rule - 1.0 {
            return None;
        }
        cuts.push(next);
        rules.push(rule);
    }
    let crossing = rules.as_slice();
    let bounds = normalized_bounds(text.bounds);
    let mut pieces = Vec::with_capacity(cuts.len() + 1);
    let mut first = 0usize;
    for (piece, end) in cuts
        .iter()
        .copied()
        .chain(std::iter::once(starts.len()))
        .enumerate()
    {
        let from = usize::try_from(starts[first].0).ok()?;
        let to = if end < starts.len() {
            usize::try_from(starts[end].0).ok()?
        } else {
            chars.len()
        };
        let body = chars.get(from..to)?.iter().collect::<String>();
        let x0 = if piece == 0 {
            bounds.x0
        } else {
            starts[first].1
        };
        // 語の後の空白で終わる字片（官報 1120）は、右端を空白の前の字の終わりにし、空白も残す。
        let number = (end < starts.len())
            .then(|| {
                digits_end(&chars, starts, end, text.font_size)
                    .or_else(|| lone_number_end(&chars, starts, first, end, text.font_size))
            })
            .flatten();
        let spaced = (end < starts.len() && number.is_none())
            .then(|| spaced_end(&chars, starts, end, text.font_size))
            .flatten();
        let x1 = if end < starts.len() {
            number
                .or(spaced)
                .map_or(crossing[piece], |ink| ink.min(crossing[piece]))
        } else {
            bounds.x1
        };
        let body = if spaced.is_some() {
            body.trim_start()
        } else {
            body.trim()
        };
        if !body.trim().is_empty() {
            pieces.push(ParsedTextElement {
                bounds: ParsedBounds {
                    x0: x0.max(bounds.x0),
                    y0: bounds.y0,
                    x1: x1.max(x0).min(bounds.x1),
                    y1: bounds.y1,
                },
                text: body.to_string(),
                ..text.clone()
            });
        }
        first = end;
    }
    Some(pieces)
}

#[cfg(test)]
mod draw_start_tests {
    use super::*;

    fn row(text: &str) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0: 457.5,
                y0: 276.1,
                x1: 776.7,
                y1: 284.1,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: text.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 一つのTJに組んだ表の行を、罫線ごとにその後ろで始まる描画の前で分ける。
    #[test]
    fn a_row_splits_before_the_draw_after_each_rule() {
        let text = row("本社収益3,770本社費用13,545");
        let starts = [(0, 457.5), (4, 585.0), (9, 620.0), (13, 745.0)];
        let pieces = split_at_draw_starts(&text, &starts, &[573.5, 617.0, 737.0]).unwrap();
        let texts = pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, ["本社収益", "3,770", "本社費用", "13,545"]);
    }

    /// 官報 1038：罫線の手前で終わる金額「17,966,236,336,976」の字片の右端は、罫線（241.0）
    /// ではなく最後の描画の数字の終わり（228.3 + 3 字 × 半 em = 240.3）にする。罫線まで
    /// 広げると、原本の金額の幅が半 em 数字の和から外れ、字幅を原本に合わせられない。
    #[test]
    fn an_amount_piece_ends_after_its_last_digits_not_at_the_rule() {
        let mut text = row("17,966,236,336,976預り金");
        text.bounds.x0 = 176.3;
        let starts = [
            (0, 176.3),
            (2, 181.3),
            (3, 186.3),
            (6, 195.3),
            (7, 200.3),
            (10, 209.3),
            (11, 214.3),
            (14, 223.3),
            (15, 228.3),
            (18, 250.05),
        ];
        let pieces = split_at_draw_starts(&text, &starts, &[241.0]).unwrap();
        assert_eq!(pieces[0].text, "17,966,236,336,976");
        assert!(
            (pieces[0].bounds.x1 - 240.3).abs() < 0.01,
            "{:?}",
            pieces[0].bounds
        );
        assert_eq!(pieces[1].text, "預り金");
        // 和文で終わる字片は、罫線までのままにする。
        let text = row("本社収益3,770本社費用13,545");
        let starts = [(0, 457.5), (4, 585.0), (9, 620.0), (13, 745.0)];
        let pieces = split_at_draw_starts(&text, &starts, &[573.5, 617.0, 737.0]).unwrap();
        assert_eq!(pieces[0].bounds.x1, 573.5);
    }

    /// 官報 1120：罫線（199.25）が語の後の空白の中を通る「道路の延長 普通態容補正」は、前の字片の
    /// 官報 1120：右端を空白の前の字の終わり（157.25 + 5 字 × 8pt = 197.25）にし、次の描画の始まり
    /// （201.25）との間に原本の空きを残す。原本の空白も字片の後ろに残し、同じ行に続けて組むときも
    /// 語の間を空ける。
    #[test]
    fn a_piece_ending_in_a_space_ends_before_the_space() {
        let mut text = row("道路の延長 普通態容補正 ");
        text.bounds.x0 = 157.25;
        text.bounds.x1 = 249.25;
        let starts = [(0, 157.25), (6, 201.25)];
        let pieces = split_at_draw_starts(&text, &starts, &[199.25]).unwrap();
        assert_eq!(pieces[0].text, "道路の延長 ");
        assert_eq!(pieces[1].text, "普通態容補正");
        let fragments = pieces.iter().collect::<Vec<_>>();
        let runs = structured_text_runs_from_row(&fragments, &[]);
        let joined = runs.iter().map(|run| run.text.as_str()).collect::<String>();
        assert_eq!(joined, "道路の延長 普通態容補正");
        assert!(
            (pieces[0].bounds.x1 - 197.25).abs() < 0.01,
            "{:?}",
            pieces[0].bounds
        );
        assert_eq!(pieces[1].bounds.x0, 201.25);
        // 欧文の混じる描画は字の送りが分からないので、罫線までのままにする。
        let text = row("Road 普通態容補正");
        let starts = [(0, 457.5), (5, 501.5)];
        let pieces = split_at_draw_starts(&text, &starts, &[499.5]).unwrap();
        assert_eq!(pieces[0].bounds.x1, 499.5);
    }

    /// 官報 1137：座標の表の番号の後の空白を罫線（92.5）が通る「108 36°…」は、番号の右端を
    /// 75.1 + 3 字 × 4pt = 87.1 にする（罫線まで広げると、中央の番号が右寄せになる）。
    #[test]
    fn a_number_ending_in_a_space_ends_at_its_last_digit() {
        let mut text = row("108 36°46′");
        text.bounds.x0 = 75.1;
        text.bounds.x1 = 155.6;
        let starts = [(0, 75.1), (4, 107.1)];
        let pieces = split_at_draw_starts(&text, &starts, &[92.5]).unwrap();
        assert!(
            (pieces[0].bounds.x1 - 87.1).abs() < 0.01,
            "{:?}",
            pieces[0].bounds
        );
    }

    /// 官報 0324：字片の最後の描画が、罫線の 1.5pt 手前から描く次の欄の減の印だけのとき
    /// （「△1,389,130,810 2,228,367,390△」）も、印の手前で分け、印は原本の位置に置く。
    #[test]
    fn a_trailing_sign_before_the_last_rule_starts_the_next_column() {
        let mut text = row("△1,389,130,810 2,228,367,390△");
        text.bounds.x0 = 167.0;
        text.bounds.x1 = 289.0;
        let starts = [
            (0, 167.0),
            (1, 179.0),
            (2, 180.0),
            (3, 185.0),
            (6, 194.0),
            (7, 199.0),
            (10, 208.0),
            (11, 213.0),
            (15, 236.0),
            (16, 237.0),
            (17, 242.0),
            (20, 251.0),
            (21, 256.0),
            (24, 265.0),
            (25, 270.0),
            (28, 281.0),
        ];
        let pieces = split_at_draw_starts(&text, &starts, &[225.5, 282.5]).unwrap();
        let placed = pieces
            .iter()
            .map(|piece| (piece.text.as_str(), piece.bounds.x0, piece.bounds.x1))
            .collect::<Vec<_>>();
        assert_eq!(
            placed,
            [
                ("△1,389,130,810", 167.0, 225.5),
                ("2,228,367,390", 236.0, 282.0),
                ("△", 281.0, 289.0),
            ]
        );
    }

    /// 前の罫線と同じ描画が続く罫線（字下げの欄の罫線）は分けず、その欄は空ける。
    #[test]
    fn a_rule_without_its_own_draw_leaves_an_empty_column() {
        let text = row("医業収益1,145,595医業費用1,127,693");
        let starts = [(0, 465.5), (4, 582.2), (13, 633.0), (17, 745.7)];
        let pieces = split_at_draw_starts(&text, &starts, &[573.5, 617.0, 625.0, 737.0]).unwrap();
        let texts = pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, ["医業収益", "1,145,595", "医業費用", "1,127,693"]);
    }

    /// 金額の途中を通る罫線では分けない（金額の桁区切りに重なる罫線）。
    #[test]
    fn a_rule_through_an_amount_does_not_cut_it() {
        let text = row("585,995 585,995");
        let starts = [
            (0, 457.5),
            (3, 466.5),
            (4, 471.5),
            (8, 600.0),
            (11, 609.0),
            (12, 614.0),
        ];
        let pieces = split_at_draw_starts(&text, &starts, &[470.0, 590.0]).unwrap();
        let texts = pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, ["585,995", "585,995"]);
    }

    /// 3 桁ごとに区切った一つの金額だけを、推定では分けない金額とみなす。
    #[test]
    fn single_amounts_are_grouped_by_threes() {
        for amount in ["585,995", "△20,327", "(1,234,567)", "－134,277,215,841"] {
            assert!(single_amount(amount), "{amount}");
        }
        for text in ["3,016,865350,955,645", "585", "12,34", "医業費用1,127"] {
            assert!(!single_amount(text), "{text}");
        }
    }

    /// 罫線をまたぐ描画があれば（罫線の後ろで始まる描画が無ければ）分けない。
    #[test]
    fn a_draw_across_a_rule_keeps_the_estimate() {
        let text = row("本社収益3,770");
        let starts = [(0, 457.5), (4, 560.0)];
        assert!(split_at_draw_starts(&text, &starts, &[573.5]).is_none());
    }
}

/// 文字片と、描画ごとの始まり（字の位置と表示座標の左端。分からなければ `None`）。
type WithDrawStarts = (ParsedTextElement, Option<Vec<(u32, f32)>>);
/// 描画の始まりを添えた文字片と、その描画の左右の端。
type WithDrawRanges = (WithDrawStarts, Vec<inner_wide_gaps::DrawRange>);

/// 描画ごとの始まりの分かる文字片に、その始まりを添える。同じ行で字の枠の重なる二つの文字片が
/// 数字の途中で切れていれば（原本が金額の途中から次の描画を始める「医業収益1」「,145,595医業
/// 費用1」「,127,693」）、一つにつなぎ、描画の始まりと、描画の左右の端もつなぐ。つないだ文字片は原本の
/// 描画の記録から引けないので、端はつなぐ前に求めておく（官報 1222 の「流動資産14」「,505流動負債1」）。
fn joined_at_cut_numbers(texts: Vec<WithDrawRanges>) -> Vec<WithDrawRanges> {
    let numeric = |ch: char| ch.is_ascii_digit() || matches!(ch, ',' | '\u{EA75}');
    let mut out: Vec<WithDrawRanges> = Vec::with_capacity(texts.len());
    for ((text, starts), ranges) in texts {
        if let Some(((left, left_starts), left_ranges)) = out.last_mut() {
            let joins = left_starts.is_some()
                && starts.is_some()
                && left.page == text.page
                && (left.bounds.y0 - text.bounds.y0).abs() <= 0.5
                && (left.bounds.y1 - text.bounds.y1).abs() <= 0.5
                && left.font_size == text.font_size
                && left.font_name == text.font_name
                && text.bounds.x0 > left.bounds.x0
                && text.bounds.x0 <= left.bounds.x1 - 1.0
                && left.text.chars().last().is_some_and(numeric)
                && text.text.chars().next().is_some_and(numeric);
            if joins
                && let (Some(left_starts), Some(right_starts)) =
                    (left_starts.as_mut(), starts.as_ref())
                && let Ok(shift) = u32::try_from(left.text.chars().count())
            {
                left_starts.extend(right_starts.iter().map(|(offset, x)| (offset + shift, *x)));
                left_ranges.extend(ranges.into_iter().map(|(offset, x)| (offset + shift, x)));
                left.text.push_str(&text.text);
                left.bounds.x1 = left.bounds.x1.max(text.bounds.x1);
                continue;
            }
        }
        out.push(((text, starts), ranges));
    }
    out
}

#[cfg(test)]
mod joined_number_tests {
    use super::*;

    /// 官報 1222 の行「流動資産14」「,505」は、つないだ後も科目の右端が分かり、罫線で分けた科目が字間を保つ。
    #[test]
    fn a_label_joined_with_its_amount_keeps_its_right_end() {
        let sample = source_grid_selection_tests::source().text_elements[0].clone();
        let text = |body: &str, x0: f32, x1: f32| ParsedTextElement {
            text: body.into(),
            font_size: 8.,
            bounds: ParsedBounds {
                x0,
                x1,
                y0: 420.,
                y1: 428.,
            },
            ..sample.clone()
        };
        let texts = vec![
            (
                (
                    text("流動資産14", 70., 133.5),
                    Some(vec![(0, 70.), (4, 125.5), (5, 129.5)]),
                ),
                vec![
                    (0, (70., Some(110.))),
                    (4, (125.5, Some(129.5))),
                    (5, (129.5, Some(133.5))),
                ],
            ),
            (
                (
                    text(",505", 130.5, 147.5),
                    Some(vec![(0, 130.5), (1, 135.5)]),
                ),
                vec![(0, (130.5, None)), (1, (135.5, Some(147.5)))],
            ),
        ];
        let joined = joined_at_cut_numbers(texts);
        let [((text, starts), ranges)] = joined.as_slice() else {
            panic!("{}", joined.len());
        };
        assert_eq!(text.text, "流動資産14,505");
        assert_eq!(ranges[3], (6, (130.5, None)));
        let mut pieces = split_at_draw_starts(text, starts.as_deref().unwrap(), &[112.]).unwrap();
        inner_wide_gaps::measure_piece(&mut pieces[0], ranges);
        assert_eq!(pieces[0].text, "流動資産");
        assert!(
            spread_labels::spacing(&pieces[0], &SourceCharacterSpacing::default())
                .is_some_and(|twips| (45..=54).contains(&twips))
        );
    }
}

/// 描画ごとの始まりの分かる文字片だけを、罫線ごとに描画の始まりで分ける（字数から推定する分け方は
/// 後の `split_text_at_vertical_rules` に任せる）。回して組み直すページは除く。
fn split_text_at_draw_starts(parsed: &mut ParsedDocument, spacing: &SourceCharacterSpacing) {
    let rotated = parsed
        .pages
        .iter()
        .filter(|page| vertical_pages::will_rotate(parsed, page))
        .map(|page| page.page_number)
        .collect::<BTreeSet<_>>();
    split_at_rules(parsed, spacing, true, &rotated);
}

fn split_text_at_vertical_rules(parsed: &mut ParsedDocument, spacing: &SourceCharacterSpacing) {
    split_at_rules(parsed, spacing, false, &BTreeSet::new());
}

/// 3 桁ごとに区切った一つの金額（負号・三角・括弧つきも）か。
fn single_amount(text: &str) -> bool {
    let body = text
        .trim()
        .trim_start_matches(['△', '▲', '\u{E888}', '－', '-', '(', '（'])
        .trim_end_matches([')', '）']);
    let mut groups = body.split([',', '\u{EA75}']);
    let first = groups.next().unwrap_or("");
    let rest = groups.collect::<Vec<_>>();
    !rest.is_empty()
        && (1..=3).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_digit())
        && rest
            .iter()
            .all(|group| group.len() == 3 && group.bytes().all(|b| b.is_ascii_digit()))
}

/// `draws_only` なら描画の始まりで分けられる文字片だけを分ける。`skip` のページは分けない。
fn split_at_rules(
    parsed: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    draws_only: bool,
    skip: &BTreeSet<usize>,
) {
    let mut rules_by_page = BTreeMap::<usize, Vec<table_grid::Rule>>::new();
    // 縦書きのページの小段の区切りの罫線は、表のマスの境目ではないので分けない（官報 0074）。
    let separators = parsed
        .pages
        .iter()
        .filter(|page| vertical_pages::is_vertical(page))
        .flat_map(|page| {
            vertical_pages::sub_tier_separators(parsed, page.page_number)
                .into_iter()
                .map(|bounds| (page.page_number, bounds))
        })
        .collect::<Vec<_>>();
    for graphic in &parsed.graphics {
        let bounds = normalized_bounds(graphic.bounds);
        if is_vertical_line(&bounds) && !separators.contains(&(graphic.page, bounds)) {
            rules_by_page
                .entry(graphic.page)
                .or_default()
                .push(table_grid::Rule {
                    at: bounds.x0,
                    start: bounds.y0,
                    end: bounds.y1,
                });
        }
    }
    if rules_by_page.is_empty() && !draws_only {
        return;
    }
    let texts = std::mem::take(&mut parsed.text_elements)
        .into_iter()
        .map(|text| {
            let starts = (draws_only || !skip.contains(&text.page))
                .then(|| spacing.draw_starts(&text).map(<[_]>::to_vec))
                .flatten();
            (text, starts)
        })
        .collect::<Vec<_>>();
    // 描画の間の空きに別の字が描かれた文字片は、その空きで分ける（罫線で分ける前に。回して
    // 組み直すページの柱も）。罫線では、回して組み直すページの文字片を分けない。
    let texts = if draws_only {
        number_row_draws::split(
            inner_text_gaps::split(running_head_draws::split(texts, parsed, spacing), spacing),
            parsed,
            &rules_by_page,
            spacing,
        )
        .into_iter()
        .map(|(text, starts)| {
            let starts = starts.filter(|_| !skip.contains(&text.page));
            (text, starts)
        })
        .collect()
    } else {
        texts
    };
    if rules_by_page.is_empty() {
        parsed.text_elements = texts.into_iter().map(|(text, _)| text).collect();
        return;
    }
    let vertical = parsed
        .pages
        .iter()
        .filter(|page| vertical_pages::is_vertical(page))
        .map(|page| page.page_number)
        .collect::<BTreeSet<_>>();
    let mut output = Vec::with_capacity(parsed.text_elements.len());
    let texts = texts
        .into_iter()
        .map(|(text, starts)| {
            let ranges =
                inner_wide_gaps::draw_ranges(&text, starts.as_deref().unwrap_or_default(), spacing);
            ((text, starts), ranges)
        })
        .collect();
    for ((text, starts), ranges) in joined_at_cut_numbers(texts) {
        let Some(rules) = rules_by_page
            .get(&text.page)
            .filter(|_| !skip.contains(&text.page))
        else {
            output.push(text);
            continue;
        };
        let bounds = normalized_bounds(text.bounds);
        // 先頭の減の印は罫線の少し手前から描かれる。その罫線では分けない（官報 0324）。
        let start_slack = if text
            .text
            .trim_start()
            .chars()
            .next()
            .is_some_and(is_minus_sign)
        {
            SIGN_OVERHANG_PT
        } else {
            1.0
        };
        let mut crossing = rules
            .iter()
            .map(|rule| rule.at)
            .filter(|x| *x > bounds.x0 + start_slack && *x < bounds.x1 - 1.0)
            .filter(|x| table_grid::is_ruled(rules, *x, bounds.y0, bounds.y1))
            .collect::<Vec<_>>();
        if crossing.is_empty() {
            output.push(text);
            continue;
        }
        crossing.sort_by(f32::total_cmp);
        crossing.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        if let Some(mut pieces) = starts
            .as_deref()
            .and_then(|starts| split_at_draw_starts(&text, starts, &crossing))
        {
            for piece in &mut pieces {
                inner_wide_gaps::measure_piece(piece, &ranges);
            }
            output.extend(pieces);
            continue;
        }
        // 一つの金額（3 桁ごとに区切った数字）は、字数からの推定では分けない（金額の桁区切りを
        // 通る罫線）。
        if draws_only || single_amount(&text.text) {
            output.push(text);
            continue;
        }
        let fragment = table_cell_text::CellFragment {
            bounds,
            text: text.text.clone(),
            font_size: text.font_size,
        };
        let mut pieces = table_cell_text::split_across_boundaries(
            &fragment,
            &crossing,
            vertical.contains(&text.page),
        )
        .into_iter()
        .map(|piece| ParsedTextElement {
            bounds: piece.bounds,
            text: piece.text,
            ..text.clone()
        })
        .collect::<Vec<_>>();
        if !vertical.contains(&text.page) {
            inner_wide_gaps::measure_estimated(&text, &mut pieces, spacing);
        }
        output.extend(pieces);
    }
    parsed.text_elements = output;
}

/// OCRで補ったページとnativeのページを同じページ順に構築する。
fn build_structured_docx_with_page_ocr(
    parsed: &ParsedDocument,
    ocr_table: &Option<OcrTable>,
    positioned_tables: &[PositionedTable],
    recognized: &BTreeMap<usize, whole_page_ocr::Lines>,
    region_lines: &BTreeMap<usize, Vec<StructuredTextLine>>,
    character_spacing: &SourceCharacterSpacing,
) -> Result<PreparedDocx, ConvertError> {
    build_structured_docx_with_image_payloads(
        parsed,
        ocr_table,
        positioned_tables,
        recognized,
        region_lines,
        &mut None,
        character_spacing,
        Default::default(),
    )
}

/// 任意の所有PNG配列から画像を移し、座標・OCR共通の構築処理を行う。
fn build_structured_docx_with_image_payloads(
    parsed: &ParsedDocument,
    ocr_table: &Option<OcrTable>,
    positioned_tables: &[PositionedTable],
    recognized: &BTreeMap<usize, whole_page_ocr::Lines>,
    region_lines: &BTreeMap<usize, Vec<StructuredTextLine>>,
    image_payloads: &mut Option<Vec<Vec<u8>>>,
    character_spacing: &SourceCharacterSpacing,
    frame_drawings: vertical_pages::Restored,
) -> Result<PreparedDocx, ConvertError> {
    let mut vertical_pages = BTreeMap::new();
    let use_source_sections = recognized.is_empty()
        && region_lines.is_empty()
        // 推定表の互換要約はpositioned_tablesで出力できる。位置不明のOCR表は従来経路で保持する。
        && (ocr_table.is_none() || !positioned_tables.is_empty());
    let pages = text_lines_with_source_layout(
        parsed,
        positioned_tables,
        true,
        use_source_sections.then_some(&mut vertical_pages),
        character_spacing,
        |_| true,
    );
    let mut page_chrome = page_chrome::extract(parsed, &pages, character_spacing);
    if parsed.image_elements.is_empty() && ocr_table.is_none() && page_chrome.takes_all_text(&pages)
    {
        // 同じ見出しだけのページが続く文書では、その見出しが本文になる。
        page_chrome = page_chrome::Plan::default();
    }
    let mut pages = page_chrome::remove(pages, &page_chrome);
    region_ocr::merge_lines(&mut pages, region_lines);
    let text_columns_by_page = pages
        .iter()
        .map(|page| {
            if region_lines.contains_key(&page.page) || vertical_pages.contains_key(&page.page) {
                None
            } else {
                detected_text_columns_for_page(parsed, page, positioned_tables)
            }
        })
        .collect::<Vec<_>>();
    let document_text_columns = (pages.len() == 1)
        .then(|| text_columns_by_page.first().cloned().flatten())
        .flatten();
    if character_spacing.has_widget_anchors() {
        for (page, columns) in pages.iter_mut().zip(&text_columns_by_page) {
            if columns.is_none() {
                source_widget_tabs::join(&mut page.lines);
            }
        }
    }
    let has_lines = !recognized.is_empty()
        || !region_lines.is_empty()
        || !vertical_pages.is_empty()
        || pages
            .iter()
            .any(|page| page.lines.iter().any(|line| !line.text.trim().is_empty()));
    if !has_lines && parsed.image_elements.is_empty() && ocr_table.is_none() {
        return Ok(Docx::new()
            .add_paragraph(Paragraph::new().add_run(text_run("(no extractable content)")))
            .into());
    }
    let can_restore_multi_page_text_columns =
        use_source_sections && pages.len() > 1 && text_columns_by_page.iter().any(Option::is_some);
    let needs_source_table_page_origins = recognized.is_empty()
        && region_lines.is_empty()
        && pages.len() > 1
        && (positioned_tables
            .iter()
            .any(|table| !table.source_cell_runs.is_empty())
            || page_table_bottom::needs_sections(parsed, positioned_tables, &pages));
    let mut chart_drawings = source_chart_package::plan(
        parsed,
        character_spacing,
        &pages,
        positioned_tables.is_empty()
            && parsed.image_elements.is_empty()
            && document_text_columns.is_none(),
        |number| {
            !recognized.contains_key(&number)
                && !region_lines.contains_key(&number)
                && !vertical_pages.contains_key(&number)
        },
    );
    for (page, drawing) in frame_drawings.drawings {
        chart_drawings.entry(page).or_default().push_str(&drawing);
    }
    if can_restore_multi_page_text_columns
        || needs_source_table_page_origins
        || !vertical_pages.is_empty()
    {
        return build_docx_with_page_sections(
            parsed,
            &pages,
            positioned_tables,
            &page_chrome,
            &text_columns_by_page,
            &vertical_pages,
            image_payloads,
            &chart_drawings,
            &frame_drawings.mixed,
            &frame_drawings.gap_table_tiers,
            &frame_drawings.full_height_regions,
        )
        .map(|docx| docx.with_chart_drawings(chart_drawings));
    }

    // 縦書きのページは段組み・柱がページごとに違うので、ページごとの section にする。
    let has_mixed_page_sizes = structured_pages_have_mixed_sizes(parsed, &pages)
        || !page_chrome.is_uniform()
        || (pages.len() > 1
            && pages
                .iter()
                .any(|page| vertical_page(parsed, page.page).is_some()));
    let document_layout_page = if has_mixed_page_sizes {
        pages.last()
    } else {
        pages.first()
    };
    let page_rules = table_rule_topology::PageRules::new(parsed);
    let mut docx = document_layout_page
        .map(|page| {
            structured_docx_with_page_layout(
                parsed,
                positioned_tables,
                page,
                page_chrome.page(page.page),
                &page_rules,
            )
        })
        .unwrap_or_else(Docx::new);
    let base_section_property = docx.document.section_property.clone();
    let leading_single_column_section = document_text_columns
        .as_ref()
        .filter(|layout| layout.has_leading_single_column)
        .map(|_| {
            let mut property = base_section_property.clone();
            property.columns = 1;
            property.section_type = None;
            property
        });
    let column_section_before_trailing = document_text_columns
        .as_ref()
        .filter(|layout| layout.has_trailing_single_column)
        .map(|layout| {
            let mut property = base_section_property.clone();
            property.columns = layout.columns.len();
            property.section_type =
                (layout.has_leading_single_column).then_some(SectionType::Continuous);
            property
        });
    if let Some(layout) = document_text_columns.as_ref() {
        let final_column_count = if layout.has_trailing_single_column {
            1
        } else {
            layout.columns.len()
        };
        docx = apply_column_count_to_docx(docx, final_column_count);
        if layout.has_leading_single_column || layout.has_trailing_single_column {
            docx.document.section_property.section_type = Some(SectionType::Continuous);
        }
    }
    if let Some(page) = document_layout_page {
        docx = add_repeated_page_chrome_to_docx(docx, page_chrome.page(page.page));
    }

    let mut header_media = Vec::new();
    let image_rows = source_image_rows::Source::new(parsed);
    let mut physical_table_pages = BTreeSet::new();
    for (page_index, page) in pages.iter().enumerate() {
        let physical_table = std::cell::Cell::new(false);
        if page_index > 0 && !has_mixed_page_sizes {
            docx = docx.add_paragraph(
                page_end::empty_page(None).add_run(Run::new().add_break(BreakType::Page)),
            );
        }
        if has_mixed_page_sizes && page_index + 1 < pages.len() {
            let section = structured_section_with_page_layout(
                parsed,
                positioned_tables,
                page,
                page_chrome.page(page.page),
                &page_rules,
            );
            let layout = structured_docx_with_page_layout(
                parsed,
                positioned_tables,
                page,
                page_chrome.page(page.page),
                &page_rules,
            )
            .document
            .section_property;
            let (section, pictures) = if let Some(lines) = recognized.get(&page.page) {
                (
                    page_ocr::add_lines(section, lines),
                    HeaderPictures::default(),
                )
            } else {
                let held = add_structured_page_blocks(
                    SectionWithHeaderPictures {
                        section,
                        pictures: HeaderPictures::default(),
                    },
                    parsed,
                    page,
                    positioned_tables,
                    None,
                    StructuredPageSectionRefs {
                        header_pictures: true,
                        physical_page_margin: Some(&layout.page_margin),
                        physical_table: Some(&physical_table),
                        gap_table_tier: frame_drawings.gap_table_tiers.contains(&page.page),
                        full_height_region: frame_drawings
                            .full_height_regions
                            .get(&page.page)
                            .copied(),
                        mixed_divider: frame_drawings.mixed.get(&page.page).copied(),
                        ..Default::default()
                    },
                    None,
                    image_payloads,
                    chart_drawings.contains_key(&page.page),
                    &image_rows,
                    &page_rules,
                )?;
                (held.section, held.pictures)
            };
            docx = append_section_with_repeated_chrome(
                docx,
                section,
                page_chrome.page(page.page),
                &layout,
                pictures,
                &mut header_media,
            )?;
        } else {
            let text_column_layout = (pages.len() == 1)
                .then_some(document_text_columns.as_ref())
                .flatten();
            docx = if let Some(lines) = recognized.get(&page.page) {
                page_ocr::add_lines(docx, lines)
            } else {
                add_structured_page_blocks(
                    docx,
                    parsed,
                    page,
                    positioned_tables,
                    text_column_layout,
                    StructuredPageSectionRefs {
                        leading_single_column: leading_single_column_section.as_ref(),
                        column_before_trailing: column_section_before_trailing.as_ref(),
                        page_end: None,
                        physical_page_margin: Some(&base_section_property.page_margin),
                        physical_table: Some(&physical_table),
                        gap_table_tier: frame_drawings.gap_table_tiers.contains(&page.page),
                        full_height_region: frame_drawings
                            .full_height_regions
                            .get(&page.page)
                            .copied(),
                        band: None,
                        band_cell_right: None,
                        preserve_band_overhang: false,
                        band_top: None,
                        mixed_divider: frame_drawings.mixed.get(&page.page).copied(),
                        ruled_strip_cell: false,
                        vertical_notice_cell: false,
                        raster_text: &[],
                        header_pictures: page_index + 1 == pages.len()
                            && (pages.len() == 1 || has_mixed_page_sizes),
                    },
                    (page_index > 0
                        && !has_mixed_page_sizes
                        && page_chrome.page(page.page).header.is_none()
                        && page_chrome.page(page.page).footer.is_none()
                        && page_chrome.page(page.page).tabbed_footer.is_none())
                    .then_some(&base_section_property.page_margin),
                    image_payloads,
                    chart_drawings.contains_key(&page.page),
                    &image_rows,
                    &page_rules,
                )?
            };
        }
        if physical_table.get() {
            physical_table_pages.insert(page.page);
        }
    }
    if positioned_tables.is_empty()
        && let Some(table) = ocr_table
    {
        table.validate().map_err(ConvertError::InvalidOcrTable)?;
        docx = docx.add_table(docx_table_from_ocr_table(table));
    }
    Ok(PreparedDocx::new(
        prepared_docx::PreparedBody {
            docx,
            chart_drawings,
        },
        document_text_columns
            .into_iter()
            .map(|layout| layout.frame)
            .collect(),
    )
    .with_vertical_tiers(
        vertical_section_tiers(parsed, &pages),
        physical_table_sections(parsed, &pages, &physical_table_pages),
    )
    .with_punctuation_compression(vertical_punctuation::source_compresses(parsed))
    .with_header_media(header_media))
}

/// header の図の中身を外し、部品の中で一意の関係 ID を付ける（梱包のときに media へ戻す）。
fn take_header_media(header: &mut Header, header_media: &mut Vec<(String, Vec<u8>)>) {
    for child in &mut header.children {
        let docx_rs::HeaderChild::Paragraph(paragraph) = child else {
            continue;
        };
        for child in &mut paragraph.children {
            let ParagraphChild::Run(run) = child else {
                continue;
            };
            for child in &mut run.children {
                let docx_rs::RunChild::Drawing(drawing) = child else {
                    continue;
                };
                let Some(docx_rs::DrawingData::Pic(picture)) = drawing.data.as_mut() else {
                    continue;
                };
                if picture.image.is_empty() {
                    continue;
                }
                let id = format!("rIdSectionHeaderImage{}", header_media.len() + 1);
                picture.id.clone_from(&id);
                header_media.push((id, std::mem::take(&mut picture.image)));
            }
        }
    }
}

/// 縦書きのページの header に置く図の run と、位置を決めた枠の段落。
#[derive(Default)]
struct HeaderPictures {
    runs: Vec<Run>,
    frames: Vec<Paragraph>,
}

impl HeaderPictures {
    fn is_empty(&self) -> bool {
        self.runs.is_empty() && self.frames.is_empty()
    }

    /// 図の run を header の先頭の段落の頭に、枠の段落を末尾に加える。
    fn merge(self, header: Option<Header>) -> Header {
        let Self { runs, frames } = self;
        let mut header = header.unwrap_or_default();
        let anchor = !frames.is_empty();
        let first = header.children.iter_mut().find_map(|child| match child {
            docx_rs::HeaderChild::Paragraph(paragraph) => Some(paragraph),
            _ => None,
        });
        if let Some(paragraph) = first {
            for run in runs.into_iter().rev() {
                paragraph
                    .children
                    .insert(0, ParagraphChild::Run(Box::new(run)));
            }
        } else {
            header =
                header.add_paragraph(runs.into_iter().fold(Paragraph::new(), Paragraph::add_run));
        }
        header = frames.into_iter().fold(header, Header::add_paragraph);
        // LibreOffice は枠の段落を後ろの段落に結びつけるので、枠の後ろに空の段落を置く。
        if anchor {
            header = header.add_paragraph(column_break_paragraph_without_break());
        }
        header
    }
}

/// 途中の section と、その header に置く図（section の header は追加時に決まるので、別に持つ）。
struct SectionWithHeaderPictures {
    section: Section,
    pictures: HeaderPictures,
}

impl StructuredPageContainer for SectionWithHeaderPictures {
    fn add_structured_paragraph(mut self, paragraph: Paragraph) -> Self {
        self.section = self.section.add_paragraph(paragraph);
        self
    }

    fn add_structured_table(mut self, table: Table) -> Self {
        self.section = self.section.add_table(table);
        self
    }

    fn add_header_runs(mut self, runs: Vec<Run>, frames: Vec<Paragraph>) -> Self {
        self.pictures.runs.extend(runs);
        self.pictures.frames.extend(frames);
        self
    }
}

/// 段のセルの中身を組む container。
struct BandCell(TableCell);

impl StructuredPageContainer for BandCell {
    fn is_table_cell(&self) -> bool {
        true
    }

    fn add_structured_paragraph(self, paragraph: Paragraph) -> Self {
        Self(self.0.add_paragraph(paragraph))
    }

    fn add_structured_table(self, table: Table) -> Self {
        Self(self.0.add_table(table))
    }
}

/// 科目の行と同じ高さの右の金額だけの行を、科目の行の flow 番号ごとに外す。
///
/// 金額の行は、科目の行のすぐ後の段落で、上端の差が [`ROW_AMOUNT_ALIGNMENT_PT`] 以内、
/// 科目の右端から字の大きさの 2 倍以上右にあるもの。科目は金額だけの行でなく、
/// [`MAX_ROW_LABEL_CHARS`] 字以下とする（2 段組みの本文の左右の行はつながない）。
/// 注記の印がある行では、円の単位を添えた金額も同じ行に置く。
fn attach_row_amounts(
    blocks: &mut Vec<StructuredBlock>,
) -> BTreeMap<usize, Vec<StructuredTextLine>> {
    let mut attached = BTreeMap::<usize, Vec<StructuredTextLine>>::new();
    let mut index = 0;
    while index < blocks.len() {
        let StructuredBlock::Paragraph {
            flow_index, line, ..
        } = &blocks[index]
        else {
            index += 1;
            continue;
        };
        let (flow_index, label) = (*flow_index, line.clone());
        let size = structured_line_max_font_size(&label).max(1.0);
        if is_amount_text(&label.text)
            || label.text.trim().chars().count() > MAX_ROW_LABEL_CHARS
            || label.text.contains('\t')
        {
            index += 1;
            continue;
        }
        let mut right = label.right_x;
        while let Some(StructuredBlock::Paragraph { line: amount, .. }) = blocks.get(index + 1) {
            let note_amount = label.text.trim_start().starts_with('※')
                && ["百万円", "千円", "万円", "円"].into_iter().any(|unit| {
                    amount
                        .text
                        .trim_end()
                        .strip_suffix(unit)
                        .is_some_and(is_amount_text)
                });
            if (amount.top_y - label.top_y).abs() > ROW_AMOUNT_ALIGNMENT_PT
                || amount.left_x < right + 2.0 * size
                || !(note_amount || is_amount_text(&amount.text))
            {
                break;
            }
            right = amount.right_x;
            let amounts = numeric_row_tabs::split_amounts(amount.clone());
            attached.entry(flow_index).or_default().extend(amounts);
            blocks.remove(index + 1);
        }
        index += 1;
    }
    attached
}

/// 科目の行と金額の行を同じ高さとみなす上端の差（pt）と、科目とみなす行の字数の上限。
const ROW_AMOUNT_ALIGNMENT_PT: f32 = 1.5;
const MAX_ROW_LABEL_CHARS: usize = 30;

/// 金額だけの文字列（数字と桁区切り・負の印・空白）か。
fn is_amount_text(text: &str) -> bool {
    let text = text.trim();
    text.chars().any(|ch| ch.is_ascii_digit())
        && text.chars().all(|ch| {
            ch.is_ascii_digit()
                || matches!(
                    ch,
                    ',' | '.' | '△' | '▲' | '-' | ' ' | '　' | '，' | '(' | ')' | '（' | '）'
                )
        })
}

/// 段のセルの中身を組む範囲（左右の x、原点）。`flat` の範囲はその中を段に分けない。
#[derive(Clone, Copy)]
struct BandRange {
    x0: f32,
    x1: f32,
    /// 表を入れる上下の範囲（表の中央の高さで決める）。
    y0: f32,
    y1: f32,
    left: f32,
    flat: bool,
}

impl BandRange {
    /// 表がこの範囲にあるか。段のセルでは、表の左右がその段に収まること（段をまたぐ全幅の表は
    /// 段の外に組む）。
    fn holds_table(&self, bounds: &ParsedBounds) -> bool {
        let (x, y) = ((bounds.x0 + bounds.x1) / 2.0, (bounds.y0 + bounds.y1) / 2.0);
        x > self.x0
            && x < self.x1
            && y > self.y0
            && y < self.y1
            && (self.flat || (bounds.x0 >= self.x0 - 2.0 && bounds.x1 <= self.x1 + 2.0))
    }
}

/// 段を並べる組み方と、それに使うページの行。
///
/// 一部の高さだけを区切る縦罫線でも分けた行（[`StructuredTextPage::band_split_lines`]）で段を
/// 並べられれば、その行を使う。並べられなければ分けない行で試す（分けた行を段に並べずに
/// 組むと、つながっていた左右の行が上下に積まれて長くなる）。
/// 段をまたぐ表のすぐ上で、表の注記とみる短い行の字数の上限。
const TABLE_NOTE_MAX_CHARS: usize = 12;

fn band_layout_with_split_lines<'a>(
    parsed: &ParsedDocument,
    page: &'a StructuredTextPage,
    positioned_tables: &[PositionedTable],
    edges: &[f32],
    range: Option<BandRange>,
    band_page_width: f32,
) -> Option<(std::borrow::Cow<'a, StructuredTextPage>, BandLayout)> {
    let attempt = |candidate: &StructuredTextPage| {
        let mut layout = band_columns(parsed, candidate, positioned_tables, edges, range)?;
        layout.raster_text = pictures_inside_bands(
            parsed,
            candidate,
            &layout,
            range,
            band_page_width,
            positioned_tables,
        )?;
        Some(layout)
    };
    if let Some(split) = &page.band_split_lines {
        // 罫線の無い段間は両側の本文を確かめてあるので、段のセルの中で分けるものも採用できる。
        let gutters = column_bands::unruled_gutters(parsed, page.page, positioned_tables);
        let rules = split
            .rules
            .iter()
            .filter(|rule| !gutters.contains(rule))
            .copied()
            .collect::<Vec<_>>();
        let alternative = StructuredTextPage {
            page: page.page,
            lines: split.lines.clone(),
            band_split_lines: None,
            landscape_prose: None,
            column_rule_x: page.column_rule_x,
            has_charts: page.has_charts,
            positioned_report: page.positioned_report,
        };
        if let Some(layout) = attempt(&alternative)
            && split_rules_have_bands(parsed, &alternative, &rules, &layout, positioned_tables)
        {
            return Some((std::borrow::Cow::Owned(alternative), layout));
        }
    }
    attempt(page).map(|layout| (std::borrow::Cow::Borrowed(page), layout))
}

/// 行を切った罫線ごとに、採用された段の境界か、段内で横に並べられる表か行（段の中の 2 段組。官報 1102）が
/// あることを確かめる。
///
/// ほかの罫線で段組みが成立しても、外れた罫線をまたぐ文字片は同じ段に積まれてしまう。
fn split_rules_have_bands(
    parsed: &ParsedDocument,
    candidate: &StructuredTextPage,
    rules: &[ParsedBounds],
    layout: &BandLayout,
    tables: &[PositionedTable],
) -> bool {
    let page = candidate.page;
    rules.iter().all(|rule| {
        layout
            .bands
            .iter()
            .skip(1)
            .any(|&(edge, _, _)| (edge - rule.x0).abs() <= PARTIAL_EDGE_CLUSTER_PT)
            || layout.bands.iter().any(|&(x0, x1, _)| {
                x0 < rule.x0
                    && rule.x0 < x1
                    && (tables_beside_split_rule(page, rule, x0, x1, tables)
                        || lines_form_columns(parsed, candidate, tables, rule, x0, x1))
            })
    })
}

/// 段 `x0`〜`x1` の行を、一部の高さの縦罫線 `rule` で、段のセルの中でさらに 2 段に並べられるか。
///
/// 並べられない段で行を罫線で切ると、左右の行が上下に積まれて段が長くなる（官報 0270・0391）。
fn lines_form_columns(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    tables: &[PositionedTable],
    rule: &ParsedBounds,
    x0: f32,
    x1: f32,
) -> bool {
    if !column_bands::separates_lines(rule, &page.lines, x0, x1) {
        return false;
    }
    let inner = StructuredTextPage {
        page: page.page,
        lines: page
            .lines
            .iter()
            .filter(|line| {
                let center = (line.left_x + line.right_x) / 2.0;
                x0 < center && center < x1
            })
            .cloned()
            .collect(),
        band_split_lines: None,
        landscape_prose: None,
        column_rule_x: page.column_rule_x,
        has_charts: page.has_charts,
        positioned_report: page.positioned_report,
    };
    let range = BandRange {
        x0,
        x1,
        left: x0,
        ..UNBOUNDED_BAND
    };
    band_columns(parsed, &inner, tables, &[rule.x0], Some(range)).is_some()
}

/// 同じ段の中で、罫線の高さに重なる左右の表を確認する。
fn tables_beside_split_rule(
    page: usize,
    rule: &ParsedBounds,
    x0: f32,
    x1: f32,
    tables: &[PositionedTable],
) -> bool {
    let in_band = |table: &PositionedTable| {
        let bounds = normalized_bounds(table.bounds);
        (table.page == page && bounds.x0 >= x0 - 2.0 && bounds.x1 <= x1 + 2.0).then_some(bounds)
    };
    tables.iter().filter_map(in_band).any(|left| {
        left.x1 <= rule.x0 + 2.0
            && tables.iter().filter_map(in_band).any(|right| {
                right.x0 >= rule.x0 - 2.0
                    && left.y0.max(right.y0).max(rule.y0) < left.y1.min(right.y1).min(rule.y1)
            })
    })
}

/// ページの図（背景を除く）が、どれも図を組める 1 つの段だけに入るか。
///
/// 上下の全幅部分と段セルの組版範囲には重なりがあり、その中の図は二重に出ることがある。
/// 図の中央がちょうど段の境界線にある場合や、横倒しの柱を置く狭い帯にある場合も、段に分けない。
/// 浮動図のうち、元の行で文字と並ぶことを確認できた画像だけを行内に置く。
fn pictures_inside_bands(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    layout: &BandLayout,
    range: Option<BandRange>,
    page_width: f32,
    positioned_tables: &[PositionedTable],
) -> Option<Vec<raster_text_runs::Attachment>> {
    let mut raster_text = Vec::new();
    for (index, image) in parsed
        .image_elements
        .iter()
        .enumerate()
        .filter(|(_, image)| image.page == page.page && !is_page_sized_image(parsed, image))
        .filter(|(_, image)| range.is_none_or(|range| range.holds_table(&image.bounds)))
    {
        let bounds = normalized_bounds(image.bounds);
        let x = f32::midpoint(bounds.x0, bounds.x1);
        let y = f32::midpoint(bounds.y0, bounds.y1);
        let (_, right, left) = layout.bands.iter().copied().find(|&(x0, x1, _)| {
            x > x0
                && x < x1
                && bounds.x0 >= x0 - 1.0
                && bounds.x1 <= x1 + 1.0
                && x1.min(page_width) - x0.max(0.0) > MARGIN_BAND_RATIO * page_width
        })?;
        if y < layout.bottom + BAND_VERTICAL_OVERLAP_PT || y > layout.top - BAND_VERTICAL_OVERLAP_PT
        {
            return None;
        }
        if image_anchor::uses_floating_anchor(image) {
            if range.is_some() || layout.split.is_some() {
                return None;
            }
            let attachment = raster_text_runs::locate(
                parsed,
                page,
                layout,
                positioned_tables,
                index,
                left,
                right.min(page_width),
            )?;
            if raster_text.iter().any(|other| attachment.same_line(other)) {
                return None;
            }
            raster_text.push(attachment);
        }
    }
    Some(raster_text)
}

/// 段セルと上下の全幅部分の組版範囲を境目から広げる幅（pt）。
const BAND_VERTICAL_OVERLAP_PT: f32 = 1.0;

/// [Word の実装仕様](https://learn.microsoft.com/en-us/openspecs/office_standards/ms-oi29500/232ad787-a044-4a52-851d-b4544c285aab)
/// で定められた一行のセル数上限。
const WORD_MAX_CELLS_PER_ROW: usize = 63;

/// 段を並べるページの、中身のある段（左右の範囲と左端、pt）と、段の上・下に全幅で組む行の番号。
struct BandLayout {
    bands: Vec<(f32, f32, f32)>,
    above: Vec<usize>,
    /// 原本の高さと字の位置から復元した全幅注記。
    source_note: Option<Vec<StructuredTextLine>>,
    /// 元の本文行の中に収まる文字画像。
    raster_text: Vec<raster_text_runs::Attachment>,
    below: Vec<usize>,
    /// 段の中身の上端・下端（これより上・下の全幅の表は段の外に組む）。
    top: f32,
    bottom: f32,
    /// 段をまたぐ行で段の中身を上下に分けたとき、その高さ（pt）。`below` の行と、これより下の
    /// 表は、その範囲の中でさらに段に分ける。
    split: Option<f32>,
}

/// 本文の流れの外に敷く、ページ全体を覆う画像か本文に重なる透かしの画像か。
fn is_page_sized_image(parsed: &ParsedDocument, image: &ParsedImageElement) -> bool {
    if overlays::is_overlay(image) {
        return true;
    }
    let Some(page) = parsed
        .pages
        .iter()
        .find(|page| page.page_number == image.page)
    else {
        return false;
    };
    let (width, height) = parsed_page_display_size_points(page);
    let b = normalized_bounds(image.bounds);
    b.x1 - b.x0 >= PAGE_BACKGROUND_RATIO * width && b.y1 - b.y0 >= PAGE_BACKGROUND_RATIO * height
}

/// ページ全体を覆う画像とみなす、ページの幅・高さに対する割合。
const PAGE_BACKGROUND_RATIO: f32 = 0.95;

/// ページの段の区切りとみなす帯の幅の下限の割合と、ページの端の余白の帯とみなす幅の割合。
const MIN_BAND_COLUMN_RATIO: f32 = 0.15;
const MARGIN_BAND_RATIO: f32 = 0.1;
/// 段の中で表の横に置いてよい行の数の上限（それより多いと、表の前に積むと高くなりすぎる）。
const MAX_LINES_BESIDE_TABLE: usize = 3;
/// 一部の高さだけを区切る縦罫線を、同じ区切りとみなす間隔（pt）。
const PARTIAL_EDGE_CLUSTER_PT: f32 = 25.0;
/// 段をまたぐ行を段の外とみなす、段の中身の端との重なりの上限（行の数）。
const SPANNING_OVERLAP_LINES: f32 = 2.0;
/// 段の外の全幅の行と一緒に組む、すぐ上・下の行との間隔の上限（行の数）。
const TITLE_GROUP_LINES: f32 = 1.5;
/// 段の区切り線（ページの高さの大半にわたる縦罫線）で分けたページで、行・表を段ごとに
/// 分けられるとき、その分け方を返す。
///
/// 段組みの section は Word の段の幅を明示できないので、段ごとのセルを横に並べた罫線の無い表に
/// して、原本の段を横に並べる（官報の横長のページの、区切り線で分けた座標の表など）。段を
/// またぐ行は、段の中身の上か下にあれば段の外に全幅で組み、段の中身と高さが重なるなら、その
/// 行がまたぐ区切り線を外して段をまとめる（まとめた段は、セルの中で残りの区切り線で分ける）。
fn band_columns(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    positioned_tables: &[PositionedTable],
    edges: &[f32],
    range: Option<BandRange>,
) -> Option<BandLayout> {
    // 段の区切りをまたぐ図（段を並べると切れる）のあるページは段に分けない。段の中に収まる図は、
    // その段のセルの中に組む。
    if edges.is_empty()
        || parsed.image_elements.iter().any(|image| {
            let bounds = normalized_bounds(image.bounds);
            image.page == page.page
                && !is_page_sized_image(parsed, image)
                && edges
                    .iter()
                    .any(|edge| bounds.x0 < edge - 1.0 && bounds.x1 > edge + 1.0)
        })
    {
        return None;
    }
    let source = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page.page)?;
    let (page_width, _) = parsed_page_display_size_points(source);
    let ruled_landscape = range.is_none()
        && matches!(edges, [separator] if landscape_table_quotes::ruled_divider(parsed, source, *separator));
    let (outer_x0, outer_x1) = range.map_or((f32::NEG_INFINITY, f32::INFINITY), |range| {
        (range.x0, range.x1)
    });
    let tables = positioned_tables
        .iter()
        .filter(|table| {
            table.page == page.page && range.is_none_or(|range| range.holds_table(&table.bounds))
        })
        .map(|table| normalized_bounds(table.bounds))
        .collect::<Vec<_>>();
    let original_edges = edges.to_vec();
    let mut edges = edges.to_vec();
    loop {
        if edges.is_empty() {
            return None;
        }
        let band_of = |x: f32| column_bands::band_of(x, &edges);
        let one_band = |x0: f32, x1: f32| {
            let band = band_of(x0 + 1.0);
            (band_of((x1 - 1.0).max(x0 + 1.0)) == band).then_some(band)
        };
        let mut lefts = BTreeMap::<usize, f32>::new();
        let mut spanning = Vec::new();
        let (mut banded_top, mut banded_bottom) = (f32::NEG_INFINITY, f32::INFINITY);
        for (index, line) in page.lines.iter().enumerate() {
            if !(line.left_x.is_finite() && line.right_x >= line.left_x) {
                return None;
            }
            let (left_x, right_x) = band_span(line, &page.lines, &edges);
            let Some(band) = one_band(left_x, right_x) else {
                spanning.push(index);
                continue;
            };
            // 段をまたぐ表のすぐ上の単位の注記（表の右上の「（単位：円）」。官報 1168）は表のもので、
            // 段の中身ではない。
            let size = structured_line_max_font_size(line);
            if tables.iter().any(|table| {
                one_band(table.x0, table.x1).is_none()
                    && (line.top_y - size - table.y1).abs() <= 1.5 * size
            }) && line.text.trim().chars().count() <= TABLE_NOTE_MAX_CHARS
                && line.text.contains("単位")
            {
                spanning.push(index);
                continue;
            }
            let left = lefts.entry(band).or_insert(line.left_x);
            *left = left.min(line.left_x);
            banded_top = banded_top.max(line.top_y);
            banded_bottom = banded_bottom.min(line.top_y - structured_line_max_font_size(line));
        }
        let mut crossing_tables = Vec::new();
        for bounds in &tables {
            let Some(band) = one_band(bounds.x0, bounds.x1) else {
                crossing_tables.push(*bounds);
                continue;
            };
            let left = lefts.entry(band).or_insert(bounds.x0);
            *left = left.min(bounds.x0);
            banded_top = banded_top.max(bounds.y1);
            banded_bottom = banded_bottom.min(bounds.y0);
        }
        // 段の中身と高さが重なる、段をまたぐ行・表がまたぐ区切り線を外して、やり直す。
        let (mut above, mut below, mut merge) = (Vec::new(), Vec::new(), Vec::new());
        let mut merge_heads = Vec::new();
        // 段の中身の端と 2 行分まで重なる行（表の上の題名など）も、段の外とみなす。
        for index in spanning {
            let line = &page.lines[index];
            let size = structured_line_max_font_size(line);
            let centre = line.top_y - 0.5 * size;
            if centre >= banded_top - SPANNING_OVERLAP_LINES * size {
                above.push(index);
            } else if centre <= banded_bottom + SPANNING_OVERLAP_LINES * size {
                below.push(index);
            } else {
                merge.push((line.left_x, line.right_x));
                merge_heads.push((line.left_x, line.right_x, line.top_y, line.top_y - size));
            }
        }
        // 段の外の全幅の行のすぐ上・下で、その行の幅の中に中央がある行（表の題名の下の期間
        // など）は、題名と一緒に段の外に組む。
        for group in [&mut above, &mut below] {
            loop {
                let joined = page.lines.iter().enumerate().find(|(index, line)| {
                    !group.contains(index)
                        && {
                            let (left_x, right_x) = band_span(line, &page.lines, &edges);
                            one_band(left_x, right_x).is_some()
                        }
                        && group.iter().any(|&member| {
                            let anchor = &page.lines[member];
                            let size = structured_line_max_font_size(anchor).max(1.0);
                            let centre = (line.left_x + line.right_x) / 2.0;
                            centre > anchor.left_x
                                && centre < anchor.right_x
                                && (line.top_y - anchor.top_y).abs() <= TITLE_GROUP_LINES * size
                        })
                });
                let Some((index, _)) = joined else {
                    break;
                };
                group.push(index);
            }
            group.sort_unstable();
        }
        // 段の中身の上・下にある全幅の表は段の外に組み、高さが重なる表だけ段をまとめる。
        let merged_tables = crossing_tables
            .iter()
            .filter(|bounds| bounds.y0 < banded_top - 1.0 && bounds.y1 > banded_bottom + 1.0)
            .copied()
            .collect::<Vec<_>>();
        merge.extend(merged_tables.iter().map(|bounds| (bounds.x0, bounds.x1)));
        if !merge.is_empty() {
            // 段をまたぐ行より上の中身がそこで終わるなら（下の段に掛けた広い箱の見出しなど）、
            // 区切り線を外さずに、その行の上で上下に分けて、それぞれを段に分ける。
            if merge.len() == merge_heads.len()
                && let Some(layout) =
                    split_band_columns(parsed, page, positioned_tables, &edges, range, &merge_heads)
            {
                return Some(layout);
            }
            if merge.len() == merge_heads.len()
                && let Some(layout) = landscape_prose_bands::split(
                    parsed,
                    page,
                    positioned_tables,
                    &edges,
                    range,
                    &merge_heads,
                )
            {
                return Some(layout);
            }
            // 区切りをまたぐ行や表がどれも下の部分だけにあるとき（上の段の囲みの列の下に、
            // 別の位置で左右に分かれた囲みの段が続くページ）は、その上で上下に分け、上を段に、
            // 下をその範囲の中でさらに段に分ける。
            if let Some(layout) = split_above_crossings(
                parsed,
                page,
                positioned_tables,
                &edges,
                range,
                &merge_heads,
                &merged_tables,
            ) {
                return Some(layout);
            }
            // またぐ行や表がどれも上の部分だけにあるとき（全幅の表の下に、一部の高さだけの
            // 区切り線で左右に分かれた部分が続くページ）は、その下で分け、上を全幅に、下を段に
            // する。
            if let Some(layout) = split_below_crossings(
                parsed,
                page,
                positioned_tables,
                &edges,
                range,
                &merge_heads,
                &merged_tables,
            ) {
                return Some(layout);
            }
            let before = edges.len();
            edges.retain(|edge| {
                !merge
                    .iter()
                    .any(|(x0, x1)| *edge > x0 + 1.0 && *edge < x1 - 1.0)
            });
            if edges.len() == before {
                return None;
            }
            continue;
        }
        // 段は本文の段の幅のもの。財務表の金額の列を区切る縦罫線のような狭い帯は、左の段に
        // まとめてやり直す（ページの端の狭い帯（余白の柱など）はそのまま）。
        let bounds_of = |band: usize| {
            let start = if band == 0 {
                outer_x0.max(0.0)
            } else {
                edges[band - 1]
            };
            let end = edges.get(band).copied().unwrap_or(outer_x1.min(page_width));
            (start, end)
        };
        let narrow = lefts.keys().copied().find(|&band| {
            let (start, end) = bounds_of(band);
            let margin = (band == 0 && end < MARGIN_BAND_RATIO * page_width)
                || (band == edges.len() && start > (1.0 - MARGIN_BAND_RATIO) * page_width);
            !margin && end - start < MIN_BAND_COLUMN_RATIO * page_width
        });
        if let Some(band) = narrow {
            edges.remove(if band == 0 { 0 } else { band - 1 });
            continue;
        }
        // 日付などの同じ行が段の上下の両方に寄せられると二重に出るため、通常の順に組む。
        if above.iter().any(|index| below.binary_search(index).is_ok()) {
            return None;
        }
        // 段の中で行と表が横に並ぶ（表の高さの範囲に表の外の行がある）ときは、セルの中で縦に
        // 積むと原本より高くなり、行の高さがページを越えるので、段を並べない。
        let taken = above.iter().chain(&below).copied().collect::<BTreeSet<_>>();
        let removed = original_edges
            .iter()
            .copied()
            .filter(|edge| !edges.contains(edge))
            // 長い段間で分けた段の中の短い段間も、セルの中で行と表を分ける。
            .chain(
                column_bands::unruled_gutters(parsed, page.page, positioned_tables)
                    .into_iter()
                    .map(|gutter| gutter.x0)
                    .filter(|x| !edges.contains(x)),
            )
            .collect::<Vec<_>>();
        let mut beside_counts = BTreeMap::<usize, usize>::new();
        for (index, line) in page.lines.iter().enumerate() {
            if taken.contains(&index) {
                continue;
            }
            let band = band_of(band_span(line, &page.lines, &edges).0 + 1.0);
            let y = line.top_y - 0.5 * structured_line_max_font_size(line);
            let neighbors = || {
                tables
                    .iter()
                    .filter(|table| band_of(table.x0 + 1.0) == band && y > table.y0 && y < table.y1)
            };
            if neighbors()
                .any(|table| stands_beside_table(line.left_x, line.right_x, table, &removed))
                && !(ruled_landscape && neighbors().any(|table| quoted_table_label(line, *table)))
            {
                *beside_counts.entry(band).or_default() += 1;
            }
        }
        // 表の横の短い見出し（縦書きの「教育費」など数行）は、表の前に積んでも高さは変わらない。
        let beside = beside_counts
            .values()
            .any(|count| *count > MAX_LINES_BESIDE_TABLE);
        if lefts.len() < 2 || beside {
            return None;
        }
        return Some(BandLayout {
            bands: lefts
                .into_iter()
                .map(|(band, left)| {
                    let (start, end) = bounds_of(band);
                    let start = if band == 0 { outer_x0 } else { start };
                    let end = if band == edges.len() { outer_x1 } else { end };
                    (start, end, left)
                })
                .collect(),
            above,
            source_note: None,
            raster_text: Vec::new(),
            below,
            top: banded_top,
            bottom: banded_bottom,
            split: None,
        });
    }
}

/// 段をまたぐ行（左右と上端・下端 `heads`）が、その下で区切り線の両側に並ぶ表の見出しのとき
/// （下の段に掛けた広い箱の見出しなど）、段の中身を上下に分ける。
///
/// 見出しの上に中身があれば、一番上のまたぐ行の上で分け、上を段に、下（またぐ行から下）を
/// `below` にする。見出しの上に何も無ければ（箱だけの範囲）、一番下のまたぐ行の下で分け、
/// 上（見出し）を全幅の `above` に、下を段にする。
fn split_band_columns(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    positioned_tables: &[PositionedTable],
    edges: &[f32],
    range: Option<BandRange>,
    heads: &[(f32, f32, f32, f32)],
) -> Option<BandLayout> {
    let cut = heads
        .iter()
        .map(|&(_, _, top, _)| top)
        .fold(f32::NEG_INFINITY, f32::max)
        + SPLIT_SLACK_PT;
    let tables_below = positioned_tables
        .iter()
        .filter(|table| table.page == page.page)
        .map(|table| normalized_bounds(table.bounds))
        .filter(|bounds| range.is_none_or(|range| range.holds_table(bounds)) && bounds.y1 <= cut)
        .collect::<Vec<_>>();
    // 段をまたぐ行の上に横に並んだ表があり、その下に全幅の注記が続くページ（表の下の注記）も、
    // その行の上で上下に分ける。
    let lowest_head = heads
        .iter()
        .map(|&(_, _, top, _)| top)
        .fold(f32::INFINITY, f32::min);
    let tables_above = positioned_tables
        .iter()
        .filter(|table| table.page == page.page)
        .map(|table| normalized_bounds(table.bounds))
        .filter(|bounds| {
            range.is_none_or(|range| range.holds_table(bounds)) && bounds.y0 >= lowest_head
        })
        .collect::<Vec<_>>();
    if !heads_side_by_side_tables(heads, edges, &tables_below)
        && !heads_side_by_side_tables(heads, edges, &tables_above)
    {
        return None;
    }
    let parts =
        parts_at(page, positioned_tables, range, cut).filter(|(_, lower)| !lower.is_empty());
    if let Some((upper, lower)) = parts {
        if upper.is_empty() {
            return heading_above_bands(
                parsed,
                page,
                positioned_tables,
                edges,
                range,
                heads,
                false,
            );
        }
        let banded_upper = band_columns(
            parsed,
            &sub_page(page, &upper),
            positioned_tables,
            edges,
            Some(BandRange {
                y0: cut,
                ..range.unwrap_or(UNBOUNDED_BAND)
            }),
        )
        .filter(|layout| layout.below.is_empty() && layout.split.is_none());
        if let Some(layout) = banded_upper {
            return Some(BandLayout {
                above: layout.above.iter().map(|&index| upper[index]).collect(),
                below: lower,
                bottom: cut,
                split: Some(cut),
                ..layout
            });
        }
    }
    // 見出しの一部の行だけが区切り線をまたぐ囲み（縦書きの公告を組み直したもの）は、見出しの
    // 左右の範囲に収まる上の行を見出しとまとめる。
    heading_above_bands(parsed, page, positioned_tables, edges, range, heads, true)
}

/// 区切りをまたぐ行（`heads`）や表（`tables`）がページの下の部分にだけある区切りを残し、
/// それらの一番上の上端の上で分けて、上を段に、下を `below` にする。上の部分をその区切りで
/// 段に分けられるときだけ。上の部分でもまたがれる区切り（下の段だけの溝など）は外す。
fn split_above_crossings(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    positioned_tables: &[PositionedTable],
    edges: &[f32],
    range: Option<BandRange>,
    heads: &[(f32, f32, f32, f32)],
    tables: &[ParsedBounds],
) -> Option<BandLayout> {
    let single = edges.len() < 2;
    let crossers = heads
        .iter()
        .map(|&(x0, x1, top, _)| (x0, x1, top))
        .chain(tables.iter().map(|b| (b.x0, b.x1, b.y1)))
        .collect::<Vec<_>>();
    // 区切りごとの、またぐものの一番上の上端。
    let reach = |edge: f32| {
        crossers
            .iter()
            .filter(|(x0, x1, _)| *x0 < edge - 1.0 && *x1 > edge + 1.0)
            .map(|&(_, _, top)| top)
            .fold(f32::NEG_INFINITY, f32::max)
    };
    let lowest = edges
        .iter()
        .map(|&edge| reach(edge))
        .fold(f32::INFINITY, f32::min);
    if !lowest.is_finite() {
        return None;
    }
    let kept = edges
        .iter()
        .copied()
        .filter(|&edge| reach(edge) <= lowest)
        .collect::<Vec<_>>();
    // またぐ行の上端から上へ、行も表も分けずに済む高さ（段の囲みの間の空き）を探す。
    let (cut, upper, lower) = (0..=MAX_SPLIT_SEARCH_STEPS).find_map(|step| {
        let cut = lowest + SPLIT_SLACK_PT + step as f32 * SPLIT_SEARCH_STEP_PT;
        let (upper, lower) = parts_at(page, positioned_tables, range, cut)?;
        (!upper.is_empty() && !lower.is_empty()).then_some((cut, upper, lower))
    })?;
    // 区切りが一本だけのページ（左右の段の間の線）は、ほかの分け方（見出しや枠で分けるもの）に
    // 任せる。ただし、下の全幅の表のすぐ上で終わる区切り線（上の部分だけを左右に分ける線）は
    // その表の上で分ける（官報 1168 の財務諸表）。
    if single {
        let divider_ends_above = |edge: f32| {
            parsed.graphics.iter().any(|graphic| {
                let g = normalized_bounds(graphic.bounds);
                graphic.page == page.page
                    && (g.x0 - edge).abs() <= 1.0
                    && (g.x1 - g.x0) <= 1.0
                    && g.y0 >= cut - SPLIT_SLACK_PT - SPLIT_SEARCH_STEP_PT
                    && g.y0 <= cut + MAX_DIVIDER_START_GAP_PT
                    && g.y1 - g.y0 > 0.0
            })
        };
        // 下の部分に、区切りの位置をまたぐ全幅の表があること（またぐ行はその題名）。
        let table_below = |edge: f32| {
            positioned_tables.iter().any(|table| {
                let b = normalized_bounds(table.bounds);
                table.page == page.page
                    && range.is_none_or(|range| range.holds_table(&b))
                    && b.y1 <= cut + SPLIT_SLACK_PT
                    && b.x0 < edge - 1.0
                    && b.x1 > edge + 1.0
            })
        };
        // 上の部分は、表（左右に並ぶ財務諸表）でも罫線の無い本文の段（官報 0569）でもよい。
        // 罫線の無い段間は、またぐ行の上で終わる範囲が見つかっている。
        let gutters = column_bands::unruled_gutters(parsed, page.page, positioned_tables);
        let gutter_ends_above = |edge: f32| {
            gutters.iter().any(|gutter| {
                (gutter.x0 - edge).abs() <= PARTIAL_EDGE_CLUSTER_PT
                    && gutter.y1 > cut
                    && gutter.y0 >= cut - MAX_DIVIDER_START_GAP_PT
            })
        };
        if !kept
            .iter()
            .all(|&edge| gutter_ends_above(edge) || divider_ends_above(edge) && table_below(edge))
        {
            return None;
        }
    }
    let layout = band_columns(
        parsed,
        &sub_page(page, &upper),
        positioned_tables,
        &kept,
        Some(BandRange {
            y0: cut,
            ..range.unwrap_or(UNBOUNDED_BAND)
        }),
    )
    .filter(|layout| layout.below.is_empty() && layout.split.is_none())?;
    Some(BandLayout {
        above: layout.above.iter().map(|&index| upper[index]).collect(),
        below: lower,
        bottom: cut,
        split: Some(cut),
        ..layout
    })
}

/// 区切りをまたぐ行（`heads`）や表（`tables`）がどれも上の部分にあるとき、それらの一番下の
/// 下端の下で分け、上を全幅の `above` に、下を段にする。
fn split_below_crossings(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    positioned_tables: &[PositionedTable],
    edges: &[f32],
    range: Option<BandRange>,
    heads: &[(f32, f32, f32, f32)],
    tables: &[ParsedBounds],
) -> Option<BandLayout> {
    // 全幅の表が区切りの上にあるときだけ（題名の行だけがまたぐページは、従来どおり区切りを外す）。
    if tables.is_empty() {
        return None;
    }
    let lowest = heads
        .iter()
        .map(|&(_, _, _, bottom)| bottom)
        .chain(tables.iter().map(|bounds| bounds.y0))
        .fold(f32::INFINITY, f32::min);
    if !lowest.is_finite() {
        return None;
    }
    // またぐものの下端から下へ、行も表も分けずに済む高さを探す。
    let (cut, upper, lower) = (0..=MAX_SPLIT_SEARCH_STEPS).find_map(|step| {
        let cut = lowest - SPLIT_SLACK_PT - step as f32 * SPLIT_SEARCH_STEP_PT;
        let (upper, lower) = parts_at(page, positioned_tables, range, cut)?;
        (!upper.is_empty() && !lower.is_empty()).then_some((cut, upper, lower))
    })?;
    // 上の部分は、またぐ表とその題名だけ（上の部分にほかの表があれば、それも段に組むべき部分）。
    let other_table_above = positioned_tables.iter().any(|table| {
        let bounds = normalized_bounds(table.bounds);
        table.page == page.page
            && range.is_none_or(|range| range.holds_table(&bounds))
            && bounds.y0 >= cut - SPLIT_SLACK_PT
            && !tables.iter().any(|crossing| {
                (crossing.x0 - bounds.x0).abs() <= 1.0 && (crossing.y1 - bounds.y1).abs() <= 1.0
            })
    });
    if other_table_above {
        return None;
    }
    // 区切りは、分ける高さの下から始まる縦罫線（全幅の表の下だけを左右に分ける線）であること。
    // 上へ伸びていても、伸びた部分が上の部分の中身を分けていなければよい。
    let divider_starts_below = |edge: f32| {
        parsed.graphics.iter().any(|graphic| {
            let g = normalized_bounds(graphic.bounds);
            graphic.page == page.page
                && (g.x0 - edge).abs() <= 1.0
                && (g.x1 - g.x0) <= 1.0
                && g.y1 >= cut - MAX_DIVIDER_START_GAP_PT
                && g.y1 - g.y0 > 0.0
                && (g.y1 <= cut + SPLIT_SLACK_PT + SPLIT_SEARCH_STEP_PT
                    || (g.y0 < cut
                        && divider_reach::clear_above(
                            page,
                            &upper,
                            positioned_tables,
                            range,
                            edge,
                            cut,
                            g.y1,
                        )))
        })
    };
    if !edges.iter().all(|&edge| divider_starts_below(edge)) {
        return None;
    }
    let layout = band_columns(
        parsed,
        &sub_page(page, &lower),
        positioned_tables,
        edges,
        Some(BandRange {
            y1: cut,
            ..range.unwrap_or(UNBOUNDED_BAND)
        }),
    )?;
    let mut above = upper;
    above.extend(layout.above.iter().map(|&index| lower[index]));
    above.sort_unstable();
    Some(BandLayout {
        above,
        below: layout.below.iter().map(|&index| lower[index]).collect(),
        ..layout
    })
}

/// 分ける高さから区切りの縦罫線の上端までの、空いてよい高さ（pt）。
const MAX_DIVIDER_START_GAP_PT: f32 = 40.0;

/// 下の部分との境を探す刻み（pt）と回数（合わせて二、三行分）。
const SPLIT_SEARCH_STEP_PT: f32 = 2.0;
const MAX_SPLIT_SEARCH_STEPS: usize = 40;

/// 一番下のまたぐ行の下で分け、上（見出し）を全幅の `above` に、下を段にした分け方。
/// `within` のときは、上の行がどれも見出しの左右の範囲に収まるときだけ。
fn heading_above_bands(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    positioned_tables: &[PositionedTable],
    edges: &[f32],
    range: Option<BandRange>,
    heads: &[(f32, f32, f32, f32)],
    within: bool,
) -> Option<BandLayout> {
    let cut = heads
        .iter()
        .map(|&(_, _, _, bottom)| bottom)
        .fold(f32::INFINITY, f32::min)
        - SPLIT_SLACK_PT;
    let (heading, rest) = parts_at(page, positioned_tables, range, cut)?;
    let (left, right) = heads.iter().fold(
        (f32::INFINITY, f32::NEG_INFINITY),
        |(left, right), &(x0, x1, _, _)| (left.min(x0), right.max(x1)),
    );
    let outside = |index: &usize| {
        let line = &page.lines[*index];
        let size = structured_line_max_font_size(line);
        line.left_x < left - HEADING_SPAN_SLACK_EM * size
            || line.right_x > right + HEADING_SPAN_SLACK_EM * size
    };
    if rest.is_empty() || (within && heading.iter().any(outside)) {
        return None;
    }
    let layout = band_columns(
        parsed,
        &sub_page(page, &rest),
        positioned_tables,
        edges,
        Some(BandRange {
            y1: cut,
            ..range.unwrap_or(UNBOUNDED_BAND)
        }),
    )?;
    let mut above = heading;
    above.extend(layout.above.iter().map(|&index| rest[index]));
    above.sort_unstable();
    Some(BandLayout {
        above,
        below: layout.below.iter().map(|&index| rest[index]).collect(),
        ..layout
    })
}

/// 見出しとまとめる上の行の、またぐ行の左右の範囲からのはみ出しの上限（字の大きさに対する比。
/// 組み直した縦書きの公告の行は長さがそろわない）。
const HEADING_SPAN_SLACK_EM: f32 = 4.0;

/// 上下の範囲を限らない、段に分ける範囲。
const UNBOUNDED_BAND: BandRange = BandRange {
    x0: f32::NEG_INFINITY,
    x1: f32::INFINITY,
    y0: f32::NEG_INFINITY,
    y1: f32::INFINITY,
    left: 0.0,
    flat: false,
};

/// 高さ `cut` で行を上下に分ける（行の中央の高さで決める）。上の行の下端か下の行の上端が
/// `cut` を越えるとき、または範囲の表が `cut` をまたぐときは分けない。
fn parts_at(
    page: &StructuredTextPage,
    positioned_tables: &[PositionedTable],
    range: Option<BandRange>,
    cut: f32,
) -> Option<(Vec<usize>, Vec<usize>)> {
    let (upper, lower): (Vec<usize>, Vec<usize>) = (0..page.lines.len()).partition(|&index| {
        let line = &page.lines[index];
        line.top_y - 0.5 * structured_line_max_font_size(line) > cut
    });
    let straddles = upper.iter().any(|&index| {
        let line = &page.lines[index];
        line.top_y - structured_line_max_font_size(line) < cut - SPLIT_SLACK_PT
    }) || lower
        .iter()
        .any(|&index| page.lines[index].top_y > cut + SPLIT_SLACK_PT);
    let crosses = positioned_tables.iter().any(|table| {
        let bounds = normalized_bounds(table.bounds);
        table.page == page.page
            && range.is_none_or(|range| range.holds_table(&bounds))
            && bounds.y0 < cut - SPLIT_SLACK_PT
            && bounds.y1 > cut + SPLIT_SLACK_PT
    });
    (!straddles && !crosses).then_some((upper, lower))
}

/// ページの行のうち `indices` の行だけのページ。
fn sub_page(page: &StructuredTextPage, indices: &[usize]) -> StructuredTextPage {
    StructuredTextPage {
        band_split_lines: None,
        landscape_prose: None,
        page: page.page,
        column_rule_x: page.column_rule_x,
        has_charts: page.has_charts,
        positioned_report: page.positioned_report,
        lines: indices
            .iter()
            .map(|&index| page.lines[index].clone())
            .collect(),
    }
}

/// 段をまたぐ行が、どれもその下で区切り線の両側の段に並ぶ表の見出しか（またぐ区切り線ごとに、
/// 左右の段のどちらにも、その段に収まる表がある）。
fn heads_side_by_side_tables(
    heads: &[(f32, f32, f32, f32)],
    edges: &[f32],
    tables_below: &[ParsedBounds],
) -> bool {
    let band_of = |x: f32| column_bands::band_of(x, edges);
    heads.iter().all(|&(x0, x1, _, _)| {
        edges
            .iter()
            .enumerate()
            .filter(|&(_, &edge)| edge > x0 + 1.0 && edge < x1 - 1.0)
            .all(|(index, _)| {
                [index, index + 1].iter().all(|&band| {
                    tables_below.iter().any(|table| {
                        band_of(table.x0 + 1.0) == band && band_of(table.x1 - 1.0) == band
                    })
                })
            })
    })
}

/// 段の中身を上下に分ける高さの、行・表の端とのゆとり（pt）。
const SPLIT_SLACK_PT: f32 = 1.0;

/// 行を段に分ける左右の端。区切り線を字の大きさまでの幅だけ越えて、残りの大半が区切り線の
/// 向こうにある行（中央や右に寄せた行の頭の字が隣の段に掛かったもの）は、越えた分を除く。
/// 同じ高さのすぐ隣に続く行のある行（1 つの行を分けた断片）は除かない。
fn band_span(line: &StructuredTextLine, lines: &[StructuredTextLine], edges: &[f32]) -> (f32, f32) {
    let size = structured_line_max_font_size(line).max(1.0);
    let continued = lines.iter().any(|other| {
        (other.top_y - line.top_y).abs() < 0.5 * size
            && ((other.right_x <= line.left_x && line.left_x - other.right_x <= size)
                || (other.left_x >= line.right_x && other.left_x - line.right_x <= size))
    });
    if continued {
        return (line.left_x, line.right_x);
    }
    let overhang = |inside: f32, outside: f32| {
        outside > 0.0 && outside <= size && inside >= MIN_OVERHANG_REST * outside
    };
    let left = edges
        .iter()
        .copied()
        .find(|&edge| overhang(line.right_x - edge, edge - line.left_x))
        .unwrap_or(line.left_x);
    let right = edges
        .iter()
        .copied()
        .find(|&edge| overhang(edge - left, line.right_x - edge))
        .unwrap_or(line.right_x);
    (left, right)
}

/// 区切り線を越えた分を除く行の、区切り線のこちら側の幅の下限（越えた幅に対する比）。
const MIN_OVERHANG_REST: f32 = 4.0;

/// 段の中の行が表の左右に並ぶか。外した区切り線（段の一部の高さだけをまたぐ行のために外した
/// もの）が行と表の間にあれば、段のセルの中でその区切り線で分けるので、表の横の行ではない。
fn stands_beside_table(left_x: f32, right_x: f32, table: &ParsedBounds, removed: &[f32]) -> bool {
    let removed_between =
        |from: f32, to: f32| removed.iter().any(|edge| (from..=to).contains(edge));
    (right_x <= table.x0 && !removed_between(right_x, table.x0))
        || (left_x >= table.x1 && !removed_between(table.x1, left_x))
}

/// 引用した表にぴったり接する開き括弧・閉じ括弧と、その短い続きだけを識別する。
fn quoted_table_label(line: &StructuredTextLine, table: ParsedBounds) -> bool {
    let em = structured_line_max_font_size(line);
    let label = line.text.trim();
    let width = line.right_x - line.left_x;
    width <= 6. * em + 0.5
        && ((-0.5..=0.5 * em).contains(&(table.x0 - line.right_x))
            && matches!(label, "「" | "『" | "（")
            || (-0.5..=0.5 * em).contains(&(line.left_x - table.x1))
                && label.starts_with(['」', '』', '）']))
}

/// ページの端の狭い帯にある、字数に比べて幅のごく狭い行（横に倒して組んだ柱の字を縦に
/// 積んだもの）を、下から上へ読む 1 つの段落にする。
fn sideways_margin_line(
    lines: &[StructuredTextLine],
    band_width: f32,
    page_width: f32,
) -> Option<Paragraph> {
    if lines.is_empty() || band_width > MARGIN_BAND_RATIO * page_width {
        return None;
    }
    let sideways = lines.iter().all(|line| {
        let size = structured_line_max_font_size(line).max(1.0);
        let chars = line.text.chars().filter(|ch| !ch.is_whitespace()).count();
        chars >= MIN_SIDEWAYS_CHARS
            && line.right_x - line.left_x <= MAX_SIDEWAYS_WIDTH_RATIO * chars as f32 * size
    });
    if !sideways {
        return None;
    }
    let mut lines = lines.iter().collect::<Vec<_>>();
    lines.sort_by(|a, b| a.top_y.total_cmp(&b.top_y));
    let paragraph = lines
        .into_iter()
        .flat_map(|line| &line.runs)
        .fold(Paragraph::new(), |paragraph, run| {
            paragraph.add_run(docx_run_from_structured_run(run))
        });
    Some(paragraph.line_spacing(LineSpacing::new().before(0).after(0)))
}

/// 横に倒した柱とみなす行の字数の下限と、行の幅の上限（横に組んだときの長さ比）。
const MIN_SIDEWAYS_CHARS: usize = 4;
const MAX_SIDEWAYS_WIDTH_RATIO: f32 = 0.3;

/// 表・本文・画像が占める右端を原本座標で求め、表のない段には適用しない。
fn band_content_right_edge(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    tables: &[PositionedTable],
    band: &BandRange,
) -> Option<f32> {
    let table_edge = tables
        .iter()
        .filter(|table| table.page == page.page && band.holds_table(&table.bounds))
        .map(|table| normalized_bounds(positioned_table_layout_bounds(table)).x1)
        .reduce(f32::max)?;
    let line_edges = page.lines.iter().map(|line| line.right_x);
    let image_edges = parsed
        .image_elements
        .iter()
        .filter(|image| image.page == page.page)
        .map(|image| normalized_bounds(image.bounds))
        .filter(|bounds| band.holds_table(bounds))
        .map(|bounds| bounds.x1);
    Some(line_edges.chain(image_edges).fold(table_edge, f32::max))
}

/// 次の段の文字・表・画像が最初に現れる原本座標を、既存の段の割り当て方で求める。
fn band_content_left_edge(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    tables: &[PositionedTable],
    band: &BandRange,
    edges: &[f32],
    taken: &BTreeSet<usize>,
) -> Option<f32> {
    let lines = page.lines.iter().enumerate().filter_map(|(index, line)| {
        let left = band_span(line, &page.lines, edges).0;
        let x = left + 1.0;
        (!taken.contains(&index) && x > band.x0 && x < band.x1).then_some(left)
    });
    let table_bounds = tables
        .iter()
        .filter(|table| table.page == page.page && band.holds_table(&table.bounds))
        .map(|table| normalized_bounds(positioned_table_layout_bounds(table)).x0);
    let image_bounds = parsed
        .image_elements
        .iter()
        .filter(|image| image.page == page.page)
        .map(|image| normalized_bounds(image.bounds))
        .filter(|bounds| band.holds_table(bounds))
        .map(|bounds| bounds.x0);
    lines
        .chain(table_bounds)
        .chain(image_bounds)
        .reduce(f32::min)
}

/// 子の段組み表の格子を親セルに収めるために必要な幅を返す。
fn nested_band_width(cell: &TableCell) -> Option<usize> {
    cell.children
        .iter()
        .filter_map(|child| match child {
            docx_rs::TableCellContent::Table(table)
                if table.rows.len() == 1 && table.grid.len() > 1 =>
            {
                Some(table.grid.iter().copied().fold(0, usize::saturating_add))
            }
            _ => None,
        })
        .max()
}

/// 段ごとの中身をセルに組み、罫線の無い 1 行の表として横に並べる。
#[allow(clippy::too_many_arguments)]
fn add_band_columns<C: StructuredPageContainer>(
    container: C,
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    positioned_tables: &[PositionedTable],
    layout: &BandLayout,
    page_width: f32,
    section_refs: StructuredPageSectionRefs<'_>,
    image_payloads: &mut Option<Vec<Vec<u8>>>,
    image_rows: &source_image_rows::Source<'_>,
    page_rules: &table_rule_topology::PageRules<'_>,
) -> Result<C, ConvertError> {
    let bands = layout.bands.as_slice();
    let origin = section_refs.band.map_or_else(
        || {
            structured_page_left_x(
                parsed,
                positioned_tables,
                page,
                page_rules.left_x(page.page),
            )
        },
        |range| range.left,
    );
    let outer = section_refs
        .band
        .map_or((f32::NEG_INFINITY, f32::INFINITY), |range| {
            (range.x0, range.x1)
        });
    let right_edge = section_refs
        .band
        .map_or(page_width, |range| range.x1.min(page_width));
    let full_width_landscape = right_edge == page_width
        && parsed
            .pages
            .iter()
            .find(|source| source.page_number == page.page)
            .is_some_and(|source| {
                let (width, height) = parsed_page_display_size_points(source);
                width > height
            });
    // 段の上・下の全幅の行は、この範囲の原点で組む（その中は段に分けない）。
    let mut container = container;
    let full_width = |indices: &[usize]| StructuredTextPage {
        band_split_lines: None,
        landscape_prose: None,
        page: page.page,
        column_rule_x: None,
        has_charts: false,
        positioned_report: false,
        lines: indices
            .iter()
            .map(|&index| page.lines[index].clone())
            .collect(),
    };
    // 上下に分けた範囲の中の段は、その範囲の上下の中だけの表を組む。
    let (outer_y0, outer_y1) = section_refs
        .band
        .map_or((f32::NEG_INFINITY, f32::INFINITY), |range| {
            (range.y0, range.y1)
        });
    let flat = BandRange {
        x0: outer.0,
        x1: outer.1,
        y0: outer_y0,
        y1: outer_y1,
        left: origin,
        flat: true,
    };
    let has_table_in = |range: &BandRange| {
        positioned_tables
            .iter()
            .any(|table| table.page == page.page && range.holds_table(&table.bounds))
    };
    // 段の中身より上・下の全幅の行と表。
    let above_range = BandRange {
        y0: layout.top - BAND_VERTICAL_OVERLAP_PT,
        ..flat
    };
    // 段をまたぐ行で上下に分けたときは、下もその範囲の中で段に分ける。
    let below_range = BandRange {
        y1: layout.bottom + BAND_VERTICAL_OVERLAP_PT,
        flat: layout.split.is_none(),
        ..flat
    };
    let has_background = parsed
        .image_elements
        .iter()
        .any(|image| image.page == page.page && is_page_sized_image(parsed, image));
    if !layout.above.is_empty() || has_table_in(&above_range) || has_background {
        let mut above = full_width(&layout.above);
        if let Some(lines) = &layout.source_note {
            above.lines.clone_from(lines);
        }
        container = add_structured_page_blocks(
            container,
            parsed,
            &above,
            positioned_tables,
            None,
            StructuredPageSectionRefs {
                band: Some(above_range),
                band_top: section_refs.band_top,
                ..Default::default()
            },
            None,
            image_payloads,
            false,
            image_rows,
            page_rules,
        )?;
    }
    let taken = layout
        .above
        .iter()
        .chain(&layout.below)
        .copied()
        .collect::<BTreeSet<_>>();
    // ページ全体の画像があるページと横長のページでは、段の字を原本の高さに置く（置かないと、段の最初の
    // 行が柱の下の罫線にかかり、横長のページでは本文が用紙に固定した枠の罫線からずれる。官報 0191・
    // 0330）。段のセルの最初の行の空きは、段の上が全幅の行（柱など）だけならその下端から、段の中に
    // 入れ子にした段なら外側の段の上端から、そうでなければどの段よりも上で始まる行の上端から測る
    // （段の上の表の高さは DOCX で原本と変わり、段の中の表の範囲は原本の罫線の外まで延びることがある
    // ので使わない）。
    let portrait = page_height(parsed, page.page).is_some_and(|height| height > page_width);
    let band_top = (has_background || !portrait)
        .then(|| {
            let page_top = page_height(parsed, page.page).unwrap_or(f32::INFINITY);
            let bottoms = layout
                .above
                .iter()
                .filter(|_| !has_table_in(&above_range))
                .map(|&index| {
                    let line = &page.lines[index];
                    page_top_lines::flow_top(line, page_top) - structured_line_max_font_size(line)
                });
            let tops = page
                .lines
                .iter()
                .enumerate()
                .filter(|(index, _)| !taken.contains(index))
                .map(|(_, line)| line.top_y);
            bottoms
                .reduce(f32::min)
                .or_else(|| {
                    section_refs
                        .band_top
                        .filter(|_| !has_table_in(&above_range))
                })
                .or_else(|| tops.reduce(f32::max))
        })
        .flatten();
    let twips = |points: f32| (points * 20.0).round().max(0.0) as usize;
    let band_edges = bands
        .iter()
        .skip(1)
        .map(|&(x0, _, _)| x0)
        .collect::<Vec<_>>();
    let mut cells = Vec::new();
    let mut grid = Vec::new();
    let mut next_origin = None;
    for (index, &(x0, x1, source_left)) in bands.iter().enumerate() {
        let preserve_band_overhang = next_origin.is_some();
        let left = next_origin.take().unwrap_or(source_left);
        let mut band = BandRange {
            x0,
            x1,
            // 段の中身の上下の範囲の表だけ（上下の全幅の部分や、範囲の外の表は入れない）。
            y0: layout
                .split
                .unwrap_or(layout.bottom - BAND_VERTICAL_OVERLAP_PT)
                .max(outer_y0),
            y1: (layout.top + BAND_VERTICAL_OVERLAP_PT).min(outer_y1),
            left,
            flat: false,
        };
        let band_page = StructuredTextPage {
            band_split_lines: None,
            landscape_prose: None,
            page: page.page,
            column_rule_x: None,
            has_charts: false,
            positioned_report: false,
            lines: page
                .lines
                .iter()
                .enumerate()
                .filter(|(index, line)| {
                    let x = band_span(line, &page.lines, &band_edges).0 + 1.0;
                    !taken.contains(index) && x > x0 && x < x1
                })
                .map(|(_, line)| line.clone())
                .collect(),
        };
        let mut right = bands
            .get(index + 1)
            .map_or(right_edge, |&(_, _, next)| next);
        if full_width_landscape
            && layout.split.is_some()
            && index + 1 == bands.len()
            && let Some(edge) =
                band_content_right_edge(parsed, &band_page, positioned_tables, &band)
            && edge > left
            && edge < right
        {
            // 原本に無い右の余白が Word の表の段幅に食い込まないようにする。
            right = edge;
            band.x1 = edge;
        }
        let mut width = twips(right - left);
        // ページの端の狭い帯に縦に並んだ短い行は、横に倒して組んだ 1 行（横長のページの柱）。
        if let Some(paragraph) = sideways_margin_line(
            &band_page.lines,
            x1.min(page_width) - x0.max(0.0),
            page_width,
        ) {
            cells.push(
                TableCell::new()
                    .width(width, WidthType::Dxa)
                    .vertical_align(VAlignType::Bottom)
                    .text_direction(docx_rs::TextDirectionType::BtLr)
                    .clear_all_border()
                    .add_paragraph(paragraph),
            );
            grid.push(width);
            continue;
        }
        let BandCell(mut cell) = add_structured_page_blocks(
            BandCell(
                TableCell::new()
                    .width(width, WidthType::Dxa)
                    .vertical_align(VAlignType::Top)
                    .clear_all_border(),
            ),
            parsed,
            &band_page,
            positioned_tables,
            None,
            StructuredPageSectionRefs {
                band: Some(band),
                band_cell_right: Some(right),
                preserve_band_overhang,
                raster_text: &layout.raster_text,
                band_top,
                ..Default::default()
            },
            None,
            image_payloads,
            false,
            image_rows,
            page_rules,
        )?;
        if let Some(&(next_x0, next_x1, next_left)) = bands.get(index + 1)
            && let Some(required) = nested_band_width(&cell)
            && required > width
            && let Ok(extra) = i32::try_from(required - width)
        {
            let next_band = BandRange {
                x0: next_x0,
                x1: next_x1,
                left: next_left,
                ..band
            };
            let end = left + required as f32 / 20.0;
            if end < next_x1
                && band_content_left_edge(
                    parsed,
                    page,
                    positioned_tables,
                    &next_band,
                    &band_edges,
                    &taken,
                )
                .is_some_and(|content| twips(end) <= twips(content))
            {
                // 次の段の字が始まるまでの空きを子表へ渡し、段内の本文は元の幅で組む。
                for child in &mut cell.children {
                    if let docx_rs::TableCellContent::Paragraph(paragraph) = child {
                        let indent = paragraph
                            .property
                            .indent
                            .get_or_insert_with(|| docx_rs::Indent::new(None, None, None, None));
                        indent.end = Some(indent.end.unwrap_or(0).saturating_add(extra));
                    }
                }
                cell = cell.width(required, WidthType::Dxa);
                width = required;
                next_origin = Some(end);
            }
        }
        // セルは段落で終える（表だけのセルは Word が開けない）。
        cells.push(cell.add_paragraph(page_end::empty_page(None)));
        grid.push(width);
    }
    let mut leading = twips(bands[0].2 - origin);
    if leading > 0
        && full_width_landscape
        && grid.len() < WORD_MAX_CELLS_PER_ROW
        && cells.iter().all(|cell| {
            cell.children
                .iter()
                .all(|child| matches!(child, docx_rs::TableCellContent::Paragraph(_)))
        })
    {
        // 横長の用紙全体に並ぶ本文は、左の空きも格子に含めて各段の幅を保つ。
        grid.insert(0, leading);
        cells.insert(
            0,
            TableCell::new()
                .width(leading, WidthType::Dxa)
                .clear_all_border()
                .add_paragraph(vertical_table_lanes::gap(1)),
        );
        leading = 0;
    }
    let keep_together = container.is_table_cell()
        && pdf_points_to_twips_f32(layout.top - layout.bottom)
            .is_some_and(|height| height > 0.0 && height < MAX_UNSPLIT_ROW_TWIPS)
        && cells.iter().all(|cell| {
            cell.children
                .iter()
                .any(|child| matches!(child, docx_rs::TableCellContent::Table(_)))
        });
    let row = TableRow::new(cells);
    // 短い並列表の途中でセル内の段が改ページされ、子表の結合セルが欠けるのを防ぐ。
    let row = if keep_together { row.cant_split() } else { row };
    let table = Table::without_borders(vec![row])
        .set_grid(grid)
        .layout(TableLayoutType::Fixed)
        .indent(i32::try_from(leading).unwrap_or(0))
        .margins(TableCellMargins::new().margin(0, 0, 0, 0));
    container = container.add_structured_table(table);
    if !layout.below.is_empty() || has_table_in(&below_range) {
        container = add_structured_page_blocks(
            container,
            parsed,
            &full_width(&layout.below),
            positioned_tables,
            None,
            StructuredPageSectionRefs {
                band: Some(below_range),
                ..Default::default()
            },
            None,
            image_payloads,
            false,
            image_rows,
            page_rules,
        )?;
    }
    Ok(container.add_structured_paragraph(page_end::empty_page(section_refs.page_end)))
}

/// structured page block を追加できる DOCX container を表す。
trait StructuredPageContainer: Sized {
    /// 段の内容が親表のセル内に置かれるか。
    fn is_table_cell(&self) -> bool {
        false
    }

    /// container へ段落を追加する。
    fn add_structured_paragraph(self, paragraph: Paragraph) -> Self;
    /// container へ表を追加する。
    fn add_structured_table(self, table: Table) -> Self;
    /// 浮かせた図だけの run を header の先頭の段落へ、位置を決めた枠の段落を header の末尾へ
    /// 加える（header を持たない container では本文の段落にする）。
    fn add_header_runs(self, runs: Vec<Run>, frames: Vec<Paragraph>) -> Self {
        let mut paragraph = column_break_paragraph();
        paragraph.children.clear();
        let container =
            self.add_structured_paragraph(runs.into_iter().fold(paragraph, Paragraph::add_run));
        frames.into_iter().fold(container, |container, mut frame| {
            frame.property.frame_property = None;
            container.add_structured_paragraph(frame)
        })
    }
}

impl StructuredPageContainer for Docx {
    fn add_structured_paragraph(self, paragraph: Paragraph) -> Self {
        self.add_paragraph(paragraph)
    }

    fn add_header_runs(mut self, runs: Vec<Run>, frames: Vec<Paragraph>) -> Self {
        let extras = HeaderPictures { runs, frames };
        if let Some((_, header)) = self.document.section_property.header.as_mut() {
            let taken = std::mem::replace(header, Header::new());
            *header = extras.merge(Some(taken));
            self
        } else {
            self.header(extras.merge(None))
        }
    }

    fn add_structured_table(self, table: Table) -> Self {
        self.add_table(table)
    }
}

impl StructuredPageContainer for Section {
    fn add_structured_paragraph(self, paragraph: Paragraph) -> Self {
        self.add_paragraph(paragraph)
    }

    fn add_structured_table(self, table: Table) -> Self {
        self.add_table(table)
    }
}

/// PDF 1ページ分の段落・表・画像を指定 container へ追加する。
fn add_structured_page_blocks<C: StructuredPageContainer>(
    mut container: C,
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    positioned_tables: &[PositionedTable],
    text_column_layout: Option<&DetectedTextColumnLayout>,
    section_refs: StructuredPageSectionRefs<'_>,
    uniform_body_margin: Option<&PageMargin>,
    image_payloads: &mut Option<Vec<Vec<u8>>>,
    mut anchor_chart: bool,
    image_rows: &source_image_rows::Source<'_>,
    page_rules: &table_rule_topology::PageRules<'_>,
) -> Result<C, ConvertError> {
    let vertical = vertical_page(parsed, page.page);
    if vertical.is_none()
        && section_refs.band.is_none()
        && section_refs.mixed_divider.is_none()
        && text_column_layout.is_none()
        && !page.has_charts
        && !anchor_chart
        && let Some(plan) = landscape_parallel_tables::plan(parsed, page, positioned_tables)
            .or_else(|| landscape_column_form::plan(parsed, page, positioned_tables, page_rules))
            .or_else(|| landscape_clipped_grids::plan(parsed, page, positioned_tables, page_rules))
            .or_else(|| {
                landscape_regulatory_columns::plan(parsed, page, positioned_tables, page_rules)
            })
            .or_else(|| landscape_stacked_tables::plan(parsed, page, positioned_tables, page_rules))
            .or_else(|| landscape_ruled_prose::plan(parsed, page))
    {
        return Ok(plan.render(container, parsed, image_payloads, section_refs.page_end));
    }
    if vertical.is_none()
        && section_refs.band.is_none()
        && text_column_layout.is_none()
        && !page.has_charts
        && !anchor_chart
        && let Some(plan) = ruled_notice_strips::page_plan(parsed, page, positioned_tables)
    {
        return ruled_notice_strips::render(
            container,
            plan,
            parsed,
            page,
            positioned_tables,
            image_payloads,
            image_rows,
            page_rules,
            section_refs.page_end,
        );
    }
    // 縦書きのページの段（回した座標では上から下へ積んだ段。段ごとに Word の段にする）。
    let vertical_tiers = vertical.map(|vertical| vertical_pages::tiers(parsed, vertical));
    let (band_edges, band_extent) = if section_refs.ruled_strip_cell {
        (Vec::new(), None)
    } else if vertical.is_some() {
        (
            Vec::new(),
            column_bands::band_edge_extent(parsed, page.page, positioned_tables),
        )
    } else {
        column_bands::column_band_edges_and_extent(parsed, page.page, positioned_tables)
    };
    let band_page_width = parsed
        .pages
        .iter()
        .find(|parsed_page| parsed_page.page_number == page.page)
        .map(|parsed_page| parsed_page_display_size_points(parsed_page).0)
        .unwrap_or(f32::MAX);
    // 段を並べられるページは、段ごとのセルを横に並べる（段のセルの中も、その範囲の内側の
    // 区切り線でさらに分ける）。
    // ページの高さの大半にわたる区切り線に加えて、一部の高さだけを区切る縦罫線も段の区切りの
    // 候補にする（上の段の下に全幅の表がある財務表など）。
    // 段のセルの中（段を上下に分けた下の部分、まとめた段など）も、ページと同じ候補で分ける。
    // ただしセルの中では、表の中を通る一部の高さの縦罫線（表の列の区切り）は使わず、左右の
    // どちらにもセルの中の表がある縦罫線（横に並ぶ囲みの間の区切り）と、左右に分かれた本文の行の
    // 並ぶ縦罫線（段の下半分だけの 2 段組。官報 1102）だけを使う。
    let full_width_range = section_refs
        .band
        .is_none_or(|range| range.x0 == f32::NEG_INFINITY && range.x1 == f32::INFINITY);
    let inside_table = |rule: &ParsedBounds| {
        positioned_tables.iter().any(|table| {
            let bounds = normalized_bounds(table.bounds);
            table.page == page.page
                && bounds.x0 + 2.0 < rule.x0
                && rule.x0 < bounds.x1 - 2.0
                && bounds.y0 < rule.y1
                && rule.y0 < bounds.y1
        })
    };
    let tables_beside = |rule: &ParsedBounds| {
        let in_range = |bounds: &ParsedBounds| {
            section_refs
                .band
                .is_none_or(|range| range.holds_table(bounds))
        };
        let side = |left: bool| {
            positioned_tables.iter().any(|table| {
                let bounds = normalized_bounds(table.bounds);
                table.page == page.page
                    && in_range(&bounds)
                    && if left {
                        bounds.x1 <= rule.x0 + 2.0
                    } else {
                        bounds.x0 >= rule.x0 - 2.0
                    }
            })
        };
        side(true) && side(false)
    };
    let candidate_edges = if vertical.is_none() && section_refs.band.is_none_or(|range| !range.flat)
    {
        // 全高の区切り線を優先し、その近くにない一部の高さの区切り線だけを加える。
        let mut xs = band_edges.clone();
        let gutters = column_bands::unruled_gutters(parsed, page.page, positioned_tables);
        for rule in column_bands::partial_band_rules(parsed, page.page, positioned_tables) {
            // 段の下に段をまたぐ行がある段間は、長い段間で分けたセルの中で分ける。
            let usable = if gutters.contains(&rule) {
                !full_width_range
                    || gutters
                        .iter()
                        .all(|other| rule.y1 - rule.y0 >= 0.9 * (other.y1 - other.y0))
            } else {
                full_width_range
                    || (!inside_table(&rule)
                        && (tables_beside(&rule)
                            || section_refs.band.is_some_and(|range| {
                                column_bands::separates_lines(
                                    &rule,
                                    &page.lines,
                                    range.x0,
                                    range.x1,
                                )
                            })))
            };
            if usable
                && !xs
                    .iter()
                    .any(|edge| (edge - rule.x0).abs() <= PARTIAL_EDGE_CLUSTER_PT)
            {
                xs.push(rule.x0);
            }
        }
        xs.sort_by(f32::total_cmp);
        xs
    } else {
        band_edges.clone()
    };
    let range_edges = candidate_edges
        .iter()
        .copied()
        .filter(|edge| {
            section_refs
                .band
                .is_none_or(|range| !range.flat && *edge > range.x0 && *edge < range.x1)
        })
        .collect::<Vec<_>>();
    if section_refs.band.is_none_or(|range| !range.flat)
        && text_column_layout.is_none()
        && !page.has_charts
        && !anchor_chart
        && let Some((band_page, layout)) = band_layout_with_split_lines(
            parsed,
            page,
            positioned_tables,
            &range_edges,
            section_refs.band,
            band_page_width,
        )
    {
        return add_band_columns(
            container,
            parsed,
            &band_page,
            positioned_tables,
            &layout,
            band_page_width,
            section_refs,
            image_payloads,
            image_rows,
            page_rules,
        );
    }
    if vertical.is_none()
        && section_refs.band.is_none()
        && text_column_layout.is_none()
        && !page.has_charts
        && !anchor_chart
        && let Some(plan) = notice_panel_rows::plan(parsed, page, positioned_tables)
    {
        return notice_panel_rows::render(
            container,
            plan,
            parsed,
            page,
            positioned_tables,
            image_payloads,
            image_rows,
            page_rules,
            section_refs.page_end,
        );
    }
    let image_inside_table = if page.lines.is_empty()
        && text_column_layout.is_none()
        && !anchor_chart
        && vertical.is_none()
        && section_refs.band.is_none()
    {
        source_image_rows::inside_enclosing_table(image_rows, page.page, positioned_tables)
    } else {
        None
    };
    let mut anchored_images = if vertical.is_none() && section_refs.band.is_none() {
        source_image_rows::select(
            image_rows,
            page.page,
            positioned_tables,
            text_column_layout.is_some(),
        )
    } else {
        Vec::new()
    };
    // 実段組の行順に並べた行を基準に、表・画像の挿入位置も求める。
    let ordered_lines = column_flow::ordered_lines(&page.lines, text_column_layout)
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
    let page_top = page_height(parsed, page.page).unwrap_or(f32::INFINITY);
    let mut blocks = ordered_lines
        .iter()
        .enumerate()
        .map(|(flow_index, line)| {
            let top_y = page_top_lines::flow_top(line, page_top);
            StructuredBlock::Paragraph {
                top_y,
                flow_index,
                line: StructuredTextLine {
                    top_y,
                    ..line.clone()
                },
                tabs: None,
            }
        })
        .collect::<Vec<_>>();
    for table in positioned_tables.iter().filter(|table| {
        table.page == page.page
            && section_refs
                .band
                .is_none_or(|range| range.holds_table(&table.bounds))
    }) {
        let flow_top_y = table.bounds.y1;
        let top_y = positioned_table_layout_bounds(table).y1;
        let center_x = (table.bounds.x0 + table.bounds.x1) / 2.0;
        blocks.push(StructuredBlock::Table {
            band_rank: column_bands::reading_rank(center_x, &band_edges, band_page_width),
            order_index: if band_edges.is_empty() {
                block_insertion_order_index(&page.lines, flow_top_y)
            } else {
                column_bands::insertion_index_in_band(
                    &ordered_lines,
                    flow_top_y,
                    center_x,
                    &band_edges,
                    band_page_width,
                    band_extent,
                )
            },
            top_y,
            table: table.clone(),
        });
    }
    // 縦書きのページの画像は本文の行の送りに入れず、原本の位置に浮かせて置く。
    let mut vertical_images = Vec::new();
    // 横書きのページ全体を覆う画像は、本文の行の送りに入れず、原本の位置に浮かせて置く（行の
    // 送りに入れると、その画像だけで一ページを使い、本文が次のページへ送られる）。本文より先に
    // 描いたと確かめられた画像（背景）だけを本文の背面に置き、それ以外は原本どおり前面に置く。
    let mut page_backgrounds: Vec<(usize, bool)> = Vec::new();
    for (image_index, image) in parsed
        .image_elements
        .iter()
        .enumerate()
        .filter(|(_, image)| image.page == page.page)
        // 段ごとに組むときは、その範囲の画像だけ。ページ全体の画像は段の上の全幅の範囲で一度だけ。
        .filter(|(_, image)| {
            section_refs.band.is_none_or(|range| {
                let top_flat_range =
                    range.flat && range.y0.is_finite() && range.y1 == f32::INFINITY;
                let page_sized = is_page_sized_image(parsed, image);
                if page_sized && image.first_page_paint {
                    full_width_range && top_flat_range
                } else {
                    range.holds_table(&image.bounds) || (page_sized && top_flat_range)
                }
            })
        })
    {
        if vertical.is_some() {
            vertical_images.push((image_index, image.clone()));
            continue;
        }
        if is_page_sized_image(parsed, image)
            && image_inside_table != Some(image_index)
            && !anchored_images.contains(&image_index)
        {
            page_backgrounds.push((image_index, image.first_page_paint));
            continue;
        }
        if image_inside_table == Some(image_index)
            || anchored_images.contains(&image_index)
            || section_refs
                .raster_text
                .iter()
                .any(|attachment| attachment.index == image_index)
        {
            continue;
        }
        let top_y = image.bounds.y1;
        let center_x = (image.bounds.x0 + image.bounds.x1) / 2.0;
        blocks.push(StructuredBlock::Image {
            band_rank: column_bands::reading_rank(center_x, &band_edges, band_page_width),
            order_index: if band_edges.is_empty() {
                block_insertion_order_index(&page.lines, top_y)
            } else {
                column_bands::insertion_index_in_band(
                    &ordered_lines,
                    top_y,
                    center_x,
                    &band_edges,
                    band_page_width,
                    band_extent,
                )
            },
            top_y,
            image: image.clone(),
            image_index,
        });
    }
    blocks.sort_by(compare_structured_blocks);
    // 回したページの図の横に横倒しで組んだ添え書きは、本文の行にせず図と同じ行に置く。
    let mut image_side_labels = if vertical.is_none() {
        image_side_labels::take(&mut blocks, parsed, page.page)
    } else {
        BTreeMap::new()
    };
    // 段に分けたページや横向きのページの、左右に並ぶ二表を一行に並べる（正立の単純なページの
    // 同じ上端の表は adjacent_source_tables が原本の位置に浮かせる）。
    let source_page = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page.page);
    let rotated = source_page.is_some_and(|source| source.rotation.rem_euclid(360) != 0);
    let landscape = vertical.is_none()
        && source_page.is_some_and(|source| {
            let (width, height) = parsed_page_display_size_points(source);
            width > height
        });
    if vertical.is_none() && (section_refs.band.is_some() || rotated) {
        side_by_side_tables::group(&mut blocks, section_refs.band.is_some());
    }
    let has_vertical_images = !vertical_images.is_empty();
    if let Some(vertical) = vertical
        && has_vertical_images
    {
        let mut runs = Vec::new();
        for (image_index, mut image) in vertical_images {
            if let Some(payloads) = image_payloads {
                image.png_bytes = std::mem::take(&mut payloads[image_index]);
            }
            if let Some(picture) =
                vertical_pages::floating_picture(image, vertical, section_refs.header_pictures)
            {
                runs.push(Run::new().add_image(picture));
            }
        }
        container = if section_refs.header_pictures {
            container.add_header_runs(runs, vertical_caption_frames(parsed, page.page, vertical))
        } else {
            let mut paragraph = column_break_paragraph();
            paragraph.children.clear();
            container.add_structured_paragraph(runs.into_iter().fold(paragraph, Paragraph::add_run))
        };
    }
    for (index, behind) in page_backgrounds {
        let mut image = parsed.image_elements[index].clone();
        if let Some(payloads) = image_payloads.as_deref_mut() {
            image.png_bytes = std::mem::take(&mut payloads[index]);
        }
        image.floating = true;
        overlays::unmark(&mut image);
        let source = parsed
            .pages
            .iter()
            .find(|source| source.page_number == image.page);
        let picture = image_anchor::picture(image, source);
        let picture = if behind {
            picture.relative_height(vertical_pages::FLOATING_PICTURE_MARK)
        } else {
            picture
        };
        container = container.add_structured_paragraph(
            page_end::empty_page(None).add_run(Run::new().add_image(picture)),
        );
    }
    if blocks.is_empty() {
        let paragraph = page_end::empty_page(section_refs.page_end);
        let paragraph = if anchor_chart {
            source_chart_package::mark(paragraph, page.page)
        } else {
            paragraph
        };
        return Ok(container.add_structured_paragraph(paragraph));
    }
    if let Some(index) = image_inside_table {
        let paragraph = page_end::empty_page(None).add_run(source_image_rows::anchored_run(
            parsed,
            index,
            image_payloads,
        ));
        container = container.add_structured_paragraph(paragraph);
    }
    let section_origin_x = section_refs
        .band
        .map(|range| range.left)
        .unwrap_or_else(|| {
            structured_page_left_x(
                parsed,
                positioned_tables,
                page,
                page_rules.left_x(page.page),
            )
        });
    let origin_x = if section_origin_x.is_finite() {
        section_origin_x
    } else {
        0.0
    };
    let source_page = parsed
        .pages
        .iter()
        .find(|parsed_page| parsed_page.page_number == page.page);
    // 段のセルの中では、右の字下げをセルの右端（段の右の区切り線）から測る。
    let page_width = source_page
        .map(|source| parsed_page_display_size_points(source).0)
        .map(|width| {
            section_refs
                .band
                .filter(|range| range.x1.is_finite())
                .map_or(width, |range| range.x1.min(width))
        });
    let plain_page = vertical.is_none() && section_refs.band.is_none();
    if text_column_layout.is_none()
        && plain_page
        && let Some(width) = page_width
    {
        if !page.has_charts
            && anchored_images.is_empty()
            && source_page.is_some_and(|source| source.rotation.rem_euclid(360) == 0)
        {
            body_prose_alignment::align(&mut blocks, origin_x, width);
            body_prose_alignment::align_shared_left(&mut blocks);
            algorithm_comment_tabs::align_steps(&mut blocks, width);
        }
        let count =
            split_body_row_tabs::combine(&mut blocks, origin_x, width, &parsed.embedded_fonts);
        blocks.truncate(count);
    }
    if vertical.is_none()
        && text_column_layout.is_none()
        && section_refs.band.is_some()
        && !section_refs.vertical_notice_cell
        && !page.has_charts
        && !anchor_chart
        && anchored_images.is_empty()
        && section_refs.raster_text.is_empty()
        && let Some(width) = page_width
    {
        let count = split_body_row_tabs::combine_shared_rows(
            &mut blocks,
            origin_x,
            width,
            &parsed.embedded_fonts,
        );
        blocks.truncate(count);
    }
    if section_refs.vertical_notice_cell
        && let Some(width) = page_width
    {
        let count = vertical_notice_cells::join_source_columns(&mut blocks, origin_x, width);
        blocks.truncate(count);
    }
    let sub_tiers = if vertical.is_some() && section_refs.band.is_none() {
        vertical_sub_tiers::stacked(parsed, page.page, positioned_tables)
    } else {
        Vec::new()
    };
    if section_refs.band.is_none()
        && text_column_layout.is_none()
        && !page.has_charts
        && !anchor_chart
        && let Some(vertical) = vertical
    {
        vertical_shared_rows::align(&mut blocks, vertical, page_rules, origin_x);
        if let Some(tiers) = vertical_tiers.as_deref() {
            // 小段の区切りの罫線の上下は別の本文で、一つの行の断片ではない。
            let rules = page_rules
                .rules(vertical.page_number)
                .iter()
                .copied()
                .filter(|rule| {
                    let bounds = normalized_bounds(rule.bounds);
                    !sub_tiers.iter().any(|split| split.rule == bounds)
                })
                .collect::<Vec<_>>();
            vertical_row_pieces::join(&mut blocks, vertical, tiers, origin_x, &rules);
        }
    }
    // 同じ高さの科目と金額（間を大きく空けて分けた行の断片）は、1 つの段落にして金額を右揃えの
    // タブで置く（別の段落にすると縦に積まれ、行が倍の高さになる）。
    let row_amounts = if vertical.is_none() && text_column_layout.is_none() {
        attach_row_amounts(&mut blocks)
    } else {
        BTreeMap::new()
    };
    let leading_section_end = text_column_layout
        .zip(section_refs.leading_single_column)
        .and_then(|(layout, _)| {
            blocks.iter().position(|block| {
                matches!(
                    block,
                    StructuredBlock::Paragraph { flow_index, .. }
                        if *flow_index == layout.column_start_index()
                )
            })
        })
        .and_then(|first_column_block| first_column_block.checked_sub(1));
    let adjacent_tables = if plain_page {
        adjacent_source_tables::select(
            &mut blocks,
            source_page,
            text_column_layout.is_some(),
            || table_rule_topology::page(parsed, page.page),
        )
    } else {
        vec![None; blocks.len()]
    };
    let block_count = blocks.len();
    if block_count == 0 {
        return Ok(container.add_structured_paragraph(page_end::empty_page(section_refs.page_end)));
    }
    if section_refs.band.is_none()
        && section_refs.mixed_divider.is_none()
        && section_refs.raster_text.is_empty()
        && (!has_vertical_images || section_refs.header_pictures)
        && !page.has_charts
        && !anchor_chart
        && let Some(vertical) = vertical
        && let Some(tiers) = vertical_tiers.as_deref()
        && let Some(margin) = section_refs.physical_page_margin
        && let Some(placed) = section_refs.physical_table
        && let Some(plan) = match section_refs.full_height_region {
            Some(region) => vertical_comparison_table::region_plan(
                &blocks, vertical, margin, page_rules, region,
            ),
            None => vertical_comparison_table::page_plan(
                &blocks,
                vertical,
                tiers,
                margin,
                page_rules,
                section_refs.gap_table_tier,
            ),
        }
    {
        for (gap, table) in plan {
            if gap > 0 {
                container = container.add_structured_paragraph(vertical_table_lanes::gap(gap));
            }
            container = container.add_structured_table(table);
        }
        if let Some(boundary) = page_end::after_table(section_refs.page_end, true) {
            container = container.add_structured_paragraph(boundary);
        }
        placed.set(true);
        return Ok(container);
    }
    let terminal_gap = uniform_body_margin
        .filter(|_| {
            plain_page
                && text_column_layout.is_none()
                && anchored_images.is_empty()
                && !page.has_charts
                && !anchor_chart
        })
        .zip(source_page.filter(|source| source.rotation.rem_euclid(360) == 0))
        .and_then(|(margin, source)| terminal_body_gap::correction(&blocks, source.height, margin));
    let mut field_rows = page_width
        .filter(|_| {
            plain_page
                && block_count >= 8
                && terminal_gap.is_none()
                && text_column_layout.is_none()
                && anchored_images.is_empty()
                && !page.has_charts
                && !anchor_chart
                && leading_section_end.is_none()
                && section_refs.page_end.is_none()
                && row_amounts.is_empty()
                && blocks
                    .iter()
                    .all(|block| matches!(block, StructuredBlock::Paragraph { .. }))
        })
        .map(|width| repeated_body_fields::select(&blocks, origin_x, width))
        .unwrap_or_default()
        .into_iter()
        .peekable();
    let mut pending_field: Option<(repeated_body_fields::Row, StructuredTextLine, u32)> = None;
    // 縦書きの段の次の段で始まる表の前は改段の段落で区切られるので、空きの段落を足さない
    // （段の末尾を埋めた表の後の空きの段落が次の段へあふれ、次の表を次のページへ送る）。
    // 空きの高さは原本の前のブロックの下端から次の表の上端まで（1pt 以上）。
    let gap_after_block = blocks
        .iter()
        .enumerate()
        .map(|(index, block)| match blocks.get(index + 1) {
            Some(next @ StructuredBlock::Table { .. })
                if vertical.is_none_or(|vertical| {
                    vertical_pages::tier_of(vertical, next.top_y())
                        <= vertical_pages::tier_of(vertical, block.top_y())
                }) =>
            {
                let gap = (block.bottom_y() - next.top_y()).max(1.0);
                Some(pdf_points_to_twips(gap).map_or(20, |twips| twips as u32))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let paragraph_after_spacing = block_after_spacing::paragraph_after_spacing(&blocks, vertical);
    let leading_table_spacings = (parsed.page_count == 1
        && plain_page
        && text_column_layout.is_none()
        && anchored_images.is_empty()
        && adjacent_tables.iter().all(Option::is_none))
    .then(|| leading_table_paragraphs::spacings(&blocks, &paragraph_after_spacing))
    .flatten();
    let source_chart_page = if page.has_charts && text_column_layout.is_none() && plain_page {
        source_page
    } else {
        None
    };
    let mut previous_line: Option<StructuredTextLine> = None;
    // 直前の段落に引いた帯。下の罫線が広げる分を次の段落の前の空きから引く。
    let mut previous_band: Option<ruled_bands::Band> = None;
    let mut previous_nonparagraph_bottom_y: Option<f32> = None;
    // 直前の図の、ブロックの番号と下端。
    let mut previous_image: Option<(usize, f32)> = None;
    // 直前にまとめて出した表の、原本の下端。続く表との空きは、段落前の空きでは置けない。
    let mut planned_table_bottom: Option<f32> = None;
    // 原本で前の行と縦に重なった行も Word では 1 行分を取る。はみ出た分をこの後の行間から返す。
    let mut overlap_debt = 0u32;
    // 縦書きの段の、最後に組んだ表・画像の下端（その後の段落を組んでも残す）。
    let mut last_nonparagraph_bottom_y: Option<f32> = None;
    let mut previous_inline_table = None;
    let mut carries_table_bottom = false;
    let mut previous_column_index = 0usize;
    // 縦書きの最初の段の上端（ほかの段の上端は 1 段の高さずつ下）。
    let vertical_top = blocks
        .iter()
        .map(StructuredBlock::top_y)
        .filter(|value| value.is_finite())
        .map(|value| {
            vertical.map_or(value, |vertical| {
                vertical_pages::in_first_tier(vertical, value)
            })
        })
        .fold(f32::NEG_INFINITY, f32::max);
    // 段の後に続ける全高の範囲だけは、前の段の最後の行の下端から始まる。
    let region_top = vertical
        .zip(section_refs.full_height_region)
        .and_then(|(page, region)| vertical_region_top::region_top(page, &region, &blocks));
    let tier_top = |page: &ParsedPage, tier: usize| {
        region_top
            .filter(|_| tier + 1 == vertical_pages::tier_count(page))
            .unwrap_or_else(|| vertical_pages::tier_top(page, vertical_top, tier))
    };
    // 縦書きの段の左端（最初の段は section の原点）。
    let tier_origin = |tier: usize| {
        vertical_tiers
            .as_ref()
            .and_then(|tiers| tiers.get(tier))
            .filter(|_| tier > 0)
            .map_or(origin_x, |(x0, _)| *x0)
    };
    let mut prose_tables = vertical
        .filter(|_| {
            section_refs.band.is_none()
                && section_refs.leading_single_column.is_none()
                && text_column_layout.is_none()
                && !anchor_chart
                && anchored_images.is_empty()
        })
        .map(|page| {
            vertical_table_prose::plans(
                &blocks,
                page,
                page_rules,
                tier_origin,
                section_refs.page_end.is_some(),
            )
        })
        .unwrap_or_default();
    let mut terminal_table_lanes = vertical
        .filter(|_| {
            section_refs.band.is_none()
                && section_refs.leading_single_column.is_none()
                && section_refs.page_end.is_none()
                && text_column_layout.is_none()
                && row_amounts.is_empty()
                && !anchor_chart
                && anchored_images.is_empty()
        })
        .and_then(|page| vertical_table_lanes::plan(&blocks, page, page_rules, origin_x));
    let mut tier_table_lanes = vertical
        .zip(vertical_tiers.as_deref())
        .filter(|_| {
            section_refs.band.is_none()
                && text_column_layout.is_none()
                && !anchor_chart
                && !page.has_charts
        })
        .map(|(page, tiers)| {
            vertical_side_prose::plans(&blocks, page, page_rules, tiers, tier_origin)
        })
        .unwrap_or_default();
    // 行の中の囲みは、囲みの前後の本文と同じ送り幅の一行の表にする（官報 0005・1321）。
    if let (Some(page), Some(tiers)) = (vertical, vertical_tiers.as_deref())
        && section_refs.band.is_none()
        && text_column_layout.is_none()
        && !anchor_chart
    {
        for (first, plan) in vertical_box_bands::plans(&blocks, page, tiers, tier_origin) {
            let taken = tier_table_lanes
                .range(..=plan.last)
                .any(|(_, other)| other.last >= first);
            if !taken {
                tier_table_lanes.insert(first, plan);
            }
        }
    }
    if let Some(page) = vertical {
        tier_table_lanes.extend(vertical_sub_tiers::plans(
            &blocks,
            page,
            &sub_tiers,
            tier_origin,
            |tier| tier_top(page, tier),
        ));
    }
    if let Some(band) = section_refs.band.filter(|band| !band.flat)
        && row_amounts.is_empty()
        && section_refs.raster_text.is_empty()
        && let Some(source) = source_page
        && [band.x0, band.x1]
            .into_iter()
            .any(|x| landscape_table_quotes::ruled_divider(parsed, source, x))
    {
        tier_table_lanes.extend(landscape_table_quotes::plans(
            &blocks,
            origin_x,
            band.x1.min(band_page_width),
        ));
    }
    // 縦書きと囲みが同居する複数段では、ページ全体で推定した寄せを使うと
    // 段の幅とずれるため、段の原点からの字下げで原本の位置を保つ。
    let mixed_prose_tiers = section_refs.mixed_divider.is_some()
        && vertical_tiers.as_ref().is_some_and(|tiers| tiers.len() > 1);
    // 縦書きの複数段では、回したページの中央は段の中の位置ではない。ページ全体で中央寄せと
    // 推定した行も段の原点からの字下げで組む（中央の字下げが段の外へ負に出るのを防ぐ）。
    let vertical_tiered = vertical.is_some_and(|page| vertical_pages::tier_count(page) > 1);
    if let Some(divider) = section_refs.mixed_divider {
        tier_table_lanes.extend(vertical_mixed_layout::plans(&blocks, divider, origin_x));
    }
    let mut pending_vertical_table: Option<vertical_table_prose::Pending> = None;
    let mut leading_tier_gap = vertical.is_some();
    let table_page = vertical.is_none()
        && numeric_row_tabs::is_table_page(blocks.iter().filter_map(|block| match block {
            StructuredBlock::Paragraph { line, .. } => Some(line),
            _ => None,
        }));
    let rule_edges = numeric_row_tabs::vertical_edges(page_rules.rules(page.page).iter().copied());
    let fill_areas = filled_boxes::areas(parsed, page.page);
    let mut blocks = blocks.into_iter().enumerate().peekable();
    while let Some((mut block_index, block)) = blocks.next() {
        if terminal_table_lanes
            .as_ref()
            .is_some_and(|plan| block_index == plan.first)
        {
            let plan = terminal_table_lanes.take().expect("terminal table lanes");
            container = container.add_structured_table(plan.table);
            break;
        }
        if pending_vertical_table.is_none()
            && let Some(plan) = tier_table_lanes.remove(&block_index)
        {
            leading_tier_gap = false;
            // 次の段で始まる一行の表（段の頭の囲みと、その行の前後の本文）は、先に改段する。
            if let Some(vertical) = vertical {
                let tier = vertical_pages::tier_of(vertical, block.top_y());
                if tier > previous_column_index {
                    container = container.add_structured_paragraph(column_break_paragraph());
                    previous_column_index = tier;
                }
            }
            if plan.before > 0 {
                container =
                    container.add_structured_paragraph(vertical_table_lanes::gap(plan.before));
            }
            container = container.add_structured_table(plan.table);
            if let Some(boundary) =
                page_end::after_table(section_refs.page_end, plan.last + 1 == block_count)
            {
                container = container.add_structured_paragraph(boundary);
            }
            for _ in block_index..plan.last {
                blocks.next();
            }
            previous_line = None;
            previous_nonparagraph_bottom_y = Some(plan.bottom);
            planned_table_bottom = Some(plan.bottom);
            continue;
        }
        let planned_bottom = planned_table_bottom.take().filter(|&bottom| {
            vertical.is_some_and(|page| {
                vertical_pages::tier_of(page, bottom)
                    == vertical_pages::tier_of(page, block.top_y())
            })
        });
        // 縦書きの最初の段が、ほかの段より下から始まるときは（題字の図の下から始まる目次など）、
        // その空きを空きの高さの空の段落で置く（LibreOffice は縦書きの section の最初の段落の
        // 段落前の空きを、ほかの段の頭にも足してしまう）。
        if let Some(vertical) = vertical
            && std::mem::take(&mut leading_tier_gap)
            && vertical_pages::tier_of(vertical, block.top_y()) == 0
            && let Some(gap) =
                pdf_vertical_blank_gap_between_y(tier_top(vertical, 0), block.top_y())
                    .filter(|gap| *gap > 0)
        {
            container = container.add_structured_paragraph(
                Paragraph::new().line_spacing(
                    LineSpacing::new()
                        .before(0)
                        .after(0)
                        .line(i32::try_from(gap).unwrap_or(i32::MAX))
                        .line_rule(docx_rs::LineSpacingType::Exact),
                ),
            );
        }
        // 縦書きの表・画像が次の段で始まるときは、先に改段する。
        if let Some(vertical) = vertical
            && !matches!(block, StructuredBlock::Paragraph { .. })
        {
            let tier = vertical_pages::tier_of(vertical, block.top_y());
            if tier > previous_column_index {
                container = container.add_structured_paragraph(column_break_paragraph());
                previous_column_index = tier;
                previous_line = None;
                previous_nonparagraph_bottom_y = None;
            }
        }
        match block {
            StructuredBlock::Paragraph {
                flow_index,
                mut line,
                tabs,
                ..
            } => {
                if let Some((row, label, before)) = pending_field.take() {
                    container = container.add_structured_table(row.table(&label, &line, before));
                    previous_line = Some(line);
                    continue;
                }
                if let Some(row) = field_rows.next_if(|row| row.index == block_index) {
                    let before =
                        pdf_vertical_blank_gap_twips(previous_line.as_ref(), &line).unwrap_or(0);
                    pending_field = Some((row, line, before));
                    continue;
                }
                if (block_index != 0 || page.positioned_report)
                    && let Some(paragraphs) = source_chart_page.and_then(|source| {
                        source_chart_labels::paragraphs(&line, source).or_else(|| {
                            if !page.positioned_report {
                                return None;
                            }
                            let baseline = source_widget_tabs::baseline(&line)?;
                            let (width, height) = parsed_page_display_size_points(source);
                            let widget = source_widget_tabs::paragraph(&mut line, origin_x, width)?;
                            let widget = position_structured_paragraph(
                                widget,
                                &line,
                                origin_x,
                                Some(width),
                                Some(section_origin_x),
                            );
                            source_chart_labels::frame(
                                widget,
                                origin_x,
                                width,
                                baseline,
                                structured_line_max_font_size(&line),
                                height,
                            )
                            .map(|frame| vec![frame])
                        })
                    })
                {
                    if block_index == 0 {
                        let mut first = page_end::empty_page(None);
                        if std::mem::take(&mut anchor_chart) {
                            first = source_chart_package::mark(first, page.page);
                        }
                        container = container.add_structured_paragraph(first);
                    }
                    for mut paragraph in paragraphs {
                        if std::mem::take(&mut anchor_chart) {
                            paragraph = source_chart_package::mark(paragraph, page.page);
                        }
                        container = container.add_structured_paragraph(paragraph);
                    }
                    if block_index + 1 == block_count && section_refs.page_end.is_some() {
                        container = container
                            .add_structured_paragraph(page_end::empty_page(section_refs.page_end));
                    }
                    continue;
                }
                let column_layout =
                    text_column_layout.filter(|layout| layout.contains_column_line(flow_index));
                let column_index = if let Some(vertical) = vertical {
                    vertical_pages::tier_of(vertical, line.top_y)
                } else {
                    column_layout
                        .map(|layout| layout.column_index(&line))
                        .unwrap_or(0)
                };
                let starts_new_column = column_index > previous_column_index;
                if starts_new_column {
                    previous_line = None;
                    previous_nonparagraph_bottom_y = None;
                }
                previous_column_index = column_index;
                let column_origin_twips = column_layout
                    .zip(page_width)
                    .and_then(|(layout, page_width)| layout.frame.origin(page_width, column_index));
                // 上段の表の脇の下段の本文は、表の下端からの字下げで組む。
                let paragraph_origin_x = pending_vertical_table
                    .as_ref()
                    .and_then(|pending| pending.plan.prose_origin())
                    .or_else(|| column_origin_twips.map(|origin| (origin / 20.0) as f32))
                    .unwrap_or_else(|| tier_origin(column_index));
                // 段のセルの中の中央の行は、原本の位置の左の字下げで組む（ページの原点で中央を
                // 求めると、右の字下げがセルの幅を越える）。表の脇の本文のセルも同じ。
                if column_layout.is_some()
                    || section_refs.band.is_some() && line.alignment == ParagraphAlignment::Center
                    || vertical_tiered
                    || mixed_prose_tiers
                    || pending_vertical_table.is_some()
                {
                    line.alignment = ParagraphAlignment::Left;
                }
                let continuation = tabs
                    .as_ref()
                    .and_then(split_body_row_tabs::Stops::continuation_position);
                let source_tabs = tabs.map(|tabs| tabs.paragraph(&line)).or_else(|| {
                    if column_layout.is_none()
                        && vertical.is_none()
                        && let Some(size) = source_page.map(parsed_page_display_size_points)
                        && let Some(head) =
                            running_head_tabs::paragraph(&mut line, paragraph_origin_x, size)
                    {
                        return Some(head);
                    }
                    column_layout
                        .filter(|layout| layout.column_rule_x.is_some())
                        .zip(column_origin_twips)
                        .and_then(|(layout, origin)| {
                            source_column_tabs::paragraph(
                                &line,
                                origin,
                                layout.frame.right_edge_twips(column_index)?,
                            )
                        })
                        .or_else(|| {
                            if column_layout.is_some() || !plain_page {
                                return None;
                            }
                            body_fragment_tabs::paragraph(
                                &line,
                                f64::from(pdf_points_to_indent_twips(origin_x)?),
                                pdf_points_to_twips(page_width?)? as f64,
                                &parsed.embedded_fonts,
                            )
                        })
                        .or_else(|| {
                            if column_layout.is_some() {
                                return None;
                            }
                            let origin = f64::from(pdf_points_to_indent_twips(origin_x)?);
                            let end =
                                pdf_points_to_twips(section_refs.band_cell_right.or(page_width)?)?
                                    as f64;
                            let paragraph = numeric_row_tabs::paragraph(
                                &line,
                                origin,
                                end,
                                table_page,
                                &rule_edges,
                            )
                            .or_else(|| {
                                numeric_row_tabs::filled_paragraph(&line, origin, end, &fill_areas)
                            })?;
                            // タブは段落の左端から測る。
                            line.alignment = ParagraphAlignment::Left;
                            Some(paragraph)
                        })
                });
                let raster_paragraph = section_refs
                    .raster_text
                    .iter()
                    .find(|attachment| attachment.matches(&line))
                    .map(|attachment| attachment.paragraph(&mut line, parsed, image_payloads));
                let mut paragraph = position_structured_paragraph(
                    raster_paragraph
                        .or_else(|| {
                            page_width
                                .filter(|_| text_column_layout.is_none() && plain_page)
                                .and_then(|width| {
                                    source_widget_tabs::paragraph(&mut line, origin_x, width)
                                })
                                .or(source_tabs)
                        })
                        .unwrap_or_else(|| line_runs(&line, vertical.is_some())),
                    &line,
                    paragraph_origin_x,
                    page_width,
                    Some(section_origin_x),
                );
                for amount in row_amounts.get(&flow_index).into_iter().flatten() {
                    if let Some(position) =
                        pdf_points_to_indent_twips(amount.right_x - paragraph_origin_x)
                            .and_then(|twips| usize::try_from(twips).ok())
                    {
                        paragraph = paragraph
                            .add_tab(Tab::new().val(TabValueType::Right).pos(position))
                            .add_run(Run::new().add_tab());
                        paragraph = amount.runs.iter().fold(paragraph, |paragraph, run| {
                            paragraph.add_run(docx_run_from_structured_run(run))
                        });
                    }
                }
                if let Some(position) = continuation
                    && let Some(first) =
                        pdf_points_to_indent_twips((line.left_x - paragraph_origin_x).max(0.))
                    && first < position
                {
                    paragraph = paragraph.indent(
                        Some(position),
                        Some(docx_rs::SpecialIndentType::Hanging(position - first)),
                        None,
                        None,
                    );
                }
                if let Some(indent) =
                    column_origin_twips
                        .zip(page_width)
                        .and_then(|(origin, width)| {
                            paragraph_anchor::column_indent(
                                line.left_x,
                                line.right_x,
                                origin,
                                width,
                            )
                        })
                {
                    paragraph = paragraph.indent(Some(indent), None, None, None);
                }
                if section_refs.preserve_band_overhang
                    && line.alignment == ParagraphAlignment::Left
                    && let Some(overhang) =
                        pdf_points_to_indent_twips(paragraph_origin_x - line.left_x)
                    && overhang > 0
                {
                    // 段の境界に掛かる見出しも、確認した原本と同じ左端に置く。
                    paragraph = paragraph.indent(Some(-overhang), None, None, None);
                }
                for image_index in anchored_images.drain(..) {
                    paragraph = paragraph.add_run(source_image_rows::anchored_run(
                        parsed,
                        image_index,
                        image_payloads,
                    ));
                }
                if starts_new_column {
                    last_nonparagraph_bottom_y = None;
                } else if vertical.is_some() && previous_nonparagraph_bottom_y.is_some() {
                    last_nonparagraph_bottom_y = previous_nonparagraph_bottom_y;
                }
                let before = terminal_gap
                    .filter(|(index, _)| *index == block_index)
                    .map(|(_, before)| before)
                    .or_else(|| {
                        let before = overlap_carried_gap_twips(
                            previous_line.as_ref(),
                            &line,
                            &mut overlap_debt,
                        )?;
                        // 段を表のセルに入れる横書きでは、同じ段の原本行間にルビを収める。
                        Some(if vertical.is_none() && !full_width_range {
                            ruby::reuse_source_space_before(before, &line.runs)
                        } else {
                            // 縦書きで、前の行が前の表の下（表の行の範囲の中）に置かれていたときは、
                            // その行は表の後に送られるので、空きは表の端から測る（官報 0043 の表の
                            // 下の「とある」の後の括弧）。
                            vertical_paragraph_gap_after_table(
                                vertical.is_some(),
                                if vertical.is_some() {
                                    ruby::absorb_space_before(before, &line.runs)
                                } else {
                                    before
                                },
                                last_nonparagraph_bottom_y,
                                line.top_y,
                            )
                        })
                    })
                    .or_else(|| {
                        previous_nonparagraph_bottom_y.and_then(|bottom_y| {
                            pdf_vertical_blank_gap_between_y(bottom_y, line.top_y)
                        })
                    })
                    .or_else(|| {
                        section_refs
                            .band_top
                            .filter(|_| block_index == 0)
                            .and_then(|top| pdf_vertical_blank_gap_between_y(top, line.top_y))
                    })
                    .unwrap_or(0);
                // 縦書きの段の最初の行は、段の上端からの空きを置く。
                let before = match vertical {
                    Some(vertical) if starts_new_column => pdf_vertical_blank_gap_between_y(
                        tier_top(vertical, column_index),
                        line.top_y,
                    )
                    .unwrap_or(0),
                    _ => before,
                };
                // 横組みのページの帯の行は、段落の上下の罫線で帯を引く。罫線が広げる分は段落の前の
                // 空きから引き、引ききれない行と、帯の字が別の行に分かれた行には引かない（縦組みの
                // section の段落罫線は Word と LibreOffice で向きが違いうるので引かない）。
                let above_band = previous_band.take().filter(|_| previous_line.is_some());
                let before = ruled_bands::space_before(before, above_band.as_ref(), None);
                if let Some(band) = ruled_bands::line_band(&line).filter(|band| {
                    vertical.is_none()
                        && before >= band.top.extent_twips()
                        && ruled_bands::in_one_line(band, &page.lines)
                }) && let Some(indents) =
                    section_refs
                        .band_cell_right
                        .or(page_width)
                        .and_then(|right_x| {
                            ruled_bands::indents(&band, &line, paragraph_origin_x, right_x)
                        })
                {
                    paragraph = ruled_bands::bordered(paragraph, &band, indents);
                    previous_band = Some(band);
                }
                let before = ruled_bands::space_before(before, None, previous_band.as_ref());
                let after = paragraph_after_spacing[block_index].unwrap_or(0);
                let spacing = leading_table_spacings
                    .as_ref()
                    .and_then(|spacings| spacings.get(block_index))
                    .cloned()
                    .or_else(|| {
                        native_line_pitch::spacing(
                            structured_line_max_font_size(&line),
                            before,
                            after,
                        )
                    });
                if let Some(spacing) = spacing {
                    paragraph = paragraph.line_spacing(spacing);
                } else if before > 0 || after > 0 {
                    paragraph =
                        paragraph.line_spacing(LineSpacing::new().before(before).after(after));
                }
                if starts_new_column && vertical.is_some() {
                    // 縦書きの段は改段だけの段落で送り、段の頭に空の行を残さない。
                    container = container.add_structured_paragraph(column_break_paragraph());
                } else if starts_new_column {
                    paragraph.children.insert(
                        0,
                        ParagraphChild::Run(Box::new(Run::new().add_break(BreakType::Column))),
                    );
                }
                if let Some(section_property) = section_refs.leading_single_column
                    && leading_section_end == Some(block_index)
                {
                    paragraph = paragraph.section_property(section_property.clone());
                }
                if let Some(section_property) = section_refs.column_before_trailing
                    && text_column_layout
                        .is_some_and(|layout| flow_index + 1 == layout.column_end_index())
                {
                    paragraph = paragraph.section_property(section_property.clone());
                }
                paragraph = page_end::paragraph(
                    paragraph,
                    section_refs.page_end,
                    block_index + 1 == block_count,
                );
                if std::mem::take(&mut anchor_chart) {
                    paragraph = source_chart_package::mark(paragraph, page.page);
                }
                if let Some(pending) = pending_vertical_table.as_mut() {
                    pending.push_paragraph(paragraph);
                    if block_index == pending.plan.last_line {
                        let pending = pending_vertical_table
                            .take()
                            .expect("active vertical table");
                        previous_nonparagraph_bottom_y = Some(pending.plan.bottom_y);
                        previous_line = None;
                        container = container.add_structured_table(pending.finish());
                        continue;
                    }
                } else {
                    container = container.add_structured_paragraph(paragraph);
                }
                let side_label = previous_inline_table
                    .take()
                    .is_some_and(|bounds| is_inline_table_side_label(&line, bounds));
                if (carries_table_bottom || side_label)
                    && let Some(bottom_y) = previous_nonparagraph_bottom_y
                    && line.top_y > bottom_y
                {
                    // 表の横のラベルは Word では表の後に積む。組んだ高さを表の下端から数える。
                    carries_table_bottom = true;
                    previous_line = None;
                    previous_nonparagraph_bottom_y =
                        Some(bottom_y - structured_line_max_font_size(&line));
                } else {
                    carries_table_bottom = false;
                    previous_line = Some(line);
                    previous_nonparagraph_bottom_y = None;
                }
            }
            StructuredBlock::Table { mut table, .. } => {
                if let Some(gap) = planned_bottom
                    .and_then(|bottom| {
                        pdf_vertical_blank_gap_between_y(bottom, normalized_bounds(table.bounds).y1)
                    })
                    .filter(|&gap| gap > 0)
                {
                    container = container.add_structured_paragraph(vertical_table_lanes::gap(gap));
                }
                // 段の頭の見出しの枠は、帯の線を用紙に固定して描くので、段の上端からの原本の空きを
                // 置く（置かないと字が帯の線にかかる。官報 0006 の「政令」）。
                if let Some(vertical) = vertical
                    && block_index != 0
                    && previous_line.is_none()
                    && previous_nonparagraph_bottom_y.is_none()
                    && hatched_bands::is_heading_frame(&table)
                {
                    let top = normalized_bounds(table.bounds).y1;
                    let tier = vertical_pages::tier_of(vertical, top);
                    let tier_top = tier_top(vertical, tier);
                    if let Some(gap) =
                        pdf_vertical_blank_gap_between_y(tier_top, top).filter(|&gap| gap > 0)
                    {
                        container =
                            container.add_structured_paragraph(vertical_table_lanes::gap(gap));
                    }
                }
                previous_line = None;
                let placement = adjacent_tables[block_index];
                carries_table_bottom = false;
                if placement.is_none()
                    && plain_page
                    && text_column_layout.is_none()
                    && block_index + 1 == block_count
                {
                    let top_allowance = if block_index == 0 {
                        thin_table_rule_height_adjustment(table.stroke_width)
                    } else {
                        0.0
                    };
                    page_table_bottom::reserve(
                        &mut table,
                        top_allowance,
                        section_refs.page_end.is_some(),
                    );
                }
                let table_bounds = normalized_bounds(positioned_table_layout_bounds(&table));
                previous_inline_table =
                    (placement.is_none() && vertical.is_none() && text_column_layout.is_none())
                        .then_some(table_bounds);
                table
                    .table
                    .validate()
                    .map_err(ConvertError::InvalidOcrTable)?;
                // 段の最初が表（縦書きの公告のセルなど）でも、最初の行と同じく原本の空きを置く。
                if block_index == 0
                    && placement.is_none()
                    && let Some(gap) = section_refs
                        .band_top
                        .and_then(|top| pdf_vertical_blank_gap_between_y(top, table_bounds.y1))
                        .filter(|&gap| gap > 0)
                {
                    container = container.add_structured_paragraph(vertical_table_lanes::gap(gap));
                }
                if let Some(pending) =
                    pending_vertical_table.take_if(|pending| block_index == pending.plan.last_line)
                {
                    let mut pending = pending;
                    pending.push_table(&table);
                    previous_nonparagraph_bottom_y = Some(pending.plan.bottom_y);
                    container = container.add_structured_table(pending.finish());
                    continue;
                }
                if let Some(plan) = prose_tables.remove(&block_index) {
                    // 短い表を上段の本文の前に置く計画では、次のブロックが下段の表。
                    let lead = plan.leads();
                    let pending = if lead
                        && let Some((main_index, StructuredBlock::Table { table: main, .. })) =
                            blocks.next()
                    {
                        main.table
                            .validate()
                            .map_err(ConvertError::InvalidOcrTable)?;
                        block_index = main_index;
                        let mut pending = plan.start(&main);
                        pending.push_table(&table);
                        pending
                    } else {
                        plan.start(&table)
                    };
                    pending_vertical_table = Some(pending);
                    // 上段の本文は、本文の前の短い表があればその後から、無ければ下段の表の
                    // 上端から送る。
                    previous_nonparagraph_bottom_y = Some(if lead {
                        table_bounds.y0
                    } else {
                        table_bounds.y1
                    });
                    continue;
                }
                let pair = if let Some(vertical) = vertical
                    && section_refs.band.is_none()
                    && let Some((_, StructuredBlock::Table { table: next, .. })) = blocks.peek()
                {
                    vertical_table_pairs::table(
                        &table,
                        next,
                        vertical,
                        page_rules,
                        tier_origin(vertical_pages::tier_of(vertical, table_bounds.y1)),
                    )
                } else {
                    None
                };
                let output = if let Some((output, bottom)) = pair {
                    blocks.next();
                    block_index += 1;
                    previous_nonparagraph_bottom_y = Some(bottom);
                    output
                } else {
                    previous_nonparagraph_bottom_y = Some(placement.map_or(
                        vertical_notice_cells::rendered_bottom(&table, table_bounds.y0),
                        |p| p.bottom,
                    ));
                    let (origin, table_placement) = if placement.is_some() {
                        (table.bounds.x0, TablePlacement::Floating)
                    } else {
                        let origin = match vertical {
                            Some(vertical) => {
                                tier_origin(vertical_pages::tier_of(vertical, table.bounds.y1))
                            }
                            None => origin_x,
                        };
                        (origin, TablePlacement::Inline)
                    };
                    let mut output =
                        docx_table_with_nested_captions(&table, origin, table_placement, landscape);
                    if placement.is_none()
                        && block_count == 1
                        && table.nested_tables.is_empty()
                        && section_refs.raster_text.is_empty()
                        && let Some(vertical) = vertical
                        && vertical_tiers
                            .as_ref()
                            .is_some_and(|tiers| tiers.len() == 1)
                        && let Some(margin) = section_refs.physical_page_margin
                        && let Some(placed) = section_refs.physical_table
                        && table_bounds.x1 - table_bounds.x0 > vertical.height
                        && vertical_table_pairs::has_source_ends(
                            page_rules.rules(page.page),
                            table_bounds,
                        )
                        && let Some(physical) = vertical_comparison_table::restore(
                            &output,
                            table_bounds,
                            vertical.height,
                            margin.left as f32 / 20.0,
                            table.docx_table.as_ref(),
                            table.native_cells.first().map_or(&[], Vec::as_slice),
                        )
                    {
                        output = physical;
                        placed.set(true);
                        // 段をまたぐ一つの表も、用紙の上端からの原本の空きの後に置く。
                        if let Some(gap) =
                            vertical_comparison_table::leading_gap(table_bounds, margin)
                        {
                            container =
                                container.add_structured_paragraph(vertical_table_lanes::gap(gap));
                        }
                    }
                    for attachment in section_refs.raster_text {
                        attachment.add_to_table(&table, &mut output, parsed, image_payloads)?;
                    }
                    match placement {
                        Some(p) => p.table(output),
                        None => output,
                    }
                };
                container = container.add_structured_table(output);
                if let Some(reservation) = placement.and_then(|p| p.reservation()) {
                    container = container.add_structured_paragraph(reservation);
                }
                if let Some(boundary) = page_end::after_table(
                    section_refs.leading_single_column,
                    leading_section_end == Some(block_index),
                )
                .or_else(|| {
                    page_end::after_table(section_refs.page_end, block_index + 1 == block_count)
                }) {
                    container = container.add_structured_paragraph(boundary);
                }
                if let Some(source_gap) = gap_after_block[block_index]
                    && placement.is_none_or(|p| p.reserve.is_some())
                {
                    let gap = terminal_table_lanes
                        .as_ref()
                        .filter(|plan| block_index + 1 == plan.first)
                        .map_or_else(
                            || table_gap_paragraph(source_gap),
                            |plan| vertical_table_lanes::gap(plan.before),
                        );
                    container = container.add_structured_paragraph(gap);
                }
            }
            StructuredBlock::Image {
                mut image,
                image_index,
                ..
            } => {
                if let Some(payloads) = image_payloads {
                    image.png_bytes = std::mem::take(&mut payloads[image_index]);
                }
                previous_line = None;
                previous_inline_table = None;
                carries_table_bottom = false;
                previous_nonparagraph_bottom_y = Some(image.bounds.y0.min(image.bounds.y1));
                let source_page = parsed
                    .pages
                    .iter()
                    .find(|page| page.page_number == image.page);
                if block_index + 1 < block_count
                    && let Some(labels) = image_side_labels.remove(&image_index)
                {
                    let bounds = normalized_bounds(image.bounds);
                    let table = image_side_labels::table(
                        Paragraph::new().add_run(
                            Run::new().add_image(image_anchor::picture(image, source_page)),
                        ),
                        &bounds,
                        &labels,
                        origin_x,
                    );
                    previous_nonparagraph_bottom_y = Some(labels.bottom().min(bounds.y0));
                    container = container.add_structured_table(table);
                    continue;
                }
                // 同じ高さに横に並ぶ図は、1 つの段落に並べる（左の図の右に、原本の左端のタブ位置で）。
                let first_block = block_index;
                let mut row = vec![image];
                while let Some((
                    next_block,
                    StructuredBlock::Image {
                        image: next,
                        image_index: next_image,
                        ..
                    },
                )) = blocks.peek()
                    && row.iter().all(|image| images_side_by_side(image, next))
                {
                    let mut next = next.clone();
                    if let Some(payloads) = image_payloads {
                        next.png_bytes = std::mem::take(&mut payloads[*next_image]);
                    }
                    block_index = *next_block;
                    row.push(next);
                    blocks.next();
                }
                row.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
                let mut paragraph = Paragraph::new();
                let row_top = row
                    .iter()
                    .map(|image| image.bounds.y0.max(image.bounds.y1))
                    .fold(f32::NEG_INFINITY, f32::max);
                if let Some((previous_block, bottom)) = previous_image
                    && previous_block + 1 == first_block
                    && let Some(gap) = pdf_points_to_floor_twips(bottom - row_top)
                        .and_then(|gap| u32::try_from(gap).ok())
                        .filter(|gap| *gap > 0)
                {
                    paragraph = paragraph.line_spacing(LineSpacing::new().before(gap));
                }
                if let Some(indent) = pdf_points_to_indent_twips(row[0].bounds.x0 - origin_x)
                    && indent > 0
                {
                    paragraph = paragraph.indent(Some(indent), None, None, None);
                }
                for (position, image) in row.into_iter().enumerate() {
                    if position > 0 {
                        let stop = pdf_points_to_floor_twips(image.bounds.x0 - origin_x)
                            .and_then(|twips| usize::try_from(twips).ok())
                            .unwrap_or(0);
                        paragraph = paragraph
                            .add_tab(Tab::new().val(TabValueType::Left).pos(stop))
                            .add_run(Run::new().add_tab());
                    }
                    previous_nonparagraph_bottom_y = Some(
                        previous_nonparagraph_bottom_y
                            .unwrap_or(f32::INFINITY)
                            .min(image.bounds.y0.min(image.bounds.y1)),
                    );
                    paragraph = paragraph
                        .add_run(Run::new().add_image(image_anchor::picture(image, source_page)));
                }
                previous_image = previous_nonparagraph_bottom_y.map(|bottom| (block_index, bottom));
                if page.lines.is_empty() && std::mem::take(&mut anchor_chart) {
                    paragraph = source_chart_package::mark(paragraph, page.page);
                }
                let paragraph = page_end::paragraph(
                    paragraph,
                    section_refs.page_end,
                    block_index + 1 == block_count,
                );
                container = container.add_structured_paragraph(paragraph);
            }
        }
    }
    Ok(container)
}

/// ページごとの段組み・縦書き・表の配置をDOCX sectionとして組み立てる。
fn build_docx_with_page_sections(
    parsed: &ParsedDocument,
    pages: &[StructuredTextPage],
    positioned_tables: &[PositionedTable],
    page_chrome: &page_chrome::Plan,
    text_columns_by_page: &[Option<DetectedTextColumnLayout>],
    vertical_pages: &BTreeMap<usize, vertical_prose::Page<'_>>,
    image_payloads: &mut Option<Vec<Vec<u8>>>,
    chart_drawings: &source_chart_package::Drawings,
    mixed_dividers: &BTreeMap<usize, ParsedBounds>,
    gap_table_tiers: &BTreeSet<usize>,
    full_height_regions: &BTreeMap<usize, vertical_pages::FullHeightRegion>,
) -> Result<PreparedDocx, ConvertError> {
    let last_page = pages
        .last()
        .expect("multi-page text layout must have pages");
    let page_rules = table_rule_topology::PageRules::new(parsed);
    let mut docx = structured_docx_with_page_layout(
        parsed,
        positioned_tables,
        last_page,
        page_chrome.page(last_page.page),
        &page_rules,
    );
    let image_rows = source_image_rows::Source::new(parsed);
    let mut physical_table_pages = BTreeSet::new();
    for (page_index, page) in pages.iter().enumerate() {
        let physical_table = std::cell::Cell::new(false);
        let chrome = page_chrome.page(page.page);
        // 各ページの見出しを登録し、その参照を同ページ内の全段組区間へ渡す。
        let clear_header =
            page_index > 0 && docx.document.section_property.header_reference.is_some();
        let clear_footer =
            page_index > 0 && docx.document.section_property.footer_reference.is_some();
        let follows_vertical =
            page_index > 0 && vertical_pages.contains_key(&pages[page_index - 1].page);
        docx.document.section_property =
            structured_docx_with_page_layout(parsed, positioned_tables, page, chrome, &page_rules)
                .document
                .section_property;
        let vertical = vertical_pages.get(&page.page);
        docx = match vertical {
            Some(vertical) => vertical.apply_layout(docx),
            None => add_repeated_page_chrome_to_docx(docx, chrome),
        };
        // ページ固有の水平見出しを後続セクションへ継承させない。
        if follows_vertical || vertical.is_some() {
            if clear_header && docx.document.section_property.header_reference.is_none() {
                docx = docx.header(Header::new().add_paragraph(Paragraph::new()));
            }
            if clear_footer && docx.document.section_property.footer_reference.is_none() {
                docx = docx.footer(Footer::new().add_paragraph(Paragraph::new()));
            }
        }
        let base_section = docx.document.section_property.clone();
        let text_column_layout = text_columns_by_page
            .get(page_index)
            .and_then(Option::as_ref);
        let sections =
            text_page_section_properties(&base_section, text_column_layout, page_index > 0);
        let is_last_page = page_index + 1 == pages.len();
        if is_last_page {
            docx.document.section_property = sections.final_section.clone();
        }
        if let Some(vertical) = vertical {
            docx = vertical.add_paragraphs(
                docx,
                &parsed.embedded_fonts,
                (!is_last_page).then_some(&sections.final_section),
            );
            continue;
        }
        docx = add_structured_page_blocks(
            docx,
            parsed,
            page,
            positioned_tables,
            text_column_layout,
            StructuredPageSectionRefs {
                leading_single_column: sections.leading_single_column.as_ref(),
                column_before_trailing: sections.column_before_trailing.as_ref(),
                page_end: (!is_last_page).then_some(&sections.final_section),
                physical_page_margin: Some(&sections.final_section.page_margin),
                physical_table: Some(&physical_table),
                gap_table_tier: gap_table_tiers.contains(&page.page),
                full_height_region: full_height_regions.get(&page.page).copied(),
                band: None,
                band_cell_right: None,
                preserve_band_overhang: false,
                band_top: None,
                mixed_divider: mixed_dividers.get(&page.page).copied(),
                ruled_strip_cell: false,
                vertical_notice_cell: false,
                raster_text: &[],
                header_pictures: is_last_page,
            },
            None,
            image_payloads,
            chart_drawings.contains_key(&page.page),
            &image_rows,
            &page_rules,
        )?;
        if physical_table.get() {
            physical_table_pages.insert(page.page);
        }
    }
    Ok(PreparedDocx::new(
        docx,
        text_columns_by_page
            .iter()
            .flatten()
            .map(|layout| layout.frame.clone())
            .collect(),
    )
    .with_vertical_tiers(
        vertical_section_tiers(parsed, pages),
        physical_table_sections(parsed, pages, &physical_table_pages),
    )
    .with_punctuation_compression(vertical_punctuation::source_compresses(parsed)))
}

/// 1ページ内の段組み区間とページ境界に対応する DOCX section property 群を作る。
fn text_page_section_properties(
    base_section: &SectionProperty,
    text_column_layout: Option<&DetectedTextColumnLayout>,
    starts_on_new_page: bool,
) -> TextPageSectionProperties {
    let page_start_type = starts_on_new_page.then_some(SectionType::NextPage);
    let Some(layout) = text_column_layout else {
        let mut final_section = base_section.clone();
        final_section.columns = 1;
        final_section.section_type = page_start_type;
        return TextPageSectionProperties {
            leading_single_column: None,
            column_before_trailing: None,
            final_section,
        };
    };

    let leading_single_column = (layout.has_leading_single_column).then(|| {
        let mut property = base_section.clone();
        property.columns = 1;
        property.section_type = page_start_type;
        property
    });
    let column_before_trailing = (layout.has_trailing_single_column).then(|| {
        let mut property = base_section.clone();
        property.columns = layout.columns.len();
        property.section_type = if layout.has_leading_single_column {
            Some(SectionType::Continuous)
        } else {
            page_start_type
        };
        property
    });
    let mut final_section = base_section.clone();
    final_section.columns = if layout.has_trailing_single_column {
        1
    } else {
        layout.columns.len()
    };
    final_section.section_type =
        if layout.has_leading_single_column || layout.has_trailing_single_column {
            Some(SectionType::Continuous)
        } else {
            page_start_type
        };
    TextPageSectionProperties {
        leading_single_column,
        column_before_trailing,
        final_section,
    }
}

/// 単一ページで安全に実段組へ変換できる text column 左端を返す。
fn detected_text_columns_for_page(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    positioned_tables: &[PositionedTable],
) -> Option<DetectedTextColumnLayout> {
    if vertical_page(parsed, page.page).is_some()
        || !column_bands::column_band_edges(parsed, page.page, positioned_tables).is_empty()
    {
        return None;
    }
    if parsed
        .image_elements
        .iter()
        .any(|image| image.page == page.page)
    {
        return None;
    }
    let page_width = parsed
        .pages
        .iter()
        .find(|parsed_page| parsed_page.page_number == page.page)
        .map(|parsed_page| parsed_page_display_size_points(parsed_page).0)?;
    let columns = layout_column_starts(&page.lines, page_width, page.column_rule_x)?;
    let leading_single_column_line_count = leading_single_column_line_count(&page.lines);
    let trailing_single_column_line_count = trailing_single_column_line_count(&page.lines);
    let column_line_count = page
        .lines
        .len()
        .saturating_sub(leading_single_column_line_count + trailing_single_column_line_count);
    let column_lines = &page.lines
        [leading_single_column_line_count..leading_single_column_line_count + column_line_count];
    // 少数の大きな行間だけで列候補ができても、本文が次列へ横断するなら実段組へ入れない。
    if column_lines.iter().any(|line| {
        let column = layout_column_index(line, &columns, page.column_rule_x);
        columns
            .get(column + 1)
            .is_some_and(|next_left| line.right_x > *next_left)
    }) {
        return None;
    }

    let mut has_leading_single_column = leading_single_column_line_count > 0;
    let mut has_trailing_single_column = trailing_single_column_line_count > 0;
    let mut page_tables = positioned_tables
        .iter()
        .filter(|table| table.page == page.page)
        .peekable();
    let has_tables = page_tables.peek().is_some();
    if (columns.len() > 2 || (has_tables && page.column_rule_x.is_none()))
        && !source_prose_columns::has_distinct_dense_columns(
            parsed,
            page,
            columns.len(),
            has_tables.then_some(column_lines),
        )
    {
        return None;
    }
    if has_tables {
        let (top, _) = text_column_vertical_bounds(column_lines)?;
        let bottom = column_lines
            .iter()
            .map(|line| line.top_y - structured_line_max_font_size(line))
            .fold(f32::INFINITY, f32::min);
        // 表を段の前後に置けるときだけ、同じページの散文を実段組へ変える。
        for table in page_tables {
            let bounds = positioned_table_layout_bounds(table);
            if bounds.y0 >= top {
                has_leading_single_column = true;
            } else if bounds.y1 <= bottom {
                has_trailing_single_column = true;
            } else {
                return None;
            }
        }
    }
    let frame = column_frame::Frame::for_lines(
        page_width,
        structured_page_left_x(
            parsed,
            positioned_tables,
            page,
            table_rule_topology::left_x(parsed, page.page),
        ),
        column_lines,
        &columns,
        page.column_rule_x,
    )?;
    Some(DetectedTextColumnLayout {
        frame,
        columns,
        column_rule_x: page.column_rule_x,
        leading_single_column_line_count,
        column_line_count,
        has_leading_single_column,
        has_trailing_single_column,
    })
}

/// DOCX 最終 section の均等段組数を設定する。
fn apply_column_count_to_docx(mut docx: Docx, column_count: usize) -> Docx {
    let document = std::mem::take(&mut docx.document).columns(column_count.max(1));
    docx.document = document;
    docx
}

/// 指定 PDF ページの寸法と配置原点を DOCX の最終 section へ反映する。
fn structured_docx_with_page_layout(
    parsed: &ParsedDocument,
    positioned_tables: &[PositionedTable],
    page: &StructuredTextPage,
    chrome: &RepeatedPageChrome,
    page_rules: &table_rule_topology::PageRules<'_>,
) -> Docx {
    let Some(((width, height), margin)) =
        structured_page_layout(parsed, positioned_tables, page, chrome, page_rules)
    else {
        return Docx::new();
    };
    if let Some(vertical) = vertical_page(parsed, page.page) {
        let ((width, height), margin) =
            vertical_pages::physical_layout(vertical, (width, height), margin);
        let mut docx = Docx::new().page_margin(margin).page_size(width, height);
        docx.document.section_property.text_direction = vertical_pages::TEXT_DIRECTION.into();
        return docx;
    }
    let docx = Docx::new().page_margin(margin).page_size(width, height);
    apply_landscape_orientation_to_docx(docx, width, height)
}

/// 改段だけの段落（次の段へ送る。段の頭に残る段落記号は最小の高さにする）。
fn column_break_paragraph() -> Paragraph {
    Paragraph::new()
        .add_run(Run::new().add_break(BreakType::Column).size(2))
        .line_spacing(
            LineSpacing::new()
                .before(0)
                .after(0)
                .line(20)
                .line_rule(docx_rs::LineSpacingType::Exact),
        )
}

/// 縦書きのページの図の添え書きを、原本の位置に置いた枠の段落にする（同じ枠の設定の段落は
/// Word・LibreOffice で 1 つの枠にまとまる）。
fn vertical_caption_frames(
    parsed: &ParsedDocument,
    page: usize,
    vertical: &ParsedPage,
) -> Vec<Paragraph> {
    let rows = vertical_pages::captions(parsed, page);
    let bounds = rows
        .iter()
        .flatten()
        .map(|text| normalized_bounds(text.bounds));
    let (x0, x1, y1) = bounds.fold(
        (f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY),
        |(x0, x1, y1), bounds| (x0.min(bounds.x0), x1.max(bounds.x1), y1.max(bounds.y1)),
    );
    let (width, height) = vertical_pages::display_size(vertical);
    if !(x0.is_finite() && x1 > x0 && y1.is_finite()) {
        return Vec::new();
    }
    let twips = |points: f32| (points * 20.0).round() as i32;
    let frame = docx_rs::FrameProperty {
        w: u32::try_from(twips(x1 - x0 + 2.0)).ok(),
        wrap: Some("none".into()),
        h_anchor: Some("page".into()),
        v_anchor: Some("page".into()),
        x: Some(twips(x0)),
        y: Some(twips(height - y1)),
        ..Default::default()
    };
    rows.into_iter()
        .filter_map(|texts| {
            let segment = TextRowSegment {
                texts,
                split_from_row: false,
            };
            let line = structured_text_line_from_segment(&segment, &[], width)?;
            let size = structured_line_max_font_size(&line);
            let mut paragraph = paragraph_from_structured_line(&line, line.left_x, None, None)
                .line_spacing(
                    LineSpacing::new()
                        .before(0)
                        .after(0)
                        .line((size * 20.0 * 1.15).round() as i32)
                        .line_rule(docx_rs::LineSpacingType::Exact),
                );
            paragraph.property.indent = None;
            paragraph.property.frame_property = Some(frame.clone());
            Some(paragraph)
        })
        .collect()
}

/// 最小の高さの空の段落。
fn column_break_paragraph_without_break() -> Paragraph {
    let mut paragraph = column_break_paragraph();
    paragraph.children.clear();
    paragraph
}

/// 縦書きとして回したページ。
fn vertical_page(parsed: &ParsedDocument, page: usize) -> Option<&ParsedPage> {
    parsed
        .pages
        .iter()
        .find(|parsed_page| parsed_page.page_number == page)
        .filter(|parsed_page| vertical_pages::is_vertical(parsed_page))
}

/// 本文 XML に現れる順の、縦書きの section の段の範囲。
fn vertical_section_tiers(
    parsed: &ParsedDocument,
    pages: &[StructuredTextPage],
) -> Vec<vertical_pages::tier_rules::SectionTiers> {
    pages
        .iter()
        .filter_map(|page| vertical_page(parsed, page.page))
        .map(|page| vertical_pages::section_tiers(parsed, page))
        .collect()
}

/// 物理用紙の向きで表を置いた縦書き section を、本文 XML に現れる順で求める。
fn physical_table_sections(
    parsed: &ParsedDocument,
    pages: &[StructuredTextPage],
    physical_table_pages: &BTreeSet<usize>,
) -> BTreeSet<usize> {
    if physical_table_pages.is_empty() {
        return BTreeSet::new();
    }
    pages
        .iter()
        .filter_map(|page| vertical_page(parsed, page.page))
        .enumerate()
        .filter_map(|(index, page)| {
            physical_table_pages
                .contains(&page.page_number)
                .then_some(index)
        })
        .collect()
}

/// 指定 PDF ページの寸法と配置原点を中間 DOCX section へ反映する。
fn structured_section_with_page_layout(
    parsed: &ParsedDocument,
    positioned_tables: &[PositionedTable],
    page: &StructuredTextPage,
    chrome: &RepeatedPageChrome,
    page_rules: &table_rule_topology::PageRules<'_>,
) -> Section {
    let Some(((width, height), margin)) =
        structured_page_layout(parsed, positioned_tables, page, chrome, page_rules)
    else {
        return Section::new();
    };
    if let Some(vertical) = vertical_page(parsed, page.page) {
        let ((width, height), margin) =
            vertical_pages::physical_layout(vertical, (width, height), margin);
        return Section::new()
            .page_margin(margin)
            .page_size(PageSize::new().size(width, height))
            .text_direction(vertical_pages::TEXT_DIRECTION.into());
    }
    let section = Section::new()
        .page_margin(margin)
        .page_size(PageSize::new().size(width, height));
    apply_landscape_orientation_to_section(section, width, height)
}

/// 横長ページへ Word の landscape orientation を明示する。
fn apply_landscape_orientation_to_docx(docx: Docx, width: u32, height: u32) -> Docx {
    if width > height {
        docx.page_orient(PageOrientationType::Landscape)
    } else {
        docx
    }
}

/// 横長の中間 section へ Word の landscape orientation を明示する。
fn apply_landscape_orientation_to_section(section: Section, width: u32, height: u32) -> Section {
    if width > height {
        section.page_orient(PageOrientationType::Landscape)
    } else {
        section
    }
}

/// 本文の流れに置く画像か（縦書きのページの画像は、どれも用紙の位置に浮かせた図にする）。
fn flows_as_block(parsed: &ParsedDocument, image: &ParsedImageElement) -> bool {
    !image.floating && vertical_page(parsed, image.page).is_none()
}

/// 上余白を決める本文の上端に数える画像か。
///
/// ページ全体を覆う画像は用紙に浮かせて置き、本文の行の送りに入らない。数えると上余白が 0 に
/// なり、本文が原本より上に組まれる。
fn sets_flow_top(parsed: &ParsedDocument, image: &ParsedImageElement) -> bool {
    flows_as_block(parsed, image) && !is_page_sized_image(parsed, image)
}

/// 見出し・画像・図形も含め、実際のセクション左余白に使う最小座標を返す。
fn structured_page_left_x(
    parsed: &ParsedDocument,
    positioned_tables: &[PositionedTable],
    page: &StructuredTextPage,
    source_rule_x: Option<f32>,
) -> f32 {
    let source_left = positioned_tables
        .iter()
        .filter(|table| table.page == page.page)
        .map(|table| table.bounds.x0)
        .chain(page.lines.iter().map(|line| line.left_x))
        .chain(
            parsed
                .image_elements
                .iter()
                .filter(|image| image.page == page.page && flows_as_block(parsed, image))
                .map(|image| image.bounds.x0),
        )
        .chain(source_rule_x)
        .filter(|value| value.is_finite() && *value >= 0.0)
        .fold(f32::INFINITY, f32::min);
    source_left.min(rotated_text_fallback::left_x(parsed, page).unwrap_or(f32::INFINITY))
}

/// 指定 PDF ページの page size と content 原点由来の margin を返す。
fn structured_page_layout(
    parsed: &ParsedDocument,
    positioned_tables: &[PositionedTable],
    page: &StructuredTextPage,
    chrome: &RepeatedPageChrome,
    page_rules: &table_rule_topology::PageRules<'_>,
) -> Option<((u32, u32), PageMargin)> {
    let parsed_page = parsed
        .pages
        .iter()
        .find(|parsed_page| parsed_page.page_number == page.page)?;
    // floating画像やheader/footerだけのページにも、確認済みの原本寸法を使う。
    // 本文flowがない場合の原点は0とし、既定A4の余白へ置き換えない。
    let has_flow = !page.lines.is_empty()
        || positioned_tables
            .iter()
            .any(|table| table.page == page.page)
        || parsed
            .image_elements
            .iter()
            .any(|image| image.page == page.page && flows_as_block(parsed, image));
    let display_height = parsed_page_display_size_points(parsed_page).1;
    let min_x = if has_flow {
        structured_page_left_x(
            parsed,
            positioned_tables,
            page,
            page_rules.left_x(page.page),
        )
    } else {
        0.
    };
    let max_y = if has_flow {
        positioned_tables
            .iter()
            .filter(|table| table.page == page.page)
            .map(|table| positioned_table_layout_bounds(table).y1)
            .chain(page.lines.iter().map(|line| line.top_y))
            .chain(
                parsed
                    .image_elements
                    .iter()
                    .filter(|image| image.page == page.page && sets_flow_top(parsed, image))
                    .map(|image| image.bounds.y1),
            )
            .filter(|value| value.is_finite())
            // 縦書きのページは段ごとに上端をそろえて比べる（どの段の行も同じ上余白から始まる）。
            .map(|value| {
                if vertical_pages::is_vertical(parsed_page) {
                    vertical_pages::in_first_tier(parsed_page, value)
                } else {
                    value
                }
            })
            .fold(f32::NEG_INFINITY, f32::max)
    } else {
        display_height
    };
    // 本文がページ全体の画像だけなら、上端は用紙の上端。
    let max_y = if max_y == f32::NEG_INFINITY && has_flow {
        display_height
    } else {
        max_y
    };
    if !min_x.is_finite() || !max_y.is_finite() {
        return None;
    }
    let left = pdf_points_to_indent_twips(min_x).unwrap_or(0);
    let stroke_adjustment = top_margin_table_stroke_adjustment(positioned_tables, page.page, max_y);
    let text_bearing_adjustment = rotated_helvetica_top_bearing_adjustment(
        parsed,
        parsed_page,
        positioned_tables,
        page,
        max_y,
    );
    let baseline_adjustment = if has_flow {
        page_top_lines::baseline_box_adjustment(parsed, parsed_page, positioned_tables, max_y)
    } else {
        0.0
    };
    let top = pdf_points_to_floor_twips(
        (display_height - max_y - stroke_adjustment
            + text_bearing_adjustment
            + baseline_adjustment)
            .max(0.0),
    )
    .unwrap_or(0);
    let top = top
        - page_table_bottom::additional_top_allowance(
            parsed,
            positioned_tables,
            page,
            chrome,
            stroke_adjustment,
            top,
        );
    let margin = PageMargin::new()
        .top(top)
        .left(left)
        .right(0)
        .bottom(0)
        .header(
            chrome
                .header
                .as_ref()
                .map(|line| line.edge_distance_twips)
                .unwrap_or(0),
        )
        .footer(
            chrome
                .footer
                .as_ref()
                .map(|line| line.edge_distance_twips)
                .unwrap_or(0),
        )
        .gutter(0);
    Some((parsed_page_size_twips(parsed_page)?, margin))
}

/// structured page 間で PDF page size が異なるか判定する。
fn structured_pages_have_mixed_sizes(
    parsed: &ParsedDocument,
    pages: &[StructuredTextPage],
) -> bool {
    let mut sizes = pages.iter().filter_map(|page| {
        parsed
            .pages
            .iter()
            .find(|parsed_page| parsed_page.page_number == page.page)
            .and_then(parsed_page_size_twips)
    });
    let Some(first) = sizes.next() else {
        return false;
    };
    sizes.any(|size| size != first)
}

/// PDF ページ寸法を Word のページサイズ（twips）へ変換する。
fn parsed_page_size_twips(page: &ParsedPage) -> Option<(u32, u32)> {
    let (display_width, display_height) = parsed_page_display_size_points(page);
    let width = u32::try_from(pdf_points_to_twips(display_width)?).ok()?;
    let height = u32::try_from(pdf_points_to_twips(display_height)?).ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    Some((width, height))
}

/// PDF page rotation適用後の表示幅と表示高さ（pt）を返す。
fn parsed_page_display_size_points(page: &ParsedPage) -> (f32, f32) {
    if page.rotation.rem_euclid(180) == 90 {
        (page.height, page.width)
    } else {
        (page.width, page.height)
    }
}

/// ページflowの上端を実際に決めた表だけへ従来の細罫線補正を適用する。
fn top_margin_table_stroke_adjustment(tables: &[PositionedTable], page: usize, top: f32) -> f32 {
    tables
        .iter()
        .filter(|table| table.page == page && positioned_table_layout_bounds(table).y1 == top)
        .map(|table| thin_table_rule_height_adjustment(table.stroke_width))
        .fold(0.0, f32::max)
}

/// 90/270度回転ページで Helvetica を Arial 代替した際の上端 bearing 差を返す。
///
/// LibreOffice は Arial を Liberation Sans で描画するため、回転後の最上段が
/// Helvetica 本文だけのページでは PDF より 1pt 上に寄る。この既知差だけを補正し、
/// 表や画像がページ上端を決める場合には余白を変えない。
fn rotated_helvetica_top_bearing_adjustment(
    parsed: &ParsedDocument,
    parsed_page: &ParsedPage,
    positioned_tables: &[PositionedTable],
    page: &StructuredTextPage,
    max_y: f32,
) -> f32 {
    if parsed_page.rotation.rem_euclid(180) != 90
        || positioned_tables
            .iter()
            .any(|table| table.page == page.page)
        || parsed
            .image_elements
            .iter()
            .any(|image| image.page == page.page && !image.floating)
    {
        return 0.0;
    }
    let top_lines = page
        .lines
        .iter()
        .filter(|line| (line.top_y - max_y).abs() < 0.01)
        .collect::<Vec<_>>();
    let has_helvetica_run = top_lines.iter().flat_map(|line| &line.runs).any(|run| {
        run.style
            .font_name
            .as_deref()
            .is_some_and(pdf_font_name_is_helvetica)
    });
    let every_run_is_helvetica = top_lines.iter().flat_map(|line| &line.runs).all(|run| {
        run.style
            .font_name
            .as_deref()
            .is_some_and(pdf_font_name_is_helvetica)
    });
    if has_helvetica_run && every_run_is_helvetica {
        1.0
    } else {
        0.0
    }
}

/// PDF font 名が Helvetica family を表すか判定する。
fn pdf_font_name_is_helvetica(font_name: &str) -> bool {
    font_name
        .split_once('+')
        .map(|(_, name)| name)
        .unwrap_or(font_name)
        .trim()
        .to_ascii_lowercase()
        .starts_with("helvetica")
}

/// PDF point 座標を切り捨てで DOCX twips に変換する。
fn pdf_points_to_floor_twips(points: f32) -> Option<i32> {
    if !points.is_finite() || points < 0.0 {
        return None;
    }
    Some((points * 20.0).floor() as i32)
}

/// PDF point 座標を EMU に変換する。
fn pdf_points_to_emu(points: f32) -> Option<i32> {
    if !points.is_finite() {
        return None;
    }
    Some((points * 12_700.0).round() as i32)
}

/// PDF point 座標を DOCX twips に変換する。
fn pdf_points_to_twips(points: f32) -> Option<usize> {
    if !points.is_finite() || points < 0.0 {
        return None;
    }
    Some((points * 20.0).round() as usize)
}

/// PDF point 座標を DOCX twips に変換する。
fn pdf_points_to_twips_f32(points: f32) -> Option<f32> {
    if !points.is_finite() || points < 0.0 {
        return None;
    }
    Some((points * 20.0).round())
}

/// PDF point 座標を DOCX paragraph indent 用 twips に変換する。
fn pdf_points_to_indent_twips(points: f32) -> Option<i32> {
    if !points.is_finite() || points < 0.0 {
        return None;
    }
    Some((points * 20.0).round() as i32)
}

/// PDF text elementを表示行へ復元し、既存のpreviewと表推定用の読順を保つ。
fn text_lines_by_page_from_pdf_text_elements(
    parsed: &ParsedDocument,
    positioned_tables: &[PositionedTable],
) -> Vec<StructuredTextPage> {
    text_lines_for_pages(parsed, positioned_tables, |_| true)
}

/// 段組の判定が必要なページだけに、通常previewと同じ読順を使う。
fn text_lines_for_pages(
    parsed: &ParsedDocument,
    positioned_tables: &[PositionedTable],
    include_page: impl Fn(usize) -> bool,
) -> Vec<StructuredTextPage> {
    let mut pages = text_lines_with_source_layout(
        parsed,
        positioned_tables,
        false,
        None,
        &SourceCharacterSpacing::default(),
        include_page,
    );
    let table_pages: BTreeSet<_> = positioned_tables.iter().map(|table| table.page).collect();
    for page in &mut pages {
        if !table_pages.contains(&page.page)
            && column_bands::column_band_edges(parsed, page.page, positioned_tables).is_empty()
        {
            page.lines = order_text_lines_for_layout(
                parsed,
                page.page,
                std::mem::take(&mut page.lines),
                page.column_rule_x,
            );
        }
    }
    pages
}

/// 本文の行推定に使う、元のページに属する要素。
#[derive(Default)]
struct BodyPageInputs<'source, 'tables> {
    /// 原本の文字。原本順を保ち、後続処理で行にまとめる。
    texts: Vec<&'source ParsedTextElement>,
    /// 表の内部にある文字を本文から除くための候補。
    tables: Vec<&'tables PositionedTable>,
    /// 整数gridへの投影前の原本罫線。
    graphics: Vec<ParsedGraphicElement>,
    /// 文字のない画像ページも出力対象か。
    has_images: bool,
}

/// 原本ページの要素を一度だけ集め、縦書きの確定ページを水平の行推定から外す。
/// 水平のルビは本文の最終出力時だけ親文字へ移し、表・段組の検出には原本の全要素を使う。
fn text_lines_with_source_layout<'a>(
    parsed: &'a ParsedDocument,
    positioned_tables: &[PositionedTable],
    recover_ruby: bool,
    mut vertical_pages: Option<&mut BTreeMap<usize, vertical_prose::Page<'a>>>,
    character_spacing: &SourceCharacterSpacing,
    include_page: impl Fn(usize) -> bool,
) -> Vec<StructuredTextPage> {
    let space_family = layout_space::family(&parsed.embedded_fonts, &parsed.text_elements);
    let mut inputs_by_page = BTreeMap::<usize, BodyPageInputs<'_, '_>>::new();
    for text in &parsed.text_elements {
        inputs_by_page
            .entry(text.page)
            .or_default()
            .texts
            .push(text);
    }
    for table in positioned_tables {
        inputs_by_page
            .entry(table.page)
            .or_default()
            .tables
            .push(table);
    }
    for image in &parsed.image_elements {
        inputs_by_page.entry(image.page).or_default().has_images = true;
    }
    for graphic in &parsed.graphics {
        if let Some(inputs) = inputs_by_page.get_mut(&graphic.page) {
            inputs.graphics.push(graphic.clone());
        }
    }

    inputs_by_page
        .into_iter()
        .filter(|(page, _)| page & vertical_pages::TAKEN_PAGE == 0 && include_page(*page))
        .filter_map(|(page, inputs)| {
            let BodyPageInputs {
                texts: page_texts,
                tables,
                graphics,
                has_images,
            } = inputs;
            let has_tables = !tables.is_empty();
            let mut texts = Vec::new();
            let mut spaces = Vec::new();
            for &text in &page_texts {
                if text.text.trim().is_empty() {
                    if native_spacing::is_space(text) {
                        spaces.push(text);
                    }
                } else if !tables
                    .iter()
                    .any(|table| text_element_is_in_table(text, table))
                {
                    texts.push(text);
                }
            }
            if texts.is_empty() && !has_tables && !has_images {
                return None;
            }
            if !has_tables
                && !has_images
                && let Some(plans) = vertical_pages.as_deref_mut()
                && let Some(source_page) = parsed
                    .pages
                    .iter()
                    .find(|source| source.page_number == page)
                && let Some(vertical) = vertical_prose::Page::detect(
                    source_page,
                    &texts,
                    &parsed.embedded_fonts,
                    &space_family,
                )
            {
                let lines = vertical.margin_lines();
                plans.insert(page, vertical);
                return Some(StructuredTextPage {
                    band_split_lines: None,
                    landscape_prose: None,
                    page,
                    lines,
                    column_rule_x: None,
                    has_charts: false,
                    positioned_report: false,
                });
            }
            // 水平行は、このページ内で合成する分数要素への参照も保持する。
            let mut texts = texts;
            let guides = if recover_ruby {
                inline_ruby::recover(&page_texts, &mut texts)
            } else {
                inline_ruby::Guides::new()
            };
            let text_order = |a: &&ParsedTextElement, b: &&ParsedTextElement| {
                native_baseline::row_y(b)
                    .total_cmp(&native_baseline::row_y(a))
                    .then(a.bounds.x0.total_cmp(&b.bounds.x0))
            };
            texts.sort_by(text_order);
            let page_width = page_width_for_layout(parsed, page, &texts);
            let chart_layout = (recover_ruby && !has_tables && !has_images)
                .then(|| {
                    let has_chart_vectors = character_spacing
                        .chart_vectors()
                        .binary_search_by_key(&page, |path| path.page)
                        .is_ok();
                    source_chart_labels::detect(&graphics, page_width, has_chart_vectors)
                })
                .flatten()
                .filter(|_| {
                    parsed
                        .pages
                        .iter()
                        .any(|source| source.page_number == page && source.rotation == 0)
                });
            let positioned_report = chart_layout
                .as_ref()
                .is_some_and(source_chart_labels::Layout::has_report_bands);
            let mut page_graphics = table_rule_topology::merge(graphics);
            body_table_rules::remove_outer_frames(&mut page_graphics, &tables);
            let fractions =
                inline_fractions::recover(&mut texts, &mut page_graphics, &parsed.embedded_fonts);
            if !fractions.is_empty() {
                texts.extend(&fractions);
                texts.sort_by(text_order);
            }
            // 縦罫線が通る高さだけで段を分け、段をまたぐ行を作らない。
            let (band_edges, band_extent) =
                column_bands::column_band_edges_and_extent(parsed, page, positioned_tables);
            // 一部の高さだけの区切り（一列に並んだ囲みの間の溝など）も、その高さの中では行を分ける。
            let mut partial_rules = column_bands::gutter_rules(parsed, page, positioned_tables);
            // 縦書きの段の中の小段も、上の小段を読み終えてから下の小段を読む。
            partial_rules.extend(
                vertical_sub_tiers::stacked(parsed, page, positioned_tables)
                    .into_iter()
                    .map(|split| split.rule),
            );
            let text_band = |text: &ParsedTextElement| {
                let x = (text.bounds.x0 + text.bounds.x1) / 2.0;
                let y = (text.bounds.y0 + text.bounds.y1) / 2.0;
                let partial = partial_rules
                    .iter()
                    .filter(|rule| y > rule.y0 && y < rule.y1 && x > rule.x0)
                    .count();
                if band_extent.is_some_and(|(y0, y1)| y < y0 || y > y1) {
                    return (0, partial);
                }
                (column_bands::band_of(x, &band_edges), partial)
            };
            let mut rows: Vec<Vec<&ParsedTextElement>> = Vec::new();
            for text in texts {
                // baseline の降順では、新しい行に達した後に前の行の許容範囲へ戻らない。
                if let Some(row) = rows
                    .iter_mut()
                    .rev()
                    .take_while(|row| {
                        (native_baseline::row_y(row[0]) - native_baseline::row_y(text)).abs()
                            <= TEXT_ROW_Y_TOLERANCE_PT
                    })
                    .find(|row| text_band(row[0]) == text_band(text))
                {
                    row.push(text);
                } else {
                    rows.push(vec![text]);
                }
            }
            for row in &mut rows {
                *row = native_spacing::with_interior_spaces(
                    spaces.iter().copied(),
                    std::mem::take(row),
                );
                row.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
            }
            let gutter = if has_images {
                None
            } else if has_tables {
                text_column_gutter::from_rule_on_table_page(
                    &rows,
                    page_width,
                    &page_graphics,
                    &tables,
                )
            } else {
                text_column_gutter::from_rule(&rows, page_width, &page_graphics)
                    .or_else(|| text_column_gutter::infer(&rows, page_width))
            };
            let column_rule_x = gutter
                .filter(|gutter| gutter.source_rule)
                .map(|gutter| gutter.x);
            let prose_gutters = if !has_images && !gutter.is_some_and(|g| g.source_rule) {
                text_column_gutter::infer_prose_gutters(&rows, page_width)
            } else {
                Vec::new()
            };
            let cuts = rows
                .iter()
                .map(|row| {
                    let mut cuts = text_row_segments::cuts(row, gutter);
                    if !prose_gutters.is_empty()
                        && let Some(first) = row.first()
                    {
                        cuts.extend(
                            prose_gutters
                                .iter()
                                .filter(|g| g.contains(first))
                                .map(|g| g.x),
                        );
                        cuts.sort_by(f32::total_cmp);
                    }
                    cuts
                })
                .collect::<Vec<_>>();
            let changed = inline_script_rows::recover(&mut rows, gutter);
            for (row, changed) in rows.iter_mut().zip(changed) {
                if changed {
                    *row = native_spacing::with_interior_spaces(
                        spaces.iter().copied(),
                        std::mem::take(row),
                    );
                    row.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
                }
            }
            let footer_limit = page_height(parsed, page).map(|height| height * 0.12);
            let make_lines = |cuts: &[Vec<f32>]| -> Vec<StructuredTextLine> {
                let lines = rows
                    .iter()
                    .zip(cuts)
                    .flat_map(|(row, cuts)| {
                        text_row_segments::split(row, gutter, cuts)
                            .into_iter()
                            .filter_map(|segment| {
                                structured_text_line_with_guides(
                                    &segment,
                                    &page_graphics,
                                    &page_texts,
                                    page_width,
                                    Some(&guides),
                                    character_spacing,
                                    chart_layout
                                        .as_ref()
                                        .map(|layout| (layout, positioned_report)),
                                )
                                .map(|mut line| {
                                    mark_embedded_fonts_in_line(
                                        &mut line,
                                        &parsed.embedded_fonts,
                                        &space_family,
                                    );
                                    line
                                })
                            })
                    })
                    .collect::<Vec<_>>();
                // ページ番号は行に単独で置く。同じ高さに別の字がある数字（「未収入金 3,186」の
                // 「3」のように字間で分かれた数の一部）はページ番号として除かない。
                let lines = lines
                    .iter()
                    .enumerate()
                    .filter(|(index, line)| {
                        !is_pdf_page_number_line(parsed, page, footer_limit, line)
                            || lines.iter().enumerate().any(|(other, sibling)| {
                                other != *index && (sibling.top_y - line.top_y).abs() <= 2.0
                            })
                    })
                    .map(|(_, line)| line.clone())
                    .collect::<Vec<_>>();
                // 縦罫線で段を区切るページは、左の段から順に読む。
                let lines = if band_edges.is_empty() {
                    lines
                } else {
                    column_bands::merge_margin_band_lines(
                        column_bands::order_lines_by_band(
                            lines,
                            &band_edges,
                            page_width,
                            band_extent,
                        ),
                        &band_edges,
                        page_width,
                        parsed
                            .pages
                            .iter()
                            .find(|parsed_page| parsed_page.page_number == page)
                            .is_some_and(|parsed_page| parsed_page.rotation.rem_euclid(180) == 90),
                    )
                };
                // 囲みの間の溝・区切りの点線の高さの中は、段ごとに、溝で分けた列ごとに読む。
                let lines =
                    column_bands::order_lines_by_gutters(lines, &partial_rules, &band_edges);
                lines
            };
            let lines = make_lines(&cuts);
            let landscape_prose = if has_images && !has_tables {
                landscape_ruled_prose::background_and_divider(parsed, page).map(
                    |(image, height)| {
                        let lines = landscape_ruled_prose::split_cuts(&rows, &cuts, height)
                            .map(|cuts| make_lines(&cuts));
                        landscape_ruled_prose::Prepared { image, lines }
                    },
                )
            } else {
                None
            };
            // 一部の高さだけの段の区切りの縦罫線でも行を分けた行（段を並べられるときだけ使う）。
            let band_split_lines = band_split_cuts(
                &rows,
                &cuts,
                &column_bands::partial_band_rules(parsed, page, positioned_tables),
            )
            .map(|(cuts, rules)| BandSplitLines {
                lines: make_lines(&cuts),
                rules,
            });
            // DOCX本文は原本の行順を保持し、実段組が採用された区間だけを出力時に並べ替える。
            (!lines.is_empty() || has_tables || has_images).then_some(StructuredTextPage {
                page,
                lines,
                band_split_lines,
                landscape_prose,
                column_rule_x,
                has_charts: chart_layout.is_some(),
                positioned_report,
            })
        })
        .collect()
}

/// 一部の高さだけを区切る縦罫線（段の区切り）の位置を、その高さの範囲の行の切れ目に加える。
///
/// 罫線の左右の文字片が同じ行に並ぶと、行の組み立てで 1 行につながり、段を並べて組めない。
/// 切れ目の増えた行が無ければ `None`。
fn band_split_cuts(
    rows: &[Vec<&ParsedTextElement>],
    cuts: &[Vec<f32>],
    rules: &[ParsedBounds],
) -> Option<(Vec<Vec<f32>>, Vec<ParsedBounds>)> {
    if rules.is_empty() {
        return None;
    }
    let mut split: Option<Vec<Vec<f32>>> = None;
    let mut used_rules = Vec::new();
    for (index, (row, original)) in rows.iter().zip(cuts).enumerate() {
        for rule in rules {
            let x = rule.x0;
            let existing = split.as_ref().map_or(original, |split| &split[index]);
            if existing.iter().any(|cut| (cut - x).abs() <= 1.0) {
                continue;
            }
            let crosses = row.windows(2).any(|pair| {
                let y = (pair[0].bounds.y0 + pair[0].bounds.y1) / 2.0;
                y > rule.y0
                    && y < rule.y1
                    && pair[0].bounds.x1 <= x + 1.0
                    && pair[1].bounds.x0 >= x - 1.0
            });
            if crosses {
                split.get_or_insert_with(|| cuts.to_vec())[index].push(x);
                if !used_rules.contains(rule) {
                    used_rules.push(*rule);
                }
            }
        }
    }
    split.map(|mut split| {
        for cuts in &mut split {
            cuts.sort_by(f32::total_cmp);
        }
        (split, used_rules)
    })
}

/// page width を layout 推定に使える値として取得する。
fn page_width_for_layout(
    parsed: &ParsedDocument,
    page: usize,
    texts: &[&ParsedTextElement],
) -> f32 {
    parsed
        .pages
        .iter()
        .find(|parsed_page| parsed_page.page_number == page)
        .map(|page| parsed_page_display_size_points(page).0)
        .unwrap_or_else(|| {
            texts
                .iter()
                .map(|text| text.bounds.x1)
                .fold(f32::NEG_INFINITY, f32::max)
        })
}

/// 同じ表示座標系で、推定表が本文から引き取る文字か判定する。
fn text_element_is_in_table(text: &ParsedTextElement, table: &PositionedTable) -> bool {
    #[cfg(test)]
    page_body_layout_tests::record_table_visit();
    if text.page != table.page {
        return false;
    }
    // 横並びの表をまとめた外側の表は、メンバーの表の範囲だけを表内とする
    // （外接矩形にかかる表の外の本文を落とさない）。
    if is_side_by_side_container(table) {
        return table
            .nested_tables
            .iter()
            .any(|member| text_element_is_in_table(text, member));
    }
    let center_x = (text.bounds.x0 + text.bounds.x1) / 2.0;
    let center_y = (text.bounds.y0 + text.bounds.y1) / 2.0;
    let inside = center_x >= table.bounds.x0 - 1.0
        && center_x <= table.bounds.x1 + 1.0
        && center_y >= table.bounds.y0 - 1.0
        && center_y <= table.bounds.y1 + 1.0;
    // 子表だけを包む空の外枠は、実際に出力する子表の範囲だけを引き取る。
    if inside
        && !table.nested_tables.is_empty()
        && let [row] = table.table.rows.as_slice()
        && let [label] = row.as_slice()
        && label.trim().is_empty()
        && table.source_cell_runs.is_empty()
        && table.native_cells.iter().flatten().all(Option::is_none)
    {
        return table
            .nested_tables
            .iter()
            .any(|child| text_element_is_in_table(text, child));
    }
    inside
}

/// 指定 page の高さを返す。
fn page_height(parsed: &ParsedDocument, page: usize) -> Option<f32> {
    parsed
        .pages
        .iter()
        .find(|parsed_page| parsed_page.page_number == page)
        .map(|page| parsed_page_display_size_points(page).1)
}

/// text row segment を DOCX 出力用の structured line に変換する。
fn structured_text_line_from_segment(
    segment: &TextRowSegment<'_>,
    page_graphics: &[ParsedGraphicElement],
    page_width: f32,
) -> Option<StructuredTextLine> {
    structured_text_line_with_guides(
        segment,
        page_graphics,
        &segment.texts,
        page_width,
        None,
        &SourceCharacterSpacing::default(),
        None,
    )
}

/// 本文の親文字に対応する読みを残して、原本の行を変換する。
fn structured_text_line_with_guides(
    segment: &TextRowSegment<'_>,
    page_graphics: &[ParsedGraphicElement],
    page_texts: &[&ParsedTextElement],
    page_width: f32,
    guides: Option<&inline_ruby::Guides>,
    character_spacing: &SourceCharacterSpacing,
    chart_layout: Option<(&source_chart_labels::Layout, bool)>,
) -> Option<StructuredTextLine> {
    let mut runs = structured_text_runs_with_guides(
        &segment.texts,
        page_graphics,
        page_texts,
        guides,
        character_spacing,
        chart_layout,
    );
    half_em_digits::fit(&segment.texts, &mut runs, character_spacing);
    mf_roman::fit(&segment.texts, &mut runs);
    fragment_gaps::keep_if_line_fits(&segment.texts, &mut runs);
    fragment_gaps::widen_extracted_spaces(&segment.texts, &mut runs, character_spacing);
    if runs.is_empty() {
        return None;
    }
    let text = runs.iter().map(|run| run.text.as_str()).collect::<String>();
    let left_x = segment
        .texts
        .iter()
        .map(|text| text.bounds.x0 - source_line::leading_inset(text, character_spacing))
        .fold(f32::INFINITY, f32::min);
    let right_x = segment
        .texts
        .iter()
        .map(|text| text.bounds.x1)
        .fold(f32::NEG_INFINITY, f32::max);
    Some(StructuredTextLine {
        top_y: segment
            .texts
            .iter()
            .map(|text| text.bounds.y1)
            .fold(f32::NEG_INFINITY, f32::max),
        left_x,
        right_x,
        alignment: infer_paragraph_alignment(left_x, right_x, page_width),
        runs,
        tab_baseline: if segment.split_from_row {
            split_body_row_tabs::baseline(&segment.texts)
        } else {
            None
        },
        algorithm_marker_baseline: algorithm_comment_tabs::marker_baseline(&text, segment),
        split_from_row: segment.split_from_row,
        text,
    })
}

/// PDF フッター由来のページ番号だけの行か判定する。
fn is_pdf_page_number_line(
    parsed: &ParsedDocument,
    page: usize,
    footer_limit: Option<f32>,
    line: &StructuredTextLine,
) -> bool {
    if !footer_limit.is_some_and(|limit| line.top_y <= limit) || !is_page_number_text(&line.text) {
        return false;
    }
    // 連番を照合できない一・二ページの裸の数字は、原本の本文位置へ残す。
    if parsed.page_count < 3
        && line
            .text
            .trim()
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, '０'..='９'))
    {
        return false;
    }
    !rotated_body_digit::is_between_body_glyphs(parsed, page, line)
}

/// ページ番号として無視してよい文字列か判定する。飾りの線は「－23－」のように数字の両側に
/// 付くものだけで、片側だけの「－23」（折り返した番号の後半）は本文として残す。
fn is_page_number_text(text: &str) -> bool {
    let trimmed = text.trim();
    let mark = |ch: char| matches!(ch, '-' | '－');
    if trimmed.is_empty() || trimmed.starts_with(mark) != trimmed.ends_with(mark) {
        return false;
    }
    let normalized = trimmed.trim_matches(|ch: char| mark(ch) || ch.is_whitespace());
    !normalized.is_empty()
        && normalized
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, '０'..='９'))
}

/// PDF の水平位置から DOCX 段落配置を推定する。
fn infer_paragraph_alignment(left_x: f32, right_x: f32, page_width: f32) -> ParagraphAlignment {
    if !left_x.is_finite() || !right_x.is_finite() || !page_width.is_finite() || page_width <= 0.0 {
        return ParagraphAlignment::Left;
    }
    let line_width = (right_x - left_x).max(0.0);
    let line_center = (left_x + right_x) / 2.0;
    let page_center = page_width / 2.0;
    let center_tolerance = (page_width * 0.08).max(18.0);
    if line_width <= page_width * 0.75 && (line_center - page_center).abs() <= center_tolerance {
        return ParagraphAlignment::Center;
    }
    let right_margin = page_width - right_x;
    let right_tolerance = (page_width * 0.12).max(24.0);
    if left_x >= page_width * 0.55 && right_margin <= right_tolerance {
        return ParagraphAlignment::Right;
    }
    ParagraphAlignment::Left
}

/// 本文の相対原点と実セクション余白を区別して配置情報つき段落を作る。
fn paragraph_from_structured_line(
    line: &StructuredTextLine,
    origin_x: f32,
    page_width: Option<f32>,
    section_origin_x: Option<f32>,
) -> Paragraph {
    position_structured_paragraph(
        structured_line_runs(line),
        line,
        origin_x,
        page_width,
        section_origin_x,
    )
}

/// 位置補正に渡す前に、本文行のrunを通常どおり直列化する。
fn structured_line_runs(line: &StructuredTextLine) -> Paragraph {
    line_runs(line, false)
}

/// 縦書きの本文行のrunを直列化する。横に倒して組む半em・四分em送りの会計用の数字は、表の
/// セルと同じく送りの一致するTimesで組む（横組みの行では、Timesの読点が下の行に隠れる。官報 0250）。
fn vertical_line_runs(line: &StructuredTextLine) -> Paragraph {
    line_runs(line, true)
}

/// 本文行のrunを直列化する。`vertical`（縦書きの行）なら会計用の数字をTimesで組み、均等に空けた
/// 見出しの字間は使わない（回した文字片は字の原点が分からず、欄の下の頁の数字との間の空きなども
/// 均等の空きに見える。官報 0198 の目次）。
fn line_runs(line: &StructuredTextLine, vertical: bool) -> Paragraph {
    line.runs.iter().fold(Paragraph::new(), |paragraph, run| {
        // 足した空白の後ろの、原本の字間を持つ run は、空白を別の run にして字間を保つ。
        let (paragraph, run) = match spaced_separator::split(run) {
            Some((separator, body)) => (
                paragraph.add_run(docx_run_from_structured_run(&separator)),
                std::borrow::Cow::Owned(body),
            ),
            None => (paragraph, std::borrow::Cow::Borrowed(run)),
        };
        let run = run.as_ref();
        if !vertical && let Some(pieces) = spread_labels::split(run) {
            return pieces.iter().fold(paragraph, |paragraph, piece| {
                paragraph.add_run(docx_run_from_structured_run(piece))
            });
        }
        let times = vertical && native_table_text::has_times_compatible_amount_advance(run);
        if !times && let Some(pieces) = half_em_digits::split_pieces(run) {
            return pieces.iter().fold(paragraph, |paragraph, piece| {
                paragraph.add_run(docx_run_from_structured_run(piece))
            });
        }
        let mut docx_run = docx_run_from_structured_run(run);
        if times {
            docx_run = docx_run.fonts(run_fonts("Times New Roman"));
        }
        let paragraph = paragraph.add_run(docx_run);
        if let Some(guide) = &run.style.ruby {
            paragraph.add_run(guide.as_ref().clone())
        } else {
            paragraph
        }
    })
}

/// 右寄せの行を左へ広げる、行の左の余りの上限と、広げる幅（字の大きさに対する比）。
const RIGHT_ALIGNED_ROOM_EMS: f32 = 3.;
const RIGHT_ALIGNED_SLACK_EMS: f32 = 0.5;

/// runを再構築せず、原本行の寄せと相対原点を既存段落へ適用する。
fn position_structured_paragraph(
    paragraph: Paragraph,
    line: &StructuredTextLine,
    origin_x: f32,
    page_width: Option<f32>,
    section_origin_x: Option<f32>,
) -> Paragraph {
    // 途中で折り返せない URL だけの行は、代わりのフォントの字幅が広くても収まるように、右の余白を
    // 置かず原本の左端から組む。
    let alignment = match line.alignment {
        ParagraphAlignment::Right
            if ["http://", "https://"]
                .iter()
                .any(|scheme| line.text.trim_start().starts_with(scheme)) =>
        {
            ParagraphAlignment::Left
        }
        alignment => alignment,
    };
    match alignment {
        ParagraphAlignment::Center => {
            let paragraph = paragraph.align(AlignmentType::Center);
            if let Some((left, right)) = page_width.and_then(|width| {
                paragraph_anchor::centred_indents(
                    line.left_x,
                    line.right_x,
                    section_origin_x.unwrap_or(origin_x),
                    width,
                )
            }) {
                return paragraph.indent(Some(left), None, Some(right), None);
            }
            if let Some(indent) = pdf_points_to_indent_twips(origin_x)
                && indent > 0
            {
                return paragraph.indent(None, None, Some(indent), None);
            }
            paragraph
        }
        ParagraphAlignment::Right => {
            let paragraph = paragraph.align(AlignmentType::Right);
            // 左の余りが少ない行は、字の送りの丸めや代わりのフォントの字幅の差で最後の字が次の行へ
            // 折り返さないよう、左へ広げる。右の余白を狭めると、行の字がすべて原本より右（縦書きでは
            // 下）へずれる（官報 0218 の最後の字は 4pt 下の欄外の罫線にかかる）。
            let size = structured_line_max_font_size(line);
            let slack = (line.left_x - origin_x < RIGHT_ALIGNED_ROOM_EMS * size)
                .then(|| -((RIGHT_ALIGNED_SLACK_EMS * size * 20.).round() as i32))
                .filter(|slack| *slack < 0);
            let right_margin = page_width
                .and_then(|width| pdf_points_to_indent_twips((width - line.right_x).max(0.0)))
                .filter(|indent| *indent > 0);
            match (slack, right_margin) {
                (None, None) => paragraph,
                (slack, right_margin) => paragraph.indent(slack, None, right_margin, None),
            }
        }
        ParagraphAlignment::Left => {
            if let Some(indent) = pdf_points_to_indent_twips((line.left_x - origin_x).max(0.0))
                && indent > 0
            {
                return paragraph.indent(Some(indent), None, None, None);
            }
            paragraph
        }
    }
}

/// 連続する PDF 本文行の間にある空白を DOCX paragraph spacing へ変換する。
fn pdf_vertical_blank_gap_twips(
    previous: Option<&StructuredTextLine>,
    current: &StructuredTextLine,
) -> Option<u32> {
    let previous = previous?;
    pdf_vertical_blank_gap_from_line_to_y(previous, current.top_y)
}

/// 前の行との空白を twips で返す。原本で前の行に重なった行は空白 0 とし、
/// 重なった分を `debt` にためて次からの空白で返す。そうしないと重なった行の数だけ段が原本より長くなる。
fn overlap_carried_gap_twips(
    previous: Option<&StructuredTextLine>,
    current: &StructuredTextLine,
    debt: &mut u32,
) -> Option<u32> {
    let Some(previous) = previous else {
        *debt = 0;
        return None;
    };
    let previous_size = structured_line_max_font_size(previous);
    let previous_bottom = previous.top_y - previous_size;
    let Some(gap) = pdf_vertical_blank_gap_between_y(previous_bottom, current.top_y) else {
        let overlap = (current.top_y - previous_bottom).min(structured_line_max_font_size(current));
        *debt += pdf_points_to_floor_twips(overlap)
            .and_then(|twips| u32::try_from(twips).ok())
            .unwrap_or(0);
        return Some(0);
    };
    // 2 行分以上の空白は本文ブロックの区切りなので、前のブロックの重なりを持ち越さない。
    if f64::from(gap) / 20.0 >= 2.0 * f64::from(previous_size) {
        *debt = 0;
        return Some(gap);
    }
    let repaid = gap.min(*debt);
    *debt -= repaid;
    Some(gap - repaid)
}

/// PDF 本文行の下端から次 block 上端までの空白を twips へ変換する。
fn pdf_vertical_blank_gap_from_line_to_y(
    line: &StructuredTextLine,
    next_top_y: f32,
) -> Option<u32> {
    let line_bottom = line.top_y - structured_line_max_font_size(line);
    pdf_vertical_blank_gap_between_y(line_bottom, next_top_y)
}

/// 表の左右のすぐ脇に同じ高さで置かれた短いラベルだけを、本文の流れから除外して測る。
fn is_inline_table_side_label(line: &StructuredTextLine, table: ParsedBounds) -> bool {
    let em = structured_line_max_font_size(line);
    let width = line.right_x - line.left_x;
    let gap = (line.left_x - table.x1).max(table.x0 - line.right_x);
    width > 0.
        && width <= 5. * em
        && (0. ..=1.5 * em).contains(&gap)
        && line.top_y <= table.y1
        && line.top_y - em >= table.y0
}

/// 2 つの図が同じ高さに横に並ぶか（高さの半分以上が重なり、左右に重ならない）。
/// 位置を決めて浮かせる図や回した図は並べない。
fn images_side_by_side(image: &ParsedImageElement, next: &ParsedImageElement) -> bool {
    let (a, b) = (
        normalized_bounds(image.bounds),
        normalized_bounds(next.bounds),
    );
    let overlap = a.y1.min(b.y1) - a.y0.max(b.y0);
    let shorter = (a.y1 - a.y0).min(b.y1 - b.y0);
    [image, next]
        .iter()
        .all(|image| !image.floating && image.rotation_degrees == 0)
        && shorter > 0.0
        && overlap >= 0.5 * shorter
        && (b.x0 >= a.x1 - 1.0 || a.x0 >= b.x1 - 1.0)
}

/// 縦書きの段で、前の表の下に配置される本文の行間を物理的な表の端で制限する。
fn vertical_paragraph_gap_after_table(
    is_vertical: bool,
    before: u32,
    table_bottom: Option<f32>,
    line_top: f32,
) -> u32 {
    if !is_vertical {
        return before;
    }
    table_bottom.map_or(before, |bottom| {
        before.min(pdf_vertical_blank_gap_between_y(bottom, line_top).unwrap_or(0))
    })
}

#[cfg(test)]
mod vertical_paragraph_gap_tests {
    use super::*;

    /// 表と重なる縦書きの行は空きを加えず、横書きの原本行間を維持する。
    #[test]
    fn only_vertical_paragraphs_use_the_table_boundary() {
        assert_eq!(
            vertical_paragraph_gap_after_table(false, 18, Some(200.0), 201.0),
            18
        );
        assert_eq!(
            vertical_paragraph_gap_after_table(true, 18, Some(200.0), 201.0),
            0
        );
        assert_eq!(
            vertical_paragraph_gap_after_table(true, 18, None, 201.0),
            18
        );
    }
}

/// 先行 block 下端と次 block 上端の PDF 座標差を twips へ変換する。
fn pdf_vertical_blank_gap_between_y(previous_bottom_y: f32, next_top_y: f32) -> Option<u32> {
    let gap_points = previous_bottom_y - next_top_y;
    u32::try_from(pdf_points_to_floor_twips(gap_points)?).ok()
}

/// PDF text row から style 情報つき structured run を作る。
/// 行の両端だけをtrimし、描画命令の境界にある明示的な空白を保持する。
fn structured_text_runs_from_row(
    row: &[&ParsedTextElement],
    page_graphics: &[ParsedGraphicElement],
) -> Vec<StructuredTextRun> {
    structured_text_runs_with_guides(
        row,
        page_graphics,
        row,
        None,
        &SourceCharacterSpacing::default(),
        None,
    )
}

/// 各要素の書式を復元し、対応するルビがあれば親文字runへ付ける。`page_texts` は下線と帯の線を
/// 見分けるための、行の上下を含むページの文字片。
fn structured_text_runs_with_guides(
    row: &[&ParsedTextElement],
    page_graphics: &[ParsedGraphicElement],
    page_texts: &[&ParsedTextElement],
    guides: Option<&inline_ruby::Guides>,
    character_spacing: &SourceCharacterSpacing,
    chart_layout: Option<(&source_chart_labels::Layout, bool)>,
) -> Vec<StructuredTextRun> {
    let Some(first) = row.first() else {
        return Vec::new();
    };
    let baseline_offsets = inline_baseline::offsets(row);
    let mut runs = Vec::new();
    let mut right = first.bounds.x1;
    let mut height_sum = 0.0;
    for (index, text) in row.iter().enumerate() {
        let mut value = row_fragment_text(&text.text, index, row.len()).to_string();
        if value.is_empty() {
            continue;
        }
        let mut synthetic_separator = false;
        let mut separator_ems = 0;
        if index > 0 {
            let previous = row[index - 1];
            let gap = text.bounds.x0 - right;
            let avg_height = height_sum / index as f32;
            if (fragment_gaps::clear_gap(previous, text, gap, character_spacing) > avg_height * 0.8
                || numeric_word_gap::needs_separator(previous, text, gap)
                || numeric_word_gap::split_by_rule(previous, text, page_graphics)
                || table_monospace_spacing::between(previous, text)
                    == Some(table_monospace_spacing::Spacing::OneSpace))
                && !value.starts_with(char::is_whitespace)
                && !runs
                    .last()
                    .is_some_and(|run: &StructuredTextRun| run.text.ends_with(char::is_whitespace))
            {
                // 前の金額の末尾に付いた減の印（「565,691△」）は、続く金額の印として空白の後へ移す。
                if let Some(mark) = numeric_word_gap::trailing_minus_mark(
                    runs.last().map(|run: &StructuredTextRun| run.text.as_str()),
                    &value,
                ) && let Some(last) = runs.last_mut()
                {
                    last.text.pop();
                    value.insert(0, mark);
                }
                separator_ems =
                    fragment_gaps::full_width_spaces(previous, text, gap, character_spacing);
                value.insert(0, ' ');
                synthetic_separator = true;
            }
        }
        let source_spacing = character_spacing
            .get(text)
            .filter(|_| synthetic_separator || value == text.text);
        let sideways_stretch = (value.trim() == text.text.trim())
            .then_some(text.horizontal_scale)
            .flatten();
        // 横倒しの単位の後ろの原本の空きは、描画側が欧文と和文の間に入れる空きが受け持つ。
        if sideways_stretch.is_some() {
            value.truncate(value.trim_end().len());
        }
        let half_em_digit_spacing = (value == text.text)
            .then(|| half_em_digits::fragment_spacing(text, character_spacing))
            .flatten();
        runs.push(StructuredTextRun {
            text: value,
            style: StructuredTextStyle {
                font_weight: text.font_weight,
                fill_stroke_width: text.fill_stroke_width,
                font_size: text.font_size,
                font_name: text.font_name.clone(),
                font_embedded: false,
                embedded_face: None,
                fill_color: text.fill_color.clone(),
                underline: text.underline.or(parsed_text_has_underline(
                    text,
                    page_graphics,
                    page_texts,
                )
                .then_some(TextUnderline::Single)),
                ruled_band: ruled_bands::band_around(text, page_graphics, page_texts),
                half_em_digit_spacing,
                spacing_pieces: Vec::new(),
                source_bounds: text
                    .baseline_y
                    .filter(|y| {
                        y.is_finite()
                            && *y == text.bounds.y0
                            && (text.bounds.y1 - text.bounds.y0 - text.font_size).abs() < 0.001
                    })
                    .map(|_| text.bounds),
                source_rect: [
                    text.bounds.x0,
                    text.bounds.x1,
                    text.bounds.y0,
                    text.bounds.y1,
                ]
                .iter()
                .all(|v| v.is_finite())
                .then_some(text.bounds),
                source_accounting_width: None,
                placement: None,
                source_spacing,
                spread_spacing: spread_labels::spacing(text, character_spacing),
                source_anchor: character_spacing
                    .widget_anchor(text)
                    .map(StructuredSourceAnchor::Widget)
                    .or_else(|| {
                        chart_layout
                            .and_then(|(layout, report)| layout.anchor(text, report))
                            .map(StructuredSourceAnchor::Chart)
                    })
                    .map(Box::new),
                synthetic_separator,
                separator_ems,
                source_stretch: sideways_stretch,
                baseline_offset: baseline_offsets[index],
                ruby: guides
                    .and_then(|guides| guides.get(&std::ptr::from_ref(*text)))
                    .cloned(),
            },
        });
        right = right.max(text.bounds.x1);
        height_sum += (text.bounds.y1 - text.bounds.y0).abs().max(1.0);
    }
    if compressed_at_punctuation(row) {
        fit_to_source_extent(&mut runs, right - first.bounds.x0);
    }
    runs
}

/// 行の字が詰められているのが、約物の後の文字片の切れ目だけか（各文字片は全角の送りで、
/// 前の文字片が約物で終わる所だけ次の文字片が前に寄る）。字送り全体を詰めた行（Tc）は
/// 原本の字間として別に扱う。
fn compressed_at_punctuation(row: &[&ParsedTextElement]) -> bool {
    let full = |text: &ParsedTextElement| {
        let count = text.text.chars().count() as f32;
        ((text.bounds.x1 - text.bounds.x0) - count * text.font_size).abs()
            <= FULL_WIDTH_TOLERANCE_PT
    };
    row.iter().all(|text| full(text))
        && row.windows(2).all(|pair| {
            let gap = pair[1].bounds.x0 - pair[0].bounds.x1;
            gap >= -FULL_WIDTH_TOLERANCE_PT
                || pair[0]
                    .text
                    .trim_end()
                    .ends_with(['、', '。', '，', '．', '）', '」', '』', '・', '：', '；'])
        })
        && row
            .windows(2)
            .any(|pair| pair[1].bounds.x0 < pair[0].bounds.x1 - FULL_WIDTH_TOLERANCE_PT)
}

/// 全角の送りとみなす文字片の幅の誤差（pt）。
const FULL_WIDTH_TOLERANCE_PT: f32 = 0.5;

/// 全角の字だけの行で、原本の行の長さが全角の送りの合計より短い分（行に収めるために約物を
/// 半角に詰めた分）を、行の字に均した負の字間にする。
///
/// 官報は行に収まらない約物を半角に詰めて組む（0416 の「，」「．」）。全角で組むと行が
/// セルや段の幅を越え、最後の字が折り返す。字間を持つ run・字の大きさの違う run のある行、
/// 詰めた幅が小さすぎる行と大きすぎる行（行の組み立ての誤り）は変えない。
fn fit_to_source_extent(runs: &mut [StructuredTextRun], extent: f32) {
    let Some(size) = runs.first().map(|run| run.style.font_size) else {
        return;
    };
    let wide = |ch: char| u32::from(ch) >= 0x3000;
    let count = runs
        .iter()
        .map(|run| run.text.chars().count())
        .sum::<usize>();
    if count == 0
        || !(size.is_finite() && size > 0.0 && extent.is_finite())
        || runs.iter().any(|run| {
            run.style.source_spacing.is_some()
                || run.style.placement.is_some()
                || run.style.ruby.is_some()
                || (run.style.font_size - size).abs() > 0.01
                || !run.text.chars().all(wide)
        })
    {
        return;
    }
    let deficit = count as f32 * size - extent;
    if deficit < MIN_FIT_EMS * size || deficit > MAX_FIT_RATIO * count as f32 * size {
        return;
    }
    let spacing = -((deficit * 20.0 / count as f32).ceil() as i32);
    for run in runs.iter_mut() {
        run.style.source_spacing = Some(spacing);
    }
}

/// 字間で詰める、行の詰まりの下限（字の大きさに対する比）と上限（行の長さに対する比）。
const MIN_FIT_EMS: f32 = 0.4;
const MAX_FIT_RATIO: f32 = 0.15;

/// 行の外側の空白だけを除き、断片間の空白は原文通り返す。
fn row_fragment_text(text: &str, index: usize, len: usize) -> &str {
    let text = if index == 0 { text.trim_start() } else { text };
    if index + 1 == len {
        text.trim_end()
    } else {
        text
    }
}

/// structured line の各runへPDF埋め込みfont利用可否を付与する。
fn mark_embedded_fonts_in_line(
    line: &mut StructuredTextLine,
    embedded_fonts: &[ParsedEmbeddedFont],
    space_family: &str,
) {
    for run in &mut line.runs {
        let font = run
            .style
            .font_name
            .as_deref()
            .and_then(|name| embedded_fonts.iter().find(|font| font.font_name == name));
        run.style.font_embedded = font.is_some();
        run.style.embedded_face = font.and_then(|font| embedded_face::Face::read(&font.bytes));
    }
    if !line.runs.iter().any(|run| run.style.ruby.is_some()) {
        positioned_type1::prepare(line, embedded_fonts, space_family);
    }
}

/// structured run から DOCX run を作る。
fn docx_run_from_structured_run(structured_run: &StructuredTextRun) -> Run {
    let mut run = text_run(fragment_gaps::run_text(structured_run).as_ref());
    if let Some(offset) = structured_run.style.baseline_offset {
        run = run.style(&inline_baseline::marker(offset));
    }
    // 原本の長さに合わせる横倍率（行に収めた横倒しの英数字、原本と一致した等幅セルの run）。
    if let Some(stretch) = structured_run.style.source_stretch
        && !structured_run.style.font_embedded
        && structured_run.style.placement.is_none()
    {
        run = run.stretch(i32::from(stretch));
    }
    if let Some(placement) = structured_run.style.placement {
        run = run
            .stretch(placement.stretch)
            .character_spacing(placement.spacing);
    } else if !structured_run.style.synthetic_separator
        && let Some(spacing) = structured_run.style.source_spacing
    {
        run = run.character_spacing(spacing);
    }
    // ゴシックの原本の半em数字を Noto で出すときは、原本の送りまで細くする。
    else if let Some(stretch) = native_table_text::noto_accounting_stretch(structured_run) {
        run = run.stretch(stretch);
    }
    // 明朝の原本の半em数字をヒラギノ明朝（数字 0.588em）で出すときは、run の長さを原本にそろえる。
    else if !structured_run.style.font_embedded
        && let Some(spacing) = structured_run.style.half_em_digit_spacing
    {
        run = run.character_spacing(spacing);
    }
    if let Some(size) = pdf_font_size_to_half_points(structured_run.style.font_size) {
        run = run.size(size);
    }
    if let Some(font_name) = structured_run.style.font_name.as_deref()
        && !font_name.trim().is_empty()
    {
        run = apply_pdf_font_name_to_run(
            run,
            font_name,
            structured_run.style.font_embedded,
            structured_run.style.embedded_face,
            structured_run.style.font_weight,
        );
    } else if let Some(bold) = declared_font_bold(
        structured_run.style.embedded_face,
        structured_run.style.font_weight,
    ) {
        run = if bold { run.bold() } else { run.disable_bold() };
    }
    if let Some(color) = structured_run.style.fill_color.as_deref()
        && is_rgb_hex_color(color)
    {
        run = run.color(color);
    }
    if structured_run.style.fill_stroke_width.is_some_and(|width| {
        let size = structured_run.style.font_size;
        width.is_finite()
            && size.is_finite()
            && size > 0.
            && (0.01..=0.04).contains(&(width / size))
    }) {
        run = run.bold();
    }
    underlined_run(run, structured_run.style.underline)
}

/// 字に添えた線の本数を DOCX の下線（`w:u`）にする。
fn underlined_run(run: Run, line: Option<TextUnderline>) -> Run {
    match line {
        Some(TextUnderline::Single) => run.underline("single"),
        Some(TextUnderline::Double) => run.underline("double"),
        None => run,
    }
}

/// 埋め込みfaceを先に使い、sourceの有効なdescriptor値を二値の太字へ対応させる。
fn declared_font_bold(face: Option<embedded_face::Face>, weight: Option<u16>) -> Option<bool> {
    face.map(|face| face.bold).or_else(|| {
        weight
            .filter(|value| (1..=1000).contains(value))
            .map(|value| value >= 700)
    })
}

/// 埋め込みfaceの属性を優先し、通常の代替fontだけ名前からstyleを推定する。
fn apply_pdf_font_name_to_run(
    mut run: Run,
    font_name: &str,
    embedded: bool,
    face: Option<embedded_face::Face>,
    source_weight: Option<u16>,
) -> Run {
    run = run.fonts(if embedded {
        run_fonts(font_name)
    } else {
        run_fonts_from_pdf_font_name(font_name)
    });
    let normalized = font_name.to_ascii_lowercase();
    let infer = !(embedded && font_name.starts_with("JadeT1-"));
    let compatible = (!embedded)
        .then(|| roman_fallback::known(font_name))
        .flatten();
    let named_weight = infer
        .then(|| source_font_weight::weight(font_name))
        .flatten();
    let weight = declared_font_bold(face, source_weight)
        .or_else(|| compatible.map(|font| font.bold))
        .or(named_weight);
    match weight {
        Some(true) => run = run.bold(),
        Some(false) => run = run.disable_bold(),
        None => {}
    }
    if face.map_or(
        infer
            && (normalized.contains("italic")
                || normalized.contains("oblique")
                || compatible.is_some_and(|font| font.italic)),
        |face| face.italic,
    ) {
        run = run.italic();
    }
    run
}

/// PDF font size（pt）を DOCX の half-points に変換する。
fn pdf_font_size_to_half_points(font_size: f32) -> Option<usize> {
    if !font_size.is_finite() || font_size <= 0.0 {
        return None;
    }
    Some((font_size * 2.0).round().max(1.0) as usize)
}

/// PDF BaseFont 名から DOCX run fonts を作る。
fn run_fonts_from_pdf_font_name(font_name: &str) -> RunFonts {
    let font_name = docx_font_name_from_pdf_font_name(font_name);
    run_fonts(font_name.as_str())
}

/// 解決済みfont名からDOCX run fontsを作る。
fn run_fonts(font_name: &str) -> RunFonts {
    RunFonts::new()
        .ascii(font_name)
        .hi_ansi(font_name)
        .east_asia(font_name)
        .cs(font_name)
}

/// PDF の subset/PostScript フォント名を DOCX renderer が解決しやすい名前へ正規化する。
fn docx_font_name_from_pdf_font_name(font_name: &str) -> String {
    if let Some(compatible) = roman_fallback::known(font_name) {
        return compatible.family.to_string();
    }
    let stripped = font_name
        .split_once('+')
        .map(|(_, name)| name)
        .unwrap_or(font_name)
        .trim();
    let lower = stripped.to_ascii_lowercase();
    if pdf_font_name_is_mincho(&lower) {
        return "Hiragino Mincho ProN".to_string();
    }
    if pdf_font_name_is_ms_pgothic(&lower) {
        return "Arial Unicode MS".to_string();
    }
    if lower.contains("hirakaku")
        || lower.contains("hiragino")
        || lower.contains("kozgo")
        || lower.contains("yugothic")
        || lower.contains("gothic")
    {
        return "Noto Sans CJK JP".to_string();
    }
    if lower.starts_with("helvetica") {
        return "Arial".to_string();
    }
    if lower == "times-roman"
        || lower.starts_with("times-bold")
        || lower.starts_with("times-italic")
    {
        return "Times New Roman".to_string();
    }
    if lower.starts_with("courier") {
        return "Courier New".to_string();
    }
    match stripped {
        "ArialMT" => "Arial".to_string(),
        "Arial-BoldMT" => "Arial".to_string(),
        "TimesNewRomanPSMT" => "Times New Roman".to_string(),
        "TimesNewRomanPS-BoldMT" | "Times New Roman,Bold" => "Times New Roman".to_string(),
        "TimesNewRomanPS-ItalicMT" => "Times New Roman".to_string(),
        "TimesNewRomanPS-BoldItalicMT" => "Times New Roman".to_string(),
        _ => stripped.to_string(),
    }
}

/// PDF font 名が和文明朝系を表すか判定する。
fn pdf_font_name_is_mincho(font_name: &str) -> bool {
    let lower = font_name.to_ascii_lowercase();
    lower.contains("hiramin")
        || lower.contains("kozmin")
        || lower.contains("yumin")
        || lower.contains("mincho")
}

/// PDF font 名が MS PGothic を表すか判定する。
fn pdf_font_name_is_ms_pgothic(font_name: &str) -> bool {
    let lower = font_name.to_ascii_lowercase();
    lower.contains("ms-pgothic") || lower.contains("mspgothic")
}

/// 代替フォントの字幅差を補う DOCX 横scale（percent）を返す。
fn docx_font_stretch_from_pdf_font_name(font_name: &str) -> Option<i32> {
    let stripped = font_name
        .split_once('+')
        .map(|(_, name)| name)
        .unwrap_or(font_name)
        .trim();
    pdf_font_name_is_ms_pgothic(stripped).then_some(92)
}

/// 表内で共通する解決可能な PDF font 名を返す。
fn common_usable_pdf_font_name<'a>(
    font_names: impl IntoIterator<Item = &'a str>,
) -> Option<String> {
    let mut common = None::<(String, String, Option<(bool, bool)>)>;
    for font_name in font_names {
        let stripped = font_name.trim().trim_start_matches('/');
        if stripped.is_empty()
            || (stripped.len() > 1
                && stripped.starts_with('F')
                && stripped[1..].chars().all(|ch| ch.is_ascii_digit()))
        {
            continue;
        }
        let normalized = docx_font_name_from_pdf_font_name(stripped);
        // 同じ互換familyでも異なるRoman faceを表全体の一つのstyleへ統合しない。
        let compatible_style = roman_fallback::known(stripped).map(|font| (font.bold, font.italic));
        match common.as_ref() {
            Some((_, current, style)) if current != &normalized || style != &compatible_style => {
                return None;
            }
            Some(_) => {}
            None => common = Some((font_name.to_string(), normalized, compatible_style)),
        }
    }
    common.map(|(font_name, _, _)| font_name)
}

/// 表内で共通する妥当な PDF font size（pt）を返す。
fn common_usable_pdf_font_size(font_sizes: impl IntoIterator<Item = f32>) -> Option<f32> {
    let sizes = font_sizes
        .into_iter()
        .filter(|size| size.is_finite() && (4.0..=96.0).contains(size))
        .collect::<Vec<_>>();
    let first = *sizes.first()?;
    if sizes.iter().any(|size| (size - first).abs() > 0.25) {
        return None;
    }
    Some(sizes.iter().sum::<f32>() / sizes.len() as f32)
}

/// RGB hex 色として扱えるかを判定する。
fn is_rgb_hex_color(color: &str) -> bool {
    color.len() == 6 && color.chars().all(|ch| ch.is_ascii_hexdigit())
}

/// ページ内の行を通常 flow または段組 flow の順に並べる。
fn order_text_lines_for_layout(
    parsed: &ParsedDocument,
    page: usize,
    lines: Vec<StructuredTextLine>,
    column_rule_x: Option<f32>,
) -> Vec<StructuredTextLine> {
    if lines.is_empty() {
        return lines;
    }
    let split_count = lines.iter().filter(|line| line.split_from_row).count();
    let Some((column_top_y, column_bottom_y)) = text_column_vertical_bounds(&lines) else {
        return lines;
    };
    let full_width_lines_are_outside_columns = lines
        .iter()
        .filter(|line| !line.split_from_row)
        .all(|line| {
            line.top_y > column_top_y + TEXT_ROW_Y_TOLERANCE_PT
                || line.top_y < column_bottom_y - TEXT_ROW_Y_TOLERANCE_PT
        });
    if split_count < 4
        || (split_count * 5 < lines.len() * 4 && !full_width_lines_are_outside_columns)
    {
        return lines;
    }
    let page_width = parsed
        .pages
        .iter()
        .find(|parsed_page| parsed_page.page_number == page)
        .map(|page| parsed_page_display_size_points(page).0)
        .unwrap_or_else(|| {
            lines
                .iter()
                .map(|line| line.right_x)
                .fold(f32::NEG_INFINITY, f32::max)
        });
    let Some(columns) = layout_column_starts(&lines, page_width, column_rule_x) else {
        return lines;
    };
    let mut leading_lines = Vec::new();
    let mut column_lines = Vec::new();
    let mut trailing_lines = Vec::new();
    for line in lines {
        if !line.split_from_row && line.top_y > column_top_y + TEXT_ROW_Y_TOLERANCE_PT {
            leading_lines.push(line);
        } else if !line.split_from_row && line.top_y < column_bottom_y - TEXT_ROW_Y_TOLERANCE_PT {
            trailing_lines.push(line);
        } else {
            column_lines.push(line);
        }
    }
    leading_lines.sort_by(|a, b| {
        b.top_y
            .total_cmp(&a.top_y)
            .then(a.left_x.total_cmp(&b.left_x))
    });
    column_lines.sort_by(|a, b| {
        layout_column_index(a, &columns, column_rule_x)
            .cmp(&layout_column_index(b, &columns, column_rule_x))
            .then(b.top_y.total_cmp(&a.top_y))
            .then(a.left_x.total_cmp(&b.left_x))
    });
    trailing_lines.sort_by(|a, b| {
        b.top_y
            .total_cmp(&a.top_y)
            .then(a.left_x.total_cmp(&b.left_x))
    });
    leading_lines.extend(column_lines);
    leading_lines.extend(trailing_lines);
    leading_lines
}

/// 分割 row 由来の段組本文が占める上端・下端 y 座標を返す。
fn text_column_vertical_bounds(lines: &[StructuredTextLine]) -> Option<(f32, f32)> {
    let mut column_y = lines
        .iter()
        .filter(|line| line.split_from_row)
        .map(|line| line.top_y);
    let first = column_y.next()?;
    Some(column_y.fold((first, first), |(top, bottom), y| {
        (top.max(y), bottom.min(y))
    }))
}

/// 段組本文より上にある1段行の数を返す。
fn leading_single_column_line_count(lines: &[StructuredTextLine]) -> usize {
    let Some((column_top_y, _)) = text_column_vertical_bounds(lines) else {
        return 0;
    };
    lines
        .iter()
        .take_while(|line| {
            !line.split_from_row && line.top_y > column_top_y + TEXT_ROW_Y_TOLERANCE_PT
        })
        .count()
}

/// 段組本文より下にある1段行の数を返す。
fn trailing_single_column_line_count(lines: &[StructuredTextLine]) -> usize {
    let Some((_, column_bottom_y)) = text_column_vertical_bounds(lines) else {
        return 0;
    };
    lines
        .iter()
        .rev()
        .take_while(|line| {
            !line.split_from_row && line.top_y < column_bottom_y - TEXT_ROW_Y_TOLERANCE_PT
        })
        .count()
}

/// 段組とみなせる column 左端を推定する。
fn infer_text_columns<'a>(
    lines: impl IntoIterator<Item = &'a StructuredTextLine>,
    page_width: f32,
) -> Option<Vec<f32>> {
    let mut lefts = lines
        .into_iter()
        .filter(|line| line.split_from_row)
        .map(|line| line.left_x)
        .collect::<Vec<_>>();
    if lefts.len() < 4 {
        return None;
    }
    lefts.sort_by(f32::total_cmp);
    let cluster_gap = (page_width * 0.2).max(48.0);
    let mut clusters: Vec<Vec<f32>> = Vec::new();
    for left in lefts {
        if let Some(cluster) = clusters
            .iter_mut()
            .find(|cluster| (cluster[0] - left).abs() <= cluster_gap)
        {
            cluster.push(left);
        } else {
            clusters.push(vec![left]);
        }
    }
    let columns = clusters
        .iter()
        .filter(|cluster| cluster.len() >= 2)
        .map(|cluster| cluster.iter().sum::<f32>() / cluster.len() as f32)
        .collect::<Vec<_>>();
    (columns.len() >= 2).then_some(columns)
}

/// line が属する column index を返す。
fn column_index_for_line(line: &StructuredTextLine, columns: &[f32]) -> usize {
    columns
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            (line.left_x - **a)
                .abs()
                .total_cmp(&(line.left_x - **b).abs())
        })
        .map(|(index, _)| index)
        .unwrap_or(0)
}

/// 原本の縦罫線があるときは、各側の最も左にある本文行を段原点にする。
fn layout_column_starts(
    lines: &[StructuredTextLine],
    page_width: f32,
    column_rule_x: Option<f32>,
) -> Option<Vec<f32>> {
    let Some(x) = column_rule_x else {
        return infer_text_columns(lines, page_width);
    };
    let mut starts = [f32::INFINITY; 2];
    for line in lines.iter().filter(|line| line.split_from_row) {
        let side = usize::from(line.left_x >= x);
        starts[side] = starts[side].min(line.left_x);
    }
    starts
        .iter()
        .all(|x| x.is_finite())
        .then(|| starts.to_vec())
}

/// 縦罫線のあるページでは、行の字下げにかかわらず罫線を段の境界にする。
fn layout_column_index(
    line: &StructuredTextLine,
    columns: &[f32],
    column_rule_x: Option<f32>,
) -> usize {
    column_rule_x.map_or_else(
        || column_index_for_line(line, columns),
        |x| usize::from(line.left_x >= x),
    )
}

/// 大きな水平ギャップで分割した text row segment。
struct TextRowSegment<'a> {
    /// segment 内の text element。
    texts: Vec<&'a ParsedTextElement>,
    /// rowの分割、または複数行で確認した空白帯の本文区間に由来するか。
    split_from_row: bool,
}

/// structured DOCX へ出力する page 単位のテキスト行。
#[derive(Debug, Clone, PartialEq)]
struct StructuredTextPage {
    /// PDF page 番号。
    page: usize,
    /// page 内の上から下へ並ぶ段落行。
    lines: Vec<StructuredTextLine>,
    /// 一部の高さだけを区切る縦罫線でも分けた行（段を並べて組めるときだけ [`Self::lines`] の
    /// 代わりに使う）。分けた行が無ければ `None`。
    band_split_lines: Option<BandSplitLines>,
    /// 原本の座標で組めると確認した横長の本文と背景。
    landscape_prose: Option<landscape_ruled_prose::Prepared>,
    /// 左右の本文を分ける原本の独立した縦罫線の横位置。
    column_rule_x: Option<f32>,
    /// 座標を確認したグラフのラベルを持つ。
    has_charts: bool,
    /// 原本の複数パネルに合わせ、同じページのフォーム行も用紙に固定する。
    positioned_report: bool,
}

/// 追加の罫線で分けた行と、実際に切れ目を足した罫線。
#[derive(Debug, Clone, PartialEq)]
struct BandSplitLines {
    /// 段組みに使う行。
    lines: Vec<StructuredTextLine>,
    /// 採用する段の境界を確認するための罫線。
    rules: Vec<ParsedBounds>,
}

/// 単一ページ内で検出した段組本文と、その前後にある全幅行を表す。
#[derive(Debug, Clone, PartialEq)]
struct DetectedTextColumnLayout {
    /// 梱包する実段幅と、本文indentに共通の段原点。
    frame: column_frame::Frame,
    /// 段組本文の各 column 左端（pt）。
    columns: Vec<f32>,
    /// 採用した原本の縦罫線の横位置。
    column_rule_x: Option<f32>,
    /// 段組本文より前に置く1段行の数。
    leading_single_column_line_count: usize,
    /// 段組本文として出力する行数。
    column_line_count: usize,
    /// 段組本文より前に全幅の段落または表がある。
    has_leading_single_column: bool,
    /// 段組本文より後に全幅の段落または表がある。
    has_trailing_single_column: bool,
}

/// 1 PDF ページの開始・段組み切り替え・終了に使う DOCX section property 群。
struct TextPageSectionProperties {
    /// 段組み本文より前の全幅 section property。
    leading_single_column: Option<SectionProperty>,
    /// 末尾の全幅注記より前に閉じる段組み section property。
    column_before_trailing: Option<SectionProperty>,
    /// ページ末尾の section property。
    final_section: SectionProperty,
}

/// structured page の段落へ付与する section property 参照群。
#[derive(Default)]
struct StructuredPageSectionRefs<'a> {
    /// 段組み本文より前の全幅 section property。
    leading_single_column: Option<&'a SectionProperty>,
    /// 末尾の全幅注記より前に閉じる段組み section property。
    column_before_trailing: Option<&'a SectionProperty>,
    /// 非最終 PDF ページの末尾へ付与する section property。
    page_end: Option<&'a SectionProperty>,
    /// 回転前の用紙の原点に表を置くときに使う物理余白。
    physical_page_margin: Option<&'a PageMargin>,
    /// この section に物理用紙の向きで表を出力したことを記録する。
    physical_table: Option<&'a std::cell::Cell<bool>>,
    /// 罫線の無い空きで原本の表の段を分けたか。
    gap_table_tier: bool,
    /// ページの全高にまたがる本文・表と二段の領域を隔てる原本の境界。
    full_height_region: Option<vertical_pages::FullHeightRegion>,
    /// 段の区切り線で分けたページの 1 つの段だけを、その段の左端を原点に組む（段ごとの
    /// セルの中身を組むとき）。
    band: Option<BandRange>,
    /// 段のセルの右端（原本の座標、pt）。セルは段の右の区切り線より右へ広がることがある。
    band_cell_right: Option<f32>,
    /// 子表の幅を確保して原点を動かした段で、原本の境界に掛かる見出しを左へ戻す。
    preserve_band_overhang: bool,
    /// 段のセルの最初の行の段落前の空きを測る原本の y（段の上の全幅の行の下端、無ければどの段
    /// よりも上で始まる段の行の上端）。本文を画像で描き、見出しだけが字のページで、段の字を表の
    /// 上端に詰めて組まず、画像の上の原本の位置に置く。
    band_top: Option<f32>,
    /// 横書きの囲みを復元したページで、縦書き本文の段を分ける原本罫線。
    mixed_divider: Option<ParsedBounds>,
    /// 原本の横長枠の内側では、ページ全体の段で表の挿入順を決めない。
    ruled_strip_cell: bool,
    /// 横に回した縦書き公告のセルで、原本の同じ文字列に属する断片をまとめる。
    vertical_notice_cell: bool,
    /// 同じ段の本文へ置く、原本で隣り合う文字と画像。
    raster_text: &'a [raster_text_runs::Attachment],
    /// 縦書きのページの浮かせた図を、本文ではなく最終 section の header に置くか。
    /// Word・LibreOffice は header を横に組むので、ページ基準の位置を原本の向きのまま使える
    /// （LibreOffice は縦書きの本文に置いた図のページ基準の位置を回して解釈する）。
    header_pictures: bool,
}

impl DetectedTextColumnLayout {
    /// 確認した段境界を使い、行が属する段を求める。
    fn column_index(&self, line: &StructuredTextLine) -> usize {
        layout_column_index(line, &self.columns, self.column_rule_x)
    }

    /// 段組本文が始まる flow index を返す。
    fn column_start_index(&self) -> usize {
        self.leading_single_column_line_count
    }

    /// 段組本文が終わる排他的 flow index を返す。
    fn column_end_index(&self) -> usize {
        self.column_start_index() + self.column_line_count
    }

    /// 指定した flow index が段組本文に含まれるか返す。
    fn contains_column_line(&self, flow_index: usize) -> bool {
        self.column_start_index() <= flow_index && flow_index < self.column_end_index()
    }
}

/// structured DOCX へ出力する 1 行。
#[derive(Debug, Clone, PartialEq)]
struct StructuredTextLine {
    /// 行上端の PDF y 座標。
    top_y: f32,
    /// 行左端の PDF x 座標。
    left_x: f32,
    /// 行右端の PDF x 座標。
    right_x: f32,
    /// PDF 水平位置から推定した段落配置。
    alignment: ParagraphAlignment,
    /// PDF text element ごとの DOCX run。
    runs: Vec<StructuredTextRun>,
    /// 分割した断片の全てで確認できた原本baseline。
    tab_baseline: Option<split_body_row_tabs::Baseline>,
    /// 疑似コードの手順番号または注記記号で確認した原本baseline。
    algorithm_marker_baseline: Option<f32>,
    /// 水平ギャップでのrow分割、または確認済みの段組み本文区間に由来するか。
    split_from_row: bool,
    /// 行テキスト。
    text: String,
}

/// DOCX page edge からの距離を伴う反復 header/footer 行。
#[derive(Debug, Clone, PartialEq)]
struct RepeatedPageChromeLine {
    /// PDF 由来の配置・style 付き行。
    line: StructuredTextLine,
    /// 対応する page edge からの距離（twips）。
    edge_distance_twips: i32,
    /// PDF 行右端から page 右端までの距離（twips）。
    right_indent_twips: i32,
    /// sectionと同じ表示幅のtwip値。未確認寸法は配置補正に使わない。
    page_width_twips: Option<u32>,
}

/// PDF page の反復 header/footer 候補。
#[derive(Debug, Clone, PartialEq, Default)]
struct RepeatedPageChrome {
    /// DOCX header へ移す配置・style 付き反復行。
    header: Option<RepeatedPageChromeLine>,
    /// DOCX footer へ移す配置・style 付き反復行。
    footer: Option<RepeatedPageChromeLine>,
    /// 原本Footerの一行の実寸、または継承解除だけの最小行高を使う。
    source_footer_spacing: bool,
    /// 同じfooterに移す上段の注記と、下段の番号。
    tabbed_footer: Option<page_chrome::TabbedFooter>,
    /// 先行sectionのheaderを空のpartで明示的に解除する。
    clear_header: bool,
    /// 先行sectionのfooterを空のpartで明示的に解除する。
    clear_footer: bool,
}

/// structured line 内で最大の PDF font size を返す。
fn structured_line_max_font_size(line: &StructuredTextLine) -> f32 {
    line.runs
        .iter()
        .map(|run| run.style.font_size)
        .filter(|size| size.is_finite() && *size > 0.0)
        .fold(0.0f32, f32::max)
}

/// 反復 page chrome 行を PDF の右端余白も含む DOCX paragraph へ変換する。
fn paragraph_from_repeated_page_chrome_line(
    chrome_line: &RepeatedPageChromeLine,
    layout: &SectionProperty,
) -> Paragraph {
    let mut line = chrome_line.line.clone();
    let head = chrome_line
        .page_width_twips
        .filter(|_| layout.text_direction == vertical_pages::TEXT_DIRECTION)
        .and_then(|width| {
            let origin = layout.page_margin.left as f32 / 20.0;
            running_head_tabs::header_paragraph(&mut line, origin, width as f32 / 20.0)
        });
    let paragraph = head.unwrap_or_else(|| paragraph_from_structured_line(&line, 0.0, None, None));
    if let Some((left, right)) = chrome_line
        .page_width_twips
        .and_then(|width| page_chrome_anchor::indents(&line, width, &layout.page_margin))
    {
        return paragraph.indent(Some(left), None, Some(right), None);
    }
    if chrome_line.line.alignment == ParagraphAlignment::Right && chrome_line.right_indent_twips > 0
    {
        paragraph.indent(None, None, Some(chrome_line.right_indent_twips), None)
    } else {
        paragraph
    }
}

/// 反復 page chrome を DOCX の header/footer part へ追加する。
fn add_repeated_page_chrome_to_docx(mut docx: Docx, chrome: &RepeatedPageChrome) -> Docx {
    if let Some(header) = repeated_header(chrome, &docx.document.section_property) {
        docx = docx.header(header);
    }
    if let Some(footer) = repeated_footer(chrome, &docx.document.section_property) {
        docx = docx.footer(footer);
    }
    docx
}

/// 原本見出しか、先行ページからの継承を解除する空headerを作る。
fn repeated_header(chrome: &RepeatedPageChrome, layout: &SectionProperty) -> Option<Header> {
    chrome
        .header
        .as_ref()
        .map(|line| {
            let paragraph = paragraph_from_repeated_page_chrome_line(line, layout);
            Header::new().add_paragraph(vertical_running_head(paragraph, line, layout))
        })
        .or_else(|| {
            chrome
                .clear_header
                .then(|| Header::new().add_paragraph(Paragraph::new()))
        })
}

/// 縦書きのページの柱を、字の大きさの行の高さで組む。
///
/// 縦書きの section の上余白は最初の段の上端（段を区切る罫線）で、柱のすぐ下にある。柱の行を
/// 既定の行の高さで組むと（ヒラギノでは字の大きさの 1.5 倍ほど）header が上余白より下まで伸び、
/// LibreOffice は本文をその分下げるので、どの段も短くなって行が折り返す。
fn vertical_running_head(
    paragraph: Paragraph,
    line: &RepeatedPageChromeLine,
    layout: &SectionProperty,
) -> Paragraph {
    let size = structured_line_max_font_size(&line.line);
    if layout.text_direction != vertical_pages::TEXT_DIRECTION || size <= 0.0 {
        return paragraph;
    }
    let Some(height) = pdf_points_to_twips_f32(size).map(|twips| twips.ceil() as u32) else {
        return paragraph;
    };
    paragraph.line_spacing(
        LineSpacing::new()
            .line_rule(docx_rs::LineSpacingType::Exact)
            .line(height as i32),
    )
}

/// 原本見出しか、先行ページからの継承を解除する空footerを作る。
fn repeated_footer(chrome: &RepeatedPageChrome, layout: &SectionProperty) -> Option<Footer> {
    if let Some(tabbed) = &chrome.tabbed_footer {
        return chrome
            .footer
            .as_ref()
            .map(|line| tabbed.build(line, layout));
    }
    chrome
        .footer
        .as_ref()
        .map(|line| {
            let mut paragraph = paragraph_from_repeated_page_chrome_line(line, layout);
            if chrome.source_footer_spacing
                && let Some(spacing) =
                    native_line_pitch::spacing(structured_line_max_font_size(&line.line), 0, 0)
            {
                paragraph = paragraph.line_spacing(spacing);
            }
            Footer::new().add_paragraph(paragraph)
        })
        .or_else(|| {
            chrome.clear_footer.then(|| {
                let mut paragraph = Paragraph::new();
                if chrome.source_footer_spacing
                    && let Some(spacing) = native_line_pitch::spacing_twips(1, 0, 0)
                {
                    paragraph = paragraph.line_spacing(spacing);
                }
                Footer::new().add_paragraph(paragraph)
            })
        })
}

/// 反復header/footerを順に確定し、混在ページの中間sectionへ本文とともに追加する。
/// docx-rs 0.4.22の同時設定は未確定footerを落とすため、footer確定後にheaderを追加する。
/// 一時追加した同じsectionをmoveして戻し、本文・画像payloadの複製を避ける。
fn append_section_with_repeated_chrome(
    mut docx: Docx,
    mut section: Section,
    chrome: &RepeatedPageChrome,
    layout: &SectionProperty,
    pictures: HeaderPictures,
    header_media: &mut Vec<(String, Vec<u8>)>,
) -> Result<Docx, ConvertError> {
    if let Some(footer) = repeated_footer(chrome, layout) {
        section = section.footer(footer);
    }
    docx = docx.add_section(section);
    let header = repeated_header(chrome, layout);
    let header = if pictures.is_empty() {
        header
    } else {
        let mut header = pictures.merge(header);
        take_header_media(&mut header, header_media);
        Some(header)
    };
    if let Some(header) = header {
        let Some(docx_rs::DocumentChild::Section(section)) = docx.document.children.pop() else {
            return Err(ConvertError::Pack(
                "missing intermediate DOCX section".into(),
            ));
        };
        docx = docx.add_section(section.header(header));
    }
    Ok(docx)
}

/// structured DOCX へ出力する 1 run。
#[derive(Debug, Clone, PartialEq)]
struct StructuredTextRun {
    /// run テキスト。
    text: String,
    /// PDF text state から推定した run style。
    style: StructuredTextStyle,
}

/// 本文文字と一意に結び付く表示位置。
#[derive(Debug, Clone, PartialEq)]
enum StructuredSourceAnchor {
    /// PDFフォーム欄の整列と位置。
    Widget(SourceWidgetAnchor),
    /// 確認済みのグラフ領域で使う原本基線と左右端。
    Chart(ParsedBounds),
}

/// structured DOCX へ反映する text style。
#[derive(Debug, Clone, PartialEq)]
struct StructuredTextStyle {
    /// 明示されたsource FontDescriptorのweight。未確認はNone。
    font_weight: Option<u16>,
    /// 原本の同色fill-and-strokeを確認した実効線幅。通常weightとは独立する。
    fill_stroke_width: Option<f32>,
    /// font size（pt）。
    font_size: f32,
    /// PDF BaseFont 名。
    font_name: Option<String>,
    /// PDFに埋め込まれた同名subset fontをDOCXへ再利用できるか。
    font_embedded: bool,
    /// SFNT内部で確認できた埋め込みfaceの属性。
    embedded_face: Option<embedded_face::Face>,
    /// RGB hex fill color。
    fill_color: Option<String>,
    /// 下線（原本の字の下の短い水平線、または字で引いた下線・傍線）。
    underline: Option<TextUnderline>,
    /// 字を上下から挟む原本の帯の罫線。
    ruled_band: Option<ruled_bands::Band>,
    /// 半em送りの原本の数字をヒラギノ明朝で組むときに、run全体の長さを原本にそろえる字間（twips）。
    half_em_digit_spacing: Option<i32>,
    /// 原本が行の中の一部の約物だけを詰めたときの、続く字の数と字間（twips）。均して詰める行は空。
    spacing_pieces: source_line::Pieces,
    /// 正立baselineとem高が確認できた、未加工のsource glyph矩形。
    source_bounds: Option<ParsedBounds>,
    /// 原本断片の表示座標での矩形。正立baselineの確認を求めない。
    source_rect: Option<ParsedBounds>,
    /// 表セルで同じ数字または区切りと対応した原本断片の横幅。
    source_accounting_width: Option<f32>,
    /// 検証済みglyph advanceに基づくDOCXの字間と幅指定。
    placement: Option<positioned_type1::Placement>,
    /// 原本で確認した和文の符号付きtwip字間。
    source_spacing: Option<i32>,
    /// 全角の字の間を均等に空けた原本の文字片の字間（twips）。最後の字には付けない。
    spread_spacing: Option<i32>,
    /// 同じ座標と値を持つと確認した表示位置。
    source_anchor: Option<Box<StructuredSourceAnchor>>,
    /// 原本の断片間の空隙を補うため、先頭にASCII空白を追加したか。
    synthetic_separator: bool,
    /// 先頭に足した空白に当たる、原本の全角の空きの数。半角空白のままなら 0。
    separator_ems: usize,
    /// 原本の長さに合わせる水平倍率（原本と一致した等幅セルrun、行に収めた横倒しの英数字）。
    source_stretch: Option<u16>,
    /// 確認済みbaselineを持つ小さい文字の、通常行に対する符号付きhalf-point位置。
    baseline_offset: Option<i32>,
    /// 原本上の位置と本文で結び付けた小さい読みrun。
    ruby: Option<Box<Run>>,
}

impl Default for StructuredTextStyle {
    fn default() -> Self {
        Self {
            font_weight: None,
            fill_stroke_width: None,
            font_size: 10.0,
            font_name: None,
            font_embedded: false,
            embedded_face: None,
            fill_color: None,
            underline: None,
            ruled_band: None,
            half_em_digit_spacing: None,
            spacing_pieces: Vec::new(),
            source_bounds: None,
            source_rect: None,
            source_accounting_width: None,
            placement: None,
            source_spacing: None,
            spread_spacing: None,
            source_anchor: None,
            synthetic_separator: false,
            separator_ems: 0,
            source_stretch: None,
            baseline_offset: None,
            ruby: None,
        }
    }
}

/// DOCX 段落へ反映する水平配置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParagraphAlignment {
    /// 左寄せ。
    Left,
    /// 中央寄せ。
    Center,
    /// 右寄せ。
    Right,
}

/// structured DOCX の page 内ブロック。
#[derive(Debug, Clone, PartialEq)]
enum StructuredBlock {
    /// 段落。
    Paragraph {
        /// ブロック上端の PDF y 座標。
        top_y: f32,
        /// 段落 flow 内の順序。
        flow_index: usize,
        /// 段落行。
        line: StructuredTextLine,
        /// 同じ原本行の後続断片を配置するタブ位置。
        tabs: Option<split_body_row_tabs::Stops>,
    },
    /// 表。
    Table {
        /// flow 内の挿入順序。
        order_index: usize,
        /// 段を読む順の順位（同じ挿入順序の表・画像を段の順に並べる）。
        band_rank: (bool, usize),
        /// ブロック上端の PDF y 座標。
        top_y: f32,
        /// 表。
        table: PositionedTable,
    },
    /// 画像。
    Image {
        /// flow 内の挿入順序。
        order_index: usize,
        /// 段を読む順の順位（同じ挿入順序の表・画像を段の順に並べる）。
        band_rank: (bool, usize),
        /// ブロック上端の PDF y 座標。
        top_y: f32,
        /// 画像要素。
        image: ParsedImageElement,
        /// 解析画像配列内の位置。
        image_index: usize,
    },
}

impl StructuredBlock {
    /// ブロック上端の PDF y 座標を返す。
    fn top_y(&self) -> f32 {
        match self {
            StructuredBlock::Paragraph { top_y, .. }
            | StructuredBlock::Table { top_y, .. }
            | StructuredBlock::Image { top_y, .. } => *top_y,
        }
    }

    /// ブロック下端の PDF y 座標を返す。
    fn bottom_y(&self) -> f32 {
        match self {
            StructuredBlock::Paragraph { line, .. } => {
                line.top_y - structured_line_max_font_size(line)
            }
            StructuredBlock::Table { table, .. } => {
                vertical_notice_cells::rendered_bottom(table, normalized_bounds(table.bounds).y0)
            }
            StructuredBlock::Image { image, .. } => normalized_bounds(image.bounds).y0,
        }
    }

    /// 表・画像の段を読む順の順位を返す（段落は段の順に並べ済み）。
    fn band_rank(&self) -> (bool, usize) {
        match self {
            StructuredBlock::Paragraph { .. } => (false, 0),
            StructuredBlock::Table { band_rank, .. } | StructuredBlock::Image { band_rank, .. } => {
                *band_rank
            }
        }
    }

    /// 同じ座標のブロックを安定して並べるための種別順を返す。
    fn kind_order(&self) -> usize {
        match self {
            StructuredBlock::Paragraph { .. } => 0,
            StructuredBlock::Table { .. } => 1,
            StructuredBlock::Image { .. } => 2,
        }
    }

    /// 段落 flow 内へ table/image を挿入するための順序を返す。
    fn flow_order(&self) -> usize {
        match self {
            StructuredBlock::Paragraph { flow_index, .. } => flow_index.saturating_mul(2) + 1,
            StructuredBlock::Table { order_index, .. }
            | StructuredBlock::Image { order_index, .. } => *order_index,
        }
    }
}

/// structured block を DOCX 出力順へ並べる。
fn compare_structured_blocks(a: &StructuredBlock, b: &StructuredBlock) -> std::cmp::Ordering {
    a.flow_order()
        .cmp(&b.flow_order())
        .then(a.kind_order().cmp(&b.kind_order()))
        .then(a.band_rank().cmp(&b.band_rank()))
        .then(b.top_y().total_cmp(&a.top_y()))
}

/// 段落 flow に対して table/image を挿入する順序を作る。
fn block_insertion_order_index(lines: &[StructuredTextLine], top_y: f32) -> usize {
    lines
        .iter()
        .position(|line| line.top_y < top_y)
        .map(|index| index.saturating_mul(2))
        .unwrap_or_else(|| lines.len().saturating_mul(2))
}

/// PDF 上の位置を保持した推定表。
#[derive(Debug, Clone, PartialEq)]
struct PositionedTable {
    /// PDF page 番号。
    page: usize,
    /// 表推定・本文挿入順の互換矩形。精密なWord寸法はsource_rule_gridを使う。
    bounds: ParsedBounds,
    /// 表罫線のおおまかな線幅。
    stroke_width: f32,
    /// 表セルで共通する解決可能な PDF BaseFont 名。
    font_name: Option<String>,
    /// 表セルの共通fontをPDF埋め込みsubsetから再利用できるか。
    font_embedded: bool,
    /// SFNT内部で確認できた埋め込みfaceの属性。
    embedded_face: Option<embedded_face::Face>,
    /// 表セルで共通する妥当な PDF font size（pt）。
    font_size: Option<f32>,
    /// DOCX 出力用の列幅（twips）。
    column_widths_twips: Vec<usize>,
    /// 寸法・セル配置へ渡した原本の物理grid。論理行分割後の行indexとは区別する。
    source_rule_grid: Option<fractional_table_rules::Grid>,
    /// 原本gridの表示順の行高（twips）。未確定の表は従来の平均高を使う。
    row_heights_twips: Vec<f32>,
    /// 子表の割当が決まるまで保持する、精密化前の行高。
    legacy_source_grid_row_heights: Option<Vec<f32>>,
    /// 書式や折返し容量から独立して確認した、原本の罫線中心間の行高。
    source_row_heights_twips: Option<Vec<f32>>,
    /// 表セル。
    table: OcrTable,
    /// セル内テキストへ付ける DOCX 下線の線の本数（下線の無いセルは None）。
    cell_underlines: Vec<Vec<Option<TextUnderline>>>,
    /// PDF座標から推定したセル内テキストの水平配置。
    cell_alignments: Vec<Vec<ParagraphAlignment>>,
    /// 全辺を確認した、結合も欠損辺もない原本の罫線grid。
    plain_source_grid: bool,
    /// 原本に行の横罫線がない表では、折り返し時に使う最小行高を指定する。
    row_heights_are_minimums: bool,
    /// DOCX 出力用のセル結合情報。
    docx_table: Option<DocxTableModel>,
    /// 原本と文字照合できたセルの位置・行・run style。
    native_cells: Vec<Vec<Option<native_table_text::Cell>>>,
    /// 混在文書の新規反復列セルと文字列が完全一致した原本run。
    source_cell_runs: Vec<Vec<text_grid_cell_styles::Cell>>,
    /// 外側セル内に含まれる子表。
    nested_tables: Vec<PositionedTable>,
    /// 補った罫線を移動する前に原本の表が途切れた位置。回転座標の下端・上端の順。
    tier_cut_edges: [Option<f32>; 2],
    /// 横書きのページの縦書きの公告を組んだ、縦書きのセルの表（[`vertical_notice_cells`]）。
    vertical_notice: Option<Box<Table>>,
}

/// 本文の挿入順を変えず、Wordの実際の位置・寸法だけへ確認済み原本境界を返す。
fn positioned_table_layout_bounds(table: &PositionedTable) -> ParsedBounds {
    table
        .source_rule_grid
        .as_ref()
        .map(|grid| grid.bounds())
        .unwrap_or(table.bounds)
}

/// DOCX 出力用の表モデル。
#[derive(Debug, Clone, PartialEq)]
struct DocxTableModel {
    /// 行。
    rows: Vec<Vec<DocxTableCellModel>>,
}

/// DOCX 出力用のセルモデル。
#[derive(Debug, Clone, PartialEq)]
struct DocxTableCellModel {
    /// セルテキスト。
    text: String,
    /// セルテキストの下線。
    underline: Option<cell_underline::CellUnderline>,
    /// セル段落の水平配置。
    alignment: ParagraphAlignment,
    /// 横方向の結合セル数。
    grid_span: usize,
    /// 縦方向の結合種別。
    vertical_merge: Option<DocxVerticalMerge>,
    /// セル幅（twips）。
    width_twips: Option<usize>,
    /// PDF graphics 由来のセル罫線。
    borders: Option<DocxCellBorders>,
}

/// DOCX 出力用のセル罫線。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DocxCellBorders {
    /// 上罫線を出力する。
    top: bool,
    /// 左罫線を出力する。
    left: bool,
    /// 下罫線を出力する。
    bottom: bool,
    /// 右罫線を出力する。
    right: bool,
    /// 原本の左上から右下の対角線幅。未確認はNone。
    diagonal_tl2br: Option<usize>,
    /// 原本の右上から左下の対角線幅。未確認はNone。
    diagonal_tr2bl: Option<usize>,
    /// DOCX の border size（1/8pt 単位）。
    size_eighths_pt: usize,
    /// 原本coverageを確認した上・左・下・右の個別線幅。未確認は代表幅を使う。
    source_side_sizes: [Option<usize>; 4],
    /// 原本で確認した上・左・下・右の破線。
    source_side_dashes: [bool; 4],
    /// 原本の上・左・下・右で確認した二重罫線の各線の幅。
    source_side_doubles: [Option<std::num::NonZeroU8>; 4],
}

impl DocxCellBorders {
    /// 上下左右すべての罫線を持つセル罫線を返す。
    fn all() -> Self {
        Self::all_with_size(2)
    }

    /// 指定した DOCX border size で上下左右すべての罫線を持つセル罫線を返す。
    fn all_with_size(size_eighths_pt: usize) -> Self {
        Self {
            top: true,
            left: true,
            bottom: true,
            right: true,
            diagonal_tl2br: None,
            diagonal_tr2bl: None,
            size_eighths_pt,
            source_side_sizes: [None; 4],
            source_side_dashes: [false; 4],
            source_side_doubles: [None; 4],
        }
    }
}

/// DOCX 出力用の縦結合種別。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DocxVerticalMerge {
    /// 縦結合の開始セル。
    Restart,
    /// 縦結合の継続セル。
    Continue,
}

/// デバッグ段落なしで OCR 本文だけを載せた DOCX を組み立てる。
fn build_body_docx(
    ocr_text_lines: &Option<Vec<String>>,
    ocr_table: &Option<OcrTable>,
) -> Result<Docx, ConvertError> {
    let mut docx = Docx::new();
    if let Some(lines) = ocr_text_lines.as_ref() {
        for line in normalize_ocr_text_lines(lines) {
            docx = docx.add_paragraph(Paragraph::new().add_run(text_run(line.as_str())));
        }
    }
    if let Some(table) = ocr_table {
        table.validate().map_err(ConvertError::InvalidOcrTable)?;
        docx = docx.add_table(docx_table_from_ocr_table(table));
    }
    Ok(docx)
}

/// DOCX 出力に使うテキストプレビューを決定する。
///
/// `ocr_text_lines` が有効値を持つ場合はそれを優先し、無ければ parser preview を使う。
fn resolve_text_preview(parser_text_preview: &str, ocr_text_lines: &Option<Vec<String>>) -> String {
    if let Some(lines) = ocr_text_lines.as_ref() {
        let normalized = normalize_ocr_text_lines(lines);
        if !normalized.is_empty() {
            return normalized.join("\n");
        }
    }
    parser_text_preview.to_string()
}

/// OCR が文中で分割した行を、段落化前に自然な本文行へ正規化する。
fn normalize_ocr_text_lines(lines: &[String]) -> Vec<String> {
    let mut normalized: Vec<String> = Vec::new();
    for line in lines
        .iter()
        .flat_map(|line| line.lines())
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        if let Some(previous) = normalized.last_mut()
            && should_join_ocr_line(previous, line)
        {
            if should_insert_space_between_joined_ocr_lines(previous, line) {
                previous.push(' ');
            }
            previous.push_str(line);
            continue;
        }
        normalized.push(line.to_string());
    }
    normalized
}

/// OCR 行同士が意図しない文中改行として連結できるか判定する。
fn should_join_ocr_line(previous: &str, next: &str) -> bool {
    contains_cjk(previous)
        && contains_cjk(next)
        && !ends_with_sentence_boundary(previous)
        && !starts_with_structural_marker(next)
}

/// OCR 行連結時に空白を挟むべきか判定する。
fn should_insert_space_between_joined_ocr_lines(previous: &str, next: &str) -> bool {
    previous
        .chars()
        .last()
        .is_some_and(|ch| ch.is_ascii_alphanumeric())
        && next
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric())
}

/// CJK 文字を含むか判定する。
fn contains_cjk(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch as u32,
            0x3040..=0x30ff | 0x3400..=0x9fff | 0xf900..=0xfaff | 0xff66..=0xff9f
        )
    })
}

/// 文や段落の終端として扱う文字で終わるか判定する。
fn ends_with_sentence_boundary(text: &str) -> bool {
    text.chars()
        .rev()
        .find(|ch| !ch.is_whitespace())
        .is_some_and(|ch| {
            matches!(
                ch,
                '。' | '．' | '.' | '？' | '?' | '！' | '!' | '」' | '』' | '）' | ')' | ']' | '】'
            )
        })
}

/// 箇条書き・番号・見出しらしい行頭か判定する。
fn starts_with_structural_marker(text: &str) -> bool {
    let trimmed = text.trim_start();
    trimmed.starts_with('・')
        || trimmed.starts_with('●')
        || trimmed.starts_with('○')
        || trimmed.starts_with('※')
        || trimmed.starts_with('第')
        || trimmed
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_digit() || matches!(ch, '(' | '（' | '[' | '【'))
}

/// text preview を browser 出力用の本文行に変換する。
fn text_preview_to_body_lines(preview: &str) -> Option<Vec<String>> {
    let lines = preview
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && *line != "(no text extracted)")
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    if lines.is_empty() { None } else { Some(lines) }
}

/// テキストプレビューを DOCX 段落へ追加する。
///
/// 複数行の preview は 1 行ごとに段落を分割し、差分確認しやすくする。
fn add_text_preview_paragraphs(docx: Docx, preview: &str) -> Docx {
    let mut next = docx.add_paragraph(Paragraph::new().add_run(text_run("text preview:")));
    for line in preview.lines() {
        next = next.add_paragraph(Paragraph::new().add_run(text_run(line)));
    }
    next
}

/// `OcrTable` から `docx-rs` の表要素を生成する。
fn docx_table_from_ocr_table(table: &OcrTable) -> Table {
    if table
        .spans
        .iter()
        .flatten()
        .any(|span| span.row_span > 1 || span.col_span > 1)
    {
        return docx_table_from_model(&docx_table_model_from_ocr_table(table));
    }

    let mut rows: Vec<TableRow> = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let cells: Vec<TableCell> = row
            .iter()
            .map(|cell_text| {
                TableCell::new()
                    .add_paragraph(Paragraph::new().add_run(text_run(cell_text.as_str())))
            })
            .collect();
        rows.push(TableRow::new(cells));
    }
    table_opening::keep_with_next(Table::new(rows))
}

/// 公開 `OcrTable` の span 情報を DOCX 出力用モデルへ変換する。
fn docx_table_model_from_ocr_table(table: &OcrTable) -> DocxTableModel {
    let rows_len = table.rows.len();
    let cols_len = table.rows.first().map_or(0, Vec::len);
    let mut covered_by = vec![vec![None::<(usize, usize)>; cols_len]; rows_len];
    for row in 0..rows_len {
        for col in 0..cols_len {
            if covered_by[row][col].is_some() {
                continue;
            }
            let span = table.spans[row][col];
            for r in row..(row + span.row_span).min(rows_len) {
                for c in col..(col + span.col_span).min(cols_len) {
                    covered_by[r][c] = Some((row, col));
                }
            }
        }
    }

    let mut rows = Vec::with_capacity(rows_len);
    for row in 0..rows_len {
        let mut modeled_row = Vec::new();
        let mut col = 0usize;
        while col < cols_len {
            let root = covered_by[row][col].unwrap_or((row, col));
            let root_span = table.spans[root.0][root.1];
            if root.0 == row && root.1 == col {
                modeled_row.push(DocxTableCellModel {
                    text: table.rows[row][col].clone(),
                    underline: None,
                    alignment: ParagraphAlignment::Left,
                    grid_span: root_span.col_span,
                    vertical_merge: (root_span.row_span > 1).then_some(DocxVerticalMerge::Restart),
                    width_twips: None,
                    borders: Some(DocxCellBorders::all()),
                });
            } else if root.1 == col {
                modeled_row.push(DocxTableCellModel {
                    text: String::new(),
                    underline: None,
                    alignment: ParagraphAlignment::Left,
                    grid_span: root_span.col_span,
                    vertical_merge: (root_span.row_span > 1).then_some(DocxVerticalMerge::Continue),
                    width_twips: None,
                    borders: Some(DocxCellBorders::all()),
                });
            }
            col += root_span.col_span.max(1);
        }
        rows.push(modeled_row);
    }
    DocxTableModel { rows }
}

/// 原本位置をWord本文または固定anchorへ渡すときの表の配置。
#[derive(Clone, Copy)]
enum TablePlacement {
    /// 段落と同じ本文flowに置く。
    Inline,
    /// 回転座標の結合を出力せず、物理用紙の向きへ直してから本文に置く。
    Transposed,
    /// ページ上の固定位置に置く。
    Floating,
    /// 別の表のセル内に置く。
    Nested,
}

impl TablePlacement {
    /// 本文flowと同じ字下げや行の空きを使う配置かを返す。
    fn is_inline(self) -> bool {
        matches!(self, Self::Inline | Self::Transposed)
    }
}

/// 位置付き表モデルから `docx-rs` の表要素を生成する。
fn docx_table_from_structured_table(
    table: &PositionedTable,
    origin_x: f32,
    placement: TablePlacement,
) -> Table {
    docx_table_with_nested_captions(table, origin_x, placement, false)
}

fn docx_table_with_nested_captions(
    table: &PositionedTable,
    origin_x: f32,
    placement: TablePlacement,
    landscape: bool,
) -> Table {
    if let Some(notice) = &table.vertical_notice {
        let indent = pdf_points_to_indent_twips((table.bounds.x0 - origin_x).max(0.0)).unwrap_or(0);
        return notice.as_ref().clone().indent(indent);
    }
    let row_height_twips = if table.nested_tables.is_empty() {
        positioned_table_row_height_twips(table)
    } else {
        None
    };
    let border_size = table_border_size_for_pdf_rule(table.stroke_width);
    let fallback;
    let model = match table.docx_table.as_ref() {
        Some(model) => model,
        None => {
            fallback = docx_table_model_from_ocr_table(&table.table);
            &fallback
        }
    };
    let model = docx_table_model_with_column_widths(model, &table.column_widths_twips);
    let model = docx_table_model_with_cell_underlines(&model, &table.cell_underlines);
    let model = docx_table_model_with_cell_alignments(&model, &table.cell_alignments);
    let model = docx_table_model_with_border_size(&model, border_size);
    let labels = (!matches!(placement, TablePlacement::Transposed))
        .then(|| native_table_text::vertical_label::split_columns(&model, table))
        .flatten();
    let (cells_model, cells_table) = labels
        .as_ref()
        .map_or((&model, table), |(model, table)| (model, table));
    let docx_table = docx_table_from_model_with_row_height_and_nested(
        cells_model,
        row_height_twips,
        Some((cells_table, placement)),
        landscape,
    );
    // 余白は分ける前の列幅で決める。
    let docx_table = apply_positioned_table_layout(docx_table, table, origin_x);
    match labels {
        Some((_, split)) => docx_table.set_grid(split.column_widths_twips),
        None => docx_table,
    }
}

/// DOCX 表モデルへ PDF 由来の列幅を割り当てる。
fn docx_table_model_with_column_widths(
    model: &DocxTableModel,
    column_widths_twips: &[usize],
) -> DocxTableModel {
    if column_widths_twips.is_empty() {
        return model.clone();
    }
    let rows = model
        .rows
        .iter()
        .map(|row| {
            let mut column = 0usize;
            row.iter()
                .map(|cell| {
                    let span = cell.grid_span.max(1);
                    let width_twips = column_widths_twips
                        .get(column..column.saturating_add(span))
                        .map(|widths| widths.iter().sum::<usize>());
                    column += span;
                    let mut cell = cell.clone();
                    cell.width_twips = width_twips;
                    cell
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    DocxTableModel { rows }
}

/// DOCX 表モデルへ PDF 由来のセル下線情報を割り当てる。
fn docx_table_model_with_cell_underlines(
    model: &DocxTableModel,
    cell_underlines: &[Vec<Option<TextUnderline>>],
) -> DocxTableModel {
    if cell_underlines.is_empty() {
        return model.clone();
    }
    let rows = model
        .rows
        .iter()
        .enumerate()
        .map(|(row_index, row)| {
            let mut column = 0usize;
            row.iter()
                .map(|cell| {
                    let span = cell.grid_span.max(1);
                    let line = (column..column.saturating_add(span))
                        .filter_map(|col| {
                            cell_underlines
                                .get(row_index)
                                .and_then(|row| row.get(col))
                                .copied()
                                .flatten()
                        })
                        .max();
                    column += span;
                    let mut cell = cell.clone();
                    cell.underline = cell_underline::CellUnderline::widen(cell.underline, line);
                    cell
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    DocxTableModel { rows }
}

/// DOCX表モデルへPDF座標から推定したセル段落配置を割り当てる。
fn docx_table_model_with_cell_alignments(
    model: &DocxTableModel,
    cell_alignments: &[Vec<ParagraphAlignment>],
) -> DocxTableModel {
    if cell_alignments.is_empty() {
        return model.clone();
    }
    let rows = model
        .rows
        .iter()
        .enumerate()
        .map(|(row_index, row)| {
            let mut column = 0usize;
            row.iter()
                .map(|cell| {
                    let span = cell.grid_span.max(1);
                    let alignment = cell_alignments
                        .get(row_index)
                        .and_then(|row| row.get(column..column.saturating_add(span)))
                        .and_then(|alignments| {
                            alignments
                                .iter()
                                .copied()
                                .find(|alignment| *alignment != ParagraphAlignment::Left)
                                .or_else(|| alignments.first().copied())
                        })
                        .unwrap_or(ParagraphAlignment::Left);
                    column += span;
                    let mut cell = cell.clone();
                    cell.alignment = alignment;
                    cell
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    DocxTableModel { rows }
}

/// DOCX 表モデル内の罫線サイズを PDF 由来の代表線幅に合わせる。
fn docx_table_model_with_border_size(
    model: &DocxTableModel,
    size_eighths_pt: usize,
) -> DocxTableModel {
    let rows = model
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| {
                    let mut cell = cell.clone();
                    if let Some(mut borders) = cell.borders {
                        borders.size_eighths_pt = size_eighths_pt;
                        cell.borders = Some(borders);
                    }
                    cell
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    DocxTableModel { rows }
}

/// PDF 上の表高さを DOCX の行高（twips）に変換する。
fn positioned_table_row_height_twips(table: &PositionedTable) -> Option<f32> {
    let row_count = table.table.rows.len();
    if row_count == 0 {
        return None;
    }
    let height = (table.bounds.y1 - table.bounds.y0).abs()
        + thin_table_rule_height_adjustment(table.stroke_width);
    pdf_points_to_twips_f32(height / row_count as f32)
}

/// 細い PDF 罫線が raster bbox に含まれる分を表高さへ足す。
fn thin_table_rule_height_adjustment(stroke_width: f32) -> f32 {
    if stroke_width.is_finite() && stroke_width > 0.0 && stroke_width < 0.75 {
        stroke_width * 2.0
    } else {
        0.0
    }
}

/// PDF 上の表矩形を DOCX 表プロパティへ反映する。
fn apply_positioned_table_layout(
    docx_table: Table,
    table: &PositionedTable,
    origin_x: f32,
) -> Table {
    let bounds = positioned_table_layout_bounds(table);
    let width = (bounds.x1 - bounds.x0).abs();
    let top_cell_margin = positioned_table_top_cell_margin_twips(table);
    let horizontal_cell_margin = table
        .font_name
        .as_deref()
        .filter(|font_name| !table.font_embedded && pdf_font_name_is_ms_pgothic(font_name))
        .map(|_| MS_PGOTHIC_TABLE_CELL_HORIZONTAL_MARGIN_TWIPS)
        .unwrap_or(POSITIONED_TABLE_CELL_HORIZONTAL_MARGIN_TWIPS);
    // 両側の余白を引くと 2 字も入らない細い列があるときは、余白を付けない（縦書きのページの
    // 正誤表では、列幅が字の行の長さになり、余白を引くと 1 行に 1 字ずつしか入らない）。
    // 列の中の 1 行の字が余白を引いた幅に収まらない列があるときも同じ。
    let two_glyphs = table
        .font_size
        .and_then(|size| pdf_points_to_twips(2.0 * size))
        .unwrap_or(0);
    let horizontal_cell_margin = if table
        .column_widths_twips
        .iter()
        .any(|&width| width < 2 * horizontal_cell_margin + two_glyphs)
        || cell_line_fit::any_column_too_narrow(table, horizontal_cell_margin)
    {
        0
    } else {
        horizontal_cell_margin
    };
    let (top_cell_margin, horizontal_cell_margin) = if side_by_side_tables::is_layout_wrapper(table)
    {
        (0, 0)
    } else {
        (top_cell_margin, horizontal_cell_margin)
    };
    let mut docx_table = docx_table
        .align(TableAlignmentType::Left)
        .layout(TableLayoutType::Fixed)
        .margins(TableCellMargins::new().margin(
            top_cell_margin,
            horizontal_cell_margin,
            0,
            horizontal_cell_margin,
        ));
    if !table.column_widths_twips.is_empty() {
        docx_table = docx_table.set_grid(table.column_widths_twips.clone());
    }
    if let Some(width_twips) = table
        .source_rule_grid
        .as_ref()
        .map(|_| table.column_widths_twips.iter().sum())
        .or_else(|| pdf_points_to_twips(width))
        && width_twips > 0
    {
        docx_table = docx_table.width(width_twips, WidthType::Dxa);
    }
    if let Some(indent) = pdf_points_to_indent_twips((bounds.x0 - origin_x).max(0.0))
        && indent > 0
    {
        docx_table = docx_table.indent(indent);
    }
    docx_table
}

/// 表形状・font・セル配置から上セル余白のbaseline補正値を返す。
fn positioned_table_top_cell_margin_twips(table: &PositionedTable) -> usize {
    let is_mincho = table
        .font_name
        .as_deref()
        .is_some_and(pdf_font_name_is_mincho);
    if !is_mincho {
        return 0;
    }
    let is_single_cell = table.table.rows.len() == 1 && table.table.col_count() == Some(1);
    let is_centered = table
        .cell_alignments
        .first()
        .and_then(|row| row.first())
        .is_some_and(|alignment| *alignment == ParagraphAlignment::Center);
    let table_height = (table.bounds.y1 - table.bounds.y0).abs();
    let is_tall = table
        .font_size
        .is_some_and(|font_size| table_height >= font_size * 8.0);
    if is_single_cell && is_centered && is_tall {
        CENTERED_MINCHO_CONTAINER_TOP_MARGIN_TWIPS
    } else {
        MINCHO_TABLE_CELL_TOP_MARGIN_TWIPS
    }
}

/// 結合情報つき表モデルから `docx-rs` の表要素を生成する。
fn docx_table_from_model(model: &DocxTableModel) -> Table {
    docx_table_from_model_with_row_height(model, None)
}

/// 結合情報つき表モデルから行高指定つき `docx-rs` の表要素を生成する。
fn docx_table_from_model_with_row_height(
    model: &DocxTableModel,
    row_height_twips: Option<f32>,
) -> Table {
    docx_table_from_model_with_row_height_and_nested(model, row_height_twips, None, false)
}

/// 結合情報つき表モデルから子表を含めて `docx-rs` の表要素を生成する。
fn docx_table_from_model_with_row_height_and_nested(
    model: &DocxTableModel,
    row_height_twips: Option<f32>,
    positioned: Option<(&PositionedTable, TablePlacement)>,
    landscape: bool,
) -> Table {
    let parent = positioned.map(|(table, _)| table);
    let nested_owners = parent.map(nested_table_ownership::Ownership::new);
    let minimums = positioned
        .filter(|(table, _)| !table.nested_tables.is_empty())
        .and_then(|(table, placement)| {
            nested_table_row_heights::minimums(
                table,
                model,
                !matches!(placement, TablePlacement::Nested),
            )
        });
    let allow_row_growth = positioned.is_some_and(|(table, placement)| {
        placement.is_inline() && native_table_text::has_room_for_editable_rows(table, model)
    });
    let (measured_row_heights, height_rule) = match parent {
        Some(table) if !table.nested_tables.is_empty() => {
            (minimums.as_deref().unwrap_or_default(), HeightRule::AtLeast)
        }
        Some(table) => (
            table.row_heights_twips.as_slice(),
            if table.row_heights_are_minimums {
                HeightRule::AtLeast
            } else {
                HeightRule::Exact
            },
        ),
        None => (&[][..], HeightRule::Exact),
    };
    let rows = model
        .rows
        .iter()
        .enumerate()
        .map(|(row_index, row)| {
            let native_row = parent.and_then(|table| table.native_cells.get(row_index));
            let row_anchor = parent
                .filter(|table| table.nested_tables.is_empty())
                .and_then(|_| native_table_text::multiline_row_anchor(native_row?));
            let mut grid_col = 0usize;
            let cells = row
                .iter()
                .enumerate()
                .map(|(cell_index, cell)| {
                    let nested_tables = nested_owners
                        .as_ref()
                        .map(|owners| owners.for_cell(row_index, grid_col, cell.grid_span))
                        .unwrap_or_default();
                    let has_nested_tables = !nested_tables.is_empty();
                    let source_cell = native_row
                        .and_then(|row| row.get(cell_index))
                        .and_then(Option::as_ref);
                    // 横長の用紙では、行高を復元できない場合も子表の前後の本文をセル幅に収める。
                    // 縦長の用紙では、行高が未確認の子表を右にずらすと右端の文字が切れる。
                    let position_to_source = minimums.is_some() || landscape;
                    let positioned_nested = match (source_cell, nested_tables.as_slice()) {
                        (Some(cell), [child]) => native_table_text::paragraphs_around_nested_table(
                            cell,
                            child,
                            position_to_source,
                        )
                        .map(|(before, after)| {
                            // 縦書きのページの子表は、セルの中に収まるなら原本の左端（用紙の上では
                            // 上の辺）に置く。セルの行の終わりには余裕があり、右端の字は折り返さない。
                            let origin = if position_to_source
                                || native_table_text::holds_on_vertical_page(cell, child)
                            {
                                native_table_text::left(cell)
                            } else {
                                child.bounds.x0
                            };
                            (
                                before,
                                docx_table_with_nested_captions(
                                    child,
                                    origin,
                                    TablePlacement::Nested,
                                    landscape,
                                ),
                                after,
                            )
                        })
                        .or_else(|| {
                            minimums.as_ref()?;
                            native_table_text::side_by_side::layout(cell, child)
                        })
                        .or_else(|| native_table_text::captions::layout(cell, child))
                        .map(|(before, table, after)| {
                            (
                                before
                                    .into_iter()
                                    .fold(TableCell::new(), TableCell::add_paragraph)
                                    .add_table(table),
                                after,
                            )
                        }),
                        // 一つのセルに上下に並ぶ子表は、行高を復元できない場合も、子表の間の本文と
                        // 原本の上から順に組む（官報 0555・0772。子表をセルの本文の後ろに出すと
                        // 本文が一つの段落にまとまり、子表の間の見出しの位置が失われる）。
                        (Some(cell), children @ [_, _, ..]) => {
                            native_table_text::stacked::layout(cell, children)
                        }
                        _ => None,
                    };
                    let native_cell = source_cell.filter(|_| !has_nested_tables);
                    let positioned_caption = position_to_source && positioned_nested.is_some();
                    let text = if positioned_nested.is_none() {
                        cell_text_without_nested_tables(
                            cell.text.as_str(),
                            source_cell,
                            &nested_tables,
                            landscape,
                        )
                    } else {
                        String::new()
                    };
                    // セルの共通fontとsizeを付けたrun。
                    let styled = |mut run: Run| {
                        if let Some(font_name) = parent.and_then(|table| table.font_name.as_deref())
                        {
                            let embedded = parent.is_some_and(|table| table.font_embedded);
                            run = apply_pdf_font_name_to_run(
                                run,
                                font_name,
                                embedded,
                                parent.and_then(|table| table.embedded_face),
                                None,
                            );
                            if !embedded
                                && let Some(stretch) =
                                    docx_font_stretch_from_pdf_font_name(font_name)
                            {
                                run = run.stretch(stretch);
                            }
                        }
                        if let Some(size) = parent
                            .and_then(|table| table.font_size)
                            .and_then(pdf_font_size_to_half_points)
                            .filter(|size| *size != DEFAULT_DOCX_FONT_SIZE_HALF_POINTS)
                        {
                            run = run.size(size);
                        }
                        run
                    };
                    let native_paragraph = native_cell
                        .and_then(native_table_text::single_line_paragraph)
                        .or_else(|| native_cell.and_then(native_table_text::fallback_paragraph))
                        .or_else(|| {
                            text_grid_cell_styles::cell_paragraph(
                                parent?.source_cell_runs.get(row_index)?.get(cell_index)?,
                            )
                        });
                    let has_native_paragraph = native_paragraph.is_some();
                    let source_indent =
                        native_cell
                            .filter(|_| has_native_paragraph)
                            .and_then(|native| {
                                native_table_text::single_line_fitted_indent(native, cell)
                            });
                    let source_line_spacing = source_indent.and_then(|_| {
                        parent.filter(|table| {
                            minimums.is_some()
                                || ((table.source_rule_grid.is_some()
                                    || table.source_row_heights_twips.is_some())
                                    && table.nested_tables.is_empty())
                        })?;
                        native_table_text::single_line_vertical_spacing(native_cell?, cell.borders?)
                    });
                    let has_source_line_spacing = source_line_spacing.is_some();
                    let mut paragraph = native_paragraph.unwrap_or_else(|| {
                        cell_underline::CellUnderline::pieces(cell.underline.as_ref(), &text)
                            .into_iter()
                            .fold(Paragraph::new(), |paragraph, (piece, line)| {
                                paragraph.add_run(underlined_run(styled(text_run(piece)), line))
                            })
                    });
                    if let Some(spacing) = source_line_spacing {
                        paragraph = paragraph.line_spacing(spacing);
                    }
                    let numeric_right = source_indent
                        .and(native_cell)
                        .and_then(native_table_text::single_line_numeric_right_indent);
                    let distributed = source_indent
                        .and(native_cell)
                        .and_then(native_table_text::distributed_label);
                    paragraph = if let Some(right) = numeric_right {
                        paragraph
                            .align(AlignmentType::Right)
                            .indent(None, None, Some(right), None)
                    } else if let Some((left, right)) = distributed {
                        paragraph.align(AlignmentType::Distribute).indent(
                            Some(left),
                            None,
                            Some(right),
                            None,
                        )
                    } else if let Some(indent) = source_indent {
                        if indent > 0 {
                            paragraph.indent(Some(indent), None, None, None)
                        } else {
                            paragraph
                        }
                    } else {
                        match cell.alignment {
                            ParagraphAlignment::Left => paragraph,
                            ParagraphAlignment::Center => paragraph.align(AlignmentType::Center),
                            ParagraphAlignment::Right => paragraph.align(AlignmentType::Right),
                        }
                    };
                    // 位置を確かめられなかった金額と、セルの端までを埋める金額は、原本の右端に
                    // そろえて組む。
                    let overflowing_amount = native_cell
                        .filter(|native| {
                            native_table_text::single_line_text(native)
                                .is_some_and(|line| line.trim() == text.trim())
                        })
                        .and_then(|native| {
                            native_table_text::spanning_amount::paragraph(
                                native,
                                source_indent.is_some(),
                            )
                        });
                    let has_overflowing_amount = overflowing_amount.is_some();
                    if let Some(amount) = overflowing_amount {
                        paragraph = amount;
                    }
                    if parent.is_some() && !has_native_paragraph {
                        paragraph = paragraph.line_spacing(LineSpacing::new().before(0).after(0));
                    }
                    // 字の無いセルの段落は行の高さを決めない高さにする（既定の 10.5pt の行の高さの
                    // ままだと、原本の行の高さより空のセルの行が高くなる。行の高さは原本の罫線で
                    // 決めてある）。
                    if parent.is_some()
                        && !has_native_paragraph
                        && positioned_nested.is_none()
                        && cell.vertical_merge.is_none()
                        && text.trim().is_empty()
                    {
                        paragraph = page_end::empty_page(None);
                    }
                    let (mut table_cell, after_nested) = match positioned_nested {
                        Some((cell, after)) => (cell, Some(after)),
                        None => (TableCell::new().add_paragraph(paragraph), None),
                    };
                    if parent.is_some() {
                        table_cell = table_cell.vertical_align(
                            if has_source_line_spacing
                                || has_nested_tables
                                || parent.is_some_and(|table| !table.source_cell_runs.is_empty())
                                // 対照表の外側の表の見出しは、原本どおり表の上端から組む。
                                || parent.is_some_and(side_by_side_tables::is_layout_wrapper)
                            {
                                VAlignType::Top
                            } else {
                                VAlignType::Center
                            },
                        );
                    }
                    if source_indent.is_some()
                        || has_overflowing_amount
                        || positioned_caption
                        || parent.is_some_and(|table| !table.source_cell_runs.is_empty())
                    {
                        table_cell.property = table_cell
                            .property
                            .margin_left(0, WidthType::Dxa)
                            .margin_right(0, WidthType::Dxa);
                    }
                    if has_source_line_spacing || positioned_caption {
                        table_cell.property = table_cell
                            .property
                            .margin_top(0, WidthType::Dxa)
                            .margin_bottom(0, WidthType::Dxa);
                    }
                    // 行の中の最大の上余白が行の全部のセルに効くので、字の無いセルに既定の余白を
                    // 残すと、余白を 0 にした隣のセルの字が下がって行の下で切れる（官報 0330）。
                    if parent.is_some() && after_nested.is_none() && text.trim().is_empty() {
                        table_cell.property = table_cell.property.margin_top(0, WidthType::Dxa);
                    }
                    let anchor = row_anchor.filter(|_| cell.vertical_merge.is_none());
                    let bottom_rule = cell.borders.is_some_and(|borders| borders.bottom);
                    if let Some(native) = native_cell.and_then(|cell| {
                        positioned?;
                        native_table_text::table_cell(cell, anchor, bottom_rule)
                    }) {
                        table_cell = native;
                    }
                    if !matches!(positioned, None | Some((_, TablePlacement::Transposed)))
                        && let Some(label) =
                            native_cell.and_then(native_table_text::vertical_label::cell)
                    {
                        table_cell = label;
                    }
                    if let Some(rgb) = native_cell.and_then(native_table_text::background) {
                        table_cell = table_cell.shading(
                            docx_rs::Shading::new()
                                .fill(format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])),
                        );
                    }
                    if after_nested.is_none() {
                        for nested_table in nested_tables {
                            table_cell = table_cell.add_table(docx_table_from_structured_table(
                                nested_table,
                                nested_table.bounds.x0,
                                TablePlacement::Nested,
                            ));
                        }
                    }
                    if let Some(after) = after_nested.filter(|paragraphs| !paragraphs.is_empty()) {
                        for paragraph in after {
                            table_cell = table_cell.add_paragraph(paragraph);
                        }
                    } else if has_nested_tables {
                        let trailing = if minimums.is_some() {
                            page_end::empty_page(None)
                        } else {
                            Paragraph::new()
                        };
                        table_cell = table_cell.add_paragraph(trailing);
                    }
                    if cell.grid_span > 1 {
                        table_cell = table_cell.grid_span(cell.grid_span);
                    }
                    if let Some(width_twips) = cell.width_twips
                        && width_twips > 0
                    {
                        table_cell = table_cell.width(width_twips, WidthType::Dxa);
                    }
                    if let Some(vertical_merge) = cell.vertical_merge
                        && !matches!(positioned, Some((_, TablePlacement::Transposed)))
                    {
                        table_cell = table_cell.vertical_merge(match vertical_merge {
                            DocxVerticalMerge::Restart => VMergeType::Restart,
                            DocxVerticalMerge::Continue => VMergeType::Continue,
                        });
                    }
                    if let Some(borders) = cell.borders
                        && !parent.is_some_and(|table| !table.source_cell_runs.is_empty())
                    {
                        table_cell = table_cell.set_borders(table_cell_borders(borders));
                    }
                    grid_col += cell.grid_span.max(1);
                    table_cell
                })
                .collect::<Vec<_>>();
            let mut table_row = TableRow::new(cells);
            let row_height_twips = measured_row_heights
                .get(row_index)
                .copied()
                .or(row_height_twips);
            // 原本の高い行（新旧対照表の、横罫線の無い本体の 1 行など）は、ページに収まらない
            // ときに行ごと次のページへ送られ、前のページがほとんど空く。高い行はページで分ける。
            // 行の高さを測れない表（新旧対照表の本体など）は、原本の行の高さか、表の高さを行の数で
            // 割った高さで判断する。
            let source_row_height = row_height_twips.or_else(|| {
                let table = parent?;
                table
                    .source_row_heights_twips
                    .as_ref()
                    .and_then(|heights| heights.get(row_index).copied())
                    .or_else(|| {
                        let bounds = normalized_bounds(table.bounds);
                        let rows = model.rows.len().max(1) as f32;
                        pdf_points_to_twips((bounds.y1 - bounds.y0) / rows)
                            .map(|twips| twips as f32)
                    })
            });
            if parent.is_some()
                && source_row_height.is_none_or(|height| height < MAX_UNSPLIT_ROW_TWIPS)
            {
                table_row = table_row.cant_split();
            } else if parent.is_some_and(|table| !nested_table_row_heights::on_vertical_page(table))
                && row_height_twips.is_none()
            {
                nested_table_row_heights::allow_nested_rows_to_grow(&mut table_row);
            }
            if let Some(row_height_twips) = row_height_twips
                && row_height_twips > 0.0
            {
                // 段の端で補った罫線は実際の行高を確定しない。分割できる長い行は、
                // 読み手の字送りで末尾が収まらない場合に伸ばせるようにする。
                let continued_row = positioned.is_some_and(|(_, placement)| placement.is_inline())
                    && row_height_twips >= MAX_UNSPLIT_ROW_TWIPS
                    && native_row.is_some_and(|cells| {
                        cells.iter().flatten().any(|cell| cell.closes_at_tier_edge)
                    });
                let rule = match (native_row, row_anchor) {
                    _ if continued_row => HeightRule::AtLeast,
                    (Some(native), Some(anchor))
                        if allow_row_growth
                            && native_table_text::can_grow_multiline_row(
                                row,
                                native,
                                anchor,
                                row_height_twips,
                            ) =>
                    {
                        HeightRule::AtLeast
                    }
                    _ => height_rule,
                };
                table_row = table_row.row_height(row_height_twips).height_rule(rule);
            }
            table_row
        })
        .collect::<Vec<_>>();
    table_opening::keep_with_next(Table::without_borders(rows))
}

/// 親セルから、座標または一意な全文で子表へ割り当てを確認した文字だけを除く。
fn cell_text_without_nested_tables(
    text: &str,
    source: Option<&native_table_text::Cell>,
    nested_tables: &[&PositionedTable],
    landscape: bool,
) -> String {
    if nested_tables.is_empty() {
        return text.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    if let Some(outside) = source.and_then(|cell| {
        native_table_text::text_outside_nested_tables(cell, nested_tables, landscape)
    }) {
        return outside.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    let mut out = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for nested_table in nested_tables {
        let mut child_text = String::new();
        for cell in nested_table.table.rows.iter().flatten() {
            let fragment = cell.split_whitespace().collect::<Vec<_>>().join(" ");
            append_cell_fragment(&mut child_text, &fragment);
        }
        if let Some(range) = unique_child_phrase(&out, &child_text) {
            out.replace_range(range, "");
        }
    }
    out.split('\n')
        .map(|line| {
            line.split('\t')
                .map(|segment| segment.split_whitespace().collect::<Vec<_>>().join(" "))
                .collect::<Vec<_>>()
                .join("\t")
        })
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// 一意に現れ、前後が原本の空白またはセル端で区切られた子表全文の範囲を返す。
fn unique_child_phrase(text: &str, phrase: &str) -> Option<std::ops::Range<usize>> {
    let first = phrase.chars().next()?;
    let start = text.find(phrase)?;
    let end = start + phrase.len();
    // 先頭の一文字から探し直し、同じ句が部分的に重なって繰り返される場合も保留する。
    if text[start + first.len_utf8()..].contains(phrase) {
        return None;
    }
    (text[..start]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace)
        && text[end..].chars().next().is_none_or(char::is_whitespace))
    .then_some(start..end)
}

/// セル罫線フラグを DOCX の `w:tcBorders` へ変換する。
fn table_cell_borders(borders: DocxCellBorders) -> TableCellBorders {
    let mut out = TableCellBorders::with_empty();
    for (index, (position, present)) in [
        (TableCellBorderPosition::Top, borders.top),
        (TableCellBorderPosition::Left, borders.left),
        (TableCellBorderPosition::Bottom, borders.bottom),
        (TableCellBorderPosition::Right, borders.right),
    ]
    .into_iter()
    .enumerate()
    {
        let double = borders.source_side_doubles[index].filter(|_| present);
        let border = table_cell_border_with_size(
            position,
            present,
            double
                .map(|size| usize::from(size.get()))
                .or(borders.source_side_sizes[index])
                .unwrap_or(borders.size_eighths_pt),
        );
        out = out.set(if double.is_some() {
            border.border_type(BorderType::Double)
        } else if present && borders.source_side_dashes[index] {
            border.border_type(BorderType::Dashed)
        } else {
            border
        });
    }
    if let Some(size) = borders.diagonal_tl2br {
        out = out.set(
            TableCellBorder::new(TableCellBorderPosition::Tl2br)
                .size(size)
                .color("000000"),
        );
    }
    if let Some(size) = borders.diagonal_tr2bl {
        out = out.set(
            TableCellBorder::new(TableCellBorderPosition::Tr2bl)
                .size(size)
                .color("000000"),
        );
    }
    out
}

/// 1 辺分の DOCX セル罫線を指定 size で返す。
fn table_cell_border_with_size(
    position: TableCellBorderPosition,
    present: bool,
    size_eighths_pt: usize,
) -> TableCellBorder {
    let border = TableCellBorder::new(position)
        .size(size_eighths_pt)
        .color("000000");
    if present {
        border
    } else {
        border.border_type(BorderType::Nil)
    }
}

/// PDF 罫線の代表線幅から DOCX border size（1/8pt 単位）を推定する。
fn table_border_size_for_pdf_rule(stroke_width: f32) -> usize {
    if stroke_width.is_finite() && stroke_width > 0.0 {
        ((stroke_width * 8.0).round() as usize).clamp(2, 96)
    } else {
        2
    }
}

/// PDF から抽出した要素を位置付き `OcrTable` 群へ変換する。
fn infer_positioned_tables_from_pdf_graphics(parsed: &ParsedDocument) -> Vec<PositionedTable> {
    infer_positioned_tables_from_pdf_graphics_with_spacing(parsed, None)
}

/// 別の推定で同じ範囲に重ねて作った表（大きい表の範囲の 8 割以上に入る小さい表）を除く。
///
/// 大きい表のセルはその範囲の文字片を本文に持つので、重ねて出すと本文が二重になる。
fn drop_tables_inside_larger_tables(tables: Vec<PositionedTable>) -> Vec<PositionedTable> {
    let area = |bounds: ParsedBounds| {
        let bounds = normalized_bounds(bounds);
        (bounds.x1 - bounds.x0).max(0.0) * (bounds.y1 - bounds.y0).max(0.0)
    };
    let inside = |small: &PositionedTable, large: &PositionedTable| {
        let (a, b) = (
            normalized_bounds(small.bounds),
            normalized_bounds(large.bounds),
        );
        let overlap =
            (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0) * (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0);
        small.page == large.page
            && area(large.bounds) > area(small.bounds)
            && overlap >= 0.8 * area(small.bounds)
    };
    let keep = tables
        .iter()
        .map(|table| !tables.iter().any(|other| inside(table, other)))
        .collect::<Vec<_>>();
    tables
        .into_iter()
        .zip(keep)
        .filter_map(|(table, keep)| keep.then_some(table))
        .collect()
}

/// 元のType3字形の二重罫線も使い、位置付きの編集可能な表を推定する。
fn infer_positioned_tables_from_pdf_graphics_with_spacing(
    parsed: &ParsedDocument,
    spacing: Option<&SourceCharacterSpacing>,
) -> Vec<PositionedTable> {
    infer_positioned_tables_for_source_pages(parsed, spacing, |_| true)
}

/// 指定した原本ページで表を推定し、座標の異なるページを検出から外す。
fn infer_positioned_tables_for_source_pages(
    parsed: &ParsedDocument,
    spacing: Option<&SourceCharacterSpacing>,
    include_page: impl Fn(usize) -> bool,
) -> Vec<PositionedTable> {
    let table_text = native_table_text::TableTextSource::new(parsed);
    let pages = parsed
        .graphics
        .iter()
        .map(|graphic| graphic.page)
        .chain(parsed.text_elements.iter().map(|text| text.page))
        .filter(|page| include_page(*page))
        .collect::<BTreeSet<_>>();
    let graphic_tables = pages
        .into_iter()
        .map(|page| {
            (
                page,
                infer_positioned_tables_from_pdf_graphics_page(
                    page,
                    &table_text,
                    spacing.map_or(&[], |source| source.type3_double_rules(page)),
                ),
            )
        })
        .collect::<Vec<_>>();
    // 罫線のない原本の散文列は表へ昇格せず、従来の混在文書の段組条件も維持する。
    let has_graphic_tables = graphic_tables.iter().any(|(_, tables)| !tables.is_empty());
    let needs_column_layout = |page| {
        include_page(page)
            && (!has_graphic_tables
                || graphic_tables
                    .binary_search_by_key(&page, |(number, _)| *number)
                    .map_or(true, |index| graphic_tables[index].1.is_empty()))
    };
    let body_column_pages = text_lines_for_pages(parsed, &[], needs_column_layout)
        .into_iter()
        .filter(|page| {
            detected_text_columns_for_page(parsed, page, &[]).is_some_and(|layout| {
                page.column_rule_x.is_some()
                    || layout.columns.len() > 2
                    || source_prose_columns::has_distinct_dense_columns(parsed, page, 2, None)
            }) || (has_graphic_tables && has_dense_body_columns(parsed, page))
        })
        .map(|page| page.page)
        .collect::<BTreeSet<_>>();
    let mut tables = graphic_tables
        .into_iter()
        .flat_map(|(page, tables)| {
            infer_positioned_tables_for_page(
                &table_text,
                page,
                tables,
                body_column_pages.contains(&page),
                has_graphic_tables,
            )
        })
        .collect::<Vec<_>>();
    verified_source_grid_heights::finish_nested(&mut tables);
    source_cell_diagonals::apply(parsed, &mut tables);
    source_cell_rule_widths::apply(parsed, &mut tables);
    let mut tables = tables
        .into_iter()
        .map(native_table_text::refine_logical_rows)
        .collect::<Vec<_>>();
    let mut page_rules = BTreeMap::new();
    tables.retain(|table| {
        let landscape = parsed
            .pages
            .iter()
            .find(|page| page.page_number == table.page)
            .map(display_page_size)
            .is_some_and(|(width, height)| width > height);
        !(landscape
            && table.table.row_count() == 1
            && page_cut_frame::is_unruled_row(
                table,
                page_rules
                    .entry(table.page)
                    .or_insert_with(|| table_text.rules.projected(table.page)),
            ))
    });
    // 罫線から作った表にかからない範囲で、罫線のない表を文字の並びから補う。
    tables.sort_by(|a, b| {
        a.page
            .cmp(&b.page)
            .then(b.bounds.y1.total_cmp(&a.bounds.y1))
    });
    drop_tables_inside_larger_tables(tables)
}

/// 罫線・反復列の選択を同じページ内だけで比較し、別ページの表を上書きしない。
fn infer_positioned_tables_for_page(
    table_text: &native_table_text::TableTextSource<'_>,
    page: usize,
    mut graphic_tables: Vec<PositionedTable>,
    dense_body_columns: bool,
    preserve_source_text: bool,
) -> Vec<PositionedTable> {
    // 字の無い小さな枠（字の飾りの細い長方形など）は表にしない。
    graphic_tables.retain(|table| !is_tiny_empty_table(table));
    // 縦書きの正誤表は欄の境の短い罫線だけで引かれるので、罫線の表より先に探し、重なる罫線の表は使わない。
    let errata = errata_tables::infer(table_text, page);
    if errata.is_empty() {
        return with_statement_tables(
            table_text.parsed,
            page,
            infer_ruled_and_text_tables_for_page(
                table_text,
                page,
                graphic_tables,
                dense_body_columns,
                preserve_source_text,
            ),
        );
    }
    graphic_tables.retain(|table| {
        !errata
            .iter()
            .any(|errata| bounds_overlap_with_tolerance(errata.bounds, table.bounds, 0.0))
    });
    let mut tables = infer_ruled_and_text_tables_for_page(
        table_text,
        page,
        graphic_tables,
        dense_body_columns,
        preserve_source_text,
    );
    tables.retain(|table| {
        !errata
            .iter()
            .any(|errata| bounds_overlap_with_tolerance(errata.bounds, table.bounds, 0.0))
    });
    tables.extend(errata);
    tables
}

/// 縦書きのページの罫線の無い財務諸表の要旨を、ほかの表と重ならない範囲で加える。
fn with_statement_tables(
    parsed: &ParsedDocument,
    page: usize,
    mut tables: Vec<PositionedTable>,
) -> Vec<PositionedTable> {
    let statements = statement_tables::infer(parsed, page)
        .into_iter()
        .filter(|statement| {
            !tables
                .iter()
                .any(|table| bounds_overlap_with_tolerance(statement.bounds, table.bounds, 0.0))
        })
        .collect::<Vec<_>>();
    tables.extend(statements);
    tables
}

/// 字の無い表とみなして捨てる、表の幅か高さの上限（pt。字の 1 字分に満たない枠）。
const TINY_EMPTY_TABLE_PT: f32 = 8.0;

/// 字も子表も無い、幅か高さが字 1 字分に満たない表か。
fn is_tiny_empty_table(table: &PositionedTable) -> bool {
    let bounds = normalized_bounds(table.bounds);
    table.nested_tables.is_empty()
        && table
            .table
            .rows
            .iter()
            .flatten()
            .all(|cell| cell.trim().is_empty())
        && (bounds.x1 - bounds.x0 < TINY_EMPTY_TABLE_PT
            || bounds.y1 - bounds.y0 < TINY_EMPTY_TABLE_PT)
}

/// 罫線の表と、罫線の無い表を文字の並びから探す。
fn infer_ruled_and_text_tables_for_page(
    table_text: &native_table_text::TableTextSource<'_>,
    page: usize,
    graphic_tables: Vec<PositionedTable>,
    dense_body_columns: bool,
    preserve_source_text: bool,
) -> Vec<PositionedTable> {
    let parsed = table_text.parsed;
    // 縦書きのページの罫線の無い記録の表は、見出しを囲む 1 マスの枠のほかに罫線の表が無いときに探す。
    if graphic_tables
        .iter()
        .all(|table| table.table.row_count() == 1 && table.table.col_count() == Some(1))
    {
        let records = record_tables::infer(parsed, page);
        if !records.is_empty() {
            let mut tables = attach_nested_positioned_tables(graphic_tables);
            tables.extend(records);
            return tables;
        }
    }
    if !graphic_tables.is_empty() {
        if let [graphic] = graphic_tables.as_slice()
            && graphic.docx_table.is_none()
            && let Some(best_text_table) =
                infer_positioned_table_from_text_grid_page(table_text, page, false)
            && !source_grid_selection::verified(graphic)
        {
            let best_text_cols = best_text_table.table.col_count().unwrap_or(0);
            let graphic_cols = graphic.table.col_count().unwrap_or(0);
            let text_non_empty = ocr_table_non_empty_cell_count(&best_text_table.table);
            let graphic_non_empty = ocr_table_non_empty_cell_count(&graphic.table);
            let text_gain = text_non_empty.saturating_sub(graphic_non_empty);
            if best_text_cols <= graphic_cols
                && text_gain > 2
                && text_grid_ownership::covers_text_of(parsed, &best_text_table, &graphic_tables[0])
            {
                return vec![best_text_table];
            }
        }
        return attach_nested_positioned_tables(graphic_tables);
    }
    let ordinary = if dense_body_columns {
        None
    } else {
        infer_positioned_table_from_text_grid_page(table_text, page, preserve_source_text)
            .or_else(|| identifier_description_tables::infer(parsed, page))
    };
    ordinary
        .or_else(|| long_text_lists::infer(parsed, page))
        .into_iter()
        .collect()
}

/// 十分な長さの本文が左右各8行以上ある既存段組は、新しい反復列の表へ昇格しない。
fn has_dense_body_columns(parsed: &ParsedDocument, page: &StructuredTextPage) -> bool {
    let Some(layout) = detected_text_columns_for_page(parsed, page, &[]) else {
        return false;
    };
    let lines = &page.lines[layout.column_start_index()..layout.column_end_index()];
    let mut count = vec![0; layout.columns.len()];
    for line in lines {
        let size = structured_line_max_font_size(line);
        if !size.is_finite() || size <= 0.0 || line.right_x - line.left_x < size * 8.0 {
            return false;
        }
        count[layout.column_index(line)] += 1;
    }
    count.into_iter().all(|count| count >= 8)
}

/// 横並びの表をまとめた外側の表（本文を持たず子表だけを持つ 1 行の表）か判定する。
fn is_side_by_side_container(table: &PositionedTable) -> bool {
    !table.nested_tables.is_empty()
        && table.table.row_count() == 1
        && table
            .table
            .rows
            .iter()
            .flatten()
            .all(|cell| cell.is_empty())
}

/// 包含された表を親表の子表として組み直す。
fn attach_nested_positioned_tables(tables: Vec<PositionedTable>) -> Vec<PositionedTable> {
    let mut parent_for = vec![None::<usize>; tables.len()];
    for child_index in 0..tables.len() {
        parent_for[child_index] = tables
            .iter()
            .enumerate()
            .filter(|(parent_index, parent)| {
                *parent_index != child_index
                    && parent.page == tables[child_index].page
                    && positioned_table_can_nest_child(parent, &tables[child_index])
            })
            .min_by(|(_, a), (_, b)| {
                table_bounds_area(a.bounds).total_cmp(&table_bounds_area(b.bounds))
            })
            .map(|(parent_index, _)| parent_index);
    }

    let mut children = vec![Vec::<usize>::new(); tables.len()];
    for (child_index, parent_index) in parent_for.iter().copied().enumerate() {
        if let Some(parent_index) = parent_index {
            children[parent_index].push(child_index);
        }
    }

    (0..tables.len())
        .filter(|index| parent_for[*index].is_none())
        .map(|index| positioned_table_tree(index, &tables, &children))
        .collect()
}

/// 指定 index の表と子孫表を再帰的に組み立てる。
fn positioned_table_tree(
    index: usize,
    tables: &[PositionedTable],
    children: &[Vec<usize>],
) -> PositionedTable {
    let mut table = tables[index].clone();
    table.nested_tables = children[index]
        .iter()
        .copied()
        .map(|child_index| positioned_table_tree(child_index, tables, children))
        .collect();
    table
}

/// 親表 bounds が子表候補を含むか判定する。
fn table_bounds_contain_nested_candidate(parent: ParsedBounds, child: ParsedBounds) -> bool {
    let parent = normalized_bounds(parent);
    let child = normalized_bounds(child);
    let parent_area = table_bounds_area(parent);
    let child_area = table_bounds_area(child);
    if child_area <= 0.0 || parent_area <= child_area * 1.2 {
        return false;
    }
    let center_x = (child.x0 + child.x1) / 2.0;
    let center_y = (child.y0 + child.y1) / 2.0;
    center_x >= parent.x0 - 2.0
        && center_x <= parent.x1 + 2.0
        && center_y >= parent.y0 - 2.0
        && center_y <= parent.y1 + 2.0
        && child.x0 >= parent.x0 - 3.0
        && child.y0 >= parent.y0 - 3.0
        && child.x1 <= parent.x1 + 3.0
        && child.y1 <= parent.y1 + 3.0
}

/// 子表が親表全体ではなく、親表の単一セルに収まるかを含めて判定する。
fn positioned_table_can_nest_child(parent: &PositionedTable, child: &PositionedTable) -> bool {
    table_bounds_contain_nested_candidate(parent.bounds, child.bounds)
        && parent.table.row_count() > 0
        && nested_table_ownership::fits_column(parent, child.bounds)
}

/// 表 bounds の面積を返す。
fn table_bounds_area(bounds: ParsedBounds) -> f32 {
    let bounds = normalized_bounds(bounds);
    (bounds.x1 - bounds.x0).abs() * (bounds.y1 - bounds.y0).abs()
}

/// PDF から抽出した罫線 graphics を矩形の `OcrTable` へ変換する。
pub fn infer_ocr_tables_from_pdf_graphics(parsed: &ParsedDocument) -> Vec<OcrTable> {
    infer_positioned_tables_from_pdf_graphics(parsed)
        .into_iter()
        .map(|table| table.table)
        .collect()
}

/// PDF から抽出した罫線 graphics を代表矩形の `OcrTable` へ変換する。
pub fn infer_ocr_table_from_pdf_graphics(parsed: &ParsedDocument) -> Option<OcrTable> {
    infer_positioned_tables_from_pdf_graphics(parsed)
        .into_iter()
        .max_by_key(|table| {
            let non_empty = table
                .table
                .rows
                .iter()
                .flatten()
                .filter(|cell| !cell.trim().is_empty())
                .count();
            (
                non_empty,
                table.table.row_count(),
                table.table.col_count().unwrap_or(0),
            )
        })
        .map(|table| table.table)
}

/// 指定 page の PDF 罫線 graphics を位置付き `OcrTable` 群へ変換する。ページの端で切れた表は、
/// 端を閉じて推定し直し、ほかの表を失わないときだけ採る。
fn infer_positioned_tables_from_pdf_graphics_page(
    page: usize,
    table_text: &native_table_text::TableTextSource<'_>,
    type3_pairs: &[[ParsedGraphicElement; 2]],
) -> Vec<PositionedTable> {
    let infer =
        |ends: &[_]| infer_page_tables_with_closed_ends(page, table_text, type3_pairs, ends);
    let mut tables = infer(&[]);
    // 縦書きのページの段は、回したあとの別の仕組みで組む。
    let Some(source) = table_text
        .parsed
        .pages
        .iter()
        .find(|source| source.page_number == page && !vertical_pages::is_vertical(source))
    else {
        return tables;
    };
    let texts = table_text
        .nonempty_texts(page)
        .map(|text| {
            let b = normalized_bounds(text.bounds);
            ParsedBounds {
                y0: b.y0.min(b.y1 - text.font_size),
                ..b
            }
        })
        .collect::<Vec<_>>();
    let mut ends = Vec::new();
    for end in page_cut_frame::closed_ends(
        &table_text.rules.projected(page),
        &texts,
        display_page_size(source).1,
    ) {
        // 同じ幅の 2 欄の半分以上の行が欄の幅いっぱいに流れる対照表（官報 0305）は、セルに入れると
        // 行の端の字が切れる。
        if let [left, middle, right] = end.columns[..]
            && ((middle - left) - (right - middle)).abs() <= 2
        {
            let (bottom, top) = end.gained();
            let (wide, lines) =
                full_width_lines(table_text.parsed, page, &end.columns, bottom, top);
            if wide * 2 >= lines {
                continue;
            }
        }
        ends.push(end.clone());
        let closed = infer(&ends);
        if page_cut_frame::extends(&tables, &closed, &end) {
            tables = closed;
        } else {
            ends.pop();
        }
    }
    let (width, height) = display_page_size(source);
    if width > height {
        page_cut_frame::without_rows_read_twice(tables)
    } else {
        tables
    }
}

/// 指定 page の罫線を、切れた端 `closed_ends` で閉じて表を推定する。
fn infer_page_tables_with_closed_ends(
    page: usize,
    table_text: &native_table_text::TableTextSource<'_>,
    type3_pairs: &[[ParsedGraphicElement; 2]],
    closed_ends: &[page_cut_frame::ClosedEnd],
) -> Vec<PositionedTable> {
    let parsed = table_text.parsed;
    // 上下の枠・表が共有する外側の縦罫線は、表ごとに切り分けてから連結成分を求める。
    let mut page_graphics = table_text.rules.projected(page);
    for end in closed_ends {
        end.align_rules(&mut page_graphics);
    }
    if let Some(table) =
        separated_box_table::infer_with_table_text(parsed, page, &page_graphics, table_text)
    {
        return vec![table];
    }
    let closing = column_ruled_frame::closing_edges(&page_graphics);
    page_graphics.extend(closing);
    // 欄の縦罫線だけの表の後ろの半分は、原本に無い上下の辺で閉じ、その辺は引かない（官報 0324）。
    let mut undrawn = bare_column_frame::page_closing_edges(table_text, page, &page_graphics);
    undrawn.extend(closed_ends.iter().map(|end| end.edge.clone()));
    page_graphics.extend(undrawn.iter().cloned());
    // 縦書きの段の端で切れて次の行へ続く囲みは、段の罫線の手前で閉じる（官報 1321）。
    if parsed
        .pages
        .iter()
        .any(|source| source.page_number == page && vertical_pages::is_vertical(source))
    {
        let cut = tier_cut_boxes::closing_edges(&page_graphics);
        page_graphics.extend(cut);
    }
    let double_rules = double_table_rules::DoubleRules::collapse(
        parsed,
        page,
        table_text,
        &mut page_graphics,
        type3_pairs,
    );
    let strict_components = split_graphics_into_components_with_tolerance(&page_graphics, 0.0);
    let mut table_rules = body_table_rules::TableRules::new(&page_graphics, &strict_components);
    table_rules.doubles = double_rules;
    table_rules.leave_undrawn(undrawn);
    let grid_graphics = table_rules.for_table_geometry(table_text, &strict_components);
    let loose_components = split_graphics_into_components_with_tolerance(
        &grid_graphics,
        GRAPHIC_COMPONENT_JOIN_TOLERANCE_PT,
    );
    let same_components = strict_components == loose_components;
    let single_page_component = matches!(loose_components.as_slice(), [component]
        if component.as_slice() == grid_graphics.as_ref());
    let loose_component_candidates = positioned_table_candidates_from_graphic_components(
        parsed,
        page,
        loose_components,
        &table_rules,
        table_text,
    );
    let component_candidates = if same_components {
        loose_component_candidates
    } else {
        let strict_component_candidates = positioned_table_candidates_from_graphic_components(
            parsed,
            page,
            strict_components,
            &table_rules,
            table_text,
        );
        let strict_nested_component_tables =
            component_tables_with_nested_parents(&strict_component_candidates);
        let loose_nested_component_tables =
            component_tables_with_nested_parents(&loose_component_candidates);
        let strict_nested_score = nested_parent_gain(
            &strict_component_candidates,
            &strict_nested_component_tables,
        ) + nested_candidate_pair_count(&strict_component_candidates);
        let loose_nested_score =
            nested_parent_gain(&loose_component_candidates, &loose_nested_component_tables)
                + nested_candidate_pair_count(&loose_component_candidates);
        if strict_nested_score > loose_nested_score {
            strict_component_candidates
        } else {
            loose_component_candidates
        }
    };
    // 全罫線と同じ単独成分から支持済みの一表を得た場合、ページ候補の再計算で列は増えない。
    if same_components
        && single_page_component
        && let [table] = component_candidates.as_slice()
        && positioned_table_is_supported_graphic_table(table)
    {
        return component_candidates;
    }
    if let Some([left, right]) = landscape_regulatory_columns::recover_pair(
        parsed,
        page,
        &component_candidates,
        &page_graphics,
        &table_text.rules,
    ) {
        return vec![left.clone(), right.clone()];
    }
    let component_tables = component_candidates
        .iter()
        .filter(|table| positioned_table_is_supported_graphic_table(table))
        .cloned()
        .collect::<Vec<_>>();
    let nested_component_tables = component_tables_with_nested_parents(&component_candidates);
    let has_nested_component_parent = nested_component_tables.len() > component_tables.len();
    if let Some(page_table) = infer_positioned_table_from_graphics_with_table_text(
        parsed,
        page,
        &grid_graphics,
        &table_rules,
        table_text,
    ) && positioned_table_is_supported_graphic_table(&page_table)
    {
        let page_cols = page_table.table.col_count().unwrap_or(0);
        let max_component_cols = component_tables
            .iter()
            .filter_map(|table| table.table.col_count())
            .max()
            .unwrap_or(0);
        if component_tables.len() > 8 && page_cols >= 2 {
            return component_tables;
        }
        if component_tables.is_empty()
            || (!has_nested_component_parent
                && component_tables.len() == 1
                && page_cols > max_component_cols)
        {
            return vec![page_table];
        }
    }
    if nested_component_tables.is_empty() {
        component_tables
    } else {
        nested_component_tables
    }
}

/// 上下に積んだ二つの表を、上の表の下辺（全幅の横罫線）で分ける。その辺を縦罫線が通るのは
/// 辺の両端（共通の外枠）だけで、内側の縦罫線は辺で終わるか辺から始まるときだけ分ける。
/// 辺は上下のどちらにも入れ、辺を通る外枠の縦罫線は辺で上下に分ける。
fn stacked_table_parts(
    component: &[ParsedGraphicElement],
) -> Option<Vec<Vec<ParsedGraphicElement>>> {
    let bounds = component
        .iter()
        .map(|rule| normalized_bounds(rule.bounds))
        .collect::<Vec<_>>();
    let verticals = bounds
        .iter()
        .filter(|b| is_vertical_line(b))
        .collect::<Vec<_>>();
    let (left, right) = verticals
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), v| {
            (l.min(v.x0), r.max(v.x0))
        });
    let edge = |x: f32| (x - left).abs() <= STACK_TOUCH_PT || (x - right).abs() <= STACK_TOUCH_PT;
    let cuts = bounds
        .iter()
        .filter(|b| {
            is_horizontal_line(b) && b.x0 <= left + STACK_TOUCH_PT && b.x1 >= right - STACK_TOUCH_PT
        })
        .map(|b| b.y0)
        .filter(|&y| {
            let inner = verticals.iter().filter(|v| !edge(v.x0)).collect::<Vec<_>>();
            let above = inner
                .iter()
                .any(|v| (v.y0 - y).abs() <= STACK_TOUCH_PT && v.y1 > y + 1.0);
            let below = inner
                .iter()
                .any(|v| (v.y1 - y).abs() <= STACK_TOUCH_PT && v.y0 < y - 1.0);
            let crossing = inner
                .iter()
                .any(|v| v.y0 < y - STACK_TOUCH_PT && v.y1 > y + STACK_TOUCH_PT);
            above && below && !crossing
        })
        .collect::<Vec<_>>();
    let [cut] = cuts.as_slice() else {
        return None;
    };
    let cut = *cut;
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    for rule in component {
        let b = normalized_bounds(rule.bounds);
        if b.y0 >= cut - STACK_TOUCH_PT {
            upper.push(rule.clone());
        }
        if b.y1 <= cut + STACK_TOUCH_PT {
            lower.push(rule.clone());
        }
        if is_vertical_line(&b) && b.y0 < cut - STACK_TOUCH_PT && b.y1 > cut + STACK_TOUCH_PT {
            let mut top = rule.clone();
            top.bounds = ParsedBounds { y0: cut, ..b };
            let mut bottom = rule.clone();
            bottom.bounds = ParsedBounds { y1: cut, ..b };
            upper.push(top);
            lower.push(bottom);
        }
    }
    (upper.len() >= 4 && lower.len() >= 4).then(|| vec![upper, lower])
}

/// 縦罫線を、成分の横罫線の上下の範囲に切り詰める（隣の表へ続く共通の外枠の縦罫線を、この表の
/// 高さに収める）。
fn within_row_rules(component: &[ParsedGraphicElement]) -> Vec<ParsedGraphicElement> {
    let (low, high) = component
        .iter()
        .map(|rule| normalized_bounds(rule.bounds))
        .filter(is_horizontal_line)
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), b| {
            (low.min(b.y0), high.max(b.y0))
        });
    if !(low.is_finite() && high > low) {
        return component.to_vec();
    }
    component
        .iter()
        .filter_map(|rule| {
            let b = normalized_bounds(rule.bounds);
            if !is_vertical_line(&b) {
                return Some(rule.clone());
            }
            let (y0, y1) = (b.y0.max(low), b.y1.min(high));
            (y1 - y0 >= 1.0).then(|| {
                let mut trimmed = rule.clone();
                trimmed.bounds = ParsedBounds { y0, y1, ..b };
                trimmed
            })
        })
        .collect()
}

/// 上の表の下辺と下の表の縦罫線の端を、接しているとみなす間隔（pt）。
const STACK_TOUCH_PT: f32 = 4.0;

/// 罫線連結成分ごとの表候補を抽出する。
fn positioned_table_candidates_from_graphic_components(
    parsed: &ParsedDocument,
    page: usize,
    components: Vec<Vec<ParsedGraphicElement>>,
    table_rules: &body_table_rules::TableRules<'_>,
    table_text: &native_table_text::TableTextSource<'_>,
) -> Vec<PositionedTable> {
    let mut candidates = Vec::new();
    // 表にならない成分の、分けたり縦罫線を切り詰めたりした代わりの成分（代わりの成分はもう
    // 分けない）。
    let mut queue = components
        .iter()
        .map(|component| (component.clone(), true))
        .collect::<std::collections::VecDeque<_>>();
    while let Some((source_component, may_split)) = queue.pop_front() {
        let source_component = &source_component;
        let expanded =
            partially_ruled_amount_table::with_detached_label_frame(source_component, &components);
        let with_labels = expanded.as_deref().and_then(|graphics| {
            infer_positioned_table_from_graphics_with_table_text(
                parsed,
                page,
                graphics,
                table_rules,
                table_text,
            )
            .map(|table| (table, graphics))
        });
        let Some((component_table, component)) = with_labels.or_else(|| {
            infer_positioned_table_from_graphics_with_table_text(
                parsed,
                page,
                source_component,
                table_rules,
                table_text,
            )
            .map(|table| (table, source_component.as_slice()))
        }) else {
            // 上の表の下辺で下の表と接しているだけの成分（外枠の縦罫線だけが続く）は、その辺で
            // 上下の表に分け、だめなら縦罫線を横罫線の上下の範囲に切り詰めて、もう一度試す。
            if may_split {
                let alternatives = stacked_table_parts(source_component).unwrap_or_else(|| {
                    Some(within_row_rules(source_component))
                        .filter(|rows| rows != source_component)
                        .into_iter()
                        .collect()
                });
                queue.extend(alternatives.into_iter().map(|part| (part, false)));
            }
            continue;
        };
        let component_table = positioned_table_with_cell_underlines(
            table_text,
            component_table,
            &table_rules.page_underlines,
        );
        let edge_nested_tables = infer_edge_aligned_nested_tables_from_component(
            parsed,
            page,
            &component_table,
            component,
            table_rules,
            table_text,
        );
        if edge_nested_tables.is_empty() {
            candidates.push(component_table);
            continue;
        }
        if positioned_table_should_keep_as_nested_parent(&component_table) {
            candidates.push(component_table);
        } else {
            candidates.push(parent_container_table_from_component(&component_table));
        }
        candidates.extend(edge_nested_tables);
    }
    candidates
}

/// 子表を含む実表として、空 1 セルコンテナへ落とさず残すべき親表か判定する。
fn positioned_table_should_keep_as_nested_parent(table: &PositionedTable) -> bool {
    let Some(cols) = table.table.col_count() else {
        return false;
    };
    cols == 2
        && (2..=4).contains(&table.table.row_count())
        && positioned_table_is_supported_graphic_table(table)
}

/// 外枠辺を共有する内側表をコンポーネント内から抽出する。
fn infer_edge_aligned_nested_tables_from_component(
    parsed: &ParsedDocument,
    page: usize,
    component_table: &PositionedTable,
    component: &[ParsedGraphicElement],
    table_rules: &body_table_rules::TableRules<'_>,
    table_text: &native_table_text::TableTextSource<'_>,
) -> Vec<PositionedTable> {
    if component_table.table.row_count() > 3 || component_table.table.col_count().unwrap_or(0) > 4 {
        return Vec::new();
    }
    let Some(component_bounds) = graphics_bounds(component) else {
        return Vec::new();
    };
    let component_bounds = normalized_bounds(component_bounds);
    let component_width = component_bounds.x1 - component_bounds.x0;
    let component_height = component_bounds.y1 - component_bounds.y0;
    if component_width <= 0.0 || component_height <= 0.0 {
        return Vec::new();
    }
    let inner_lines = component
        .iter()
        .filter(|graphic| {
            let bounds = normalized_bounds(graphic.bounds);
            let width = bounds.x1 - bounds.x0;
            let height = bounds.y1 - bounds.y0;
            (is_horizontal_line(&bounds) && width > 8.0 && width < component_width * 0.95)
                || (is_vertical_line(&bounds) && height > 8.0 && height < component_height * 0.95)
        })
        .cloned()
        .collect::<Vec<_>>();
    if inner_lines.len() < 3 {
        return Vec::new();
    }

    split_graphics_into_components_with_tolerance(&inner_lines, GRAPHIC_COMPONENT_JOIN_TOLERANCE_PT)
        .into_iter()
        .filter_map(|inner_component| {
            if !graphic_component_has_horizontal_and_vertical_lines(&inner_component) {
                return None;
            }
            let Some(inner_bounds) = graphics_bounds(&inner_component) else {
                return None;
            };
            let inner_bounds = normalized_bounds(inner_bounds);
            if table_bounds_area(inner_bounds) >= table_bounds_area(component_bounds) * 0.45 {
                return None;
            }
            if !bounds_are_near_any_edge(component_bounds, inner_bounds, 6.0) {
                return None;
            }
            if !table_bounds_contain_nested_candidate(component_bounds, inner_bounds) {
                return None;
            }
            let mut child_graphics = inner_component;
            add_clipped_component_edges(&mut child_graphics, component, inner_bounds);
            infer_positioned_table_from_graphics_with_table_text(
                parsed,
                page,
                &child_graphics,
                table_rules,
                table_text,
            )
            .filter(positioned_table_is_supported_graphic_table)
            .map(|table| {
                positioned_table_with_cell_underlines(
                    table_text,
                    table,
                    &table_rules.page_underlines,
                )
            })
        })
        .collect()
}

/// graphic component が水平・垂直両方の実罫線を持つか判定する。
fn graphic_component_has_horizontal_and_vertical_lines(component: &[ParsedGraphicElement]) -> bool {
    let has_horizontal = component
        .iter()
        .map(|graphic| normalized_bounds(graphic.bounds))
        .any(|bounds| is_horizontal_line(&bounds));
    let has_vertical = component
        .iter()
        .map(|graphic| normalized_bounds(graphic.bounds))
        .any(|bounds| is_vertical_line(&bounds));
    has_horizontal && has_vertical
}

/// child bounds が parent のいずれかの辺に近いか判定する。
fn bounds_are_near_any_edge(parent: ParsedBounds, child: ParsedBounds, tolerance: f32) -> bool {
    (child.x0 - parent.x0).abs() <= tolerance
        || (child.x1 - parent.x1).abs() <= tolerance
        || (child.y0 - parent.y0).abs() <= tolerance
        || (child.y1 - parent.y1).abs() <= tolerance
}

/// 子表で共有される親罫線を子表 bounds に切り出して補う。
fn add_clipped_component_edges(
    child_graphics: &mut Vec<ParsedGraphicElement>,
    component: &[ParsedGraphicElement],
    child_bounds: ParsedBounds,
) {
    let stroke_width = component
        .iter()
        .map(|graphic| graphic.stroke_width)
        .filter(|width| width.is_finite() && *width > 0.0)
        .fold(0.5f32, f32::min);
    for x in [child_bounds.x0, child_bounds.x1] {
        if !child_graphics.iter().any(|graphic| {
            let bounds = normalized_bounds(graphic.bounds);
            is_vertical_line(&bounds) && (bounds.x0 - x).abs() <= 1.5
        }) {
            child_graphics.push(ParsedGraphicElement {
                dashed: false,
                page: component.first().map(|graphic| graphic.page).unwrap_or(0),
                bounds: ParsedBounds {
                    x0: x,
                    y0: child_bounds.y0,
                    x1: x,
                    y1: child_bounds.y1,
                },
                stroke_width,
            });
        }
    }
    for y in [child_bounds.y0, child_bounds.y1] {
        if !child_graphics.iter().any(|graphic| {
            let bounds = normalized_bounds(graphic.bounds);
            is_horizontal_line(&bounds) && (bounds.y0 - y).abs() <= 1.5
        }) {
            child_graphics.push(ParsedGraphicElement {
                dashed: false,
                page: component.first().map(|graphic| graphic.page).unwrap_or(0),
                bounds: ParsedBounds {
                    x0: child_bounds.x0,
                    y0: y,
                    x1: child_bounds.x1,
                    y1: y,
                },
                stroke_width,
            });
        }
    }
}

/// コンポーネント全体を 1 セルの親表として作り直す。
fn parent_container_table_from_component(table: &PositionedTable) -> PositionedTable {
    let width_twips = pdf_points_to_twips(
        normalized_bounds(table.bounds).x1 - normalized_bounds(table.bounds).x0,
    )
    .into_iter()
    .collect::<Vec<_>>();
    PositionedTable {
        page: table.page,
        bounds: table.bounds,
        stroke_width: table.stroke_width,
        font_name: None,
        font_embedded: false,
        embedded_face: None,
        font_size: None,
        column_widths_twips: width_twips,
        source_rule_grid: None,
        row_heights_twips: Vec::new(),
        legacy_source_grid_row_heights: None,
        source_row_heights_twips: table
            .source_row_heights_twips
            .as_ref()
            .map(|heights| vec![heights.iter().sum()]),
        table: OcrTable::new(vec![vec![String::new()]]),
        cell_underlines: vec![vec![None]],
        cell_alignments: vec![vec![ParagraphAlignment::Left]],
        plain_source_grid: false,
        row_heights_are_minimums: false,
        docx_table: None,
        native_cells: Vec::new(),
        source_cell_runs: Vec::new(),
        nested_tables: Vec::new(),
        tier_cut_edges: [None; 2],
        vertical_notice: None,
    }
}

/// ページ全体の graphics を使って表セル内テキスト下線を補う。
fn positioned_table_with_cell_underlines(
    table_text: &native_table_text::TableTextSource<'_>,
    mut table: PositionedTable,
    graphics: &[ParsedGraphicElement],
) -> PositionedTable {
    let Some(col_count) = table.table.col_count() else {
        return table;
    };
    let row_count = table.table.row_count();
    if row_count == 0 || col_count == 0 {
        return table;
    }
    let mut cell_underlines = if table.cell_underlines.len() == row_count
        && table
            .cell_underlines
            .iter()
            .all(|row| row.len() == col_count)
    {
        table.cell_underlines.clone()
    } else {
        vec![vec![None; col_count]; row_count]
    };
    let bounds = normalized_bounds(table.bounds);
    let widths = table
        .column_widths_twips
        .iter()
        .map(|width| *width as f32)
        .collect::<Vec<_>>();
    let x_edges = float_edges_to_i32(&cell_edges(bounds.x0, bounds.x1, &widths, col_count));
    // 行の高さは上から並ぶので、上端から下へ測った境を下から並べ直す。
    let mut ys = cell_edges(-bounds.y1, -bounds.y0, &table.row_heights_twips, row_count)
        .into_iter()
        .map(|y| -y)
        .collect::<Vec<_>>();
    ys.reverse();
    let y_edges = float_edges_to_i32(&ys);
    let page_texts = table_text.nonempty_texts(table.page).collect::<Vec<_>>();
    for &text in &page_texts {
        let center_x = (text.bounds.x0 + text.bounds.x1) / 2.0;
        let center_y = (text.bounds.y0 + text.bounds.y1) / 2.0;
        let Some(col) = column_index_for_x(center_x, &x_edges) else {
            continue;
        };
        // `row_index_for_y` は上からの行の番号を返す。
        let Some(row) = row_index_for_y(center_y, &y_edges) else {
            continue;
        };
        if let Some(cell) = cell_underlines
            .get_mut(row)
            .and_then(|row| row.get_mut(col))
        {
            let line = text
                .underline
                .or(parsed_text_has_underline(text, graphics, &page_texts)
                    .then_some(TextUnderline::Single));
            *cell = (*cell).max(line);
        }
    }
    table.cell_underlines = cell_underlines;
    table
}

/// `start` から `end` までを `count` 個のセルに分ける境。セルの寸法（twips）の数が合えばその比で、
/// 合わなければ等分で分ける。
fn cell_edges(start: f32, end: f32, sizes_twips: &[f32], count: usize) -> Vec<f32> {
    let total = sizes_twips.iter().sum::<f32>();
    if sizes_twips.len() != count || !(total.is_finite() && total > 0.0) {
        return (0..=count)
            .map(|index| start + (end - start) * index as f32 / count as f32)
            .collect();
    }
    let mut edges = vec![start];
    let mut sum = 0.0;
    for size in sizes_twips {
        sum += size;
        edges.push(start + (end - start) * sum / total);
    }
    edges
}

/// PDF 座標 edge を既存 grid helper 用に丸める。
fn float_edges_to_i32(edges: &[f32]) -> Vec<i32> {
    edges.iter().map(|edge| edge.round() as i32).collect()
}

/// graphics 群の外接 bounds を返す。
fn graphics_bounds(graphics: &[ParsedGraphicElement]) -> Option<ParsedBounds> {
    let mut bounds = graphics
        .iter()
        .map(|graphic| normalized_bounds(graphic.bounds));
    let first = bounds.next()?;
    Some(bounds.fold(first, |acc, bounds| ParsedBounds {
        x0: acc.x0.min(bounds.x0),
        y0: acc.y0.min(bounds.y0),
        x1: acc.x1.max(bounds.x1),
        y1: acc.y1.max(bounds.y1),
    }))
}

/// 親として追加保持されたネスト外枠候補数を返す。
fn nested_parent_gain(
    candidates: &[PositionedTable],
    nested_component_tables: &[PositionedTable],
) -> usize {
    let supported_count = candidates
        .iter()
        .filter(|table| positioned_table_is_supported_graphic_table(table))
        .count();
    nested_component_tables
        .len()
        .saturating_sub(supported_count)
}

/// 候補同士の包含関係数を返す。
fn nested_candidate_pair_count(candidates: &[PositionedTable]) -> usize {
    candidates
        .iter()
        .enumerate()
        .map(|(parent_index, parent)| {
            candidates
                .iter()
                .enumerate()
                .filter(|(child_index, child)| {
                    *child_index != parent_index
                        && parent.page == child.page
                        && positioned_table_is_supported_graphic_table(parent)
                        && positioned_table_is_supported_graphic_table(child)
                        && table_bounds_contain_nested_candidate(parent.bounds, child.bounds)
                })
                .count()
        })
        .sum()
}

/// 子表を含む外枠コンポーネントを親表候補として残す。
fn component_tables_with_nested_parents(candidates: &[PositionedTable]) -> Vec<PositionedTable> {
    let mut keep = candidates
        .iter()
        .map(positioned_table_is_supported_graphic_table)
        .collect::<Vec<_>>();
    for (parent_index, parent) in candidates.iter().enumerate() {
        if keep[parent_index] || !positioned_table_is_wide_single_cell_container(parent) {
            continue;
        }
        if candidates.iter().enumerate().any(|(child_index, child)| {
            child_index != parent_index
                && parent.page == child.page
                && keep[child_index]
                && table_bounds_contain_nested_candidate(parent.bounds, child.bounds)
        }) {
            keep[parent_index] = true;
        }
    }

    candidates
        .iter()
        .zip(keep)
        .filter_map(|(table, keep)| keep.then_some(table.clone()))
        .collect()
}

/// OCR table の非空セル数を返す。
fn ocr_table_non_empty_cell_count(table: &OcrTable) -> usize {
    table
        .rows
        .iter()
        .flatten()
        .filter(|cell| !cell.trim().is_empty())
        .count()
}

/// 表として出力できる罫線グリッドか判定する。
fn positioned_table_is_supported_graphic_table(table: &PositionedTable) -> bool {
    let Some(cols) = table.table.col_count() else {
        return false;
    };
    if cols >= 2 {
        return true;
    }
    let width = normalized_bounds(table.bounds).x1 - normalized_bounds(table.bounds).x0;
    cols == 1
        && width >= WIDE_SINGLE_COLUMN_TABLE_MIN_WIDTH_PT
        && ocr_table_non_empty_cell_count(&table.table) > 0
}

/// 子表を格納できる幅を持つ 1 セル外枠か判定する。
fn positioned_table_is_wide_single_cell_container(table: &PositionedTable) -> bool {
    let Some(cols) = table.table.col_count() else {
        return false;
    };
    let width = normalized_bounds(table.bounds).x1 - normalized_bounds(table.bounds).x0;
    cols == 1 && table.table.row_count() == 1 && width >= WIDE_SINGLE_COLUMN_TABLE_MIN_WIDTH_PT
}

/// tolerance 付きで罫線 graphics の連結成分を抽出する。
fn split_graphics_into_components_with_tolerance(
    graphics: &[ParsedGraphicElement],
    tolerance: f32,
) -> Vec<Vec<ParsedGraphicElement>> {
    let mut components: Vec<Vec<ParsedGraphicElement>> = Vec::new();
    for graphic in graphics {
        let mut matching = Vec::new();
        for (index, component) in components.iter().enumerate() {
            if component
                .iter()
                .any(|other| graphics_are_connected_with_tolerance(graphic, other, tolerance))
            {
                matching.push(index);
            }
        }
        if matching.is_empty() {
            components.push(vec![graphic.clone()]);
            continue;
        }
        let first = matching[0];
        components[first].push(graphic.clone());
        for index in matching.into_iter().skip(1).rev() {
            let mut merged = components.remove(index);
            components[first].append(&mut merged);
        }
    }
    components
}

/// 2 つの graphics が tolerance 内で同じ表罫線成分に属するか判定する。
fn graphics_are_connected_with_tolerance(
    a: &ParsedGraphicElement,
    b: &ParsedGraphicElement,
    tolerance: f32,
) -> bool {
    if a.page != b.page {
        return false;
    }
    let a = normalized_bounds(a.bounds);
    let b = normalized_bounds(b.bounds);
    bounds_overlap_with_tolerance(a, b, tolerance)
}

/// 2 つの bounds が tolerance つきで交差するか判定する。
fn bounds_overlap_with_tolerance(a: ParsedBounds, b: ParsedBounds, tolerance: f32) -> bool {
    a.x0 <= b.x1 + tolerance
        && a.x1 + tolerance >= b.x0
        && a.y0 <= b.y1 + tolerance
        && a.y1 + tolerance >= b.y0
}

/// 個別の罫線表を検査するテストでも、実変換と同じ空白候補を使う。
#[cfg(test)]
fn infer_positioned_table_from_graphics(
    parsed: &ParsedDocument,
    page: usize,
    page_graphics: &[ParsedGraphicElement],
) -> Option<PositionedTable> {
    let table_text = native_table_text::TableTextSource::new(parsed);
    let legacy_graphics = table_rule_topology::page(parsed, page);
    let components = split_graphics_into_components_with_tolerance(&legacy_graphics, 0.0);
    let table_rules = body_table_rules::TableRules::new(&legacy_graphics, &components);
    infer_positioned_table_from_graphics_with_table_text(
        parsed,
        page,
        page_graphics,
        &table_rules,
        &table_text,
    )
}

#[cfg(test)]
thread_local! {
    /// 同一ページの罫線候補から表を組み立てた回数。
    static GRAPHIC_TABLE_INFERENCE_PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 外枠の縦罫線だけが表の下の注記まで続き、列の縦罫線が注記の上で終わる表（表の下に備考の
/// 欄を同じ枠で囲んだもの）の、列の縦罫線の位置と、それらの上下の範囲。外枠の間に、同じ
/// 上下の端を持つ縦罫線が [`MIN_SHORTER_COLUMN_RULES`] 本以上あり、枠の高さの半分以上に
/// わたるときだけ返す。
fn shorter_column_rules(
    vertical: &[ParsedBounds],
    frame: &[i32],
    frame_len: f32,
) -> Option<(Vec<i32>, ParsedBounds)> {
    let [left, right] = frame else {
        return None;
    };
    let mut groups = BTreeMap::<(i32, i32), Vec<i32>>::new();
    for rule in vertical {
        let x = rule.x0.round() as i32;
        // 外枠のすぐ内側の線（二重の枠の内側の線）は列の区切りではない。
        if x > *left + MIN_COLUMN_WIDTH_PT
            && x < *right - MIN_COLUMN_WIDTH_PT
            && rule.y1 - rule.y0 >= 0.5 * frame_len
        {
            groups
                .entry((rule.y0.round() as i32, rule.y1.round() as i32))
                .or_default()
                .push(x);
        }
    }
    groups
        .into_iter()
        .filter(|(_, xs)| xs.len() >= MIN_SHORTER_COLUMN_RULES)
        .max_by_key(|(_, xs)| xs.len())
        .map(|((y0, y1), xs)| {
            let extent = ParsedBounds {
                x0: xs[0] as f32,
                y0: y0 as f32,
                x1: xs[0] as f32,
                y1: y1 as f32,
            };
            (xs, extent)
        })
}

/// 列の縦罫線がどれも一番上・下の横罫線より先まで続き（前・次のページへ続く表の、切り取った
/// 縦罫線）、その間に半分以上の列の字がある行を、表の行に加える。
fn rows_past_open_ends(
    xs: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
    table_text: &native_table_text::TableTextSource<'_>,
    page: usize,
) -> Vec<i32> {
    let (first, last) = (ys[0] as f32, ys[ys.len() - 1] as f32);
    let column_rules = xs
        .iter()
        .map(|&x| {
            vertical
                .iter()
                .filter(|rule| (rule.x0 - x as f32).abs() <= 1.0)
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), rule| {
                    (low.min(rule.y0), high.max(rule.y1))
                })
        })
        .collect::<Vec<_>>();
    let reach_low = column_rules
        .iter()
        .map(|&(low, _)| low)
        .fold(f32::NEG_INFINITY, f32::max);
    let reach_high = column_rules
        .iter()
        .map(|&(_, high)| high)
        .fold(f32::INFINITY, f32::min);
    let filled = |low: f32, high: f32| {
        let mut columns = BTreeSet::new();
        for text in table_text.nonempty_texts(page) {
            let bounds = normalized_bounds(text.bounds);
            let (x, y) = ((bounds.x0 + bounds.x1) / 2.0, (bounds.y0 + bounds.y1) / 2.0);
            if y > low
                && y < high
                && let Some(column) = column_index_for_x(x, xs)
            {
                columns.insert(column);
            }
        }
        2 * columns.len() >= xs.len() - 1
    };
    let mut ys = ys.to_vec();
    // 切り取った縦罫線は、どの列も同じ高さで終わる。
    let even = |end: fn(&(f32, f32)) -> f32| {
        let (low, high) = column_rules
            .iter()
            .map(end)
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), y| {
                (low.min(y), high.max(y))
            });
        high - low <= 1.0
    };
    // 足すのは、切り取られた 1 行分の高さまで（ほかの表に続く長い縦罫線の先は足さない）。
    let mut heights = ys
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .collect::<Vec<_>>();
    heights.sort_unstable();
    let row = heights.get(heights.len() / 2).copied().unwrap_or(0) as f32;
    // 前後のページへ続く表の、ページの本文の端で切れた本体は、数行分まで行とみなす。用紙の端
    // まで引いた罫線（表の外の枠や、紙の端まで続く線）の先は数行分を足さない。
    let paper_height = table_text
        .parsed
        .pages
        .iter()
        .find(|candidate| candidate.page_number == page)
        .map(|candidate| parsed_page_display_size_points(candidate).1);
    let inside_paper = |from: f32, to: f32| {
        paper_height.is_some_and(|height| from > PAPER_EDGE_PT && to < height - PAPER_EDGE_PT)
    };
    // ページの本文の上・下の端（用紙の端から [`BODY_EDGE_PT`] まで）で切れた本体は、行の数に
    // かかわらず足す（新旧対照表の本体は、横罫線の無い高い 1 行）。
    let at_body_edge = |from: f32, to: f32| {
        paper_height.is_some_and(|height| {
            (from > PAPER_EDGE_PT && from <= BODY_EDGE_PT)
                || (to < height - PAPER_EDGE_PT && to >= height - BODY_EDGE_PT)
        })
    };
    // 表の本体なら、字は列の中に収まる。列の罫線をまたいで続く文（同じ行で、罫線の左右の字が
    // 間を空けずに並ぶ）は、表の上や下の別の文。
    let within_columns = |low: f32, high: f32| {
        let glyphs = table_text
            .nonempty_texts(page)
            .map(|text| normalized_bounds(text.bounds))
            .filter(|bounds| {
                let y = (bounds.y0 + bounds.y1) / 2.0;
                y > low && y < high
            })
            .collect::<Vec<_>>();
        !xs[1..xs.len() - 1]
            .iter()
            .any(|&x| runs_across(&glyphs, x as f32))
    };
    // 列の罫線をまたぐ字（表の下の見出しなど）のある範囲は、どの場合も表の行にしない
    // （官報 1242 の、clip で隠れた縦罫線の先にある「財務諸表の概要」の見出し）。
    let one_row = |from: f32, to: f32| {
        within_columns(from, to)
            && (to - from <= MAX_OPEN_END_ROWS * row
                || (to - from <= MAX_CONTINUED_END_ROWS * row && inside_paper(from, to))
                || (inside_paper(from, to)
                    && at_body_edge(from, to)
                    && paper_height
                        .is_some_and(|height| to - from <= MAX_BODY_EDGE_ROW_RATIO * height)))
    };
    if reach_high > last + OPEN_END_ROW_PT
        && one_row(last, reach_high)
        && even(|&(_, high)| high)
        && filled(last, reach_high)
    {
        ys.push(reach_high.round() as i32);
    }
    if reach_low < first - OPEN_END_ROW_PT
        && one_row(reach_low, first)
        && even(|&(low, _)| low)
        && filled(reach_low, first)
    {
        ys.insert(0, reach_low.round() as i32);
    }
    ys
}

/// 二重の枠の外側と内側の線の間や、表の外の余白の罫線との間の、字の無い狭い両端の列を除く
/// （内側の線を表の端にする）。
fn without_empty_frame_gaps(
    xs: &[i32],
    ys: &[i32],
    table_text: &native_table_text::TableTextSource<'_>,
    page: usize,
) -> Vec<i32> {
    let (bottom, top) = (ys[0] as f32, ys[ys.len() - 1] as f32);
    let empty = |x0: i32, x1: i32| {
        !table_text.nonempty_texts(page).any(|text| {
            let bounds = normalized_bounds(text.bounds);
            let (x, y) = ((bounds.x0 + bounds.x1) / 2.0, (bounds.y0 + bounds.y1) / 2.0);
            x > x0 as f32 && x < x1 as f32 && y > bottom && y < top
        })
    };
    let mut xs = xs.to_vec();
    if xs.len() > 3 && xs[1] - xs[0] <= MAX_FRAME_GAP_PT && empty(xs[0], xs[1]) {
        xs.remove(0);
    }
    let last = xs.len() - 1;
    if xs.len() > 3 && xs[last] - xs[last - 1] <= MAX_FRAME_GAP_PT && empty(xs[last - 1], xs[last])
    {
        xs.pop();
    }
    xs
}

/// 二重の枠の線の間の列とみなす幅の上限（pt）。
const MAX_FRAME_GAP_PT: i32 = 14;

/// 行の横罫線がどれも一番外の縦罫線より先まで同じ位置で伸び（縦罫線の無い外側の欄）、表の欄に
/// 字のある行のどれにも、その間に字がある欄を、表の欄に加える。
fn columns_past_open_sides(
    xs: &[i32],
    ys: &[i32],
    horizontal: &[ParsedBounds],
    table_text: &native_table_text::TableTextSource<'_>,
    page: usize,
) -> Vec<i32> {
    let (first, last) = (xs[0] as f32, xs[xs.len() - 1] as f32);
    let (bottom, top) = (ys[0] as f32, ys[ys.len() - 1] as f32);
    let rows = horizontal
        .iter()
        .filter(|rule| rule.y0 >= bottom - 1.0 && rule.y0 <= top + 1.0)
        .filter(|rule| rule.x0 <= first + 1.0 && rule.x1 >= last - 1.0)
        .collect::<Vec<_>>();
    if rows.len() < 3 {
        return xs.to_vec();
    }
    let reach = |end: fn(&&ParsedBounds) -> f32| {
        let ends = rows.iter().map(end).collect::<Vec<_>>();
        let (low, high) = ends
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), &e| {
                (l.min(e), h.max(e))
            });
        (high - low <= 1.0).then_some((low + high) / 2.0)
    };
    // 表の欄に字のある行（字の高さ）は、どれも外側の欄にも同じ高さの字がある（欠けた行があれば
    // 欄とはみなさない）。罫線の行は数行の字をまとめることがあるので、字の高さで比べる。
    let lines_with_text = |x0: f32, x1: f32| {
        table_text
            .nonempty_texts(page)
            .map(|text| normalized_bounds(text.bounds))
            .filter_map(|b| {
                let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
                (x > x0 && x < x1 && y > bottom && y < top).then_some(y)
            })
            .collect::<Vec<_>>()
    };
    let table_lines = lines_with_text(first, last);
    let filled = |x0: f32, x1: f32| {
        let strip = lines_with_text(x0, x1);
        !table_lines.is_empty()
            && (table_lines
                .iter()
                .all(|y| strip.iter().any(|other| (other - y).abs() <= SAME_LINE_PT))
                || open_side_headings::head_every_row(ys, &table_lines, &strip))
    };
    let mut xs = xs.to_vec();
    if let Some(left) = reach(|rule| rule.x0)
        && left < first - OPEN_END_ROW_PT
        && filled(left, first)
    {
        xs.insert(0, left.round() as i32);
    }
    if let Some(right) = reach(|rule| rule.x1)
        && right > last + OPEN_END_ROW_PT
        && filled(last, right)
    {
        xs.push(right.round() as i32);
    }
    xs
}

/// 同じ行の字とみなす、字の中央の高さの差（pt）。
const SAME_LINE_PT: f32 = 3.0;

#[cfg(test)]
mod open_end_rows_tests {
    use super::*;

    /// 列の縦罫線が表の下へ 73pt（約 5 行分）伸び、その先に字がある原本。
    fn source_with(texts: &[(&str, f32, f32, f32)]) -> ParsedDocument {
        let mut parsed = source_grid_selection_tests::source();
        parsed.pages[0].width = 842.;
        parsed.pages[0].height = 595.;
        parsed.graphics.clear();
        let template = parsed.text_elements[0].clone();
        parsed.text_elements = texts
            .iter()
            .map(|&(text, x0, x1, y0)| ParsedTextElement {
                text: text.into(),
                baseline_y: Some(y0),
                bounds: ParsedBounds {
                    x0,
                    x1,
                    y0,
                    y1: y0 + 8.,
                },
                ..template.clone()
            })
            .collect();
        parsed
    }

    fn rows(parsed: &ParsedDocument) -> Vec<i32> {
        let vertical = [70., 118., 166.]
            .map(|x| ParsedBounds {
                x0: x,
                x1: x,
                y0: 380.,
                y1: 498.,
            })
            .to_vec();
        let table_text = native_table_text::TableTextSource::new(parsed);
        rows_past_open_ends(
            &[70, 118, 166],
            &[453, 468, 483, 498],
            &vertical,
            &table_text,
            0,
        )
    }

    /// 官報 1242：clip で隠れた縦罫線の先にある見出しは列の罫線をまたぐので、表の行にしない。
    #[test]
    fn a_heading_across_the_column_rules_below_the_table_is_not_a_row() {
        let parsed = source_with(&[("令和７事業年度財務諸表の概要", 61., 173., 385.)]);
        assert_eq!(rows(&parsed), vec![453, 468, 483, 498]);
    }

    /// 列の中に収まる字は、切れた表の続きの行として残す。
    #[test]
    fn text_inside_the_columns_below_the_table_is_a_continued_row() {
        let parsed = source_with(&[("略", 80., 88., 420.), ("同", 128., 136., 420.)]);
        assert_eq!(rows(&parsed), vec![380, 453, 468, 483, 498]);
    }
}

/// 切り取った縦罫線の先を行とみなす、表の行の高さの中央値に対する長さの上限。
const MAX_OPEN_END_ROWS: f32 = 1.5;
/// ページの本文の端で切れた表の本体の縦罫線の先を行とみなす、行の高さの中央値に対する長さの
/// 上限。
const MAX_CONTINUED_END_ROWS: f32 = 6.0;
/// 用紙の端まで引いた罫線とみなす、用紙の端からの距離（pt）。
const PAPER_EDGE_PT: f32 = 10.0;
/// 字の範囲 `glyphs` に、縦罫線 `x` をまたいで続く文があるか。罫線の位置で切り分けた字も、同じ行で
/// 間を空けずに並べば続きとみる。
fn runs_across(glyphs: &[ParsedBounds], x: f32) -> bool {
    glyphs.iter().any(|left| {
        let height = left.y1 - left.y0;
        (left.x0 < x - RUN_ACROSS_RULE_PT && left.x1 > x + RUN_ACROSS_RULE_PT)
            || (left.x0 < x
                && left.x1 <= x + RUN_ACROSS_RULE_PT
                && glyphs.iter().any(|right| {
                    right.x1 > x
                        && right.x0 >= x - RUN_ACROSS_RULE_PT
                        && right.x0 - left.x1 < RUN_GLYPH_GAP_RATIO * height
                        && ((right.y0 + right.y1) - (left.y0 + left.y1)).abs() < height / 2.0
                }))
    })
}

/// 列の罫線をまたぐ字とみなす、罫線を越えた幅（pt）。
const RUN_ACROSS_RULE_PT: f32 = 2.0;
/// 同じ文の続きとみなす、隣の字との間の、字の高さに対する割合。罫線の位置で切った字の間に
/// 残る隙間（2pt ほど）は越え、表の枠の内側の余白より狭い。
const RUN_GLYPH_GAP_RATIO: f32 = 0.3;
/// ページの本文の上・下の端とみなす、用紙の端からの距離の上限（pt）。
const BODY_EDGE_PT: f32 = 80.0;
/// ページの本文の端で切れた本体を 1 行とする、行の高さの用紙の高さに対する上限（それより高い
/// 行は分けられず、表がまるごと次のページへ送られる）。
const MAX_BODY_EDGE_ROW_RATIO: f32 = 0.35;
/// 切り取った縦罫線の先を行とみなす、横罫線からの長さの下限（pt）。
const OPEN_END_ROW_PT: f32 = 4.0;

/// 外枠から列の縦罫線までの間隔の下限（pt）。
const MIN_COLUMN_WIDTH_PT: i32 = 8;
/// 注記の上で終わる列の縦罫線とみなす本数の下限。
const MIN_SHORTER_COLUMN_RULES: usize = 3;

/// 指定 graphics 群を位置付き `OcrTable` へ変換する。
fn infer_positioned_table_from_graphics_with_table_text(
    parsed: &ParsedDocument,
    page: usize,
    page_graphics: &[ParsedGraphicElement],
    table_rules: &body_table_rules::TableRules<'_>,
    table_text: &native_table_text::TableTextSource<'_>,
) -> Option<PositionedTable> {
    #[cfg(test)]
    GRAPHIC_TABLE_INFERENCE_PASSES.with(|passes| passes.set(passes.get() + 1));
    let horizontal = page_graphics
        .iter()
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(is_horizontal_line)
        .collect::<Vec<_>>();
    let vertical = page_graphics
        .iter()
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(is_vertical_line)
        .collect::<Vec<_>>();
    let horizontal_only = vertical.is_empty();
    if horizontal.is_empty() || (horizontal_only && horizontal.len() < 3) {
        return None;
    }

    let max_horizontal_len = horizontal
        .iter()
        .map(|bounds| bounds.x1 - bounds.x0)
        .fold(0.0f32, f32::max);
    let max_vertical_len = vertical
        .iter()
        .map(|bounds| bounds.y1 - bounds.y0)
        .fold(0.0f32, f32::max);
    let full_horizontal = horizontal
        .iter()
        .filter(|bounds| bounds.x1 - bounds.x0 >= max_horizontal_len * 0.8)
        .collect::<Vec<_>>();
    let full_vertical = vertical
        .iter()
        .filter(|bounds| bounds.y1 - bounds.y0 >= max_vertical_len * 0.8)
        .collect::<Vec<_>>();

    let mut xs = full_vertical
        .iter()
        .map(|bounds| bounds.x0.round() as i32)
        .collect::<Vec<_>>();
    let mut ys = full_horizontal
        .iter()
        .map(|bounds| bounds.y0.round() as i32)
        .collect::<Vec<_>>();

    xs.sort();
    xs.dedup();
    ys.sort();
    ys.dedup();
    let mut framed_columns = false;
    if xs.len() == 2
        && let Some((columns, extent)) = shorter_column_rules(&vertical, &xs, max_vertical_len)
    {
        framed_columns = true;
        xs.extend(columns);
        xs.sort();
        xs.dedup();
        // 列の縦罫線の端までを行にする（注記の欄は表の外に残す）。
        ys = partially_ruled_amount_table::with_frame_ends(&ys, &[extent]);
    }

    let mut unruled_labels =
        partially_ruled_amount_table::matches_frame(&xs, &ys, &vertical, &horizontal);
    if unruled_labels {
        ys = partially_ruled_amount_table::with_frame_ends(&ys, &vertical);
    }
    if !unruled_labels
        && let Some((framed_xs, framed_ys)) =
            partially_ruled_amount_table::framed_amount_grid(&vertical, &horizontal)
    {
        (xs, ys) = (framed_xs, framed_ys);
        unruled_labels = true;
    }
    if horizontal_only {
        xs = horizontal_rule_table::columns(parsed, page, &full_horizontal, &ys)?;
    } else if xs.len() < 2
        && let Some(augmented_xs) =
            synthesize_xs_from_text_columns_and_graphics(table_text, page, &page_graphics)
    {
        xs = augmented_xs;
    }
    // 前のページから続く表の、ページの頭で切れた本体（下端の行罫線だけを持つ）。
    let cut_top = parsed
        .pages
        .get(page)
        // 縦書きのページの段は、回したあとの別の仕組みで組む。
        .filter(|page| !vertical_pages::is_vertical(page))
        .map(display_page_size)
        .and_then(|size| page_cut_table_top(&xs, &ys, &vertical, &horizontal, size));
    // 備考の行を持つ広い表のうち、本文が列の幅いっぱいに流れる対照表（官報 0305）は、行を
    // 文の行ごとに切ると読めなくなるため表にしない。図を入れた子表を持つ対照表（官報 1112）は、
    // 左右の表と図を並べる別の組み方に任せる。一つの欄に子表が上下に二つ重なる対照表（官報
    // 1059）は、子表の間の見出しの位置を保てないため表にしない。
    let cut_top = cut_top.filter(|&top| {
        ys.len() == 1
            || !(prose_columns(parsed, page, &xs, ys[0] as f32, top as f32)
                || holds_figures(parsed, page, &xs, ys[0] as f32, top as f32)
                || stacks_inner_tables(parsed, page, &xs, ys[0] as f32, top as f32))
    });
    if let Some(top) = cut_top {
        ys.push(top);
    }
    // 前のページから続き、次のページへも続く表の、ページの上下で切れた本体（行罫線は中の 1 本だけ）。
    let cut_both = cut_top
        .is_none()
        .then(|| {
            parsed
                .pages
                .get(page)
                .filter(|page| !vertical_pages::is_vertical(page))
                .map(display_page_size)
                .and_then(|size| page_cut_table_both_ends(&xs, &ys, &vertical, &horizontal, size))
        })
        .flatten();
    if let Some((bottom, top)) = cut_both {
        // 二重線の中の罫線は 1 本の行の境にする。
        ys.truncate(1);
        ys[0] = ys[0].max(*ys.last().unwrap_or(&ys[0]));
        ys.insert(0, bottom);
        ys.push(top);
    }
    let open_edge_rows =
        graphic_table_outer_edges::open_horizontal_rows(&xs, &ys, &vertical, &horizontal);
    if let Some(rows) = open_edge_rows {
        ys = rows.into();
    } else if ys.len() < 2
        && let Some(augmented_ys) =
            synthesize_ys_from_text_rows_and_graphics(table_text, page, &page_graphics)
    {
        ys = augmented_ys;
    }
    xs = graphic_table_outer_edges::augment(&xs, &ys, &vertical, &horizontal);
    xs = augment_xs_from_partial_verticals(&xs, &ys, &vertical);
    let augmented_ys = augment_ys_from_partial_horizontals(&xs, &ys, &horizontal);
    if horizontal_only && augmented_ys != ys {
        return None;
    }
    ys = augmented_ys;
    let side_framed_top = side_framed_table_top(&xs, &ys, &vertical, &horizontal);
    if let Some(top) = side_framed_top {
        ys.push(top);
    }
    let cut_bottom = (side_framed_top.is_none() && open_edge_rows.is_none())
        .then(|| page_cut_table_bottom(&xs, &ys, &vertical, &horizontal))
        .flatten();
    if let Some(bottom) = cut_bottom {
        // 切れた下端の直前の行は、字形が罫線の端より下へ出ることがあるので、表の中の字の
        // 下端まで表を伸ばす。
        let (left, right) = (xs[0] as f32, xs[xs.len() - 1] as f32);
        let lowest = table_text
            .nonempty_texts(page)
            .filter_map(|text| {
                let bounds = normalized_bounds(text.bounds);
                let x = (bounds.x0 + bounds.x1) / 2.0;
                let y = (bounds.y0 + bounds.y1) / 2.0;
                (x > left && x < right && y > bottom as f32 && y < ys[0] as f32)
                    .then(|| bounds.y0.min(bounds.y1 - text.font_size))
            })
            .fold(bottom as f32, f32::min);
        ys.insert(0, lowest.floor() as i32);
    }
    let has_side_framed_rows = open_edge_rows.is_some()
        || side_framed_top.is_some()
        || cut_bottom.is_some()
        || cut_top.is_some()
        || cut_both.is_some();
    let mut text_augmented_columns = false;
    if !horizontal_only
        && !unruled_labels
        && xs.len() >= 2
        && ys.len() >= 2
        && !has_side_framed_rows
        // 内側罫線が全行を分ける完成グリッドや、横に結合した行（備考の行など）のほかは内側罫線で
        // 分かれるグリッドは、セル内の折返しアンカーで置き換えない。
        && !(xs.len() > 2
            && (has_grid_lines(page_graphics, &xs, &ys)
                || has_relaxed_span_grid_lines(page_graphics, &xs, &ys)))
        && let Some(augmented_xs) = augment_xs_from_text_columns(table_text, page, &xs, &ys)
    {
        text_augmented_columns = augmented_xs != xs;
        xs = augmented_xs;
    }
    let open_side_grid =
        open_side_table_grid::detect(&xs, &ys, &horizontal, &vertical, table_text, page);
    let open_side_rows = open_side_grid.is_some();
    let stepped_grid = stepped_table_grid::detect(&horizontal, &vertical);
    let stepped = stepped_grid.is_some();
    if let Some((cols, rows)) = stepped_grid {
        xs = cols;
        ys = rows;
        text_augmented_columns = false;
    } else if let Some(grid) = open_side_grid {
        xs = grid.xs;
        ys = grid.ys;
        text_augmented_columns = false;
    }
    if xs.len() < 2
        || ys.len() < 2
        || (!open_side_rows
            && !stepped
            && !unruled_labels
            && !framed_columns
            && (graphic_table_free_ends::has_unanchored_column(&xs, &ys, &vertical, &horizontal)
                || (!horizontal_only
                    && !has_grid_lines(&page_graphics, &xs, &ys)
                    && !has_partial_grid_lines(&page_graphics, &xs, &ys)
                    && !has_span_grid_lines(&page_graphics, &xs, &ys)
                    && !has_relaxed_span_grid_lines(&page_graphics, &xs, &ys)
                    && !has_borderless_grid_lines(&page_graphics, &xs, &ys)
                    && !has_side_framed_rows)))
    {
        return None;
    }

    // 確かめた格子に、切り取った縦罫線の先の行を足す（罫線の無い行で格子の判定を外さない）。
    if !horizontal_only && !stepped && xs.len() >= 3 {
        ys = rows_past_open_ends(&xs, &ys, &vertical, table_text, page);
        xs = columns_past_open_sides(&xs, &ys, &horizontal, table_text, page);
        xs = without_empty_frame_gaps(&xs, &ys, table_text, page);
    } else if !horizontal_only && !stepped {
        // 内側の縦罫線の無い一列の表も、罫線の無い外側の見出しの欄を持つことがある（官報 0463）。
        xs = columns_past_open_sides(&xs, &ys, &horizontal, table_text, page);
    }
    let rows = ys.len() - 1;
    let cols = xs.len() - 1;
    let mut cells = vec![vec![String::new(); cols]; rows];
    let mut cell_source_texts = vec![vec![Vec::new(); cols]; rows];
    let mut cell_underlines = vec![vec![None; cols]; rows];
    let mut cell_text_bounds = vec![vec![None::<ParsedBounds>; cols]; rows];
    let mut assigned_font_names = Vec::new();
    let mut assigned_font_sizes = Vec::new();
    let underline_graphics = table_rules.for_underlines(page_graphics);
    // 列の境界をまたいで字間を空けた見出しは、1 つのセルにまとめる。
    let spaced = spaced_labels::columns(table_text.nonempty_texts(page), &xs, &ys, page_graphics);
    // 縦罫線の通らない境界を字の行がまたぐ行では、またがれた列を一つの列にする。
    let crossed = crossed_boundaries::CrossedBoundaries::new(
        table_text.nonempty_texts(page),
        &xs,
        &ys,
        page_graphics,
    );
    let page_texts = table_text.nonempty_texts(page).collect::<Vec<_>>();
    for &text in &page_texts {
        let center_x = (text.bounds.x0 + text.bounds.x1) / 2.0;
        let center_y = (text.bounds.y0 + text.bounds.y1) / 2.0;
        let Some(row) = row_index_for_y(center_y, &ys) else {
            continue;
        };
        let Some(col) = spaced
            .get(&std::ptr::from_ref(text))
            .copied()
            .or_else(|| column_index_for_x(center_x, &xs))
            .map(|col| {
                // 結合を表のセルに反映できる格子だけで、またがれた列を寄せる。
                if horizontal_only || text_augmented_columns {
                    col
                } else {
                    crossed.column(row, col)
                }
            })
        else {
            continue;
        };
        if stepped && row + col + 1 < cols {
            // 罫線で囲まれていない階段の外に本文がある場合は、表へ取り込まない。
            return None;
        }
        let source_texts = &mut cell_source_texts[row][col];
        if source_texts.last().is_some_and(|previous| {
            table_monospace_spacing::between(previous, text)
                == Some(table_monospace_spacing::Spacing::Adjacent)
        }) {
            cells[row][col].push_str(&text.text);
        } else {
            append_cell_fragment(&mut cells[row][col], text.text.trim());
        }
        source_texts.push(text.clone());
        let line =
            text.underline.or(
                parsed_text_has_underline(text, &underline_graphics, &page_texts)
                    .then_some(TextUnderline::Single),
            );
        cell_underlines[row][col] = cell_underlines[row][col].max(line);
        let bounds = normalized_bounds(text.bounds);
        cell_text_bounds[row][col] = Some(match cell_text_bounds[row][col] {
            Some(existing) => ParsedBounds {
                x0: existing.x0.min(bounds.x0),
                y0: existing.y0.min(bounds.y0),
                x1: existing.x1.max(bounds.x1),
                y1: existing.y1.max(bounds.y1),
            },
            None => bounds,
        });
        if let Some(font_name) = text.font_name.as_deref() {
            assigned_font_names.push(font_name.to_string());
        }
        assigned_font_sizes.push(text.font_size);
    }
    if unruled_labels && !partially_ruled_amount_table::has_paired_rows(&cells, &cell_text_bounds) {
        return None;
    }
    let cell_alignments = cell_text_bounds
        .iter()
        .map(|row| {
            row.iter()
                .enumerate()
                .map(|(col, bounds)| {
                    if rows != 1 || cols != 1 {
                        return ParagraphAlignment::Left;
                    }
                    let Some(bounds) = bounds else {
                        return ParagraphAlignment::Left;
                    };
                    let cell_left = xs[col] as f32;
                    let cell_width = (xs[col + 1] - xs[col]) as f32;
                    infer_paragraph_alignment(
                        bounds.x0 - cell_left,
                        bounds.x1 - cell_left,
                        cell_width,
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    // 行は既に正規PDF座標の上から下へ割り当て済みであり、paint順や数値で反転しない。
    let modeled_grid = (!text_augmented_columns)
        .then(|| {
            graphic_table_cells::model(
                &table_rules.for_borders(page_graphics),
                &xs,
                &ys,
                &cells,
                &cell_underlines,
                graphic_table_cells::Options {
                    allow_horizontal_merges: !horizontal_only,
                    unruled_labels,
                    open_side_rows,
                    doubles: &table_rules.doubles,
                    text_bounds: &cell_text_bounds,
                },
            )
        })
        .flatten();
    let plain_source_grid = !horizontal_only && !text_augmented_columns && modeled_grid.is_none();
    let docx_table = modeled_grid.filter(|model| model_preserves_grid_cell_texts(model, &cells));
    let table = if let Some(model) = docx_table.as_ref() {
        OcrTable::with_spans(cells, ocr_spans_from_docx_table_model(model, rows, cols))
    } else {
        OcrTable::new(cells)
    };
    let physical_grid = (!horizontal_only && !text_augmented_columns)
        .then(|| {
            let rules = table_rules.for_measuring(&parsed.graphics);
            fractional_table_rules::physical_grid(&rules, &xs, &ys, Some(page))
        })
        .flatten();
    // ページの下端で切れた表は、下端のほかの境界を原本の罫線で測る。縦書きのページの段の下端で
    // 切れた表は対象外（行が伸びて段からあふれる。官報 1241）。
    let source_row_heights_twips = if cut_bottom.is_some()
        && !horizontal_only
        && !parsed
            .pages
            .iter()
            .any(|source| source.page_number == page && vertical_pages::is_vertical(source))
    {
        open_bottom_rows::heights(&parsed.graphics, &xs, &ys, Some(page))
    } else {
        physical_grid
            .as_ref()
            .filter(|_| !has_side_framed_rows)
            .and_then(|grid| grid.heights(0.0))
    };
    let mut geometry = physical_grid.filter(|grid| grid.differs_from_projection(&xs, &ys));
    let model = docx_table
        .clone()
        .unwrap_or_else(|| docx_table_model_from_ocr_table(&table));
    let mut native_cells = native_table_text::cells_with_geometry(
        table_text,
        table_rules,
        &xs,
        &ys,
        &cell_source_texts,
        &model,
        geometry.as_ref(),
    );
    if geometry.is_some() && !native_table_text::fractional_geometry_is_safe(&native_cells, &model)
    {
        geometry = None;
        native_cells = native_table_text::cells_with_geometry(
            table_text,
            table_rules,
            &xs,
            &ys,
            &cell_source_texts,
            &model,
            None,
        );
    }
    let font_name = common_usable_pdf_font_name(assigned_font_names.iter().map(String::as_str));
    let embedded_font = font_name.as_deref().and_then(|name| {
        parsed
            .embedded_fonts
            .iter()
            .find(|font| font.font_name == name)
    });
    let font_embedded = embedded_font.is_some();
    let embedded_face = embedded_font.and_then(|font| embedded_face::Face::read(&font.bytes));
    let mut positioned = PositionedTable {
        page,
        bounds: ParsedBounds {
            x0: *xs.first().expect("xs is not empty") as f32,
            y0: *ys.first().expect("ys is not empty") as f32,
            x1: *xs.last().expect("xs is not empty") as f32,
            y1: *ys.last().expect("ys is not empty") as f32,
        },
        stroke_width: table_rule_stroke_width(&page_graphics, &xs, &ys),
        font_name,
        font_embedded,
        embedded_face,
        font_size: common_usable_pdf_font_size(assigned_font_sizes),
        column_widths_twips: geometry
            .as_ref()
            .map(|g| g.widths())
            .unwrap_or_else(|| table_column_widths_twips(&xs)),
        row_heights_twips: geometry
            .as_ref()
            .and_then(|g| {
                g.heights(thin_table_rule_height_adjustment(table_rule_stroke_width(
                    page_graphics,
                    &xs,
                    &ys,
                )))
            })
            .unwrap_or_else(|| {
                native_table_rows::heights(
                    &ys,
                    thin_table_rule_height_adjustment(table_rule_stroke_width(
                        page_graphics,
                        &xs,
                        &ys,
                    )),
                )
            }),
        source_rule_grid: geometry,
        legacy_source_grid_row_heights: None,
        source_row_heights_twips,
        table,
        cell_underlines,
        cell_alignments,
        plain_source_grid,
        // 上端が開いた一行の本文帯は、セルの折り返しを固定高で切らない。
        row_heights_are_minimums: open_side_rows || (cut_top.is_some() && rows == 1),
        docx_table,
        native_cells,
        source_cell_runs: Vec::new(),
        nested_tables: Vec::new(),
        tier_cut_edges: [None; 2],
        vertical_notice: None,
    };
    verified_source_grid_heights::apply(&mut positioned, page_graphics, &xs, &ys);
    (!horizontal_only && !open_side_rows && !stepped
        || (positioned.docx_table.is_some() && text_grid_ownership::preserves(parsed, &positioned)))
    .then_some(positioned)
}

/// 欠けた縦罫線を結合として扱ってよいか判定する。
fn should_merge_across_missing_vertical_boundary(row: &[String], col: usize, span: usize) -> bool {
    let current_has_text = row[col..col + span]
        .iter()
        .any(|cell| !cell.trim().is_empty());
    let next_has_text = row
        .get(col + span)
        .is_some_and(|cell| !cell.trim().is_empty());
    !(current_has_text && next_has_text)
}

/// 罫線の欠損から横結合を反映した DOCX 表モデルを作る。
#[cfg(test)]
fn docx_table_model_from_grid(
    graphics: &[ParsedGraphicElement],
    xs: &[i32],
    ys: &[i32],
    cells: &[Vec<String>],
    cell_underlines: &[Vec<Option<TextUnderline>>],
) -> Option<DocxTableModel> {
    graphic_table_cells::model(
        graphics,
        xs,
        ys,
        cells,
        cell_underlines,
        graphic_table_cells::Options {
            allow_horizontal_merges: true,
            unruled_labels: false,
            open_side_rows: false,
            doubles: &double_table_rules::DoubleRules::default(),
            text_bounds: &[],
        },
    )
}

/// PDF の列境界を DOCX cell width（twips）へ変換する。
fn table_column_widths_twips(xs: &[i32]) -> Vec<usize> {
    xs.windows(2)
        .filter_map(|pair| pdf_points_to_twips((pair[1] - pair[0]).abs() as f32))
        .collect()
}

/// 推定表を構成する罫線から代表 stroke width を返す。
fn table_rule_stroke_width(page_graphics: &[ParsedGraphicElement], xs: &[i32], ys: &[i32]) -> f32 {
    page_graphics
        .iter()
        .filter(|graphic| {
            let b = normalized_bounds(graphic.bounds);
            let x0 = b.x0.round() as i32;
            let x1 = b.x1.round() as i32;
            let y0 = b.y0.round() as i32;
            let y1 = b.y1.round() as i32;
            (ys.contains(&y0)
                && xs.first().is_some_and(|min_x| x0 <= *min_x + 1)
                && xs.last().is_some_and(|max_x| x1 >= *max_x - 1))
                || (xs.contains(&x0)
                    && ys.first().is_some_and(|min_y| y0 <= *min_y + 1)
                    && ys.last().is_some_and(|max_y| y1 >= *max_y - 1))
        })
        .map(|graphic| graphic.stroke_width)
        .filter(|width| width.is_finite() && *width > 0.0)
        .fold(0.0f32, f32::max)
}

/// 同一セルに分割抽出された文字片を自然な区切りで追加する。
fn append_cell_fragment(cell: &mut String, fragment: &str) {
    if fragment.is_empty() {
        return;
    }
    if !cell.is_empty() && needs_space_between_fragments(cell, fragment) {
        cell.push(' ');
    }
    cell.push_str(fragment);
}

/// 横の線を下線にできる 1 行の字の高さの上限（字の大きさに対する比）。これより高い字片は
/// 縦組みの列か複数行で、その下を通る横の線は下線ではない（官報 0038 の欄の名前の下の区切り線）。
const ONE_LINE_MAX_HEIGHT_EM: f32 = 1.5;

/// 下線とみなす線が字の下端から下がる距離の上限（字の高さに対する比）。分子と分母の間の線は
/// 0.4 倍まで下がる（官報 0306）。半分ほど下がった線は行の間の罫線で、柱の下の線（官報 0020）・
/// 表の上の辺（官報 1074）・枠の中の区切り線（官報 1265 の署名の下）がこれに当たる。
const UNDERLINE_MAX_DROP: f32 = 0.45;

/// PDF text の直下にある短い水平線を文字下線として扱う。縦の線と接する表・枠の罫線と、
/// 字を上下から挟む帯の線は除く。`page_texts` は帯が挟む字と続く行の下線を調べるための、ページの文字片。
fn parsed_text_has_underline(
    text: &ParsedTextElement,
    graphics: &[ParsedGraphicElement],
    page_texts: &[&ParsedTextElement],
) -> bool {
    let text_bounds = normalized_bounds(text.bounds);
    if (text_bounds.y1 - text_bounds.y0).abs() > text.font_size.max(1.0) * ONE_LINE_MAX_HEIGHT_EM {
        return false;
    }
    let text_width = (text_bounds.x1 - text_bounds.x0).abs().max(1.0);
    let text_height = (text_bounds.y1 - text_bounds.y0)
        .abs()
        .max(text.font_size.max(1.0));
    let x_tolerance = text_height * 0.6;
    let min_y = text_bounds.y0 - text_height * UNDERLINE_MAX_DROP;
    let max_y = text_bounds.y0 + text_height * 0.35;
    graphics.iter().any(|graphic| {
        if graphic.page != text.page {
            return false;
        }
        let bounds = normalized_bounds(graphic.bounds);
        if !is_horizontal_line(&bounds) {
            return false;
        }
        let line_width = bounds.x1 - bounds.x0;
        if line_width < text_width * 0.35 || line_width > (text_width * 8.0).max(180.0) {
            return false;
        }
        let line_y = bounds.y0;
        let text_center_x = (text_bounds.x0 + text_bounds.x1) / 2.0;
        line_y >= min_y
            && line_y <= max_y
            && text_center_x >= bounds.x0 - x_tolerance
            && text_center_x <= bounds.x1 + x_tolerance
            && lies_under(&bounds, &text_bounds)
            && !joined_rules::is_joined(&bounds, text.page, graphics)
            && !ruled_bands::is_band_bottom(&bounds, text, graphics, page_texts)
            && !ruled_bands::is_band_top(&bounds, text, graphics, page_texts)
    })
}

/// 下線とみなす線が字と横に重なる長さの下限（線と字の短い方の長さに対する比）。
const UNDERLINE_MIN_OVERLAP: f32 = 0.5;

/// 横の線 `rule` が字 `text` の下にあるか（横に重なるか）。字の隣の外字を細い線で描いた字形の
/// 画（官報 0019・0409）は字の横にあり、字の下に無い。
fn lies_under(rule: &ParsedBounds, text: &ParsedBounds) -> bool {
    let overlap = rule.x1.min(text.x1) - rule.x0.max(text.x0);
    let shorter = (rule.x1 - rule.x0).min(text.x1 - text.x0);
    overlap > 0.0 && overlap >= shorter * UNDERLINE_MIN_OVERLAP
}

/// 2 つの text fragment の間に空白を補うべきか判定する。
fn needs_space_between_fragments(left: &str, right: &str) -> bool {
    let Some(left) = left.chars().last() else {
        return false;
    };
    let Some(right) = right.chars().next() else {
        return false;
    };
    left.is_ascii_alphanumeric() && right.is_ascii_alphanumeric()
}

/// 結合後の矩形所有ごとに原本の文字を照合し、欠落・複製・別セルへの移動を拒否する。
fn model_preserves_grid_cell_texts(model: &DocxTableModel, cells: &[Vec<String>]) -> bool {
    graphic_table_ownership::preserves(model, cells)
}

/// 内部 DOCX 表モデルの結合情報を公開 `OcrTable` の矩形 span grid へ変換する。
fn ocr_spans_from_docx_table_model(
    model: &DocxTableModel,
    rows_len: usize,
    cols_len: usize,
) -> Vec<Vec<OcrCellSpan>> {
    let mut spans = vec![vec![OcrCellSpan::single(); cols_len]; rows_len];
    let mut covered = vec![vec![false; cols_len]; rows_len];
    for (row_index, row) in model.rows.iter().enumerate().take(rows_len) {
        let mut col = 0usize;
        for cell in row {
            if col >= cols_len {
                break;
            }
            let col_span = cell.grid_span.max(1).min(cols_len - col);
            if !matches!(cell.vertical_merge, Some(DocxVerticalMerge::Continue)) {
                let row_span = vertical_merge_row_span(model, row_index, col, rows_len);
                let range_is_uncovered = !covered[row_index][col..col.saturating_add(col_span)]
                    .iter()
                    .any(|covered| *covered);
                if range_is_uncovered {
                    spans[row_index][col] = OcrCellSpan::new(row_span, col_span);
                    for covered_row in covered
                        .iter_mut()
                        .skip(row_index)
                        .take(row_span.min(rows_len - row_index))
                    {
                        for covered_cell in covered_row.iter_mut().skip(col).take(col_span) {
                            *covered_cell = true;
                        }
                    }
                }
            }
            col += col_span;
        }
    }
    spans
}

/// `w:vMerge restart` の開始セルから継続行数を数える。
fn vertical_merge_row_span(
    model: &DocxTableModel,
    row_index: usize,
    col: usize,
    rows_len: usize,
) -> usize {
    let mut row_span = 1usize;
    for next_row in (row_index + 1)..rows_len {
        let Some(cell) = docx_model_cell_at_column(model, next_row, col) else {
            break;
        };
        if matches!(cell.vertical_merge, Some(DocxVerticalMerge::Continue)) {
            row_span += 1;
        } else {
            break;
        }
    }
    row_span
}

/// compact な DOCX 表モデルから grid column 位置のセルを探す。
fn docx_model_cell_at_column(
    model: &DocxTableModel,
    row_index: usize,
    target_col: usize,
) -> Option<&DocxTableCellModel> {
    let row = model.rows.get(row_index)?;
    let mut col = 0usize;
    for cell in row {
        let span = cell.grid_span.max(1);
        if target_col >= col && target_col < col + span {
            return Some(cell);
        }
        col += span;
    }
    None
}

/// 外枠が欠けた表の column 境界を text cluster と部分罫線から合成する。
fn synthesize_xs_from_text_columns_and_graphics(
    table_text: &native_table_text::TableTextSource<'_>,
    page: usize,
    graphics: &[ParsedGraphicElement],
) -> Option<Vec<i32>> {
    let mut centers = table_text
        .nonempty_texts(page)
        .map(|text| (text.bounds.x0 + text.bounds.x1) / 2.0)
        .collect::<Vec<_>>();
    if centers.len() < 4 {
        return None;
    }
    centers.sort_by(f32::total_cmp);
    let anchors = clustered_axis_anchors(&centers, 18.0, 2);
    if anchors.len() < 2 || anchors.len() > 6 {
        return None;
    }
    let (min_graphic_x, max_graphic_x) = graphics
        .iter()
        .map(|graphic| normalized_bounds(graphic.bounds))
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(min_x, max_x), b| {
            (min_x.min(b.x0), max_x.max(b.x1))
        });
    if !min_graphic_x.is_finite() || !max_graphic_x.is_finite() {
        return None;
    }
    let mut xs = Vec::with_capacity(anchors.len() + 1);
    xs.push(min_graphic_x.round() as i32);
    for pair in anchors.windows(2) {
        xs.push(((pair[0] + pair[1]) / 2.0).round() as i32);
    }
    xs.push(max_graphic_x.round() as i32);
    xs.sort();
    xs.dedup();
    (xs.len() >= 3).then_some(xs)
}

/// 外枠が欠けた表の row 境界を text cluster と部分罫線から合成する。
fn synthesize_ys_from_text_rows_and_graphics(
    table_text: &native_table_text::TableTextSource<'_>,
    page: usize,
    graphics: &[ParsedGraphicElement],
) -> Option<Vec<i32>> {
    let mut centers = table_text
        .nonempty_texts(page)
        .map(|text| (text.bounds.y0 + text.bounds.y1) / 2.0)
        .collect::<Vec<_>>();
    if centers.len() < 4 {
        return None;
    }
    centers.sort_by(f32::total_cmp);
    let anchors = clustered_axis_anchors(&centers, 8.0, 2);
    if anchors.len() < 2 || anchors.len() > 20 {
        return None;
    }
    let (min_graphic_y, max_graphic_y) = graphics
        .iter()
        .map(|graphic| normalized_bounds(graphic.bounds))
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(min_y, max_y), b| {
            (min_y.min(b.y0), max_y.max(b.y1))
        });
    if !min_graphic_y.is_finite() || !max_graphic_y.is_finite() {
        return None;
    }
    let mut ys = Vec::with_capacity(anchors.len() + 1);
    ys.push(min_graphic_y.round() as i32);
    for pair in anchors.windows(2) {
        ys.push(((pair[0] + pair[1]) / 2.0).round() as i32);
    }
    ys.push(max_graphic_y.round() as i32);
    ys.sort();
    ys.dedup();
    (ys.len() >= 3).then_some(ys)
}

/// 近接する軸座標をクラスタ化して代表アンカーを返す。
fn clustered_axis_anchors(values: &[f32], tolerance: f32, min_cluster_size: usize) -> Vec<f32> {
    let mut clusters: Vec<Vec<f32>> = Vec::new();
    for value in values {
        if let Some(cluster) = clusters
            .iter_mut()
            .find(|cluster| (cluster[0] - *value).abs() <= tolerance)
        {
            cluster.push(*value);
        } else {
            clusters.push(vec![*value]);
        }
    }
    clusters
        .iter()
        .filter(|cluster| cluster.len() >= min_cluster_size)
        .map(|cluster| cluster.iter().sum::<f32>() / cluster.len() as f32)
        .collect()
}

/// 部分的な横罫線を row 境界候補へ補完する。
fn augment_ys_from_partial_horizontals(
    xs: &[i32],
    ys: &[i32],
    horizontal: &[ParsedBounds],
) -> Vec<i32> {
    let mut augmented = ys.to_vec();
    let Some(&min_y) = ys.first() else {
        return augmented;
    };
    let Some(&max_y) = ys.last() else {
        return augmented;
    };
    for bounds in horizontal {
        let y = bounds.y0.round() as i32;
        if y <= min_y + 1 || y >= max_y - 1 {
            continue;
        }
        if xs.windows(2).any(|band| {
            bounds.x0.round() as i32 <= band[0] + 1 && bounds.x1.round() as i32 >= band[1] - 1
        }) {
            augmented.push(y);
        }
    }
    augmented.sort();
    augmented.dedup();
    augmented
}

/// ページの下端で切れた表（次のページへ続く新旧対照表など）の下端を返す。
///
/// 上端と各行の罫線は全幅にあり、すべての列の縦罫線が最下行の罫線より下の同じ高さまで
/// 伸びて、そこに行罫線が無いときは、縦罫線の下端を表の下端とする（罫線は足さない）。
fn page_cut_table_bottom(
    xs: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
    horizontal: &[ParsedBounds],
) -> Option<i32> {
    if xs.len() < 3 || ys.len() < 2 {
        return None;
    }
    let left = *xs.first()? as f32;
    let right = *xs.last()? as f32;
    let lowest_row = *ys.first()? as f32;
    let top = *ys.last()? as f32;
    let tolerance = TABLE_RULE_JOIN_TOLERANCE_PT as f32;
    let full_width = |y: f32| {
        horizontal.iter().any(|line| {
            (line.y0 - y).abs() <= 1.
                && (line.x0 - left).abs() <= tolerance
                && (line.x1 - right).abs() <= tolerance
        })
    };
    if !ys.iter().all(|&y| full_width(y as f32)) {
        return None;
    }
    // 各列の縦罫線の、上端から最下行の罫線より下へ伸びる下端。
    let bottoms = xs
        .iter()
        .map(|&x| {
            vertical
                .iter()
                .filter(|line| {
                    (line.x0 - x as f32).abs() <= 1.
                        && (line.y1 - top).abs() <= tolerance
                        && line.y0 < lowest_row - tolerance
                })
                .map(|line| line.y0)
                .reduce(f32::min)
        })
        .collect::<Option<Vec<_>>>()?;
    let bottom = bottoms.iter().copied().fold(f32::INFINITY, f32::min);
    (bottoms.iter().all(|y| (y - bottom).abs() <= 1.) && !full_width(bottom))
        .then_some(bottom.round() as i32)
}

/// 前後のページへ続く表の、ページの上下で切れた本体の下端と上端を返す。行罫線は表の幅いっぱいの
/// 中の 1 本だけで、どの列の縦罫線も（継ぎ目で途切れても）同じ下端から同じ上端まで、その罫線の
/// 上下へ続き、上端と下端に行罫線が無い表（官報 1309 の新旧対照表の続き）。
fn page_cut_table_both_ends(
    xs: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
    horizontal: &[ParsedBounds],
    (_, page_height): (f32, f32),
) -> Option<(i32, i32)> {
    // 中の罫線は二重線（数 pt 離れた 2 本）のこともある。
    let middle = match ys {
        [middle] => *middle,
        [low, high] if high - low <= 3 => *high,
        _ => return None,
    };
    if xs.len() < 3 {
        return None;
    }
    let middle = middle as f32;
    let (left, right) = (*xs.first()? as f32, *xs.last()? as f32);
    let tolerance = TABLE_RULE_JOIN_TOLERANCE_PT as f32;
    let full_width = |y: f32| {
        horizontal.iter().any(|line| {
            (line.y0 - y).abs() <= 1.
                && (line.x0 - left).abs() <= tolerance
                && (line.x1 - right).abs() <= tolerance
        })
    };
    if !full_width(middle) {
        return None;
    }
    // 各列の縦罫線をつないだ、中の罫線をまたぐ範囲。
    let spans = xs
        .iter()
        .map(|&x| {
            let mut segments = vertical
                .iter()
                .filter(|line| (line.x0 - x as f32).abs() <= 1.)
                .map(|line| (line.y0, line.y1))
                .collect::<Vec<_>>();
            segments.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut joined: Vec<(f32, f32)> = Vec::new();
            for (y0, y1) in segments {
                match joined.last_mut() {
                    Some(last) if y0 <= last.1 + tolerance => last.1 = last.1.max(y1),
                    _ => joined.push((y0, y1)),
                }
            }
            joined
                .into_iter()
                .find(|&(y0, y1)| y0 < middle - tolerance && y1 > middle + tolerance)
        })
        .collect::<Option<Vec<_>>>()?;
    let bottom = spans.iter().map(|s| s.0).fold(f32::NEG_INFINITY, f32::max);
    let top = spans.iter().map(|s| s.1).fold(f32::INFINITY, f32::min);
    let same = spans
        .iter()
        .all(|s| (s.0 - bottom).abs() <= 1. && (s.1 - top).abs() <= 1.);
    // 数行分より低い切れ端や、用紙の端まで引いた線は扱わない。
    let min_height = 30.0;
    (same
        && middle - bottom >= min_height
        && top - middle >= min_height
        && top < page_height - 10.0
        && bottom > 10.0
        && !full_width(bottom)
        && !full_width(top))
    .then_some((bottom.round() as i32, top.round() as i32))
}

/// 回転を当てたあとのページの幅と高さ（本文の座標はこの向きで持つ）。
fn display_page_size(page: &ParsedPage) -> (f32, f32) {
    if page.rotation.rem_euclid(180) == 90 {
        (page.height, page.width)
    } else {
        (page.width, page.height)
    }
}

/// 表の列の中の縦罫線（子表の罫線）が、同じ横位置で途切れて上下に二つ以上並ぶか。
fn stacks_inner_tables(
    parsed: &ParsedDocument,
    page: usize,
    xs: &[i32],
    bottom: f32,
    top: f32,
) -> bool {
    let (Some(&left), Some(&right)) = (xs.first(), xs.last()) else {
        return false;
    };
    let mut segments = BTreeMap::<i32, Vec<(f32, f32)>>::new();
    for graphic in parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
    {
        let b = normalized_bounds(graphic.bounds);
        if (b.x1 - b.x0).abs() > 0.5
            || b.x0 <= left as f32 + 1.
            || b.x0 >= right as f32 - 1.
            || xs.iter().any(|&x| (b.x0 - x as f32).abs() <= 1.)
            || b.y0 < bottom - 1.
            || b.y1 > top + 1.
        {
            continue;
        }
        segments
            .entry(b.x0.round() as i32)
            .or_default()
            .push((b.y0, b.y1));
    }
    segments.values_mut().any(|spans| {
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut reach = f32::NEG_INFINITY;
        let mut runs = 0;
        for &(y0, y1) in spans.iter() {
            if y0 > reach + 5. {
                runs += 1;
            }
            reach = reach.max(y1);
        }
        runs >= 2
    })
}

/// 表の範囲の中に、範囲より小さい画像があるか。
fn holds_figures(parsed: &ParsedDocument, page: usize, xs: &[i32], bottom: f32, top: f32) -> bool {
    let (Some(&left), Some(&right)) = (xs.first(), xs.last()) else {
        return false;
    };
    parsed
        .image_elements
        .iter()
        .filter(|image| image.page == page)
        .map(|image| normalized_bounds(image.bounds))
        .any(|b| b.x0 >= left as f32 && b.x1 <= right as f32 && b.y0 >= bottom && b.y1 <= top)
}

/// 列の中の文の行の 4 分の 1 以上が、いちばん狭い列の幅いっぱいまで続くか。
fn prose_columns(parsed: &ParsedDocument, page: usize, xs: &[i32], bottom: f32, top: f32) -> bool {
    let (wide, lines) = full_width_lines(parsed, page, xs, bottom, top);
    lines > 0 && wide * 4 >= lines
}

/// 列の中の文の行のうち、いちばん狭い列の幅いっぱいまで続く行の数と、すべての行の数。
fn full_width_lines(
    parsed: &ParsedDocument,
    page: usize,
    xs: &[i32],
    bottom: f32,
    top: f32,
) -> (usize, usize) {
    let (Some(&left), Some(&right)) = (xs.first(), xs.last()) else {
        return (0, 0);
    };
    let narrow = xs.windows(2).map(|w| w[1] - w[0]).min().unwrap_or(0) as f32;
    let mut lines = BTreeMap::<(usize, i32), (f32, f32)>::new();
    for b in parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page)
        .map(|text| normalized_bounds(text.bounds))
        .filter(|b| b.y0 >= bottom && b.y1 <= top && b.x0 >= left as f32 && b.x1 <= right as f32)
    {
        let column = xs.iter().filter(|&&x| x as f32 <= b.x0).count();
        let line = lines
            .entry((column, b.y0.round() as i32))
            .or_insert((f32::MAX, f32::MIN));
        line.0 = line.0.min(b.x0);
        line.1 = line.1.max(b.x1);
    }
    let wide = lines
        .values()
        .filter(|(x0, x1)| x1 - x0 >= 0.85 * narrow)
        .count();
    (wide, lines.len())
}

/// 前のページから続く表の、ページの頭で切れた本体の上端を返す。行罫線は下端の 1 本だけで、
/// どの列の縦罫線も（継ぎ目で途切れても）その罫線から同じ高さまで続き、上端に行罫線が無い表。
fn page_cut_table_top(
    xs: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
    horizontal: &[ParsedBounds],
    (page_width, page_height): (f32, f32),
) -> Option<i32> {
    // 下端の行罫線のほか、表の下の備考の行を分ける行罫線を 1 本まで許す（官報 0558）。
    let (bottom, note) = match ys {
        [bottom] => (*bottom as f32, None),
        [bottom, note] => (*bottom as f32, Some(*note as f32)),
        _ => return None,
    };
    if xs.len() < 3 {
        return None;
    }
    let (left, right) = (*xs.first()? as f32, *xs.last()? as f32);
    // 段を分ける本文の枠（左右の段にまたがる幅のもの）は表ではない。ただし真ん中の縦罫線で
    // 同じ幅の 2 欄に分けた枠は、前のページから続く新旧対照表（官報 0142）なので表にする。
    let even_pair = matches!(xs, [_, middle, _]
        if ((*middle as f32 - left) - (right - *middle as f32)).abs() <= 2.0);
    if note.is_none() && right - left > 0.6 * page_width && !even_pair {
        return None;
    }
    let tolerance = TABLE_RULE_JOIN_TOLERANCE_PT as f32;
    let full_width = |y: f32| {
        horizontal.iter().any(|line| {
            (line.y0 - y).abs() <= 1.
                && (line.x0 - left).abs() <= tolerance
                && (line.x1 - right).abs() <= tolerance
        })
    };
    if !full_width(bottom) || note.is_some_and(|y| !full_width(y)) {
        return None;
    }
    // 各列の縦罫線を下端の罫線からつないで、届く高さを測る。
    let tops = xs
        .iter()
        .map(|&x| {
            let mut segments = vertical
                .iter()
                .filter(|line| (line.x0 - x as f32).abs() <= 1.)
                .map(|line| (line.y0, line.y1))
                .collect::<Vec<_>>();
            segments.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut reach = None::<f32>;
            for (y0, y1) in segments {
                match reach {
                    None if (y0 - bottom).abs() <= tolerance
                        || note.is_some_and(|note| (y0 - note).abs() <= tolerance) =>
                    {
                        reach = Some(y1)
                    }
                    Some(top) if y0 <= top + tolerance => reach = Some(top.max(y1)),
                    _ => {}
                }
            }
            reach
        })
        .collect::<Option<Vec<_>>>()?;
    let top = tops.iter().copied().fold(f32::INFINITY, f32::min);
    // 数行分より低い切れ端は表にしない。
    let min_height = 30.0;
    // 用紙の端まで引いた縦線は、ページの頭で切れた表ではない。
    let below_paper_edge = top < page_height - 10.0;
    (tops.iter().all(|y| (y - top).abs() <= 1.)
        && top - bottom >= min_height
        && below_paper_edge
        && !full_width(top))
    .then_some(top.round() as i32)
}

/// 左右の縦罫線が、幅の大半を覆う行罫線の上で同じ高さまで伸びる表の上端を返す。
fn side_framed_table_top(
    xs: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
    horizontal: &[ParsedBounds],
) -> Option<i32> {
    if xs.len() < 3 || ys.len() < 3 {
        return None;
    }
    let left = *xs.first()? as f32;
    let right = *xs.last()? as f32;
    let bottom = *ys.first()? as f32;
    let last_row = *ys.last()? as f32;
    let tolerance = TABLE_RULE_JOIN_TOLERANCE_PT as f32;
    let side_ends = |x: f32| {
        vertical.iter().filter_map(move |line| {
            ((line.x0 - x).abs() <= 1.
                && (line.y0 - bottom).abs() <= tolerance
                && line.y1.is_finite()
                && line.y1 > last_row + tolerance)
                .then_some(line.y1)
        })
    };
    let top = side_ends(left).find_map(|left_top| {
        side_ends(right)
            .find(|right_top| (left_top - right_top).abs() <= 1.)
            .map(|right_top| left_top.min(right_top))
    })?;

    let full_width = |y: f32| {
        horizontal.iter().any(|line| {
            (line.y0 - y).abs() <= 1.
                && (line.x0 - left).abs() <= tolerance
                && (line.x1 - right).abs() <= tolerance
        })
    };
    if !full_width(bottom) || full_width(last_row) {
        return None;
    }
    let rows_are_ruled = ys[1..].iter().all(|&y| {
        horizontal.iter().any(|line| {
            (line.y0 - y as f32).abs() <= 1.
                && line.x0 >= left - tolerance
                && (line.x1 - right).abs() <= tolerance
                && line.x1 - line.x0 >= (right - left) * 0.8
        })
    });
    rows_are_ruled.then_some(top.round() as i32)
}

/// 部分的な縦罫線を column 境界候補へ補完する。
fn augment_xs_from_partial_verticals(
    xs: &[i32],
    ys: &[i32],
    vertical: &[ParsedBounds],
) -> Vec<i32> {
    let mut augmented = xs.to_vec();
    let Some(&min_x) = xs.first() else {
        return augmented;
    };
    let Some(&max_x) = xs.last() else {
        return augmented;
    };
    for bounds in vertical {
        let x = bounds.x0.round() as i32;
        if x <= min_x + 1 || x >= max_x - 1 {
            continue;
        }
        if ys.windows(2).any(|band| {
            bounds.y0.round() as i32 <= band[0] + 1 && bounds.y1.round() as i32 >= band[1] - 1
        }) {
            augmented.push(x);
        }
    }
    augmented.sort();
    augmented.dedup();
    augmented
}

/// 指定 row band を縦罫線が分割しているか判定する。
fn has_vertical_boundary_in_band<'a>(
    graphics: impl IntoIterator<Item = &'a ParsedGraphicElement>,
    x: i32,
    bottom: i32,
    top: i32,
) -> bool {
    graphics.into_iter().any(|graphic| {
        #[cfg(test)]
        graphic_table_cells::BOUNDARY_RULE_VISITS.with(|visits| visits.set(visits.get() + 1));
        let b = normalized_bounds(graphic.bounds);
        is_vertical_line(&b)
            && (b.x0.round() as i32).abs_diff(x) <= 1
            && b.y0.round() as i32 <= bottom.saturating_add(TABLE_RULE_JOIN_TOLERANCE_PT)
            && b.y1.round() as i32 >= top.saturating_sub(TABLE_RULE_JOIN_TOLERANCE_PT)
    })
}

/// 指定 column band を横罫線が分割しているか判定する。
fn has_horizontal_boundary_in_column_band<'a>(
    graphics: impl IntoIterator<Item = &'a ParsedGraphicElement>,
    y: i32,
    left: i32,
    right: i32,
) -> bool {
    graphics.into_iter().any(|graphic| {
        #[cfg(test)]
        graphic_table_cells::BOUNDARY_RULE_VISITS.with(|visits| visits.set(visits.get() + 1));
        let b = normalized_bounds(graphic.bounds);
        is_horizontal_line(&b)
            && (b.y0.round() as i32).abs_diff(y) <= 1
            && b.x0.round() as i32 <= left.saturating_add(TABLE_RULE_JOIN_TOLERANCE_PT)
            && b.x1.round() as i32 >= right.saturating_sub(TABLE_RULE_JOIN_TOLERANCE_PT)
    })
}

/// 欠損した内側縦罫線を text column の中心から補完する。
fn augment_xs_from_text_columns(
    table_text: &native_table_text::TableTextSource<'_>,
    page: usize,
    xs: &[i32],
    ys: &[i32],
) -> Option<Vec<i32>> {
    let min_x = *xs.first()? as f32;
    let max_x = *xs.last()? as f32;
    let min_y = *ys.first()? as f32;
    let max_y = *ys.last()? as f32;
    let mut centers = table_text
        .nonempty_texts(page)
        .filter_map(|text| {
            let center_x = (text.bounds.x0 + text.bounds.x1) / 2.0;
            let center_y = (text.bounds.y0 + text.bounds.y1) / 2.0;
            (center_x >= min_x - 1.0
                && center_x <= max_x + 1.0
                && center_y >= min_y - 1.0
                && center_y <= max_y + 1.0)
                .then_some(center_x)
        })
        .collect::<Vec<_>>();
    if centers.len() < 4 {
        return None;
    }
    centers.sort_by(f32::total_cmp);
    let mut clusters: Vec<Vec<f32>> = Vec::new();
    for center in centers {
        if let Some(cluster) = clusters
            .iter_mut()
            .find(|cluster| (cluster[0] - center).abs() <= 18.0)
        {
            cluster.push(center);
        } else {
            clusters.push(vec![center]);
        }
    }
    let anchors = clusters
        .iter()
        .filter(|cluster| cluster.len() >= 2)
        .map(|cluster| cluster.iter().sum::<f32>() / cluster.len() as f32)
        .collect::<Vec<_>>();
    if anchors.len() < 2 || anchors.len() > 6 || anchors.len() + 1 <= xs.len() {
        return None;
    }
    if !text_columns_repeat_across_row_bands(table_text, page, &anchors, xs, ys) {
        return None;
    }
    let mut augmented = Vec::with_capacity(anchors.len() + 1);
    augmented.push(xs[0]);
    for pair in anchors.windows(2) {
        let boundary = (pair[0] + pair[1]) / 2.0;
        if text_column_crossings::separates_some_row(
            table_text.nonempty_texts(page),
            boundary,
            xs,
            ys,
        ) {
            augmented.push(boundary.round() as i32);
        }
    }
    augmented.push(*xs.last()?);
    augmented.sort();
    augmented.dedup();
    Some(augmented)
}

/// 推定した text column が各 row band で繰り返し現れるか判定する。
fn text_columns_repeat_across_row_bands(
    table_text: &native_table_text::TableTextSource<'_>,
    page: usize,
    anchors: &[f32],
    xs: &[i32],
    ys: &[i32],
) -> bool {
    let Some(&min_x) = xs.first() else {
        return false;
    };
    let Some(&max_x) = xs.last() else {
        return false;
    };
    let row_bands = ys.windows(2).collect::<Vec<_>>();
    if row_bands.len() < 2 {
        return false;
    }
    row_bands.iter().all(|band| {
        let bottom = band[0] as f32;
        let top = band[1] as f32;
        let mut occupied = vec![false; anchors.len()];
        for text in table_text.nonempty_texts(page) {
            let center_x = (text.bounds.x0 + text.bounds.x1) / 2.0;
            let center_y = (text.bounds.y0 + text.bounds.y1) / 2.0;
            if center_x < min_x as f32 - 1.0
                || center_x > max_x as f32 + 1.0
                || center_y < bottom - 1.0
                || center_y > top + 1.0
            {
                continue;
            }
            if let Some(index) = nearest_text_column_anchor(center_x, anchors)
                && (center_x - anchors[index]).abs() <= 24.0
            {
                occupied[index] = true;
            }
        }
        occupied.iter().filter(|occupied| **occupied).count() >= 2
    })
}

/// text center に最も近い column anchor を返す。
fn nearest_text_column_anchor(x: f32, anchors: &[f32]) -> Option<usize> {
    anchors
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (x - **a).abs().total_cmp(&(x - **b).abs()))
        .map(|(index, _)| index)
}

/// 指定 page の座標付き text element を反復列の表へ変換する。
fn infer_positioned_table_from_text_grid_page(
    table_text: &native_table_text::TableTextSource<'_>,
    page: usize,
    preserve_source_layout: bool,
) -> Option<PositionedTable> {
    let parsed = table_text.parsed;
    let mut page_texts = text_grid_limits::fragments(table_text.nonempty_texts(page))?;
    let page_graphics = table_text.rules.projected(page);
    let has_page_graphics = !page_graphics.is_empty();
    let min_texts = if has_page_graphics { 4 } else { 6 };
    let min_rows = if has_page_graphics { 2 } else { 3 };
    if page_texts.len() < min_texts {
        return None;
    }
    let y_increases_in_content_order = page_texts
        .first()
        .zip(page_texts.last())
        .is_some_and(|(first, last)| last.bounds.y0 > first.bounds.y0 + 1.0);
    // 新しく混在ページから採用する表は、描画順ではなくPDF座標の上から下へ並べる。
    if y_increases_in_content_order && !preserve_source_layout {
        page_texts.sort_by(|a, b| {
            a.bounds
                .y0
                .total_cmp(&b.bounds.y0)
                .then(a.bounds.x0.total_cmp(&b.bounds.x0))
        });
    } else {
        page_texts.sort_by(|a, b| {
            b.bounds
                .y0
                .total_cmp(&a.bounds.y0)
                .then(a.bounds.x0.total_cmp(&b.bounds.x0))
        });
    }

    let row_cells = text_grid_row_cells(text_grid_limits::sorted_rows(page_texts)?);
    if row_cells.len() < min_rows {
        return None;
    }
    let anchors = repeated_column_anchors(&row_cells);
    if !has_page_graphics && let Some(table) = accounting_text_grid::infer(parsed, page, &row_cells)
    {
        return Some(table);
    }
    if anchors.len() < 2 {
        return None;
    }
    positioned_table_from_text_grid(
        parsed,
        page,
        row_cells,
        &anchors,
        &page_graphics,
        min_rows,
        preserve_source_layout,
    )
}

/// 各行の原本文字片を、字面の間隔に従ってセル候補にまとめる。
fn text_grid_row_cells(rows: Vec<Vec<&ParsedTextElement>>) -> Vec<Vec<TextGridCell<'_>>> {
    rows.into_iter()
        .filter_map(|mut row| {
            row.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
            merge_text_row_into_cells(&row)
        })
        .collect()
}

/// 確認済みの反復列から、原本文字と位置を保つ編集可能な表モデルを作る。
fn positioned_table_from_text_grid(
    parsed: &ParsedDocument,
    page: usize,
    row_cells: Vec<Vec<TextGridCell<'_>>>,
    anchors: &[f32],
    page_graphics: &[ParsedGraphicElement],
    min_rows: usize,
    preserve_source_layout: bool,
) -> Option<PositionedTable> {
    let mut table_bounds = None;
    let mut table_rows = Vec::new();
    let mut source_cell_runs = Vec::new();
    let mut source_row_bounds = Vec::new();
    for cells in row_cells {
        let mut row = vec![String::new(); anchors.len()];
        let mut source_texts = vec![Vec::new(); anchors.len()];
        let mut row_bounds = None;
        for cell in cells {
            if let Some(index) = nearest_column_anchor(cell.x0, anchors) {
                row_bounds = Some(extend_text_grid_bounds(
                    row_bounds,
                    ParsedBounds {
                        x0: cell.x0,
                        y0: cell.y0,
                        x1: cell.x1,
                        y1: cell.y1,
                    },
                ));
                if !row[index].is_empty() {
                    row[index].push(' ');
                }
                row[index].push_str(&cell.text);
                source_texts[index].extend(cell.texts);
            }
        }
        if row.iter().filter(|value| !value.trim().is_empty()).count() >= 2 {
            let row_bounds = row_bounds?;
            table_bounds = Some(extend_text_grid_bounds(table_bounds, row_bounds));
            if preserve_source_layout {
                source_cell_runs.push(
                    source_texts
                        .iter()
                        .zip(&row)
                        .map(|(texts, value)| {
                            text_grid_cell_styles::cell(
                                parsed,
                                page_graphics,
                                texts,
                                value,
                                row_bounds.y1,
                            )
                        })
                        .collect::<Option<Vec<_>>>()?,
                );
                source_row_bounds.push((row_bounds.y1, row_bounds.y0));
            }
            table_rows.push(row);
        }
    }

    if table_rows.len() < min_rows {
        return None;
    }
    let bounds = table_bounds?;
    let column_widths_twips = if preserve_source_layout {
        anchors
            .iter()
            .enumerate()
            .map(|(index, x)| {
                pdf_points_to_twips(anchors.get(index + 1).copied().unwrap_or(bounds.x1) - x)
                    .filter(|width| *width > 0)
            })
            .collect::<Option<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let row_heights_twips = source_row_bounds
        .iter()
        .enumerate()
        .map(|(index, (top, bottom))| {
            pdf_points_to_twips_f32(
                source_row_bounds
                    .get(index + 1)
                    .map_or(top - bottom, |(next_top, _)| (top - next_top).abs()),
            )
            .filter(|height| *height > 0.)
        })
        .collect::<Option<Vec<_>>>()?;
    let table = PositionedTable {
        page,
        bounds,
        stroke_width: 0.0,
        font_name: None,
        font_embedded: false,
        embedded_face: None,
        font_size: None,
        column_widths_twips,
        source_rule_grid: None,
        row_heights_twips,
        legacy_source_grid_row_heights: None,
        source_row_heights_twips: None,
        table: OcrTable::new(table_rows),
        cell_underlines: Vec::new(),
        cell_alignments: Vec::new(),
        plain_source_grid: false,
        row_heights_are_minimums: false,
        docx_table: None,
        native_cells: Vec::new(),
        source_cell_runs,
        nested_tables: Vec::new(),
        tier_cut_edges: [None; 2],
        vertical_notice: None,
    };
    text_grid_ownership::preserves(parsed, &table).then_some(table)
}

/// 行内の別セルとして扱う最小の字面間隔（pt）。
const TEXT_CELL_GAP_POINTS: f32 = 24.0;

/// 1 行分の text element を大きな x gap でセル候補にまとめる。
fn merge_text_row_into_cells<'a>(row: &[&'a ParsedTextElement]) -> Option<Vec<TextGridCell<'a>>> {
    let first = row.first()?;
    let mut cells = Vec::new();
    let mut current_text = first.text.trim().to_string();
    let mut current_sources = vec![*first];
    let mut current_x0 = first.bounds.x0;
    let mut current_x1 = first.bounds.x1;

    for text in row.iter().skip(1) {
        let gap = text.bounds.x0 - current_x1;
        if gap > TEXT_CELL_GAP_POINTS {
            cells.push(TextGridCell {
                x0: current_x0,
                y0: row
                    .iter()
                    .map(|text| text.bounds.y0)
                    .fold(f32::INFINITY, f32::min),
                x1: current_x1,
                y1: row
                    .iter()
                    .map(|text| text.bounds.y1)
                    .fold(f32::NEG_INFINITY, f32::max),
                text: current_text,
                texts: current_sources,
            });
            current_text = text.text.trim().to_string();
            current_sources = vec![*text];
            current_x0 = text.bounds.x0;
            current_x1 = text.bounds.x1;
        } else {
            append_cell_fragment(&mut current_text, text.text.trim());
            current_sources.push(*text);
            current_x1 = current_x1.max(text.bounds.x1);
        }
    }
    cells.push(TextGridCell {
        x0: current_x0,
        y0: row
            .iter()
            .map(|text| text.bounds.y0)
            .fold(f32::INFINITY, f32::min),
        x1: current_x1,
        y1: row
            .iter()
            .map(|text| text.bounds.y1)
            .fold(f32::NEG_INFINITY, f32::max),
        text: current_text,
        texts: current_sources,
    });

    (cells.len() >= 2).then_some(cells)
}

/// 採用したセルや行の範囲を既存の外接矩形に追加する。
fn extend_text_grid_bounds(bounds: Option<ParsedBounds>, next: ParsedBounds) -> ParsedBounds {
    bounds.map_or(next, |bounds| ParsedBounds {
        x0: bounds.x0.min(next.x0),
        y0: bounds.y0.min(next.y0),
        x1: bounds.x1.max(next.x1),
        y1: bounds.y1.max(next.y1),
    })
}

/// 複数行に繰り返し現れる列 x 座標を抽出する。
fn repeated_column_anchors(rows: &[Vec<TextGridCell<'_>>]) -> Vec<f32> {
    let mut anchors: Vec<(f32, usize)> = Vec::new();
    for cell in rows.iter().flatten() {
        if let Some((anchor, count)) = anchors
            .iter_mut()
            .find(|(anchor, _)| (*anchor - cell.x0).abs() <= 18.0)
        {
            *anchor = (*anchor * *count as f32 + cell.x0) / (*count as f32 + 1.0);
            *count += 1;
        } else {
            anchors.push((cell.x0, 1));
        }
    }
    let min_count = 3usize.min(rows.len()).max(rows.len() / 5);
    let mut anchors = anchors
        .into_iter()
        .filter(|(_, count)| *count >= min_count)
        .map(|(x, _)| x)
        .collect::<Vec<_>>();
    anchors.sort_by(|a, b| a.total_cmp(b));
    anchors
}

/// cell の x 座標に最も近い列 index を返す。
fn nearest_column_anchor(x: f32, anchors: &[f32]) -> Option<usize> {
    anchors
        .iter()
        .enumerate()
        .filter(|(_, anchor)| (x - **anchor).abs() <= 28.0)
        .min_by(|(_, a), (_, b)| (x - **a).abs().total_cmp(&(x - **b).abs()))
        .map(|(index, _)| index)
}

/// text grid から推定したセル候補。
#[derive(Debug, Clone)]
struct TextGridCell<'a> {
    /// セル文字列を構成した原本断片。
    texts: Vec<&'a ParsedTextElement>,
    /// セル左端の PDF x 座標。
    x0: f32,
    /// セル下端の PDF y 座標。
    y0: f32,
    /// セル右端の PDF x 座標。
    x1: f32,
    /// セル上端の PDF y 座標。
    y1: f32,
    /// セル内テキスト。
    text: String,
}

/// x 座標から表セルの列 index を返す。
fn column_index_for_x(x: f32, xs: &[i32]) -> Option<usize> {
    xs.windows(2)
        .position(|pair| x >= pair[0] as f32 - 1.0 && x <= pair[1] as f32 + 1.0)
}

/// y 座標から表セルの行 index（上から下）を返す。
fn row_index_for_y(y: f32, ys: &[i32]) -> Option<usize> {
    ys.windows(2)
        .position(|pair| y >= pair[0] as f32 - 1.0 && y <= pair[1] as f32 + 1.0)
        .map(|bottom_interval| ys.len().saturating_sub(2).saturating_sub(bottom_interval))
}

/// 抽出座標が表格子として使えるだけの水平/垂直線を持つか判定する。
fn has_grid_lines(graphics: &[ParsedGraphicElement], xs: &[i32], ys: &[i32]) -> bool {
    let min_x = *xs.first().expect("xs must not be empty");
    let max_x = *xs.last().expect("xs must not be empty");
    let min_y = *ys.first().expect("ys must not be empty");
    let max_y = *ys.last().expect("ys must not be empty");

    let horizontal_count = ys
        .iter()
        .filter(|&&y| {
            graphics.iter().any(|graphic| {
                let b = normalized_bounds(graphic.bounds);
                is_horizontal_line(&b)
                    && (b.y0.round() as i32 - y).abs() <= 1
                    && b.x0.round() as i32 <= min_x + 1
                    && b.x1.round() as i32 >= max_x - 1
            })
        })
        .count();
    let vertical_count = xs
        .iter()
        .filter(|&&x| {
            graphics.iter().any(|graphic| {
                let b = normalized_bounds(graphic.bounds);
                is_vertical_line(&b)
                    && (b.x0.round() as i32 - x).abs() <= 1
                    && b.y0.round() as i32 <= min_y + 1
                    && b.y1.round() as i32 >= max_y - 1
            })
        })
        .count();

    horizontal_count == ys.len() && vertical_count == xs.len()
}

/// 内側罫線欠損を許容できる外枠と横罫線を持つか判定する。
fn has_partial_grid_lines(graphics: &[ParsedGraphicElement], xs: &[i32], ys: &[i32]) -> bool {
    let min_x = *xs.first().expect("xs must not be empty");
    let max_x = *xs.last().expect("xs must not be empty");
    let min_y = *ys.first().expect("ys must not be empty");
    let max_y = *ys.last().expect("ys must not be empty");

    let horizontal_count = ys
        .iter()
        .filter(|&&y| {
            graphics.iter().any(|graphic| {
                let b = normalized_bounds(graphic.bounds);
                is_horizontal_line(&b)
                    && (b.y0.round() as i32 - y).abs() <= 1
                    && b.x0.round() as i32 <= min_x + 1
                    && b.x1.round() as i32 >= max_x - 1
            })
        })
        .count();
    let has_left = graphics.iter().any(|graphic| {
        let b = normalized_bounds(graphic.bounds);
        is_vertical_line(&b)
            && (b.x0.round() as i32 - min_x).abs() <= 1
            && b.y0.round() as i32 <= min_y + 1
            && b.y1.round() as i32 >= max_y - 1
    });
    let has_right = graphics.iter().any(|graphic| {
        let b = normalized_bounds(graphic.bounds);
        is_vertical_line(&b)
            && (b.x0.round() as i32 - max_x).abs() <= 1
            && b.y0.round() as i32 <= min_y + 1
            && b.y1.round() as i32 >= max_y - 1
    });

    horizontal_count == ys.len() && has_left && has_right
}

/// 結合セルを含む表として扱える外枠/部分罫線を持つか判定する。
fn has_span_grid_lines(graphics: &[ParsedGraphicElement], xs: &[i32], ys: &[i32]) -> bool {
    let min_x = *xs.first().expect("xs must not be empty");
    let max_x = *xs.last().expect("xs must not be empty");
    let min_y = *ys.first().expect("ys must not be empty");
    let max_y = *ys.last().expect("ys must not be empty");

    let has_top = has_horizontal_boundary_in_column_band(graphics, max_y, min_x, max_x);
    let has_bottom = has_horizontal_boundary_in_column_band(graphics, min_y, min_x, max_x);
    let vertical_count = xs
        .iter()
        .filter(|&&x| {
            graphics.iter().any(|graphic| {
                let b = normalized_bounds(graphic.bounds);
                is_vertical_line(&b)
                    && (b.x0.round() as i32 - x).abs() <= 1
                    && b.y0.round() as i32 <= min_y + 1
                    && b.y1.round() as i32 >= max_y - 1
            })
        })
        .count();
    let partial_horizontal_count = ys
        .iter()
        .filter(|&&y| y != min_y && y != max_y)
        .filter(|&&y| {
            xs.windows(2)
                .any(|band| has_horizontal_boundary_in_column_band(graphics, y, band[0], band[1]))
        })
        .count();

    has_top && has_bottom && vertical_count == xs.len() && partial_horizontal_count + 2 == ys.len()
}

/// 各列に部分的な縦罫線がある結合セルの格子を判定する。
fn has_relaxed_span_grid_lines(graphics: &[ParsedGraphicElement], xs: &[i32], ys: &[i32]) -> bool {
    let min_x = *xs.first().expect("xs must not be empty");
    let max_x = *xs.last().expect("xs must not be empty");
    let min_y = *ys.first().expect("ys must not be empty");
    let max_y = *ys.last().expect("ys must not be empty");
    let has_top = has_horizontal_boundary_in_column_band(graphics, max_y, min_x, max_x);
    let has_bottom = has_horizontal_boundary_in_column_band(graphics, min_y, min_x, max_x);
    let vertical_count = xs
        .iter()
        .filter(|&&x| {
            ys.windows(2)
                .any(|band| has_vertical_boundary_in_band(graphics, x, band[0], band[1]))
        })
        .count();
    let partial_horizontal_count = ys
        .iter()
        .filter(|&&y| y != min_y && y != max_y)
        .filter(|&&y| {
            xs.windows(2)
                .any(|band| has_horizontal_boundary_in_column_band(graphics, y, band[0], band[1]))
        })
        .count();
    has_top && has_bottom && vertical_count == xs.len() && partial_horizontal_count + 2 == ys.len()
}

/// 外枠が無くても内側罫線だけで表格子とみなせるか判定する。
fn has_borderless_grid_lines(graphics: &[ParsedGraphicElement], xs: &[i32], ys: &[i32]) -> bool {
    if xs.len() < 3 || ys.len() < 3 {
        return false;
    }
    let min_y = *ys.first().expect("ys must not be empty");
    let max_y = *ys.last().expect("ys must not be empty");
    let min_x = *xs.first().expect("xs must not be empty");
    let max_x = *xs.last().expect("xs must not be empty");

    let internal_vertical_count = xs[1..xs.len() - 1]
        .iter()
        .filter(|&&x| {
            graphics.iter().any(|graphic| {
                let b = normalized_bounds(graphic.bounds);
                is_vertical_line(&b)
                    && (b.x0.round() as i32 - x).abs() <= 3
                    && b.y0.round() as i32 <= min_y + 3
                    && b.y1.round() as i32 >= max_y - 3
            })
        })
        .count();
    let internal_horizontal_count = ys[1..ys.len() - 1]
        .iter()
        .filter(|&&y| {
            graphics.iter().any(|graphic| {
                let b = normalized_bounds(graphic.bounds);
                is_horizontal_line(&b)
                    && (b.y0.round() as i32 - y).abs() <= 3
                    && b.x0.round() as i32 <= min_x + 3
                    && b.x1.round() as i32 >= max_x - 3
            })
        })
        .count();

    internal_vertical_count == xs.len() - 2 && internal_horizontal_count == ys.len() - 2
}

/// bounds を左下/右上順へ正規化する。
fn normalized_bounds(bounds: ParsedBounds) -> ParsedBounds {
    ParsedBounds {
        x0: bounds.x0.min(bounds.x1),
        y0: bounds.y0.min(bounds.y1),
        x1: bounds.x0.max(bounds.x1),
        y1: bounds.y0.max(bounds.y1),
    }
}

/// 水平線か判定する。
fn is_horizontal_line(bounds: &ParsedBounds) -> bool {
    (bounds.y0 - bounds.y1).abs() < f32::EPSILON && (bounds.x1 - bounds.x0).abs() > 1.0
}

/// 垂直線か判定する。
fn is_vertical_line(bounds: &ParsedBounds) -> bool {
    (bounds.x0 - bounds.x1).abs() < f32::EPSILON && (bounds.y1 - bounds.y0).abs() > 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    /// 上の表の下辺で下の表と接するだけの成分は、その辺で分け、外枠の縦罫線は辺で上下に分ける。
    /// 内側の縦罫線が辺をまたぐ成分は分けない。
    #[test]
    fn stacked_tables_split_at_the_upper_tables_bottom_border() {
        let mut component = vec![
            rule(70., 332., 781., 332.),
            rule(70., 400., 781., 400.),
            rule(70., 485., 781., 485.),
            rule(70., 46., 781., 46.),
            rule(70., 46., 70., 485.),
            rule(781., 46., 781., 485.),
            rule(300., 332., 300., 485.),
            rule(500., 46., 500., 332.),
        ];
        let parts = stacked_table_parts(&component).expect("split");
        let extent = |part: &[ParsedGraphicElement]| {
            part.iter().fold((f32::MAX, f32::MIN), |(low, high), r| {
                let b = normalized_bounds(r.bounds);
                (low.min(b.y0), high.max(b.y1))
            })
        };
        assert_eq!(extent(&parts[0]), (332., 485.));
        assert_eq!(extent(&parts[1]), (46., 332.));
        component.push(rule(400., 100., 400., 450.));
        assert!(stacked_table_parts(&component).is_none());
    }

    /// 縦罫線は成分の横罫線の上下の範囲に切り詰め、その外だけの縦罫線は除く。
    #[test]
    fn vertical_rules_are_trimmed_to_the_rows() {
        let component = vec![
            rule(70., 332., 781., 332.),
            rule(70., 485., 781., 485.),
            rule(781., 46., 781., 485.),
            rule(500., 46., 500., 300.),
        ];
        let trimmed = within_row_rules(&component);
        assert_eq!(trimmed.len(), 3);
        assert_eq!(normalized_bounds(trimmed[2].bounds).y0, 332.);
    }

    /// 外枠だけが表の下の備考まで続く表は、外枠の内側で同じ上下の端を持つ縦罫線を列にする
    /// （官報 0495 の右の表の座標）。外枠のすぐ内側の線や、本数の足りない線は列にしない。
    #[test]
    fn column_rules_that_stop_above_a_notes_block_split_the_table() {
        let v = |x: f32, y0: f32, y1: f32| ParsedBounds {
            x0: x,
            y0,
            x1: x,
            y1,
        };
        let mut vertical = vec![v(437.5, 46.0, 595.0), v(780.5, 46.0, 595.0)];
        vertical.extend([468.5, 500.0, 531.5, 563.0].map(|x| v(x, 173.5, 595.0)));
        let (columns, extent) = shorter_column_rules(&vertical, &[438, 781], 549.0).unwrap();
        assert_eq!(columns, vec![469, 500, 532, 563]);
        assert_eq!((extent.y0, extent.y1), (174.0, 595.0));
        let doubled = [
            v(437.5, 46.0, 595.0),
            v(442.0, 173.5, 595.0),
            v(776.0, 173.5, 595.0),
            v(610.0, 173.5, 595.0),
            v(780.5, 46.0, 595.0),
        ];
        assert!(shorter_column_rules(&doubled, &[438, 781], 549.0).is_none());
    }

    /// 広い箱の見出し（区切り線をまたぐ行）は、その下で区切り線の両側に表があるときだけ見出しと
    /// みなす（官報 0021 の座標）。
    #[test]
    fn spanning_heads_over_side_by_side_tables() {
        let b = |x0: f32, x1: f32| ParsedBounds {
            x0,
            y0: 58.0,
            x1,
            y1: 176.0,
        };
        let edges = [213.5, 383.5];
        let heads = [(367.2, 462.6, 224.6, 215.6), (376.5, 535.8, 208.3, 199.3)];
        let both = [b(57.0, 199.0), b(231.0, 373.0), b(393.0, 536.0)];
        assert!(heads_side_by_side_tables(&heads, &edges, &both));
        // 右の段に表が無ければ（段をまたぐ本文の行など）、見出しではない。
        assert!(!heads_side_by_side_tables(&heads, &edges, &both[..2]));
        // 段をまたぐ表は、どちらの段の表にも数えない。
        assert!(!heads_side_by_side_tables(
            &heads,
            &edges,
            &[b(231.0, 536.0)]
        ));
    }

    /// 表の左右の行は表の横に並ぶ行とみなし、外した区切り線の向こうの行（別の箱の中身）は
    /// 横に並ぶ行に数えない。
    #[test]
    fn lines_past_a_removed_band_edge_do_not_stand_beside_a_table() {
        let table = ParsedBounds {
            x0: 100.0,
            y0: 300.0,
            x1: 300.0,
            y1: 500.0,
        };
        assert!(stands_beside_table(320.0, 360.0, &table, &[]));
        assert!(stands_beside_table(40.0, 90.0, &table, &[]));
        assert!(!stands_beside_table(400.0, 500.0, &table, &[383.5]));
        assert!(!stands_beside_table(20.0, 60.0, &table, &[80.0]));
        // 外した区切り線が行の向こう側にあれば、行は表の横に並ぶ。
        assert!(stands_beside_table(320.0, 360.0, &table, &[383.5]));
        // 表と高さの重なる、表の上の行は横に並ぶ行ではない。
        assert!(!stands_beside_table(150.0, 250.0, &table, &[]));
    }

    /// 次のページへ続く表は、そろった縦罫線の下端を表の下端とし、開いた枠や欠けた列では返さない。
    #[test]
    fn page_cut_table_bottom_follows_aligned_column_rules() {
        let b = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedBounds { x0, y0, x1, y1 };
        let xs = [70, 425, 781];
        let ys = [457, 474];
        let horizontal = [b(69.5, 456.9, 780.5, 456.9), b(69.5, 474.1, 780.5, 474.1)];
        let vertical = [
            b(69.5, 46.0, 69.5, 474.1),
            b(425.0, 46.0, 425.0, 474.1),
            b(780.5, 46.0, 780.5, 474.1),
        ];
        assert_eq!(
            page_cut_table_bottom(&xs, &ys, &vertical, &horizontal),
            Some(46)
        );
        // 下端に行罫線があれば閉じた表なので扱わない。
        let closed = [horizontal[0], horizontal[1], b(69.5, 46.0, 780.5, 46.0)];
        assert_eq!(page_cut_table_bottom(&xs, &ys, &vertical, &closed), None);
        // 中の縦罫線が途中で終わる表は扱わない。
        let short = [vertical[0], b(425.0, 300.0, 425.0, 474.1), vertical[2]];
        assert_eq!(page_cut_table_bottom(&xs, &ys, &short, &horizontal), None);
    }

    /// 前のページから続く表の本体（官報 1039 の左段の財務表）は、下端の行罫線から継ぎ目で
    /// 途切れながら続く列の縦罫線の上端までを 1 行にする。
    #[test]
    fn page_cut_table_top_follows_column_rules_from_the_bottom_rule() {
        let b = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedBounds { x0, y0, x1, y1 };
        let xs = [70, 309, 413];
        let ys = [69];
        let horizontal = [b(69.5, 69.4, 412.5, 69.4)];
        let vertical = xs
            .iter()
            .flat_map(|&x| {
                let x = x as f32;
                [
                    b(x, 69.4, x, 274.0),
                    b(x, 274.0, x, 424.0),
                    b(x, 424.0, x, 549.0),
                ]
            })
            .collect::<Vec<_>>();
        let page = (842.0, 595.0);
        assert_eq!(
            page_cut_table_top(&xs, &ys, &vertical, &horizontal, page),
            Some(549)
        );
        // 上端に行罫線があれば閉じた表なので扱わない。
        let closed = [horizontal[0], b(69.5, 549.0, 412.5, 549.0)];
        assert_eq!(page_cut_table_top(&xs, &ys, &vertical, &closed, page), None);
        // 用紙の端まで引いた縦線は扱わない。
        let edge = xs
            .iter()
            .map(|&x| b(x as f32, 69.4, x as f32, 595.0))
            .collect::<Vec<_>>();
        assert_eq!(page_cut_table_top(&xs, &ys, &edge, &horizontal, page), None);
        // 左右の段にまたがる枠のうち、真ん中で同じ幅の 2 欄に分けた枠は、前のページから続く
        // 新旧対照表（官報 0142 の「改正後｜改正前」）なので表にする。
        let wide = |frame_xs: &[i32]| {
            let frame_h = [b(69.5, 198.1, 780.5, 198.1)];
            let frame_v = frame_xs
                .iter()
                .map(|&x| b(x as f32, 198.1, x as f32, 549.0))
                .collect::<Vec<_>>();
            page_cut_table_top(frame_xs, &[198], &frame_v, &frame_h, page)
        };
        assert_eq!(wide(&[70, 425, 781]), Some(549));
        // 欄の幅がそろわない枠や欄の多い枠は、左右の段にまたがる本文の枠とみて表にしない
        // （官報 0391 の財務表）。
        assert_eq!(wide(&[70, 300, 781]), None);
        assert_eq!(wide(&[70, 221, 301, 381, 781]), None);
    }

    /// 一つの欄に子表が上下に二つ重なる対照表（官報 1059）は、子表の縦罫線が同じ横位置で途切れる。
    #[test]
    fn stacked_inner_tables_break_their_column_rules() {
        let mut parsed = source_grid_selection_tests::source();
        let rule = |x: f32, y0: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0,
                x1: x,
                y1,
            },
            stroke_width: 0.5,
            dashed: false,
        };
        let xs = [70, 425, 781];
        parsed.graphics = vec![rule(83.0, 78.0, 241.0), rule(83.0, 280.0, 549.0)];
        assert!(stacks_inner_tables(&parsed, 0, &xs, 46.0, 549.0));
        // 一つの子表の罫線（継ぎ目で少し途切れるものを含む）は重ならない。
        parsed.graphics = vec![rule(83.0, 141.0, 200.0), rule(83.0, 202.0, 221.0)];
        assert!(!stacks_inner_tables(&parsed, 0, &xs, 46.0, 549.0));
    }

    /// 前のページから続く新旧対照表（官報 0558）は、下の備考の行を分ける幅いっぱいの行罫線を
    /// 持ち、中央の縦罫線はその罫線から上へ続く。広い表でも、上端の開いた本体として扱う。
    #[test]
    fn page_cut_table_top_allows_a_note_row_below_the_body() {
        let b = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedBounds { x0, y0, x1, y1 };
        let xs = [70, 425, 781];
        let ys = [159, 179];
        let horizontal = [b(70.0, 159.0, 781.0, 159.0), b(70.0, 179.0, 781.0, 179.0)];
        let vertical = [
            b(70.0, 159.0, 70.0, 549.0),
            b(425.0, 179.0, 425.0, 549.0),
            b(781.0, 159.0, 781.0, 549.0),
        ];
        let page = (842.0, 595.0);
        assert_eq!(
            page_cut_table_top(&xs, &ys, &vertical, &horizontal, page),
            Some(549)
        );
        // 備考を分ける罫線が幅いっぱいでなければ扱わない。
        let partial = [horizontal[0], b(70.0, 179.0, 425.0, 179.0)];
        assert_eq!(
            page_cut_table_top(&xs, &ys, &vertical, &partial, page),
            None
        );
    }

    /// 前後のページへ続く表の本体（官報 1309 の新旧対照表の続き）は、中の二重線の行罫線の上下へ
    /// 続く列の縦罫線の端までを 2 行にする。上下の端に行罫線があれば閉じた表なので扱わない。
    #[test]
    fn table_cut_at_both_page_ends_spans_its_column_rules() {
        let b = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedBounds { x0, y0, x1, y1 };
        let xs = [179, 243, 411];
        let ys = [312, 314];
        let horizontal = [b(179., 312., 411., 312.), b(181., 314., 413., 314.)];
        let vertical = xs
            .iter()
            .map(|&x| b(x as f32, 46., x as f32, 549.))
            .collect::<Vec<_>>();
        let page = (842.0, 595.0);
        assert_eq!(
            page_cut_table_both_ends(&xs, &ys, &vertical, &horizontal, page),
            Some((46, 549))
        );
        let closed = [horizontal[0], horizontal[1], b(179., 549., 411., 549.)];
        assert_eq!(
            page_cut_table_both_ends(&xs, &ys, &vertical, &closed, page),
            None
        );
    }

    /// 数字に挟まれた小さな私用領域の点は小数点に戻し、離れた字はそのまま残す。
    #[test]
    fn private_use_dot_between_digits_becomes_decimal_point() {
        let text = |x0: f32, y0: f32, x1: f32, y1: f32, body: &str| ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        let mut parsed = ParsedDocument {
            quality: Default::default(),
            path: "decimal.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: Vec::new(),
            graphics: Vec::new(),
            fills: Vec::new(),
            text_elements: vec![
                text(400.0, 526.9, 402.5, 532.8, "1"),
                text(403.8, 526.5, 404.8, 527.5, "\u{EA74}"),
                text(405.6, 526.8, 416.5, 532.8, "061"),
                text(100.0, 526.5, 101.0, 527.5, "\u{EA74}"),
            ],
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        };
        recover_decimal_points(&mut parsed);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["1", ".", "061", "\u{EA74}"]);
    }

    /// 座標の並びから度分秒の記号を学習し、文書中の同じ私用領域の字を置き換える。
    #[test]
    fn private_use_angle_marks_become_degree_minute_second() {
        let text = |x0: f32, x1: f32, y0: f32, body: &str| ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0,
                x1,
                y1: y0 + 8.0,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        let mut parsed = ParsedDocument {
            quality: Default::default(),
            path: "dms.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: Vec::new(),
            graphics: Vec::new(),
            fills: Vec::new(),
            text_elements: vec![
                text(
                    100.0,
                    140.0,
                    300.0,
                    "36 \u{EA6F} 47\u{EA6D} 11.6908\u{EA6E}",
                ),
                text(100.0, 112.0, 200.0, "138"),
                text(112.0, 120.0, 200.0, "\u{EA6F}"),
            ],
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        };
        recover_angle_marks(&mut parsed);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["36 ° 47′ 11.6908″", "138", "°"]);
    }

    /// 上付きの記号を別の文字片で置いた座標（官報の実配置）からも学習する。
    #[test]
    fn raised_angle_mark_fragments_are_learned() {
        let text = |x0: f32, y0: f32, x1: f32, y1: f32, body: &str| ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        let mut parsed = ParsedDocument {
            quality: Default::default(),
            path: "dms-real.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: Vec::new(),
            graphics: Vec::new(),
            fills: Vec::new(),
            text_elements: vec![
                text(263.6, 87.5, 290.7, 93.5, "１ 31"),
                text(291.9, 91.8, 293.9, 93.8, "\u{EA6F}"),
                text(295.8, 87.5, 303.2, 93.5, "53"),
                text(303.7, 91.8, 305.3, 93.9, "\u{EA6D}"),
                text(307.8, 87.5, 315.2, 93.5, "30"),
                text(316.0, 87.2, 317.0, 88.2, "\u{EA74}"),
                text(317.8, 87.5, 333.2, 93.5, "6145"),
                text(333.9, 91.8, 337.1, 93.9, "\u{EA6E}"),
            ],
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        };
        recover_decimal_points(&mut parsed);
        recover_angle_marks(&mut parsed);
        let joined = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<String>();
        assert_eq!(joined, "１ 31°53′30.6145″");
    }

    /// 官報の DynaFont の既知の私用領域の字は置き換え、罫線用フォントの字は除く。
    #[test]
    fn known_dynafont_private_use_glyphs_are_mapped() {
        let text = |font: &str, body: &str| ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0: 0.0,
                y0: 0.0,
                x1: 10.0,
                y1: 8.0,
            },
            font_size: 8.0,
            font_name: Some(font.to_string()),
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        let mut parsed = ParsedDocument {
            quality: Default::default(),
            path: "dynafont.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: Vec::new(),
            graphics: Vec::new(),
            fills: Vec::new(),
            text_elements: vec![
                text(
                    "ABCDEF+DFHSMinchoRPro6N-W3",
                    "号外第\u{E88B}\u{E890}\u{E88F}号",
                ),
                text("ABCDEF+DFHSMinchoRPro6N-W3", "\u{E888}12"),
                text("ABCDEF+DFHSMinchoRPro6N-W3", "\u{E7B4}\u{E7D2}"),
                text("ABCDEF+MFHSLine-W3", "\u{E007}\u{E007}"),
                text("Other", "\u{E88B}"),
                text("ABCDEF+MFRoman", "\u{E20A}Due to reasons\u{E209}"),
                text(
                    "ABCDEF+DFHSMinchoRPro6N-W3",
                    "\u{EAC1}\u{EACB}\u{EAC2}\u{EAD4}",
                ),
                text(
                    "ABCDEF+DFHSMinchoRPro6N-W3",
                    "\u{EAED}社員退職給付引当\u{EAEF}",
                ),
                text("ABCDEF+DFHSMinchoRPro6N-W3", "\u{EAEE}金\u{EAF0}"),
                text(
                    "ABCDEF+DFHSMinchoRPro6N-W3",
                    "支給額\u{EAD6}\u{EAE4}・\u{EAD6}\u{EADF}\u{E7A5}\u{EB31}\u{E7A4}",
                ),
                text("ABCDEF+DFHSMinchoRPro6N-W3", "8000㎏／\u{E690}"),
                text(
                    "ABCDEF+DFHSMinchoRPro6N-W3",
                    "Ｅ－\u{E7BF}－\u{EAD7}\u{EAE0}－\u{EAD8}\u{EAE8}－\u{EAD8}\u{EAE4}",
                ),
                text(
                    "ABCDEF+DFHSMinchoRPro6N-W3",
                    "\u{E9FE}式\u{EAC8}\u{EACD}0.3\u{E24F}m Article \u{E81D}",
                ),
                text(
                    "ABCDEF+DFHSMinchoRPro6N-W3",
                    "兵庫県\u{E40E}屋市\u{E43F}原\u{EA01}\u{EA0C}\u{E952}\u{E858}",
                ),
                text(
                    "ABCDEF+MFRoman",
                    "Fu\u{E226}ball I\u{E21B}slands Jama\u{E21F}at",
                ),
            ],
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        };
        map_known_private_use_glyphs(&mut parsed);
        for text in &mut parsed.text_elements {
            vertical_punctuation::unmark(&mut text.text);
        }
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            vec![
                "号外第165号",
                "△12",
                "⑶②",
                "\u{E88B}",
                "“Due to reasons”",
                "(11)(20)",
                "（社員退職給付引当",
                "金）",
                "支給額㉖・㉑",
                "8000㎏／㎥",
                "Ｅ－⑭－㉜－㊵－㊻",
                "(ハ)式(83)0.3μm Article XIII",
                "兵庫県芦屋市榊原(ヘ)(リ)(D)㈠",
                "Fußball I\u{0301}slands Jamaʿat",
            ]
        );
    }

    /// 重ねて組んだ丸囲みの番号の右の字が、続く字と 1 つの文字片になっていても左の字と 1 字にする。
    #[test]
    fn overlaid_circled_number_halves_join_across_fragments() {
        let text = |x0: f32, x1: f32, body: &str| ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0: 322.2,
                x1,
                y1: 330.5,
            },
            font_size: 8.0,
            font_name: Some("ABCDEF+DFHSMinchoRPro6N-W3".to_string()),
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        let mut parsed = ParsedDocument {
            quality: Default::default(),
            path: "circled.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: Vec::new(),
            graphics: Vec::new(),
            fills: Vec::new(),
            text_elements: vec![
                text(437.0, 453.0, "－\u{EAD8}"),
                text(445.0, 461.0, "\u{EAE8}－"),
                text(461.0, 501.0, "48488"),
            ],
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        };
        map_known_private_use_glyphs(&mut parsed);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["－㊵", "－", "48488"]);
    }

    /// ページ番号の飾りの線は数字の両側に付く。片側だけの「－23」は、折り返した番号の後半
    /// （官報 0739 の「2026－ＧＥ0002／－23」）で、ページの端に近くてもページ番号ではない。
    #[test]
    fn a_number_with_a_mark_on_one_side_is_not_a_page_number() {
        for text in ["23", "－23－", "- 23 -", " １２ "] {
            assert!(is_page_number_text(text), "{text}");
        }
        for text in ["－23", "-23", "23－", "－", "２－３"] {
            assert!(!is_page_number_text(text), "{text}");
        }
    }

    /// 1 字の枠に重ねて組んだ 2 桁の括弧付き番号の左右の半分は、別の文字片でも 1 つの番号に
    /// して 1 字の枠に組む（官報 0766 の縦書きの「⑴～(29)」。右の半分を別の字として後ろに置くと、
    /// 番号が 2 つに割れて間に空白が入る）。Unicode の対応の無い CID の字の組（官報 1311 の
    /// 「備考２(18)」。左の半分の後に空白が付く）も同じに組む。
    #[test]
    fn overlaid_ordinal_halves_join_into_one_em() {
        let text = |x0: f32, x1: f32, body: &str| ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0: 359.0,
                x1,
                y1: 383.0,
            },
            font_size: 8.0,
            font_name: Some("ABCDEF+DFHSMinchoRPro6N-W3".to_string()),
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        for (left, right) in [("～\u{EAC2}", "\u{EAD3}"), ("～\u{F661E} ", "\u{F662F}")] {
            let mut parsed = ParsedDocument {
                quality: Default::default(),
                path: "ordinal.pdf".into(),
                byte_len: 0,
                header: "%PDF-1.7".to_string(),
                version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
                page_count: 1,
                pages: Vec::new(),
                graphics: Vec::new(),
                fills: Vec::new(),
                text_elements: vec![text(100.0, 124.0, left), text(116.0, 124.0, right)],
                image_elements: Vec::new(),
                embedded_fonts: Vec::new(),
                text_preview: String::new(),
                source_diagonals: Vec::new(),
            };
            map_known_private_use_glyphs(&mut parsed);
            let texts = parsed
                .text_elements
                .iter()
                .map(|text| text.text.clone())
                .collect::<Vec<_>>();
            assert_eq!(
                texts,
                vec![format!(
                    "～{}",
                    vertical_punctuation::mark_tate_chu_yoko("(29)")
                )]
            );
        }
    }

    /// 縦の行の中で重ねた左右の半分は、右の半分が続く番号と 1 つの文字片になる（官報 0775 の
    /// 「(39)(i)」）。左の半分の文字片の最後の 1 字の枠に、右の文字片の頭を重ねる。
    #[test]
    fn overlaid_ordinal_halves_join_in_a_vertical_line() {
        let text = |y0: f32, y1: f32, body: &str| ParsedTextElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 338.9,
                y0,
                x1: 346.7,
                y1,
            },
            baseline_y: None,
            underline: None,
            horizontal_scale: None,
            font_size: 8.0,
            font_name: Some("ABCDEF+DFHSMinchoRPro6N-W3".to_string()),
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        let halves = |right_top: f32| {
            let mut elements = vec![
                text(677.5, 684.7, "\u{F661F} "),
                text(right_top - 14.6, right_top, "\u{F662F}中"),
            ];
            join_overlaid_halves(&mut elements);
            elements
                .into_iter()
                .map(|text| (text.text, text.bounds.y1))
                .collect::<Vec<_>>()
        };
        let one_em = vertical_punctuation::mark_tate_chu_yoko;
        assert_eq!(
            halves(684.1),
            [(one_em("(39)"), 684.7), ("中".to_string(), 677.5)]
        );
        // 次の行の字の枠にある右の半分は、別の番号なので寄せない。
        assert_eq!(halves(668.1).len(), 2);
        assert_eq!(halves(668.1)[0].0, "\u{F661F} ");
    }

    /// DynaFont の括弧付き番号・かな・ローマ数字の私用領域の字は、原本では 1 字の枠の字形なので、
    /// 1 字の枠に組む印を付け、括弧と数字は半角にする（官報 1325 の「(17)」の左右の半分を全角の
    /// 「（１」「７）」にすると 4 字分になり、行が折り返して段からあふれる）。
    #[test]
    fn one_em_dynafont_glyphs_keep_one_em_each() {
        let one_em = crate::vertical_punctuation::mark_tate_chu_yoko;
        assert_eq!(
            dynafont_private_use_glyph('\u{EAC1}').as_deref(),
            Some(one_em("(1").as_str())
        );
        assert_eq!(
            dynafont_private_use_glyph('\u{EAD1}').as_deref(),
            Some(one_em("7)").as_str())
        );
        assert_eq!(
            dynafont_private_use_glyph('\u{E9E5}').as_deref(),
            Some(one_em("(ア)").as_str())
        );
        assert_eq!(
            dynafont_private_use_glyph('\u{E82F}').as_deref(),
            Some(one_em("(Ⅰ)").as_str())
        );
    }

    /// 罫線用フォントの細長い私用領域の字は除き、点のような字は文字のまま残す。
    #[test]
    fn rule_glyphs_are_dropped() {
        let text = |x0: f32, y0: f32, x1: f32, y1: f32, body: &str| ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        let mut parsed = ParsedDocument {
            quality: Default::default(),
            path: "rule-glyphs.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: Vec::new(),
            graphics: Vec::new(),
            fills: Vec::new(),
            text_elements: vec![
                text(10.0, 99.5, 40.0, 100.0, "\u{E005}\u{E005}"),
                text(20.0, 100.0, 21.0, 101.0, "\u{EA74}"),
                text(10.0, 102.0, 40.0, 110.0, "1.061"),
                text(50.0, 96.0, 90.0, 104.0, "\u{E02D}\u{E02D}\u{E02D}\u{E02D}"),
            ],
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        };
        drop_rule_glyphs(&mut parsed);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["\u{EA74}", "1.061"]);
        assert!(
            parsed.graphics.is_empty(),
            "rule glyphs must not become table rules"
        );
    }

    /// 同じ子表文字が親本文にも現れる場合は、原本座標なしに文字を削除しない。
    #[test]
    fn nested_fallback_requires_a_unique_whole_phrase() {
        assert_eq!(
            unique_child_phrase("Body Right Detail A B C D", "Detail A B C D"),
            Some(11..25)
        );
        assert_eq!(unique_child_phrase("Body Right", "B"), None);
        assert_eq!(
            unique_child_phrase("Alpha Alpha Alpha", "Alpha Alpha"),
            None
        );
        assert_eq!(unique_child_phrase("帳票項目", "項目"), None);
        assert_eq!(unique_child_phrase("Cafe\u{301}", "Cafe"), None);
    }

    #[test]
    fn ocr_spans_from_docx_model_drops_span_that_crosses_existing_vertical_merge() {
        let model = DocxTableModel {
            rows: vec![
                vec![
                    DocxTableCellModel {
                        text: "merged".to_string(),
                        underline: None,
                        alignment: ParagraphAlignment::Left,
                        grid_span: 2,
                        vertical_merge: Some(DocxVerticalMerge::Restart),
                        width_twips: None,
                        borders: Some(DocxCellBorders::all()),
                    },
                    DocxTableCellModel {
                        text: "right".to_string(),
                        underline: None,
                        alignment: ParagraphAlignment::Left,
                        grid_span: 1,
                        vertical_merge: None,
                        width_twips: None,
                        borders: Some(DocxCellBorders::all()),
                    },
                ],
                vec![
                    DocxTableCellModel {
                        text: String::new(),
                        underline: None,
                        alignment: ParagraphAlignment::Left,
                        grid_span: 1,
                        vertical_merge: Some(DocxVerticalMerge::Continue),
                        width_twips: None,
                        borders: Some(DocxCellBorders::all()),
                    },
                    DocxTableCellModel {
                        text: "wide".to_string(),
                        underline: None,
                        alignment: ParagraphAlignment::Left,
                        grid_span: 2,
                        vertical_merge: None,
                        width_twips: None,
                        borders: Some(DocxCellBorders::all()),
                    },
                ],
            ],
        };

        let spans = ocr_spans_from_docx_table_model(&model, 2, 3);
        let table = OcrTable::with_spans(
            vec![
                vec!["merged".to_string(), String::new(), "right".to_string()],
                vec![String::new(), "wide".to_string(), String::new()],
            ],
            spans,
        );

        table
            .validate()
            .expect("public OcrTable spans must not overlap");
        assert_eq!(table.spans[0][0], OcrCellSpan::new(2, 2));
        assert_eq!(table.spans[1][1], OcrCellSpan::single());
    }

    #[test]
    fn nested_candidate_allows_small_pdf_rule_rounding_overlap() {
        let parent = ParsedBounds {
            x0: 0.0,
            y0: 0.0,
            x1: 280.0,
            y1: 160.0,
        };
        let child = ParsedBounds {
            x0: 10.0,
            y0: -0.5,
            x1: 130.0,
            y1: 54.0,
        };

        assert!(table_bounds_contain_nested_candidate(parent, child));
    }

    #[test]
    fn nested_candidate_rejects_peer_tables_with_similar_area() {
        let parent = ParsedBounds {
            x0: 0.0,
            y0: 0.0,
            x1: 140.0,
            y1: 160.0,
        };
        let peer = ParsedBounds {
            x0: 139.0,
            y0: 0.0,
            x1: 280.0,
            y1: 160.0,
        };

        assert!(!table_bounds_contain_nested_candidate(parent, peer));
    }

    /// 官報 0879 の訂正公告の本文の金額（「2,360,160」）は、半 em の数字と四分 em の区切りの
    /// 数字用フォント MFMingRailwayNum で組む。名前のまま残すと描画側が字幅の広い字で代用し、
    /// 行が段より長くなって最後の字が折り返す。縦書きの行では表のセルと同じく、送りの同じ
    /// Times で組む。
    #[test]
    fn vertical_body_amounts_in_the_half_em_digit_font_use_times() {
        let line = StructuredTextLine {
            text: "2,360,160".into(),
            top_y: 100.0,
            left_x: 625.0,
            right_x: 657.0,
            alignment: ParagraphAlignment::Left,
            runs: vec![StructuredTextRun {
                text: "2,360,160".into(),
                style: StructuredTextStyle {
                    font_name: Some("ABCDEF+MFMingRailwayNum".into()),
                    font_size: 8.0,
                    source_bounds: Some(ParsedBounds {
                        x0: 625.0,
                        y0: 92.0,
                        x1: 657.0,
                        y1: 100.0,
                    }),
                    ..StructuredTextStyle::default()
                },
            }],
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
        };
        let xml = String::from_utf8(docx_rs::BuildXML::build(&vertical_line_runs(&line))).unwrap();
        assert!(xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
        // 横組みの行は読点が下の行に隠れるので、Timesにしない（官報 0250）。
        let xml =
            String::from_utf8(docx_rs::BuildXML::build(&structured_line_runs(&line))).unwrap();
        assert!(!xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
    }

    #[test]
    fn pdf_font_names_are_normalized_for_docx_renderers() {
        assert_eq!(
            docx_font_name_from_pdf_font_name("LTJAPV+HiraKakuProN-W3"),
            "Noto Sans CJK JP"
        );
        assert_eq!(
            docx_font_name_from_pdf_font_name("LTJAPV+KozGoPr6N-Medium"),
            "Noto Sans CJK JP"
        );
        assert_eq!(
            docx_font_name_from_pdf_font_name("AAAAAA+MS-PGothic"),
            "Arial Unicode MS"
        );
        assert_eq!(
            docx_font_name_from_pdf_font_name("AAAAAC+YuMincho-Regular"),
            "Hiragino Mincho ProN"
        );
        assert_eq!(docx_font_name_from_pdf_font_name("ArialMT"), "Arial");
        assert_eq!(docx_font_name_from_pdf_font_name("Helvetica-Bold"), "Arial");
        assert_eq!(
            docx_font_name_from_pdf_font_name("Helvetica-Oblique"),
            "Arial"
        );
        assert_eq!(
            docx_font_name_from_pdf_font_name("TimesNewRomanPSMT"),
            "Times New Roman"
        );
        assert_eq!(
            docx_font_name_from_pdf_font_name("Times New Roman,Bold"),
            "Times New Roman"
        );
        assert_eq!(
            docx_font_name_from_pdf_font_name("Times-BoldItalic"),
            "Times New Roman"
        );
        assert_eq!(
            docx_font_name_from_pdf_font_name("Courier-BoldOblique"),
            "Courier New"
        );
        assert_eq!(
            docx_font_stretch_from_pdf_font_name("AAAAAA+MS-PGothic"),
            Some(92)
        );
        assert_eq!(docx_font_stretch_from_pdf_font_name("YuMincho"), None);
    }

    #[test]
    fn table_font_selection_ignores_resource_handles_and_rejects_mixed_families() {
        assert_eq!(common_usable_pdf_font_name(["F4"]), None);
        assert_eq!(
            common_usable_pdf_font_name(["AAAAAC+YuMincho-Regular", "BBBBBB+YuMincho-Regular",]),
            Some("AAAAAC+YuMincho-Regular".to_string())
        );
        assert_eq!(
            common_usable_pdf_font_name(["YuMincho-Regular", "YuGothic-Regular"]),
            None
        );
    }
}

#[cfg(test)]
mod band_split_cut_tests {
    use super::*;

    fn text(body: &str, x0: f32, x1: f32, y: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: Some(y),
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0: y,
                x1,
                y1: y + 8.0,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 一部の高さだけを区切る縦罫線の左右に並んだ文字片は、その高さの中でだけ行を分ける
    /// （官報 0769 の財務表の段。分けないと左右の段の行が 1 行につながる）。
    #[test]
    fn rows_crossing_a_partial_band_rule_get_a_cut_inside_its_height() {
        let rule = ParsedBounds {
            x0: 241.0,
            y0: 46.0,
            x1: 241.0,
            y1: 362.0,
        };
        let (left, right) = (
            text("左の段の行", 90.0, 230.0, 357.0),
            text("右の段の行", 250.0, 293.0, 357.0),
        );
        let (above_left, above_right) = (
            text("上の行", 90.0, 230.0, 380.0),
            text("続き", 250.0, 300.0, 380.0),
        );
        let rows = vec![vec![&left, &right], vec![&above_left, &above_right]];
        let cuts = vec![Vec::new(), Vec::new()];
        let (split, rules) =
            band_split_cuts(&rows, &cuts, &[rule]).expect("one row crosses the rule");
        assert_eq!(split, vec![vec![241.0], Vec::new()]);
        assert_eq!(rules, vec![rule]);
        assert_eq!(band_split_cuts(&rows[1..], &cuts[1..], &[rule]), None);
    }
}
