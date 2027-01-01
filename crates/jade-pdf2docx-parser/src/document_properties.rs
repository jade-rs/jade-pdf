//! 署名・フォーム・添付・準拠規格など、本文以外の文書属性を読む。
use super::{OpenDocument, missing_objects, rewrite};
use crate::{
    ParseError, ParseOptions, decode::DecodeBudget, limits::check_limit, metadata,
    object_index::Objects,
};
use std::path::Path;

/// 本文の変換では使わない、文書全体の属性。
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct PdfProperties {
    /// 暗号化されているか。
    pub encrypted: bool,
    /// AcroFormの入力欄を持つか。
    pub acro_form: bool,
    /// XFAフォームを持つか。
    pub xfa: bool,
    /// 電子署名の数。
    pub signatures: usize,
    /// 変更範囲を制限する認証署名があるか。
    pub certified: bool,
    /// 添付ファイルの数。
    pub attachments: usize,
    /// 論理構造のtagを持つか。
    pub tagged: bool,
    /// 文書の主要な言語。
    pub language: Option<String>,
    /// PDF/Aの部番号と適合水準（例: `2B`）。宣言を写すだけで、適合は検証しない。
    pub pdf_a: Option<String>,
    /// PDF/UAの部番号。宣言を写すだけで、適合は検証しない。
    pub pdf_ua: Option<String>,
    /// Adobe拡張の基準版と拡張水準（例: `1.7-3`）。
    pub adobe_extension: Option<String>,
    /// 作成時から変わらないファイル識別子の16進表記。
    pub permanent_id: Option<String>,
    /// 保存ごとに変わるファイル識別子の16進表記。
    pub instance_id: Option<String>,
}

/// PDFファイルの文書属性を読む。暗号化と入力上限の扱いは解析時と同じにする。
pub fn read_pdf_properties(
    path: impl AsRef<Path>,
    options: &ParseOptions,
) -> Result<PdfProperties, ParseError> {
    let path = path.as_ref();
    let limits = &options.limits;
    let mut budget = DecodeBudget::with_cancellation(limits, options.cancellation.as_ref());
    budget.allow_copy_restricted = options.allow_copy_restricted;
    let input = crate::input::read(std::fs::File::open(path)?, limits, &budget)?;
    check_limit("input bytes", input.len() as u64, limits.max_input_bytes)?;
    let mut properties = native(path, &input)?;
    // SDKで平文かつ非圧縮のobjectへ直してから、catalogの宣言を読む。
    if let Ok(saved) = rewrite(path, &input, limits, &budget, true) {
        declared(&budget, &saved, &mut properties);
    }
    budget.check()?;
    Ok(properties)
}

/// SDKが直接返す属性を読む。
fn native(path: &Path, input: &[u8]) -> Result<PdfProperties, ParseError> {
    let pdfium = super::super::library::bind(path)?;
    let bindings = pdfium.bindings();
    let handle = bindings.FPDF_LoadMemDocument64(input, None);
    if handle.is_null() {
        return Err(ParseError::UnsupportedEncryption { path: path.into() });
    }
    let document = OpenDocument {
        bindings,
        handle,
        _input: input,
    };
    let form = bindings.FPDF_GetFormType(document.handle);
    let signatures = bindings.FPDF_GetSignatureCount(document.handle).max(0);
    let identifier = |kind| {
        let mut buffer = [0u8; 256];
        let length = bindings.FPDF_GetFileIdentifier(
            document.handle,
            kind,
            buffer.as_mut_ptr().cast(),
            buffer.len() as _,
        ) as usize;
        // 長さには終端のNULを含む。bufferより長い識別子は切り詰めず省く。
        let bytes = buffer.get(..length.checked_sub(1)?)?;
        (!bytes.is_empty()).then(|| bytes.iter().map(|byte| format!("{byte:02X}")).collect())
    };
    Ok(PdfProperties {
        encrypted: bindings.FPDF_GetSecurityHandlerRevision(document.handle) != -1,
        acro_form: form > 0,
        xfa: form > 1,
        signatures: signatures as usize,
        certified: (0..signatures).any(|index| {
            let signature = bindings.FPDF_GetSignatureObject(document.handle, index);
            !signature.is_null() && bindings.FPDFSignatureObj_GetDocMDPPermission(signature) != 0
        }),
        attachments: bindings.FPDFDoc_GetAttachmentCount(document.handle).max(0) as usize,
        tagged: bindings.is_true(bindings.FPDFCatalog_IsTagged(document.handle)),
        permanent_id: identifier(0),
        instance_id: identifier(1),
        ..Default::default()
    })
}

