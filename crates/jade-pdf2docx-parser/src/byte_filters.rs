//! 画素や本文を包むbyte filterの連鎖を、共通の展開予算で外側から順に復号する。
use super::{DecodeBudget, decode_zlib, image_ascii85, image_predictor};
use crate::{
    metadata,
    syntax::{Lexer, Token},
};

/// 一つのstreamへ適用できるfilter数。循環や過大な宣言を走査しない。
const MAX_FILTERS: usize = 8;

/// 画像形式に依存せず、byte列だけを復元するfilter。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ByteFilter {
    /// zlib圧縮。
    Flate,
    /// MSB-first LZW圧縮。
    Lzw,
    /// 85進表記。
    Ascii85,
    /// 16進表記。
    AsciiHex,
    /// byte単位のrun length圧縮。
    RunLength,
}

impl ByteFilter {
    /// 正式名だけを選び、未知のfilterを推測しない。
    pub(super) fn read(name: &[u8]) -> Option<Self> {
        [
            (b"FlateDecode".as_slice(), Self::Flate),
            (b"LZWDecode", Self::Lzw),
            (b"ASCII85Decode", Self::Ascii85),
            (b"ASCIIHexDecode", Self::AsciiHex),
            (b"RunLengthDecode", Self::RunLength),
        ]
        .into_iter()
        .find_map(|(expected, filter)| metadata::is_name(name, expected).then_some(filter))
    }

    /// 一段を復号し、圧縮filterだけに定義された予測差分も戻す。
    pub(super) fn decode(
        self,
        budget: &DecodeBudget,
        pdf: &[u8],
        parameters: &[u8],
        data: &[u8],
    ) -> Option<Vec<u8>> {
        let mut decoded = match self {
            Self::Flate => decode_zlib(data, budget)?,
            Self::Lzw => {
                let early = early_change(parameters)?;
                crate::decode::decode_lzw(data, budget, early)?
            }
            Self::Ascii85 => return image_ascii85::decode(data, budget),
            Self::AsciiHex => return ascii_hex(data, budget),
            Self::RunLength => return run_length(data, budget),
        };
        image_predictor::restore(budget, pdf, parameters, &mut decoded)?;
        Some(decoded)
    }
}

/// Filterの名前または名前配列を、宣言順に返す。
pub(super) fn names(dictionary: &[u8]) -> Option<Vec<&[u8]>> {
    let value = metadata::value(dictionary, b"Filter")?;
    let names = match metadata::array_values(value, MAX_FILTERS) {
        Some(names) => names,
        None => vec![value],
    };
    let named = |value: &&[u8]| {
        matches!(
            Lexer {
                bytes: value,
                cursor: 0
            }
            .next(),
            Some(Token::Name(_))
        )
    };
    (!names.is_empty() && names.iter().all(named)).then_some(names)
}

/// EarlyChangeを0/1だけ受け付け、省略時はPDFの既定値1を使う。
fn early_change(parameters: &[u8]) -> Option<u8> {
    match metadata::value(parameters, b"EarlyChange") {
        None => Some(1),
        Some(value) => match value.trim_ascii() {
            b"0" => Some(0),
            b"1" => Some(1),
            _ => None,
        },
    }
}

/// PDF空白を除いた16進数字を読み、奇数個なら末尾へ0を補う。
fn ascii_hex(data: &[u8], budget: &DecodeBudget) -> Option<Vec<u8>> {
    let length = data
        .iter()
        .take_while(|byte| **byte != b'>')
        .filter(|byte| byte.is_ascii_hexdigit())
        .count()
        .div_ceil(2);
    budget.charge_form_bytes(length)?;
    let mut output = budget.try_vector_capacity(length)?;
    let mut high = None;
    for (index, &byte) in data.iter().enumerate() {
        if index % 4096 == 0 && budget.is_stopped() {
            return None;
        }
        match byte {
            b'>' => break,
            0 | 9 | 10 | 12 | 13 | 32 => continue,
            _ => {}
        }
        let digit = char::from(byte).to_digit(16)? as u8;
        match high.take() {
            Some(value) => output.push(value << 4 | digit),
            None => high = Some(digit),
        }
    }
    if let Some(value) = high {
        output.push(value << 4);
    }
    Some(output)
}

