//! 単一descriptorを共有する、別subset名の完成Identity CID resourceだけを結ぶ。
use crate::{
    decode::DecodeBudget,
    identity_cid_font::{name, reference, same_name, single_descendant, unique},
    metadata, metadata_names,
    object_index::Objects,
    syntax,
    text::ToUnicodeCMap,
};

/// 共有programへ対応した名前・親辞書・個別の完成ToUnicodeを保持する。
pub(crate) struct Alias<'source, 'map> {
    /// 唯一の所有Type0 object番号。
    pub(crate) number: u32,
    /// 検証済みのType0群が参照するCIDFontType2 object番号。
    pub(crate) child: u32,
    /// 幅の検証に使う原本Type0辞書。
    pub(crate) parent: &'source [u8],
    /// 元のsubset prefixを保つ、文書内の書体名。
    pub(crate) name: String,
    /// 別aliasのCID解釈と混合しない原本ToUnicode。
    pub(crate) mapping: &'map ToUnicodeCMap,
}

/// 名前・世代・全所有参照が一致する、最大32件の別名群だけを返す。
pub(crate) fn for_descriptor<'source, 'map>(
    budget: &DecodeBudget,
    objects: &Objects<'source>,
    descriptor: u32,
    mut mapping: impl FnMut(u32) -> Option<&'map ToUnicodeCMap>,
) -> Option<Vec<Alias<'source, 'map>>> {
    if budget.is_stopped() {
        return None;
    }
    let &(generation, dictionary) = objects.get(&descriptor)?;
    if generation != 0
        || !metadata::has_type(dictionary, b"FontDescriptor")
        || !unique(dictionary, &[b"Type", b"FontName", b"Flags", b"FontFile2"])
        || metadata::value(dictionary, b"FontFile").is_some()
        || metadata::value(dictionary, b"FontFile3").is_some()
    {
        return None;
    }
    let file = reference(dictionary, b"FontFile2")?;
    if objects.get(&file)?.0 != 0 {
        return None;
    }
    let flags = u32::try_from(syntax::integer(metadata::value(dictionary, b"Flags")?)?).ok()?;
    if !matches!(flags & 36, 4 | 32) {
        return None;
    }
    let canonical = metadata_names::name(budget, dictionary, b"FontName")?;
    let expected_family = family(&canonical)?;
    let mut aliases: Vec<Alias<'source, 'map>> = Vec::new();
    for (&number, &(generation, parent)) in objects.iter() {
        if budget.is_stopped() {
            return None;
        }
        if !metadata::has_type(parent, b"Font") || !name(parent, b"Subtype", b"Type0") {
            continue;
        }
        // 解決できないType0を、このdescriptorと無関係と推測しない。
        let child = single_descendant(objects, metadata::value(parent, b"DescendantFonts")?)?;
        let &(child_generation, descendant) = objects.get(&child)?;
        if reference(descendant, b"FontDescriptor")? != descriptor {
            continue;
        }
        if generation != 0
            || child_generation != 0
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
            || !name(parent, b"Encoding", b"Identity-H")
            || !name(descendant, b"CIDToGIDMap", b"Identity")
            // 子は当該親の別名か、共有descriptorの正式名だけを名乗れる。
            || !(same_name(
                metadata::value(parent, b"BaseFont")?,
                metadata::value(descendant, b"BaseFont")?,
            ) || same_name(
                metadata::value(dictionary, b"FontName")?,
                metadata::value(descendant, b"BaseFont")?,
            ))
        {
            return None;
        }
        let to_unicode = reference(parent, b"ToUnicode")?;
        if objects.get(&to_unicode)?.0 != 0 {
            return None;
        }
        let alias_name = metadata_names::name(budget, parent, b"BaseFont")?;
        let cmap = mapping(number)?;
        if family(&alias_name)? != expected_family
            || !cmap.is_complete_word_bmp_mapping()
            || aliases.len() == 32
            || aliases
                .iter()
                .any(|alias| alias.name.eq_ignore_ascii_case(&alias_name))
        {
            return None;
        }
        if aliases.len() == aliases.capacity() {
            let mut grown = budget.metadata_vector(aliases.capacity().saturating_mul(2).max(4))?;
            grown.append(&mut aliases);
            aliases = grown;
        }
        aliases.push(Alias {
            number,
            child,
            parent,
            name: alias_name,
            mapping: cmap,
        });
    }
    if aliases.len() < 2 || !aliases.iter().any(|alias| alias.name == canonical) {
        return None;
    }
    let mut owners = 0;
    for (&number, &(generation, body)) in objects.iter() {
        if budget.is_stopped() {
            return None;
        }
        if metadata::has_type(body, b"Font") {
            if let Some((target, reference_generation)) = metadata::value(body, b"FontDescriptor")
                .and_then(metadata::reference_with_generation)
                && target == descriptor
            {
                if generation != 0
                    || reference_generation != 0
                    || !aliases.iter().any(|alias| alias.child == number)
                {
                    return None;
                }
                owners += 1;
            }
            if !aliases
                .iter()
                .any(|alias| alias.number == number || alias.child == number)
                && collides(body, b"BaseFont", &aliases)
            {
                return None;
            }
        }
        if number != descriptor
            && metadata::has_type(body, b"FontDescriptor")
            && collides(body, b"FontName", &aliases)
        {
            return None;
        }
    }
    // 複数の親が同じ子を参照しても、descriptorへの所有参照は子objectごとに数える。
    let children = aliases
        .iter()
        .enumerate()
        .filter(|(index, alias)| {
            !aliases[..*index]
                .iter()
                .any(|previous| previous.child == alias.child)
        })
        .count();
    (owners == children).then_some(aliases)
}

/// 正式な六文字の大文字subset prefixと、制御文字を含まないASCII familyを読む。
fn family(value: &str) -> Option<&str> {
    let bytes = value.as_bytes();
    (bytes.len() > 7
        && bytes.len() <= 127
        && bytes[..6].iter().all(u8::is_ascii_uppercase)
        && bytes[6] == b'+'
        && bytes[7..]
            .iter()
            .all(|byte| byte.is_ascii() && !byte.is_ascii_control() && *byte != b'+'))
    .then(|| &value[7..])
}

/// 重複keyやPDF名escapeも走査し、Wordが区別できない同名の外部所有者を検出する。
fn collides(dictionary: &[u8], key: &[u8], aliases: &[Alias<'_, '_>]) -> bool {
    metadata::entries(dictionary).is_some_and(|entries| {
        entries
            .filter(|(name, _)| syntax::name_is(name, key))
            .any(|(_, value)| {
                aliases
                    .iter()
                    .any(|alias| word_name_matches(value, &alias.name))
            })
    })
}

/// 一つのPDF名を追加確保せず復号し、ASCIIの大文字小文字を同じWord名として扱う。
fn word_name_matches(value: &[u8], expected: &str) -> bool {
    let mut lexer = syntax::Lexer {
        bytes: value,
        cursor: 0,
    };
    let Some(syntax::Token::Name(raw)) = lexer.next() else {
        return false;
    };
    if lexer.next().is_some() {
        return false;
    }
    let mut decoded = metadata_names::name_bytes(raw);
    let mut expected = expected.bytes();
    loop {
        match (decoded.next(), expected.next()) {
            (Some(Some(a)), Some(b)) if a.eq_ignore_ascii_case(&b) => (),
            (None, None) => return true,
            _ => return false,
        }
    }
}