/// catalogとXMPに書かれた宣言を読む。読めない項目は省略のまま残す。
fn declared(budget: &DecodeBudget, saved: &[u8], properties: &mut PdfProperties) -> Option<()> {
    let ((root, _), _) = missing_objects::trailer(saved)?;
    let masked = crate::text::pdf_bytes_without_stream_payloads(budget, saved);
    let objects = crate::object_index::build(budget, &masked)?;
    let (_, catalog) = *objects.get(&root)?;
    properties.language = attribute(&objects, catalog, b"Lang").and_then(text);
    properties.adobe_extension = adobe_extension(&objects, catalog);
    let number = metadata::reference(metadata::value(catalog, b"Metadata")?)?;
    let offsets = crate::parser::stream_object_offsets(budget, saved);
    let xmp = crate::parser::form_stream_payload(budget, saved, number, &offsets)?;
    let xmp = String::from_utf8_lossy(&xmp);
    properties.pdf_a = xmp_value(&xmp, "pdfaid:part")
        .map(|part| part + &xmp_value(&xmp, "pdfaid:conformance").unwrap_or_default());
    properties.pdf_ua = xmp_value(&xmp, "pdfuaid:part");
    Some(())
}

/// 辞書の属性を一段だけ参照解決する。
fn attribute<'a>(objects: &Objects<'a>, dictionary: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let value = metadata::value(dictionary, key)?;
    match metadata::reference(value) {
        Some(number) => objects.get(&number).map(|(_, body)| *body),
        None => Some(value),
    }
}

/// Adobe拡張の基準版と水準をつなげる。
fn adobe_extension(objects: &Objects<'_>, catalog: &[u8]) -> Option<String> {
    let extensions = attribute(objects, catalog, b"Extensions")?;
    let adobe = attribute(objects, extensions, b"ADBE")?;
    let base = metadata::value(adobe, b"BaseVersion")?
        .trim_ascii()
        .strip_prefix(b"/")?;
    let level = metadata::value(adobe, b"ExtensionLevel")?.trim_ascii();
    Some(format!(
        "{}-{}",
        std::str::from_utf8(base).ok()?,
        std::str::from_utf8(level).ok()?
    ))
}

/// PDFの文字列を、BOMがあればUTF-16BE、なければ1 byte文字として読む。
fn text(value: &[u8]) -> Option<String> {
    let mut bytes = Vec::new();
    crate::pdf_binary_string::visit_string(value, |byte| {
        bytes.push(byte);
        Some(())
    })?;
    let text = match bytes.strip_prefix(&[0xFE, 0xFF]) {
        Some(utf16) => {
            let units = utf16
                .chunks_exact(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]));
            char::decode_utf16(units).collect::<Result<_, _>>().ok()?
        }
        None => bytes.iter().copied().map(char::from).collect::<String>(),
    };
    (!text.is_empty()).then_some(text)
}

/// XMPの項目を、属性形式と要素形式のどちらからでも読む。
fn xmp_value(xmp: &str, name: &str) -> Option<String> {
    xmp.match_indices(name).find_map(|(start, _)| {
        let rest = xmp[start + name.len()..].trim_start();
        let value = if let Some(element) = rest.strip_prefix('>') {
            element.split('<').next()?
        } else {
            let quoted = rest.strip_prefix('=')?.trim_start();
            let quote = quoted.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            quoted[1..].split(quote).next()?
        };
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

#[cfg(test)]
#[path = "document_properties_tests.rs"]
mod tests;
