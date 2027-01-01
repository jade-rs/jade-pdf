//! multipart要求を、作業フォルダー内のPDFと出力形式へ変換する。
use crate::{ApiError, names};
use axum::extract::Multipart;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use tokio::io::AsyncWriteExt;

/// 1要求で受け付けるファイルの数の上限。
const MAX_FILES: usize = 100;

/// 出力できる形式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    /// Word文書。
    Docx,
    /// 解析結果のJSON。
    Json,
    /// Adobe PDF Extract APIと同じ項目名のJSON。
    Extract,
}

impl Format {
    /// 要求とCLIで使う名前。
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Json => "json",
            Self::Extract => "extract",
        }
    }

    /// 出力ファイルの拡張子。二種類のJSONが同じ名前にならないようにする。
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Extract => "extract.json",
            _ => self.name(),
        }
    }
}

/// 保存済みの一つの入力。
#[derive(Debug)]
pub(crate) struct Source {
    /// ZIPで使う、拡張子のない名前。
    pub(crate) name: String,
    /// 作業フォルダー内の番号付きPDF。
    pub(crate) path: PathBuf,
}

/// `file` と `formats` を読む。形式の省略時はDOCXにする。
pub(crate) async fn receive(
    mut form: Multipart,
    directory: &Path,
) -> Result<(Vec<Source>, Vec<Format>), ApiError> {
    let mut sources = Vec::new();
    let mut formats = Vec::new();
    let mut used = HashSet::new();
    while let Some(mut field) = form.next_field().await.map_err(invalid)? {
        match field.name() {
            Some("formats") => read_formats(&field.text().await.map_err(invalid)?, &mut formats)?,
            Some("file") => {
                if sources.len() == MAX_FILES {
                    return Err(ApiError::bad_request(format!(
                        "at most {MAX_FILES} files are allowed"
                    )));
                }
                let name = names::unique(
                    names::stem(field.file_name().unwrap_or_default()),
                    &mut used,
                );
                let path = directory.join(format!("{}.pdf", sources.len()));
                let mut file = tokio::fs::File::create(&path)
                    .await
                    .map_err(ApiError::internal)?;
                while let Some(chunk) = field.chunk().await.map_err(invalid)? {
                    file.write_all(&chunk).await.map_err(ApiError::internal)?;
                }
                file.flush().await.map_err(ApiError::internal)?;
                sources.push(Source { name, path });
            }
            name => {
                return Err(ApiError::bad_request(format!(
                    "unknown field: {}",
                    name.unwrap_or_default()
                )));
            }
        }
    }
    if sources.is_empty() {
        return Err(ApiError::bad_request("at least one `file` is required"));
    }
    if formats.is_empty() {
        formats.push(Format::Docx);
    }
    Ok((sources, formats))
}

/// 上限超過は413、形式の誤りは400としてaxumの判定を引き継ぐ。
fn invalid(error: axum::extract::multipart::MultipartError) -> ApiError {
    ApiError {
        status: error.status(),
        message: error.body_text(),
    }
}

/// カンマ区切りの形式を、重複なく追加する。
fn read_formats(value: &str, formats: &mut Vec<Format>) -> Result<(), ApiError> {
    for name in value.split(',').map(str::trim) {
        let format = [Format::Docx, Format::Json, Format::Extract]
            .into_iter()
            .find(|format| format.name() == name)
            .ok_or_else(|| ApiError::bad_request(format!("unsupported format: {name}")))?;
        if !formats.contains(&format) {
            formats.push(format);
        }
    }
    Ok(())
}
