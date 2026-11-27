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
