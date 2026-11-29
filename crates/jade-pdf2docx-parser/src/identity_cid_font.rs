//! 単一のIdentity-H resourceから、同じgidを使うCIDFontType2とdescriptorを結ぶ。
use crate::{decode::DecodeBudget, metadata, object_index::Objects, syntax};

/// 参照世代・名前・所有関係を確認したCID fontの原本辞書。
pub(crate) struct Context<'a> {
    /// 同じToUnicodeを使う原本FontDescriptorの番号。
    pub(crate) descriptor: u32,
    /// 確認済みのEncodingとDescendantFontsを持つType0辞書。
    pub(crate) parent: &'a [u8],
}

/// 完成ToUnicodeを取得したType0から、唯一の所有descriptorへ対応を渡す。
pub(crate) fn for_type0<'a>(
    budget: &DecodeBudget,
    objects: &Objects<'a>,
    number: u32,
) -> Option<Context<'a>> {
    if budget.is_stopped() {
        return None;
    }
    let &(generation, parent) = objects.get(&number)?;
    if generation != 0
        || !unique(
            parent,
            &[
                b"Type",
                b"Subtype",
                b"BaseFont",
                b"Encoding",
                b"DescendantFonts",
                b"ToUnicode",
            ],
        )
        || !metadata::has_type(parent, b"Font")
        || !name(parent, b"Subtype", b"Type0")
        || !name(parent, b"Encoding", b"Identity-H")
    {
        return None;
    }
    reference(parent, b"ToUnicode")?;
    let child = single_descendant(objects, metadata::value(parent, b"DescendantFonts")?)?;
    let &(generation, descendant) = objects.get(&child)?;
    if generation != 0
        || !unique(
            descendant,
            &[
                b"Type",
                b"Subtype",
                b"BaseFont",
                b"FontDescriptor",
                b"CIDToGIDMap",
                b"DW",
                b"W",
            ],
        )
        || !metadata::has_type(descendant, b"Font")
        || !name(descendant, b"Subtype", b"CIDFontType2")
        || !name(descendant, b"CIDToGIDMap", b"Identity")
    {
        return None;
    }
    let descriptor = reference(descendant, b"FontDescriptor")?;
    let &(generation, dictionary) = objects.get(&descriptor)?;
    if generation != 0
        || !unique(dictionary, &[b"Type", b"FontName", b"Flags", b"FontFile2"])
        || !metadata::has_type(dictionary, b"FontDescriptor")
    {
        return None;
    }
    reference(dictionary, b"FontFile2")?;
    let flags = metadata::value(dictionary, b"Flags").and_then(syntax::integer)?;
    let font_name = metadata::value(dictionary, b"FontName")?;
    if !matches!(flags & 36, 4 | 32)
        || !same_name(metadata::value(parent, b"BaseFont")?, font_name)
        || !same_name(metadata::value(descendant, b"BaseFont")?, font_name)
    {
        return None;
    }
    let mut parent_count = 0;
    let mut descriptor_count = 0;
    for (&candidate, &(generation, body)) in objects.iter() {
        if budget.is_stopped() {
            return None;
        }
        // Wordのfamily名だけでは別descriptorのprogramや対応表を選び分けられない。
        if candidate != descriptor
            && metadata::has_type(body, b"FontDescriptor")
            && metadata::entries(body).is_some_and(|entries| {
                entries
                    .filter(|(key, _)| syntax::name_is(key, b"FontName"))
                    .any(|(_, other)| same_word_name(other, font_name))
            })
        {
            return None;
        }
        if !metadata::has_type(body, b"Font") {
            continue;
        }
        // 他descriptorの共有aliasも、FontDescriptorの代表名だけでは見つからない。
        if candidate != number
            && candidate != child
            && metadata::entries(body).is_some_and(|entries| {
                entries
                    .filter(|(key, _)| syntax::name_is(key, b"BaseFont"))
                    .any(|(_, other)| same_word_name(other, font_name))
            })
        {
            return None;
        }
        if metadata::value(body, b"FontDescriptor")
            .and_then(metadata::reference_with_generation)
            .is_some_and(|(id, _)| id == descriptor)
        {
            if generation != 0 || candidate != child {
                return None;
            }
            descriptor_count += 1;
        }
        if name(body, b"Subtype", b"Type0") {
            // 所有を解析できないType0を、同じ字形を使わないと推測しない。
            let target = single_descendant(objects, metadata::value(body, b"DescendantFonts")?)?;
            if target == child {
                if generation != 0 || candidate != number {
                    return None;
                }
                parent_count += 1;
            }
        }
    }
    (parent_count == 1 && descriptor_count == 1).then_some(Context { descriptor, parent })
}

