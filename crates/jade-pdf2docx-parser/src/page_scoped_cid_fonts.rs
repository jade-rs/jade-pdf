//! 正式ページで排他的に参照する、同名・直接CID descriptorの元programを区別する。
use super::{font_object_tounicode_cmaps_in, stream_object_offsets};
use crate::{
    ParsedEmbeddedFont, ParsedTextElement, decode::DecodeBudget, identity_cid_font as cid,
    metadata, metadata_map, metadata_names, metadata_workspace, object_index::Objects,
    resource_resolver::ResourceResolver, syntax,
};
use std::io::Write;

/// 各正式ページが一つだけ指す親object。同名候補が同一ページに混在すれば作らない。
struct Group {
    /// 同名Type0親のobject番号。既存のfont件数上限内だけを保持する。
    owners: Vec<u32>,
    /// 正式ページ順の参照先。該当fontのないページはNone。
    pages: Vec<Option<u32>>,
}

/// 元programと全実使用文字を検査した後だけ、ページ内の参照名を文書内別名へ結ぶ。
#[cfg(test)]
pub(crate) fn apply(
    budget: &DecodeBudget,
    bytes: &[u8],
    fonts: &mut Vec<ParsedEmbeddedFont>,
    texts: &mut [ParsedTextElement],
) {
    apply_with_spacing(budget, bytes, fonts, texts, &mut Default::default());
}

/// 文字要素と同じ元programへの参照を、確認済み字間の完全一致キーにも反映する。
pub(crate) fn apply_with_spacing(
    budget: &DecodeBudget,
    bytes: &[u8],
    fonts: &mut Vec<ParsedEmbeddedFont>,
    texts: &mut [ParsedTextElement],
    spacing: &mut crate::SourceCharacterSpacing,
) {
    let mut renamed = false;
    let _ = apply_checked(budget, bytes, fonts, texts, spacing, &mut renamed);
    if renamed && !budget.is_stopped() {
        spacing.sort_font_keys();
    }
}

