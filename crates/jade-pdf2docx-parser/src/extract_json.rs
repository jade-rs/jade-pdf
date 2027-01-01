//! Adobe PDF Extract APIが公開する構造化JSONと同じ項目名で、文書の要素を読み書きする。
//!
//! 画像はJSONだけで受け渡せるように、独自の項目 `png_base64` へ入れる。
use crate::{
    DocumentJsonError, ParseLimits, ParsedBounds, ParsedDocument, ParsedGraphicElement,
    ParsedImageElement, ParsedPage, ParsedTextElement, PdfProperties, PdfVersion, QualityReport,
    limits::check_limit,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    io::{Read, Write},
};

/// 書き出す文書全体。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExtractDocument {
    /// 形式の版。
    pub version: ExtractVersion,
    /// 文書属性。
    pub extended_metadata: ExtractMetadata,
    /// 読む順に並んだ要素。
    pub elements: Vec<ExtractElement>,
    /// ページ寸法。
    pub pages: Vec<ExtractPage>,
}

/// 形式の版。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExtractVersion {
    /// 公開スキーマの版。
    pub schema: String,
}

/// 文書属性。
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ExtractMetadata {
    /// 作成時から変わらないファイル識別子。
    #[serde(rename = "ID_permanent")]
    pub id_permanent: String,
    /// 保存ごとに変わるファイル識別子。
    #[serde(rename = "ID_instance")]
    pub id_instance: String,
    /// PDFの版。
    pub pdf_version: String,
    /// PDF/Aの宣言。
    pub pdfa_compliance_level: String,
    /// PDF/UAの宣言。
    pub pdfua_compliance_level: String,
    /// 暗号化されているか。
    pub is_encrypted: bool,
    /// AcroFormの入力欄を持つか。
    pub has_acroform: bool,
    /// XFAフォームを持つか。
    #[serde(rename = "is_XFA")]
    pub is_xfa: bool,
    /// 電子署名を持つか。
    pub is_digitally_signed: bool,
    /// 認証署名を持つか。
    pub is_certified: bool,
    /// 添付ファイルを持つか。
    pub has_embedded_files: bool,
    /// 主要な言語。
    pub language: String,
    /// ページ数。
    pub page_count: usize,
}

impl ExtractMetadata {
    /// 解析結果と文書属性から作る。
    pub fn new(document: &ParsedDocument, properties: &PdfProperties) -> Self {
        let text = |value: &Option<String>| value.clone().unwrap_or_default();
        Self {
            id_permanent: text(&properties.permanent_id),
            id_instance: text(&properties.instance_id),
            pdf_version: format!("{}.{}", document.version.major, document.version.minor),
            pdfa_compliance_level: text(&properties.pdf_a),
            pdfua_compliance_level: text(&properties.pdf_ua),
            is_encrypted: properties.encrypted,
            has_acroform: properties.acro_form,
            is_xfa: properties.xfa,
            is_digitally_signed: properties.signatures > 0,
            is_certified: properties.certified,
            has_embedded_files: properties.attachments > 0,
            language: text(&properties.language),
            page_count: document.page_count,
        }
    }
}

/// 変換に使う項目だけを読む入力。属性の書き方は出力元で異なるので、版だけを見る。
#[derive(Deserialize)]
struct Input {
    /// 文書属性。
    #[serde(default)]
    extended_metadata: InputMetadata,
    /// 読む順に並んだ要素。
    elements: Vec<ExtractElement>,
    /// ページ寸法。
    pages: Vec<ExtractPage>,
}

/// 変換に使う文書属性。
#[derive(Default, Deserialize)]
#[serde(default)]
struct InputMetadata {
    /// PDFの版。
    pdf_version: String,
}

/// ページ寸法。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractPage {
    /// 0始まりのページ番号。
    pub page_number: usize,
    /// 回転前の幅（pt）。
    pub width: f32,
    /// 回転前の高さ（pt）。
    pub height: f32,
    /// 時計回りの回転角度。
    #[serde(default)]
    pub rotation: i32,
}

/// 本文・表・図の一要素。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ExtractElement {
    /// 文書構造上の場所。
    pub path: String,
    /// 0始まりのページ番号。
    pub page: usize,
    /// 左・下・右・上。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<[f32; 4]>,
    /// 本文。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// 文字の大きさ（pt）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<f32>,
    /// 書体。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<ExtractFont>,
    /// 表とセルの属性。
    #[serde(rename = "attributes", skip_serializing_if = "Option::is_none")]
    pub attributes: Option<ExtractAttributes>,
    /// 画像のPNG。公開スキーマにはない独自の項目。
    #[serde(
        rename = "png_base64",
        with = "png",
        skip_serializing_if = "Option::is_none"
    )]
    pub png: Option<Vec<u8>>,
}

