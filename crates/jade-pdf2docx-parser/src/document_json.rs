//! 解析結果と、Word変換に使う原本の根拠をJSONで保存・復元する。
use crate::{ParseError, ParseLimits, ParsedBounds, ParsedDocument, SourceCharacterSpacing};
use serde::{Deserialize, Serialize};
use std::{
    fmt::{Display, Formatter},
    io::{Read, Write},
};

/// 他のJSONと区別する形式名。
const FORMAT: &str = "jade-pdf-document";
/// 互換性のない変更をしたときに上げる形式番号。
const VERSION: u32 = 1;

/// 中間JSONの読み書きに失敗した理由。
#[derive(Debug)]
pub enum DocumentJsonError {
    /// 入出力の失敗。
    Io(std::io::Error),
    /// JSONの構文か、項目の型が合わない。
    Syntax(serde_json::Error),
    /// この版が扱う形式ではない。
    UnsupportedFormat {
        /// 入力に書かれていた形式名。
        format: String,
        /// 入力に書かれていた形式番号。
        version: u32,
    },
    /// 値の組合せが文書として成立しない。
    InvalidDocument(&'static str),
    /// 入力またはページ数が上限を超えた。
    Limit(ParseError),
}

impl Display for DocumentJsonError {
    /// 失敗の原因を表示する。
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "document JSON I/O: {error}"),
            Self::Syntax(error) => write!(f, "invalid document JSON: {error}"),
            Self::UnsupportedFormat { format, version } => write!(
                f,
                "unsupported document JSON: format {format:?} version {version}"
            ),
            Self::InvalidDocument(reason) => write!(f, "invalid document JSON: {reason}"),
            Self::Limit(error) => write!(f, "document JSON: {error}"),
        }
    }
}

impl std::error::Error for DocumentJsonError {}

/// 本体を読む前に確かめる見出し。
#[derive(Deserialize)]
struct Header {
    /// 形式名。
    format: String,
    /// 形式番号。
    version: u32,
}

/// 一つの画像またはページ全体を文字認識した結果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageRecognition {
    /// 0始まりのページ番号。
    pub page: usize,
    /// 認識した画像の `image_elements` 内の位置。ページ全体を認識したときは持たない。
    pub image: Option<usize>,
    /// 認識の結論。
    pub state: RecognitionState,
    /// 読む順に並んだ行。
    pub lines: Vec<RecognizedLine>,
}

/// 認識の結論。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecognitionState {
    /// 文字を認識した。
    Text,
    /// 全白の画像と確認した。
    Blank,
    /// 文字を見つけられず、白紙とも確認していない。
    NoText,
}

/// 認識した一行。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecognizedLine {
    /// 認識した本文。
    pub text: String,
    /// ほかの文字と同じ座標系の矩形。
    pub bounds: Option<ParsedBounds>,
}

/// 保存した解析結果。
#[derive(Serialize, Deserialize)]
pub struct SavedDocument {
    /// ページ・文字・画像・罫線。
    pub document: ParsedDocument,
    /// Wordの配置に使う、原本の字間や描画の根拠。
    pub layout: SourceCharacterSpacing,
    /// 文字認識の結果。認識していなければ空にする。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recognition: Vec<PageRecognition>,
}

/// 保存時に借用する全体。
#[derive(Serialize)]
struct Output<'a, P> {
    /// 形式名。
    format: &'static str,
    /// 形式番号。
    version: u32,
    /// 署名・フォームなどの文書属性。変換には使わない。
    #[serde(skip_serializing_if = "Option::is_none")]
    properties: Option<&'a P>,
    /// 解析と文字認識の結果。
    #[serde(flatten)]
    saved: &'a SavedDocument,
}

/// 解析結果を一つのJSONオブジェクトとして書き出す。
/// `properties` には、読み込み時に無視される文書属性を添えられる。
pub fn write_document_json(
    properties: Option<&impl Serialize>,
    saved: &SavedDocument,
    mut output: impl Write,
) -> Result<(), DocumentJsonError> {
    serde_json::to_writer(
        &mut output,
        &Output {
            format: FORMAT,
            version: VERSION,
            properties,
            saved,
        },
    )
    .map_err(DocumentJsonError::Syntax)?;
    output.flush().map_err(DocumentJsonError::Io)
}

/// JSONから解析結果を復元する。画像を含むので、入力は展開量の累積上限で制限する。
pub fn read_document_json(
    input: impl Read,
    limits: &ParseLimits,
) -> Result<SavedDocument, DocumentJsonError> {
    let limit = limits.max_total_decoded_bytes;
    let mut bytes = Vec::new();
    input
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(DocumentJsonError::Io)?;
    check("document JSON bytes", bytes.len() as u64, limit)?;
    let header: Header = serde_json::from_slice(&bytes).map_err(DocumentJsonError::Syntax)?;
    if header.format != FORMAT || header.version != VERSION {
        return Err(DocumentJsonError::UnsupportedFormat {
            format: header.format,
            version: header.version,
        });
    }
    let saved: SavedDocument = serde_json::from_slice(&bytes).map_err(DocumentJsonError::Syntax)?;
    let document = &saved.document;
    let pages = document.pages.iter().map(|page| page.page_number);
    let highest = pages.max().map_or(0, |page| page.saturating_add(1));
    let count = document.page_count.max(highest).max(document.pages.len());
    check("page count", count as u64, limits.max_pages as u64)?;
    if document.page_count < highest {
        return Err(DocumentJsonError::InvalidDocument(
            "page number is outside page_count",
        ));
    }
    if !saved.layout.fits(document.text_elements.len()) {
        return Err(DocumentJsonError::InvalidDocument(
            "layout refers to missing text elements",
        ));
    }
    let known = |entry: &PageRecognition| {
        let image = entry.image.map(|index| document.image_elements.get(index));
        document
            .pages
            .iter()
            .any(|page| page.page_number == entry.page)
            && image.is_none_or(|image| image.is_some_and(|image| image.page == entry.page))
    };
    if !saved.recognition.iter().all(known) {
        return Err(DocumentJsonError::InvalidDocument(
            "recognition refers to a missing page or image",
        ));
    }
    Ok(saved)
}

/// 上限超過を解析時と同じ資源エラーで返す。
fn check(resource: &'static str, actual: u64, limit: u64) -> Result<(), DocumentJsonError> {
    crate::limits::check_limit(resource, actual, limit).map_err(DocumentJsonError::Limit)
}

/// 画像とfontのbyte列をBase64文字列で表す。
pub(crate) mod base64_bytes {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    /// byte列を標準のBase64で書く。
    pub(crate) fn serialize<S: Serializer>(bytes: &[u8], output: S) -> Result<S::Ok, S::Error> {
        output.serialize_str(&STANDARD.encode(bytes))
    }

    /// 標準のBase64だけを受け付ける。
    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<u8>, D::Error> {
        STANDARD
            .decode(String::deserialize(input)?)
            .map_err(D::Error::custom)
    }
}

#[cfg(test)]
#[path = "document_json_tests.rs"]
mod tests;
