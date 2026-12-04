//! 文字列・配列・コメント内の偽命令を実行せず、ページ本文のMCID範囲を読む。
use crate::{
    decode::DecodeBudget,
    metadata, metadata_workspace,
    syntax::{Lexer, Token},
};

/// BDCとEMCで閉じた、一意なページ内IDの命令範囲。
pub(super) struct Span {
    /// BDC直後のbyte位置。
    pub(super) start: usize,
    /// EMC直前のbyte位置。
    pub(super) end: usize,
    /// 正の上限を持つページ内ID。
    pub(super) mcid: u32,
}

/// inline MCIDの単一整数値を、重複属性や余剰tokenなしで読む。
fn id(dictionary: &[u8]) -> Option<Option<u32>> {
    if !metadata::dictionary_entries_complete(dictionary) {
        return None;
    }
    let mut entries =
        metadata::entries(dictionary)?.filter(|(name, _)| crate::syntax::name_is(name, b"MCID"));
    let Some((_, bytes)) = entries.next() else {
        return Some(None);
    };
    if entries.next().is_some() {
        return None;
    }
    let mut lexer = Lexer { bytes, cursor: 0 };
    let Token::Word(word) = lexer.next()? else {
        return None;
    };
    let value = u32::try_from(crate::syntax::integer(word)?).ok()?;
    (value <= i32::MAX as u32 && lexer.next().is_none()).then_some(Some(value))
}

/// Form・inline画像・named property・入れ子MCIDは推測せず、未完の範囲も公開しない。
pub(super) fn read(budget: &DecodeBudget, content: &[u8]) -> Option<Vec<Span>> {
    let mut lexer = Lexer {
        bytes: content,
        cursor: 0,
    };
    let mut args = [None; 2];
    let mut count = 0usize;
    let mut stack: Vec<(Option<u32>, usize)> = Vec::new();
    let mut ids = metadata_workspace::Set::default();
    let mut spans = Vec::new();
    while let Some((token, range)) = lexer.next_spanned() {
        if budget.is_stopped() {
            return None;
        }
        let operator = match token {
            Token::Word(word) if crate::page_attributes::number_value(word).is_none() => Some(word),
            _ => None,
        };
        let Some(word) = operator else {
            let mut value = Lexer {
                bytes: content,
                cursor: range.start,
            };
            let span = metadata::value_span(&mut value)?;
            lexer.cursor = value.cursor;
            if count < 2 {
                args[count] = Some(&content[span]);
            }
            count = count.saturating_add(1);
            continue;
        };
        match word {
            b"BI" | b"Do" => return None,
            b"BDC" | b"BMC" => {
                if stack.len() >= 32 || stack.iter().any(|(id, _)| id.is_some()) {
                    return None;
                }
                let expected = if word == b"BDC" { 2 } else { 1 };
                if count != expected
                    || !matches!(
                        Lexer {
                            bytes: args[0]?,
                            cursor: 0
                        }
                        .next(),
                        Some(Token::Name(_))
                    )
                {
                    return None;
                }
                let mcid = if word == b"BDC" { id(args[1]?)? } else { None };
                if let Some(id) = mcid {
                    if ids.len() >= 4096 || !ids.insert(budget, id).ok()? {
                        return None;
                    }
                }
                metadata_workspace::try_push(budget, &mut stack, (mcid, lexer.cursor))?;
            }
            b"EMC" => {
                if count != 0 {
                    return None;
                }
                let (id, start) = stack.pop()?;
                if let Some(mcid) = id {
                    metadata_workspace::try_push(
                        budget,
                        &mut spans,
                        Span {
                            start,
                            end: range.start,
                            mcid,
                        },
                    )?;
                }
            }
            _ => {}
        }
        count = 0;
        args = [None; 2];
    }
    if !stack.is_empty() {
        return None;
    }
    spans.sort_unstable_by_key(|span| span.start);
    Some(spans)
}

/// 一つ以上の細い罫線と小さい継ぎ目だけで構成された、未変換の矩形塗りを確認する。
pub(super) fn filled_rule(budget: &DecodeBudget, content: &[u8]) -> bool {
    let mut lexer = Lexer {
        bytes: content,
        cursor: 0,
    };
    let mut has_rule = false;
    while let Some(first) = lexer.next() {
        if budget.is_stopped() {
            return false;
        }
        let dimensions = [Some(first), lexer.next(), lexer.next(), lexer.next()].map(|token| {
            let Some(Token::Word(number)) = token else {
                return None;
            };
            crate::syntax::number_word(number)
        });
        let [Some(_), Some(_), Some(width), Some(height)] = dimensions else {
            return false;
        };
        let width = width.abs();
        let height = height.abs();
        if width.min(height) == 0.
            || width.min(height) > crate::parser::MAX_FILLED_RULE_THICKNESS
            || !matches!(lexer.next(), Some(Token::Word(b"re")))
            || !matches!(lexer.next(), Some(Token::Word(b"f" | b"f*" | b"F")))
        {
            return false;
        }
        has_rule |= width.max(height) > crate::parser::MAX_FILLED_RULE_THICKNESS;
    }
    has_rule
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 文字列やコメントのEMC/MCIDを解釈せず、escaped nameも標準名として読む。
    #[test]
    fn source_tagged_header_markers_are_lexical_and_names_decode() {
        let source = b"% /P << /MCID 4 >> BDC\n/P << /M#43ID 2 >> BDC BT (EMC /MCID 3) Tj ET EMC";
        let rows = read(&DecodeBudget::default(), source).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].mcid, 2);
        assert!(
            source[rows[0].start..rows[0].end]
                .windows(2)
                .any(|s| s == b"Tj")
        );
    }

    /// 複数の所有や別resourceを使うIDを、先勝ち・後勝ちで対応させない。
    #[test]
    fn source_tagged_header_bad_marked_sequences_are_declined() {
        for source in [
            "/P << /MCID 0 >> BDC EMC /P << /MCID 0 >> BDC EMC",
            "/P << /MCID 0 >> BDC /P << /MCID 1 >> BDC EMC EMC",
            "/P << /MCID -1 >> BDC EMC",
            "/P << /MCID 0 /MCID 1 >> BDC EMC",
            "/P /Named BDC EMC",
            "/P << /MCID 0 >> BDC",
            "EMC",
            "/P << /MCID 0 >> BDC /Form Do EMC",
        ] {
            assert!(
                read(&DecodeBudget::default(), source.as_bytes()).is_none(),
                "{source}"
            );
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]
        /// 任意の小さな未信頼本文をpanicせず処理し、公開範囲は入力内に閉じる。
        #[test]
        fn source_tagged_header_ranges_never_escape_input(bytes in proptest::collection::vec(any::<u8>(), 0..512)) {
            if let Some(spans) = read(&DecodeBudget::default(), &bytes) {
                for span in spans { prop_assert!(span.start <= span.end && span.end <= bytes.len()); }
            }
        }
    }
}