/// 書体。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtractFont {
    /// PDF内の書体名。
    pub name: String,
    /// subsetの接頭辞を除いた名前。
    pub family_name: String,
    /// 一部の字だけを埋め込んだ書体か。
    pub subset: bool,
    /// 太さ。不明なら省く。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<u16>,
}

impl ExtractFont {
    /// PDF内の書体名から作る。
    pub fn new(name: &str, weight: Option<u16>) -> Self {
        let family = name.split_once('+').map(|(_, family)| family);
        Self {
            name: name.into(),
            family_name: family.unwrap_or(name).into(),
            subset: family.is_some(),
            weight,
        }
    }
}

/// 表とセルの属性。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ExtractAttributes {
    /// 罫線の矩形。左・下・右・上。
    #[serde(rename = "BBox", skip_serializing_if = "Option::is_none")]
    pub bbox: Option<[f32; 4]>,
    /// 表の行数。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_row: Option<usize>,
    /// 表の列数。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub num_col: Option<usize>,
    /// セルの0始まりの行。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_index: Option<usize>,
    /// セルの0始まりの列。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub col_index: Option<usize>,
    /// 縦に結合した行数。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_span: Option<usize>,
    /// 横に結合した列数。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub col_span: Option<usize>,
}

/// 文書を一つのJSONオブジェクトとして書き出す。
pub fn write_extract_json(
    document: &ExtractDocument,
    mut output: impl Write,
) -> Result<(), DocumentJsonError> {
    serde_json::to_writer(&mut output, document).map_err(DocumentJsonError::Syntax)?;
    output.flush().map_err(DocumentJsonError::Io)
}

