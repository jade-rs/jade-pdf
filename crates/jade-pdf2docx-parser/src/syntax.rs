/// stream 本文・コメント・文字列を除外するための最小字句。
#[derive(Clone, Copy)]
pub(crate) enum Token<'a> {
    /// PDF 名の未展開 byte 列。
    Name(&'a [u8]),
    /// 数字または keyword。
    Word(&'a [u8]),
    /// dictionary（true）または array（false）の開始。
    Open(bool),
    /// dictionary（true）または array（false）の終了。
    Close(bool),
    /// 内容を読み飛ばした文字列など。
    Other,
}

/// バイト列を追加コピーせずに読む字句走査器。
#[derive(Clone)]
pub(crate) struct Lexer<'a> {
    /// 解析対象。
    pub(crate) bytes: &'a [u8],
    /// 次に読む位置。
    pub(crate) cursor: usize,
}

impl<'a> Lexer<'a> {
    /// コメントと空白を除き、次の字句を読む。
    pub(crate) fn next(&mut self) -> Option<Token<'a>> {
        self.skip_trivia();
        self.next_token()
    }

    /// 空白とコメントを除いた現在位置から字句を読む。
    fn next_token(&mut self) -> Option<Token<'a>> {
        let start = self.cursor;
        let first = *self.bytes.get(start)?;
        self.cursor += 1;
        match first {
            b'(' => {
                let mut depth = 1usize;
                while let Some(&byte) = self.bytes.get(self.cursor) {
                    self.cursor += 1;
                    match byte {
                        b'\\' => self.cursor = (self.cursor + 1).min(self.bytes.len()),
                        b'(' => depth += 1,
                        b')' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                Some(Token::Other)
            }
            b'<' if self.bytes.get(self.cursor) == Some(&b'<') => {
                self.cursor += 1;
                Some(Token::Open(true))
            }
            b'>' if self.bytes.get(self.cursor) == Some(&b'>') => {
                self.cursor += 1;
                Some(Token::Close(true))
            }
            b'<' => {
                while self.bytes.get(self.cursor).is_some_and(|b| *b != b'>') {
                    self.cursor += 1;
                }
                self.cursor = (self.cursor + 1).min(self.bytes.len());
                Some(Token::Other)
            }
            b'[' => Some(Token::Open(false)),
            b']' => Some(Token::Close(false)),
            b'/' => {
                while self.bytes.get(self.cursor).is_some_and(|b| !delimiter(*b)) {
                    self.cursor += 1;
                }
                Some(Token::Name(&self.bytes[start + 1..self.cursor]))
            }
            byte if delimiter(byte) => Some(Token::Other),
            _ => {
                while self.bytes.get(self.cursor).is_some_and(|b| !delimiter(*b)) {
                    self.cursor += 1;
                }
                Some(Token::Word(&self.bytes[start..self.cursor]))
            }
        }
    }

    /// 空白・コメントを含まない字句と、その元入力内の範囲を返す。
    pub(crate) fn next_spanned(&mut self) -> Option<(Token<'a>, std::ops::Range<usize>)> {
        self.skip_trivia();
        let start = self.cursor;
        let token = self.next_token()?;
        Some((token, start..self.cursor))
    }

    /// 字句前の空白とコメントを読み飛ばす。
    fn skip_trivia(&mut self) {
        while let Some(&byte) = self.bytes.get(self.cursor) {
            if whitespace(byte) {
                self.cursor += 1;
            } else if byte == b'%' {
                while self
                    .bytes
                    .get(self.cursor)
                    .is_some_and(|b| !matches!(b, b'\r' | b'\n'))
                {
                    self.cursor += 1;
                }
            } else {
                break;
            }
        }
    }

    /// stream keyword に続く CR/LF を除いた本文開始位置を返す。
    pub(crate) fn stream_data_start(&self) -> usize {
        let mut start = self.cursor;
        if self.bytes.get(start) == Some(&b'\r') {
            start += 1;
        }
        if self.bytes.get(start) == Some(&b'\n') {
            start += 1;
        }
        start
    }

    /// length があればそれを使い、正しい境界を確認できたか返す。未解決なら marker を探す。
    pub(crate) fn skip_stream(&mut self, length: Option<usize>) -> bool {
        self.cursor = self.stream_data_start();
        if let Some(end) = length
            .and_then(|n| self.cursor.checked_add(n))
            .filter(|end| *end <= self.bytes.len())
        {
            let mut marker = end;
            while self.bytes.get(marker).is_some_and(|b| whitespace(*b)) {
                marker += 1;
            }
            if self.bytes[marker..].starts_with(b"endstream")
                && self
                    .bytes
                    .get(marker + 9)
                    .is_none_or(|byte| delimiter(*byte))
            {
                self.cursor = marker + b"endstream".len();
                return true;
            }
        }
        self.cursor = self.bytes[self.cursor..]
            .windows(9)
            .position(|w| w == b"endstream")
            .map_or(self.bytes.len(), |offset| self.cursor + offset + 9);
        false
    }
}