/// EODまたは入力終端までrunを訪問し、途中で切れたrunは拒否する。
fn visit_runs(
    data: &[u8],
    budget: &DecodeBudget,
    mut emit: impl FnMut(&[u8], usize) -> Option<()>,
) -> Option<()> {
    let mut rest = data;
    while let Some((&length, tail)) = rest.split_first() {
        if budget.is_stopped() {
            return None;
        }
        let length = usize::from(length);
        if length == 128 {
            break;
        }
        let count = if length < 128 { length + 1 } else { 1 };
        let bytes = tail.get(..count)?;
        emit(bytes, if length < 128 { 1 } else { 257 - length })?;
        rest = &tail[count..];
    }
    Some(())
}

/// 展開後の長さを先に数え、予算を確認してからrunを復元する。
fn run_length(data: &[u8], budget: &DecodeBudget) -> Option<Vec<u8>> {
    let mut length = 0usize;
    visit_runs(data, budget, |bytes, repeat| {
        length = length.checked_add(bytes.len() * repeat)?;
        Some(())
    })?;
    budget.charge_form_bytes(length)?;
    let mut output = budget.try_vector_capacity(length)?;
    visit_runs(data, budget, |bytes, repeat| {
        for _ in 0..repeat {
            output.extend_from_slice(bytes);
        }
        Some(())
    })?;
    Some(output)
}

/// 16進・run length、または他のfilterと重ねたLZWを含み、全段を復号できる本文だけを処理対象にする。
pub(super) fn handles_content(dictionary: &[u8]) -> bool {
    names(dictionary).is_some_and(|names| {
        let mut extended = false;
        names.iter().all(|name| {
            let filter = ByteFilter::read(name);
            extended |= matches!(filter, Some(ByteFilter::AsciiHex | ByteFilter::RunLength))
                || (names.len() > 1 && filter == Some(ByteFilter::Lzw));
            filter.is_some()
        }) && extended
    })
}

/// 本文streamの全filterを直接parameterだけで復号し、破損を空白の成功にしない。
pub(super) fn decode_content(
    budget: &DecodeBudget,
    dictionary: &[u8],
    data: &[u8],
) -> Option<Vec<u8>> {
    let decoded = decode_direct_chain(budget, dictionary, data);
    if decoded.is_none() {
        budget.reject_content(
            std::io::ErrorKind::InvalidData,
            "invalid or unsupported content filter chain",
        );
    }
    decoded
}

/// 間接参照のないparameterを各段へ対応付け、外側から復号する。
fn decode_direct_chain(budget: &DecodeBudget, dictionary: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let names = names(dictionary)?;
    let parameters = metadata::value(dictionary, b"DecodeParms");
    let entries = parameters.and_then(|value| metadata::array_values(value, MAX_FILTERS));
    if entries
        .as_ref()
        .is_some_and(|entries| entries.len() != names.len())
        || (entries.is_none()
            && names.len() > 1
            && parameters.is_some_and(|value| !crate::page_attributes::is_null(value)))
    {
        return None;
    }
    let mut current = std::borrow::Cow::Borrowed(data);
    for (index, name) in names.iter().enumerate() {
        let value = entries
            .as_ref()
            .map_or(parameters, |entries| entries.get(index).copied());
        let value = match value {
            Some(value) if !crate::page_attributes::is_null(value) => {
                if !metadata::dictionary_entries_complete(value) {
                    return None;
                }
                value
            }
            _ => b"<< >>",
        };
        current = ByteFilter::read(name)?
            .decode(budget, &[], value, &current)?
            .into();
    }
    Some(current.into_owned())
}

#[cfg(test)]
#[path = "byte_filters_tests.rs"]
mod tests;