/// 通常の単一名は無変更とし、停止状態は呼出し元のbudget.checkまで保持する。
fn apply_checked(
    budget: &DecodeBudget,
    bytes: &[u8],
    fonts: &mut Vec<ParsedEmbeddedFont>,
    texts: &mut [ParsedTextElement],
    spacing: &mut crate::SourceCharacterSpacing,
    renamed: &mut bool,
) -> Option<()> {
    if !budget.has_page_tree() {
        return Some(());
    }
    let source = budget.parser_source(bytes)?;
    if !has_duplicate_names(budget, &source) {
        return (!budget.is_stopped()).then_some(());
    }
    let objects = crate::object_index::build(budget, &source)?;
    let pages = budget.page_resources(&source)?;
    // Form内の同名資源はページのfont辞書だけでは所有を確定できない。
    if pages
        .iter()
        .flatten()
        .any(|page| metadata::value(page, b"XObject").is_some())
    {
        return Some(());
    }
    let offsets = stream_object_offsets(budget, bytes);
    let cmaps = font_object_tounicode_cmaps_in(budget, bytes, &objects, &offsets);
    let mut visited = [0u32; super::MAX_EMBEDDED_FONT_COUNT];
    let mut visited_len = 0;
    for (&number, &(_, parent)) in objects.iter() {
        if budget.is_stopped() {
            return None;
        }
        if !cid::name(parent, b"Subtype", b"Type0") || visited[..visited_len].contains(&number) {
            continue;
        }
        let Some(raw_name) = metadata::value(parent, b"BaseFont") else {
            continue;
        };
        let Some(group) = group(budget, &objects, &pages, raw_name) else {
            continue;
        };
        for &owner in &group.owners {
            if visited_len == visited.len() {
                return Some(());
            }
            visited[visited_len] = owner;
            visited_len += 1;
        }
        for &owner in &group.owners {
            let Some(context) =
                super::inline_cid_fonts::scoped_context(budget, &objects, owner, &group.owners)
            else {
                continue;
            };
            let Some(mapping) = cmaps
                .get(&owner)
                .filter(|map| map.is_complete_word_bmp_mapping())
            else {
                continue;
            };
            let Some(name) = metadata_names::name(budget, context.descriptor, b"FontName") else {
                continue;
            };
            if name.is_empty() || name.len() > 127 || !name.bytes().all(|b| b.is_ascii_graphic()) {
                continue;
            }
            let alias = alias(budget, owner)?;
            if name_exists(budget, &objects, alias.as_bytes()) {
                continue;
            }
            let alias = metadata_map::copy(budget, &alias[1..])?;
            if !texts.iter().any(|text| {
                group.pages.get(text.page) == Some(&Some(owner))
                    && !text.text.trim().is_empty()
                    && text
                        .font_name
                        .as_deref()
                        .is_some_and(|n| n.eq_ignore_ascii_case(&name) || n == alias)
            }) {
                continue;
            }
            let Some(program) = super::embedded_font_payload(budget, bytes, context.file, &offsets)
            else {
                continue;
            };
            if program.is_empty()
                || program.len() > super::MAX_EMBEDDED_FONT_BYTES
                || super::sfnt_embedding_permission(&program)
                    != super::SfntEmbeddingPermission::Allowed
                || !crate::font_repair::existing_identity_cid_program_is_verified(
                    budget,
                    &objects,
                    context.parent,
                    &program,
                    mapping,
                )
            {
                continue;
            }
            let existing = fonts
                .iter()
                .position(|font| font.font_name.eq_ignore_ascii_case(&alias));
            if let Some(index) = existing {
                if fonts[index].font_name != alias || fonts[index].bytes != program {
                    continue;
                }
            } else {
                if fonts.len() == super::MAX_EMBEDDED_FONT_COUNT {
                    continue;
                }
                budget.check_embedded_font_count(fonts.len() + 1)?;
            }
            for text in texts
                .iter_mut()
                .filter(|text| group.pages.get(text.page) == Some(&Some(owner)))
            {
                if text
                    .font_name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&name))
                {
                    text.font_name = Some(metadata_map::copy(budget, &alias)?);
                }
            }
            if !crate::font_validation::complete_unicode_cmap_covers_actual_text(
                budget, &program, &alias, texts,
            ) {
                for text in texts
                    .iter_mut()
                    .filter(|text| text.font_name.as_deref() == Some(&alias))
                {
                    text.font_name = Some(metadata_map::copy(budget, &name)?);
                }
                if let Some(index) = existing {
                    fonts.remove(index);
                }
                for (page, _) in group
                    .pages
                    .iter()
                    .enumerate()
                    .filter(|(_, font)| **font == Some(owner))
                {
                    *renamed |= spacing.rename_font_for_page(budget, page, &alias, &name)?;
                }
                continue;
            }
            for (page, _) in group
                .pages
                .iter()
                .enumerate()
                .filter(|(_, font)| **font == Some(owner))
            {
                *renamed |= spacing.rename_font_for_page(budget, page, &name, &alias)?;
            }
            if existing.is_none() {
                metadata_workspace::try_push(
                    budget,
                    fonts,
                    ParsedEmbeddedFont {
                        font_name: alias,
                        bytes: program,
                    },
                )?;
            }
        }
    }
    fonts.sort_unstable_by(|a, b| a.font_name.cmp(&b.font_name));
    (!budget.is_stopped()).then_some(())
}

/// 通常入力で新しい索引を作らず、最大32個のType0名の衝突だけを借用比較する。
fn has_duplicate_names(budget: &DecodeBudget, source: &[u8]) -> bool {
    let mut names: [Option<&[u8]>; super::MAX_EMBEDDED_FONT_COUNT] =
        [None; super::MAX_EMBEDDED_FONT_COUNT];
    let mut count = 0;
    let mut duplicate = false;
    for object in metadata::objects(source, None) {
        if budget.is_stopped() {
            return false;
        }
        if !cid::name(object.body, b"Subtype", b"Type0") {
            continue;
        }
        let Some(name) = metadata::value(object.body, b"BaseFont") else {
            continue;
        };
        if count == names.len() {
            return false;
        }
        duplicate |= names[..count]
            .iter()
            .flatten()
            .any(|other| cid::same_word_name(other, name));
        names[count] = Some(name);
        count += 1;
    }
    duplicate
}

