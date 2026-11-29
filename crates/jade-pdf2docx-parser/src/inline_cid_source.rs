//! 直接CIDFontとdescriptorの辞書を、文字列やstream本文へ立ち入らず借用する。
use crate::{decode::DecodeBudget, metadata, object_index::Objects, syntax};

/// 直接値または世代0参照を32段まで解決し、最終object番号も保持する。
fn resolved<'a>(objects: &Objects<'a>, mut value: &'a [u8]) -> Option<(&'a [u8], Option<u32>)> {
    let mut seen = [0; 32];
    let mut count = 0;
    let mut last = None;
    while let Some((number, generation)) = metadata::reference_with_generation(value) {
        if number == 0 || generation != 0 || count == seen.len() || seen[..count].contains(&number)
        {
            return None;
        }
        seen[count] = number;
        count += 1;
        let &(generation, body) = objects.get(&number)?;
        if generation != 0 {
            return None;
        }
        value = body;
        last = Some(number);
    }
    Some((value, last))
}

/// DescendantFontsの一要素を直接辞書でも参照でも読み、余分な配列要素を認めない。
pub(super) fn descendant<'a>(
    objects: &Objects<'a>,
    parent: &'a [u8],
) -> Option<(&'a [u8], Option<u32>)> {
    let (array, _) = resolved(objects, metadata::value(parent, b"DescendantFonts")?)?;
    let mut entries = metadata::ArrayValues::new(array, 1)?;
    let first = entries.next_value()??;
    if entries.next_value()?.is_some() {
        return None;
    }
    let (body, number) = resolved(objects, first)?;
    metadata::dictionary_entries_complete(body).then_some((body, number))
}

/// 最初のobject値だけを字句走査し、入れ子内の直接descriptorを配列なしで列挙する。
pub(super) fn direct_descriptors<'a>(
    budget: &'a DecodeBudget,
    body: &'a [u8],
) -> impl Iterator<Item = &'a [u8]> {
    let mut first = syntax::Lexer {
        bytes: body,
        cursor: 0,
    };
    let span = metadata::value_span(&mut first).unwrap_or(0..0);
    let mut lexer = syntax::Lexer {
        bytes: &body[span],
        cursor: 0,
    };
    std::iter::from_fn(move || {
        while let Some(token) = lexer.next() {
            if budget.is_stopped() {
                return None;
            }
            if !matches!(token, syntax::Token::Name(key) if syntax::name_is(key, b"FontDescriptor"))
            {
                continue;
            }
            let mut next = lexer.clone();
            let span = metadata::value_span(&mut next)?;
            let value = &lexer.bytes[span];
            lexer = next;
            if metadata::dictionary_entries_complete(value)
                && metadata::has_type(value, b"FontDescriptor")
            {
                return Some(value);
            }
        }
        None
    })
}