/// 同じdescriptorを使う唯一のType0を探し、修復時にも全所有関係を再検証する。
pub(crate) fn for_descriptor<'a>(
    budget: &DecodeBudget,
    objects: &Objects<'a>,
    descriptor: u32,
) -> Option<Context<'a>> {
    for (&number, &(_, body)) in objects.iter() {
        if budget.is_stopped() {
            return None;
        }
        if name(body, b"Subtype", b"Type0")
            && let Some(child) = metadata::value(body, b"DescendantFonts")
                .and_then(|value| single_descendant(objects, value))
            && let Some(&(_, child_body)) = objects.get(&child)
            && reference(child_body, b"FontDescriptor") == Some(descriptor)
            && let Some(context) = for_type0(budget, objects, number)
            && context.descriptor == descriptor
        {
            return Some(context);
        }
    }
    None
}

/// 間接配列も最大32段で解決し、唯一の世代0参照だけを受け付ける。
pub(crate) fn single_descendant<'a>(objects: &Objects<'a>, mut value: &'a [u8]) -> Option<u32> {
    let mut seen = [0u32; 32];
    let mut count = 0;
    while let Some((number, generation)) = metadata::reference_with_generation(value) {
        if generation != 0 || count == seen.len() || seen[..count].contains(&number) {
            return None;
        }
        seen[count] = number;
        count += 1;
        let &(generation, body) = objects.get(&number)?;
        if generation != 0 {
            return None;
        }
        value = body;
    }
    let mut lexer = syntax::Lexer {
        bytes: value,
        cursor: 0,
    };
    if !matches!(lexer.next(), Some(syntax::Token::Open(false))) {
        return None;
    }
    let syntax::Token::Word(number) = lexer.next()? else {
        return None;
    };
    let number = u32::try_from(syntax::integer(number)?).ok()?;
    if number == 0
        || !matches!(lexer.next(), Some(syntax::Token::Word(b"0")))
        || !matches!(lexer.next(), Some(syntax::Token::Word(b"R")))
        || !matches!(lexer.next(), Some(syntax::Token::Close(false)))
        || lexer.next().is_some()
    {
        return None;
    }
    Some(number)
}

/// 参照値全体を解析し、未確認世代と番号0を除く。
pub(crate) fn reference(dictionary: &[u8], key: &[u8]) -> Option<u32> {
    let (number, generation) =
        metadata::value(dictionary, key).and_then(metadata::reference_with_generation)?;
    (number != 0 && generation == 0).then_some(number)
}

/// 値全体が一つの指定PDF名であることを確認する。
pub(crate) fn name(dictionary: &[u8], key: &[u8], expected: &[u8]) -> bool {
    metadata::value(dictionary, key).is_some_and(|value| metadata::is_name(value, expected))
}

/// 重複したescape名も含め、完全な辞書の重要属性を一意にする。
pub(crate) fn unique(dictionary: &[u8], keys: &[&[u8]]) -> bool {
    metadata::dictionary_entries_complete(dictionary)
        && keys.iter().all(|key| {
            metadata::entries(dictionary).is_some_and(|entries| {
                entries
                    .filter(|(name, _)| syntax::name_is(name, key))
                    .count()
                    <= 1
            })
        })
}

/// 名前を配列へ複製せず復号し、不正escape同士も同じ名前と見なさない。
pub(crate) fn same_name(left: &[u8], right: &[u8]) -> bool {
    compare_names(left, right, false)
}

/// PDF名を復号し、WordのASCII大文字小文字の違いだけでは別書体と見なさない。
pub(crate) fn same_word_name(left: &[u8], right: &[u8]) -> bool {
    compare_names(left, right, true)
}

/// 未信頼の名前を追加確保せず走査し、不正escapeを一致と読み替えない。
fn compare_names(left: &[u8], right: &[u8], ignore_case: bool) -> bool {
    let mut a = syntax::Lexer {
        bytes: left,
        cursor: 0,
    };
    let mut b = syntax::Lexer {
        bytes: right,
        cursor: 0,
    };
    let (Some(syntax::Token::Name(a_name)), Some(syntax::Token::Name(b_name))) =
        (a.next(), b.next())
    else {
        return false;
    };
    if a.next().is_some() || b.next().is_some() {
        return false;
    }
    let mut a = crate::metadata_names::name_bytes(a_name);
    let mut b = crate::metadata_names::name_bytes(b_name);
    loop {
        match (a.next(), b.next()) {
            (Some(Some(a)), Some(Some(b)))
                if a == b || ignore_case && a.eq_ignore_ascii_case(&b) =>
            {
                ()
            }
            (None, None) => return true,
            _ => return false,
        }
    }
}