/// 同名親を全て列挙し、各ページの同名fontが唯一の正式親へ解決できることを確認する。
fn group(
    budget: &DecodeBudget,
    objects: &Objects<'_>,
    pages: &[Option<&[u8]>],
    name: &[u8],
) -> Option<Group> {
    let mut owners = Vec::new();
    for (&number, &(generation, parent)) in objects.iter() {
        if budget.is_stopped() {
            return None;
        }
        if cid::name(parent, b"Subtype", b"Type0")
            && metadata::value(parent, b"BaseFont").is_some_and(|v| cid::same_word_name(v, name))
        {
            if generation != 0 || owners.len() == super::MAX_EMBEDDED_FONT_COUNT {
                return None;
            }
            metadata_workspace::try_push(budget, &mut owners, number)?;
        }
    }
    if owners.len() < 2 {
        return None;
    }
    let mut result = budget.metadata_vector(pages.len())?;
    let mut resolver = ResourceResolver::new(objects, budget);
    for page in pages {
        let mut owner = None;
        if page.is_some_and(|page| !cid::unique(page, &[b"Font", b"XObject"])) {
            return None;
        }
        if let Some(value) = page.and_then(|p| metadata::value(p, b"Font")) {
            let (dictionary, _) = resolver.resolve(value)?;
            if !metadata::dictionary_entries_complete(dictionary) {
                return None;
            }
            let mut keys: [Option<&[u8]>; super::MAX_EMBEDDED_FONT_COUNT] =
                [None; super::MAX_EMBEDDED_FONT_COUNT];
            let mut key_count = 0;
            for (key, value) in metadata::entries(dictionary)? {
                if key_count == keys.len()
                    || !metadata_names::valid_resource_name(key)
                    || keys[..key_count]
                        .iter()
                        .flatten()
                        .any(|previous| metadata_names::same_resource_name(previous, key))
                {
                    return None;
                }
                keys[key_count] = Some(key);
                key_count += 1;
                let (font, number) = resolver.resolve(value)?;
                if metadata::value(font, b"BaseFont").is_some_and(|v| cid::same_word_name(v, name))
                {
                    let number = number.filter(|n| owners.contains(n))?;
                    if owner.is_some_and(|previous| previous != number) {
                        return None;
                    }
                    owner = Some(number);
                }
            }
        }
        result.push(owner);
    }
    owners
        .iter()
        .all(|n| result.contains(&Some(*n)))
        .then_some(Group {
            owners,
            pages: result,
        })
}

/// 名前の保存容量を先に予約し、object番号から文書内だけの決定的な別名を作る。
fn alias(budget: &DecodeBudget, number: u32) -> Option<String> {
    let mut buffer = budget.metadata_vector::<u8>(32)?;
    write!(&mut buffer, "/JadeCIDScope{number:08X}").ok()?;
    String::from_utf8(buffer).ok()
}

/// 元辞書中の全BaseFont/FontNameと照合し、入力の名やescapeを生成別名で上書きしない。
fn name_exists(budget: &DecodeBudget, objects: &Objects<'_>, name: &[u8]) -> bool {
    for (_, &(_, body)) in objects.iter() {
        let mut first = syntax::Lexer {
            bytes: body,
            cursor: 0,
        };
        let span = metadata::value_span(&mut first).unwrap_or(0..0);
        let mut lexer = syntax::Lexer {
            bytes: &body[span],
            cursor: 0,
        };
        while let Some(token) = lexer.next() {
            if budget.is_stopped() {
                return true;
            }
            if matches!(token,syntax::Token::Name(key) if syntax::name_is(key,b"BaseFont") || syntax::name_is(key,b"FontName"))
            {
                let mut next = lexer.clone();
                if let Some(span) = metadata::value_span(&mut next) {
                    if cid::same_word_name(&lexer.bytes[span], name) {
                        return true;
                    }
                }
            }
        }
    }
    false
}