/// JSONから、DOCXへ変換できる解析結果を作る。
/// Adobeの出力のように画像の実体を別ファイルに持つJSONでは、その画像を省く。
pub fn read_extract_json(
    input: impl Read,
    limits: &ParseLimits,
) -> Result<ParsedDocument, DocumentJsonError> {
    let limit = limits.max_total_decoded_bytes;
    let mut bytes = Vec::new();
    input
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(DocumentJsonError::Io)?;
    let checked = |resource, actual: usize, limit| {
        check_limit(resource, actual as u64, limit).map_err(DocumentJsonError::Limit)
    };
    checked("document JSON bytes", bytes.len(), limit)?;
    let source: Input = serde_json::from_slice(&bytes).map_err(DocumentJsonError::Syntax)?;
    checked("page count", source.pages.len(), limits.max_pages as u64)?;
    let known: HashSet<_> = source.pages.iter().map(|page| page.page_number).collect();
    if known.len() != source.pages.len() || known.iter().any(|page| *page >= known.len()) {
        return Err(DocumentJsonError::InvalidDocument(
            "pages must be numbered from zero without gaps",
        ));
    }
    let mut parsed = ParsedDocument {
        quality: QualityReport::default(),
        path: Default::default(),
        byte_len: bytes.len(),
        header: format!("%PDF-{}", source.extended_metadata.pdf_version),
        version: version(&source.extended_metadata.pdf_version),
        page_count: source.pages.len(),
        pages: source
            .pages
            .iter()
            .map(|page| ParsedPage {
                page_number: page.page_number,
                width: page.width,
                height: page.height,
                rotation: page.rotation,
            })
            .collect(),
        graphics: Vec::new(),
        fills: Vec::new(),
        source_diagonals: Vec::new(),
        text_elements: Vec::new(),
        image_elements: Vec::new(),
        embedded_fonts: Vec::new(),
        text_preview: String::new(),
    };
    let mut rules = HashSet::new();
    for element in source.elements {
        if !known.contains(&element.page) {
            return Err(DocumentJsonError::InvalidDocument(
                "element refers to a missing page",
            ));
        }
        let has_text = element
            .text
            .as_deref()
            .is_some_and(|text| !text.trim().is_empty());
        if has_text && element.bounds.and_then(text_area).is_none() {
            return Err(DocumentJsonError::InvalidDocument(
                "text needs Bounds ordered as left, bottom, right, top",
            ));
        }
        add(&mut parsed, element, &mut rules);
    }
    parsed.text_preview = parsed
        .text_elements
        .iter()
        .map(|element| element.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    Ok(parsed)
}

/// `主.副` の版を読み、読めなければ一般的な1.7とする。
fn version(text: &str) -> PdfVersion {
    text.split_once('.')
        .and_then(|(major, minor)| {
            Some(PdfVersion {
                major: major.parse().ok()?,
                minor: minor.parse().ok()?,
            })
        })
        .unwrap_or(PdfVersion { major: 1, minor: 7 })
}

/// 一要素を、文字・セルの罫線・画像として加える。
fn add(parsed: &mut ParsedDocument, element: ExtractElement, rules: &mut HashSet<[u32; 5]>) {
    let page = element.page;
    let last = element.path.rsplit('/').next().unwrap_or_default();
    if last.starts_with("TD") || last.starts_with("TH") {
        let attributes = element.attributes.as_ref();
        if let Some(cell) = attributes.and_then(|value| value.bbox).and_then(rectangle) {
            for bounds in [
                ParsedBounds {
                    y1: cell.y0,
                    ..cell
                },
                ParsedBounds {
                    y0: cell.y1,
                    ..cell
                },
                ParsedBounds {
                    x1: cell.x0,
                    ..cell
                },
                ParsedBounds {
                    x0: cell.x1,
                    ..cell
                },
            ] {
                let key = [bounds.x0, bounds.y0, bounds.x1, bounds.y1].map(f32::to_bits);
                // 隣り合うセルが共有する辺は一度だけ引く。
                if rules.insert([page as u32, key[0], key[1], key[2], key[3]]) {
                    parsed.graphics.push(ParsedGraphicElement {
                        page,
                        bounds,
                        stroke_width: 0.5,
                        dashed: false,
                    });
                }
            }
        }
    }
    if let Some(bounds) = element.bounds.and_then(rectangle)
        && let Some(png_bytes) = element
            .png
            .filter(|png| png.len() >= 24 && png.starts_with(b"\x89PNG\r\n\x1a\n"))
    {
        let size =
            |at: usize| u32::from_be_bytes([0, 1, 2, 3].map(|offset| png_bytes[at + offset]));
        parsed.image_elements.push(ParsedImageElement {
            page,
            bounds,
            width_px: size(16),
            height_px: size(20),
            png_bytes,
            floating: false,
            first_page_paint: false,
            rotation_degrees: 0,
        });
    }
    let Some(text) = element.text.filter(|text| !text.trim().is_empty()) else {
        return;
    };
    let Some(bounds) = element.bounds.and_then(text_area) else {
        return;
    };
    let lines: Vec<_> = text.lines().collect();
    let pitch = (bounds.y1 - bounds.y0) / lines.len() as f32;
    let font_size = element
        .text_size
        .filter(|size| size.is_finite() && *size > 0.0)
        .unwrap_or(pitch);
    for (index, line) in lines.into_iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let top = bounds.y1 - pitch * index as f32;
        parsed.text_elements.push(ParsedTextElement {
            source_background: None,
            baseline_y: None,
            page,
            bounds: ParsedBounds {
                y0: top - font_size,
                y1: top,
                ..bounds
            },
            font_size,
            font_weight: element.font.as_ref().and_then(|font| font.weight),
            fill_stroke_width: None,
            font_name: element
                .font
                .as_ref()
                .map(|font| font.name.clone())
                .filter(|name| !name.is_empty()),
            fill_color: None,
            text: line.into(),
            underline: None,
            horizontal_scale: None,
        });
    }
}

/// 本文の範囲を返す。結合文字だけの行は送り幅がないので、幅0も認める。
fn text_area([x0, y0, x1, y1]: [f32; 4]) -> Option<ParsedBounds> {
    let finite = [x0, y0, x1, y1].into_iter().all(f32::is_finite);
    (finite && x0 <= x1 && y0 < y1).then_some(ParsedBounds { x0, y0, x1, y1 })
}

/// 有限で正の大きさを持つ矩形だけを返す。
fn rectangle([x0, y0, x1, y1]: [f32; 4]) -> Option<ParsedBounds> {
    let finite = [x0, y0, x1, y1].into_iter().all(f32::is_finite);
    (finite && x0 < x1 && y0 < y1).then_some(ParsedBounds { x0, y0, x1, y1 })
}

/// 省略できるPNGをBase64文字列で表す。
mod png {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

    /// PNGを標準のBase64で書く。
    pub(super) fn serialize<S: Serializer>(
        value: &Option<Vec<u8>>,
        output: S,
    ) -> Result<S::Ok, S::Error> {
        value
            .as_ref()
            .map(|bytes| STANDARD.encode(bytes))
            .serialize(output)
    }

    /// 標準のBase64だけを受け付ける。
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        input: D,
    ) -> Result<Option<Vec<u8>>, D::Error> {
        Option::<String>::deserialize(input)?
            .map(|text| STANDARD.decode(text).map_err(D::Error::custom))
            .transpose()
    }
}