/// PDF の空白（NUL を含む）かを判定する。
pub(crate) const fn whitespace(byte: u8) -> bool {
    matches!(byte, 0 | b'\t' | b'\n' | 12 | b'\r' | b' ')
}

/// 頻繁に読む字句境界の判定を、すべてのbyteについてコンパイル時に計算する。
const DELIMITERS: [bool; 256] = {
    let mut table = [false; 256];
    let mut index = 0;
    while index < table.len() {
        let byte = index as u8;
        table[index] = whitespace(byte)
            || matches!(
                byte,
                b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
            );
        index += 1;
    }
    table
};

/// PDF token を区切る byte かを判定する。
fn delimiter(byte: u8) -> bool {
    DELIMITERS[usize::from(byte)]
}

/// 取得済みの数値wordを、字句の再走査なしで有限のf32に変換する。
pub(crate) fn number_word(word: &[u8]) -> Option<f32> {
    if !word
        .iter()
        .all(|byte| matches!(*byte, b'0'..=b'9' | b'+' | b'-' | b'.'))
    {
        return None;
    }
    let number = std::str::from_utf8(word).ok()?.parse::<f32>().ok()?;
    number.is_finite().then_some(number)
}

/// 非負整数を追加 allocation なしで読む。
pub(crate) fn integer(word: &[u8]) -> Option<usize> {
    if word.is_empty() {
        return None;
    }
    // 最大値より桁数が少なければ、各桁の加算で範囲を超えない。
    if word.len() > usize::MAX.ilog10() as usize {
        if !word.iter().all(u8::is_ascii_digit) {
            return None;
        }
        return std::str::from_utf8(word).ok()?.parse().ok();
    }
    let mut value = 0;
    for &byte in word {
        let digit = byte.wrapping_sub(b'0');
        if digit > 9 {
            return None;
        }
        value = value * 10 + usize::from(digit);
    }
    Some(value)
}

/// #xx escape を復元しながら PDF 名を比較する。
pub(crate) fn name_is(raw: &[u8], expected: &[u8]) -> bool {
    let mut cursor = 0;
    for &byte in expected {
        let Some(&actual) = raw.get(cursor) else {
            return false;
        };
        let decoded = if actual == b'#' {
            let Some(hex) = raw.get(cursor + 1..cursor + 3) else {
                return false;
            };
            let Ok(hex) = std::str::from_utf8(hex) else {
                return false;
            };
            let Ok(value) = u8::from_str_radix(hex, 16) else {
                return false;
            };
            cursor += 3;
            value
        } else {
            cursor += 1;
            actual
        };
        if decoded != byte {
            return false;
        }
    }
    cursor == raw.len()
}

#[cfg(test)]
mod tests {
    use super::{Lexer, Token, delimiter};

    /// 従来の文字種と標準整数parseの結果を比較基準にする。
    fn reference_integer(word: &[u8]) -> Option<usize> {
        if !word.iter().all(u8::is_ascii_digit) {
            return None;
        }
        std::str::from_utf8(word).ok()?.parse().ok()
    }

    /// 通常の短い値・固定幅の値・アーキテクチャごとの上限を確認する。
    #[test]
    fn integer_keeps_unsigned_grammar_and_overflow() {
        for word in [
            b"".as_slice(),
            b"0",
            b"0000000001",
            b"12",
            b"+1",
            b"-1",
            b"1.0",
            b"12 0",
            b"3\xff",
        ] {
            assert_eq!(super::integer(word), reference_integer(word), "{word:?}");
        }
        let maximum = usize::MAX.to_string();
        assert_eq!(super::integer(maximum.as_bytes()), Some(usize::MAX));
        assert_eq!(super::integer(format!("{maximum}0").as_bytes()), None);
        assert_eq!(
            super::integer(format!("{:0>48}", maximum).as_bytes()),
            Some(usize::MAX)
        );
    }

