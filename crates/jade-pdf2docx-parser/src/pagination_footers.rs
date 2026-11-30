//! 明示的なPagination Footerの描画範囲だけを原本の根拠として扱う。
use crate::{
    decode::DecodeBudget,
    metadata,
    syntax::{Lexer, Token},
};
use std::ops::Range;

/// 単一の完全なFooter印が覆うcontent stream内の描画命令範囲を返す。
pub(crate) fn single_range(budget: &DecodeBudget, bytes: &[u8]) -> Option<Range<usize>> {
    if !bytes
        .windows(b"/Artifact".len())
        .any(|word| word == b"/Artifact")
    {
        return None;
    }
    let mut lexer = Lexer { bytes, cursor: 0 };
    let mut footer = None;
    while let Some((token, span)) = lexer.next_spanned() {
        if budget.is_stopped() {
            return None;
        }
        match token {
            Token::Name(b"Artifact") => {
                let mut declaration = lexer.clone();
                if read_declaration(&mut declaration).is_some() {
                    if footer.is_some() {
                        return None;
                    }
                    let start = declaration.cursor;
                    let end = read_scope_end(budget, &mut declaration)?;
                    footer = Some(start..end);
                    lexer = declaration;
                }
            }
            Token::Word(b"BI") => return None,
            Token::Open(_) => {
                crate::text_draws::operand(&mut lexer, token, span.start);
            }
            _ => {}
        }
    }
    footer
}

/// inlineの属性辞書とBDCを照合し、Headerや単なるArtifactは対象にしない。
fn read_declaration(lexer: &mut Lexer<'_>) -> Option<()> {
    let (token @ Token::Open(true), span) = lexer.next_spanned()? else {
        return None;
    };
    crate::text_draws::operand(lexer, token, span.start);
    let dictionary = &lexer.bytes[span.start..lexer.cursor];
    if !dictionary.ends_with(b">>")
        || !metadata::is_name(metadata::value(dictionary, b"Type")?, b"Pagination")
        || !metadata::is_name(metadata::value(dictionary, b"Subtype")?, b"Footer")
        || !matches!(lexer.next(), Some(Token::Word(b"BDC")))
    {
        return None;
    }
    Some(())
}

/// 入れ子の marked content を数えて、元のFooterに対応するEMCを見つける。
fn read_scope_end(budget: &DecodeBudget, lexer: &mut Lexer<'_>) -> Option<usize> {
    let mut depth = 1usize;
    while let Some((token, span)) = lexer.next_spanned() {
        if budget.is_stopped() {
            return None;
        }
        match token {
            Token::Word(b"BMC" | b"BDC") => depth += 1,
            Token::Word(b"EMC") => {
                depth -= 1;
                if depth == 0 {
                    return Some(span.start);
                }
            }
            Token::Word(b"BI") => return None,
            Token::Open(_) => {
                crate::text_draws::operand(lexer, token, span.start);
            }
            _ => {}
        }
    }
    None
}
