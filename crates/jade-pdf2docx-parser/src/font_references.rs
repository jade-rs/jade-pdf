//! コメント・文字列・streamを除き、name直後の完全な間接参照を借用する。
use crate::syntax::{Lexer, Token, integer};

#[cfg(test)]
std::thread_local! {
    /// fallback試験で同じPDF本文を字句解析した回数を数える。
    pub(crate) static NAMED_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 追加配列を作らず、元入力のresource名と参照番号/世代を列挙する。
pub(crate) fn named(bytes: &[u8]) -> impl Iterator<Item = (&[u8], u32, u16)> {
    #[cfg(test)]
    NAMED_SCANS.with(|scans| scans.set(scans.get() + 1));
    let mut lexer = Lexer { bytes, cursor: 0 };
    let mut depth = 0usize;
    let mut dictionary_start = None;
    let mut stream_dictionary = None;
    std::iter::from_fn(move || {
        while let Some((token, span)) = lexer.next_spanned() {
            match token {
                Token::Name(name) => {
                    let mut value = lexer.clone();
                    if let Some(Token::Word(number)) = value.next()
                        && let Some(number) = integer(number).and_then(|n| u32::try_from(n).ok())
                        && let Some(Token::Word(generation)) = value.next()
                        && let Some(generation) =
                            integer(generation).and_then(|n| u16::try_from(n).ok())
                        && matches!(value.next(), Some(Token::Word(b"R")))
                    {
                        lexer = value;
                        return Some((name, number, generation));
                    }
                }
                Token::Open(dictionary) => {
                    if depth == 0 {
                        dictionary_start = dictionary.then_some(span.start);
                    }
                    depth += 1;
                }
                Token::Close(_) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        stream_dictionary = dictionary_start.take().map(|start| start..span.end);
                    }
                }
                Token::Word(b"stream") if depth == 0 => {
                    // streamを持たない辞書はLengthを探すために再走査しない。
                    let length = stream_dictionary
                        .take()
                        .and_then(|range| crate::metadata::value(&bytes[range], b"Length"))
                        .and_then(|value| integer(value.trim_ascii()));
                    lexer.skip_stream(length);
                }
                Token::Word(b"endobj") if depth == 0 => {
                    stream_dictionary = None;
                }
                _ => {}
            }
        }
        None
    })
}