    proptest::proptest! {
        /// 先頭ゼロ・文字種違反・境界付近の値も従来の結果と同じにする。
        #[test]
        fn integer_matches_reference(
            number in proptest::prop_oneof![0usize..10_000, proptest::prelude::any::<usize>()],
            width in 0usize..48,
            index in 0usize..48,
            byte in proptest::prelude::any::<u8>(),
        ) {
            let mut word = format!("{number:0width$}").into_bytes();
            proptest::prop_assert_eq!(super::integer(&word), Some(number));
            let at = index % word.len();
            word[at] = byte;
            proptest::prop_assert_eq!(super::integer(&word), reference_integer(&word));
        }
    }

    /// 数値wordを再走査せず、以前の有限値と符号付きゼロをビット単位で保つ。
    #[test]
    fn numeric_words_match_existing_number_values() {
        for word in [
            b"-0".as_slice(),
            b"-.0",
            b"+0.",
            b".25",
            b"10.5",
            b"16777217",
            b"1.000000059604644775390625",
            b"0.000000000000000000000000000000000000000000001",
            b"340282350000000000000000000000000000000",
            b"340282360000000000000000000000000000000",
            b"1e2",
            b"NaN",
            b"Infinity",
            b"1-2",
            b".",
            b"+",
            b"--1",
            b"1..0",
            b"cm",
            b"12\xff",
        ] {
            let expected = reference_number_word(word).map(f32::to_bits);
            assert_eq!(
                super::number_word(word).map(f32::to_bits),
                expected,
                "{word:?}"
            );
            assert_eq!(
                crate::page_attributes::number_value(word).map(f32::to_bits),
                expected
            );
        }
    }

    /// 最適化前のwordの文字種と標準の丸めを比較基準にする。
    fn reference_number_word(word: &[u8]) -> Option<f32> {
        if !word
            .iter()
            .all(|byte| byte.is_ascii_digit() || matches!(*byte, b'+' | b'-' | b'.'))
        {
            return None;
        }
        let number = std::str::from_utf8(word).ok()?.parse::<f32>().ok()?;
        number.is_finite().then_some(number)
    }

    /// 辞書の値にはPDFの空白とコメントを許すが、二つ目の字句は許さない。
    #[test]
    fn numeric_value_requires_a_single_word() {
        let read = crate::page_attributes::number_value;
        assert_eq!(read(b"\0 % first\r\n-.25% tail"), Some(-0.25));
        assert_eq!(read(b"12\0"), Some(12.));
        assert_eq!(read(b"12 % done\n 0 R"), None);
        assert_eq!(read(b"12[3]"), None);
        assert_eq!(read(b"[12]"), None);
    }

    /// 全バイトについて、従来どおりの空白または区切り文字を識別する。
    #[test]
    fn token_boundaries_accept_the_same_bytes() {
        for byte in 0..=u8::MAX {
            let expected = b"\0\t\n\x0c\r ()<>[]{}/%".contains(&byte);
            assert_eq!(delimiter(byte), expected, "{byte:#04x}");
        }
    }

    /// コメント・空白・入れ子文字列がある入力で、返す値とPDF内の範囲を揃える。
    #[test]
    fn token_spans_exclude_trivia_and_include_string_delimiters() {
        let bytes = b"\0% entries\r\n  /F1 [123 (a\\)b(c)) <3031>]/Length 12 % trailing";
        let mut lexer = Lexer { bytes, cursor: 0 };
        let mut plain = lexer.clone();
        for expected in [
            b"/F1".as_slice(),
            b"[",
            b"123",
            b"(a\\)b(c))",
            b"<3031>",
            b"]",
            b"/Length",
            b"12",
        ] {
            let (token, range) = lexer.next_spanned().unwrap();
            assert_eq!(&bytes[range], expected);
            match (token, plain.next().unwrap()) {
                (Token::Name(a), Token::Name(b)) | (Token::Word(a), Token::Word(b)) => {
                    assert_eq!(a, b)
                }
                (Token::Open(a), Token::Open(b)) | (Token::Close(a), Token::Close(b)) => {
                    assert_eq!(a, b)
                }
                (Token::Other, Token::Other) => {}
                _ => panic!("token mismatch at {}", lexer.cursor),
            }
            assert_eq!(lexer.cursor, plain.cursor);
        }
        assert!(lexer.next_spanned().is_none());
        assert!(plain.next().is_none());
        assert_eq!(lexer.cursor, bytes.len());
        assert_eq!(plain.cursor, bytes.len());
    }
}
