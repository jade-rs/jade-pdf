//! 直接FontDescriptorの所有関係と完成Unicode programを確認し、元bytesだけを追加する。
use crate::{
    ParsedEmbeddedFont, ParsedTextElement, decode::DecodeBudget, identity_cid_font as cid,
    metadata, metadata_names, object_index::Objects, syntax, text::ToUnicodeCMap,
};

#[path = "inline_cid_source.rs"]
mod source;

/// 完成CMapを持つ一つのType0と、直接descriptor・元streamの対応。
pub(super) struct Context<'a> {
    /// 幅とToUnicodeが属するType0辞書。
    pub(super) parent: &'a [u8],
    /// CIDFont内の直接FontDescriptor辞書。
    pub(super) descriptor: &'a [u8],
    /// 世代0で明示した元FontFile2 stream。
    pub(super) file: u32,
}

/// 既存font collectorと同じ保存量・件数・metadata上限で、完成済みprogramを追加する。
pub(super) fn append<'m>(
    budget: &DecodeBudget,
    source: &[u8],
    fonts: &mut Vec<ParsedEmbeddedFont>,
    mut payload: impl FnMut(u32) -> Option<Vec<u8>>,
    mut mapping: impl FnMut(u32) -> Option<&'m ToUnicodeCMap>,
) -> Option<()> {
    if !has_direct(budget, source) {
        return (!budget.is_stopped()).then_some(());
    }
    let Some(objects) = crate::object_index::build(budget, source) else {
        return (!budget.is_stopped()).then_some(());
    };
    let mut attempted = 0;
    for (&number, &(_, parent)) in objects.iter() {
        if budget.is_stopped() {
            return None;
        }
        if fonts.len() == super::MAX_EMBEDDED_FONT_COUNT {
            break;
        }
        if !cid::name(parent, b"Subtype", b"Type0") {
            continue;
        }
        let Some((child, _)) = source::descendant(&objects, parent) else {
            continue;
        };
        if direct_descriptor(child).is_none() {
            continue;
        }
        // 不正候補を大量に並べても、全所有者の走査は既存font件数上限までにする。
        if attempted == super::MAX_EMBEDDED_FONT_COUNT {
            break;
        }
        attempted += 1;
        let Some(context) = context(budget, &objects, number) else {
            continue;
        };
        let Some(cmap) = mapping(number).filter(|map| map.is_complete_word_bmp_mapping()) else {
            continue;
        };
        let Some(name) = metadata_names::name(budget, context.descriptor, b"FontName") else {
            if budget.is_stopped() {
                return None;
            }
            continue;
        };
        if name.is_empty()
            || name.len() > 127
            || !name.bytes().all(|b| b.is_ascii_graphic())
            || fonts
                .iter()
                .any(|font| font.font_name.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        let Some(bytes) = payload(context.file) else {
            if budget.is_stopped() {
                return None;
            }
            continue;
        };
        if bytes.is_empty()
            || bytes.len() > super::MAX_EMBEDDED_FONT_BYTES
            || super::sfnt_embedding_permission(&bytes) != super::SfntEmbeddingPermission::Allowed
            || !crate::font_repair::existing_identity_cid_program_is_verified(
                budget,
                &objects,
                context.parent,
                &bytes,
                cmap,
            )
        {
            continue;
        }
        budget.check_embedded_font_count(fonts.len() + 1)?;
        crate::metadata_workspace::try_push(
            budget,
            fonts,
            ParsedEmbeddedFont {
                font_name: name,
                bytes,
            },
        )?;
    }
    fonts.sort_unstable_by(|left, right| left.font_name.cmp(&right.font_name));
    (!budget.is_stopped()).then_some(())
}

/// 正式なCIDFont直下の完全な直接辞書だけを借用し、参照・文字列を代用しない。
fn direct_descriptor(body: &[u8]) -> Option<&[u8]> {
    if !metadata::has_type(body, b"Font") || !cid::name(body, b"Subtype", b"CIDFontType2") {
        return None;
    }
    let descriptor = metadata::value(body, b"FontDescriptor")?;
    (metadata::dictionary_entries_complete(descriptor)
        && metadata::has_type(descriptor, b"FontDescriptor"))
    .then_some(descriptor)
}

/// 直接辞書がない通常入力では、追加索引や配列を確保しない。
fn has_direct(budget: &DecodeBudget, source: &[u8]) -> bool {
    for object in metadata::objects(source, None) {
        if budget.is_stopped() {
            return false;
        }
        if source::direct_descriptors(budget, object.body)
            .next()
            .is_some()
        {
            return true;
        }
    }
    false
}

/// 全所有者とWord名を走査し、親・子・直接descriptorが一対一の群だけを返す。
fn context<'a>(budget: &DecodeBudget, objects: &Objects<'a>, number: u32) -> Option<Context<'a>> {
    scoped_context(budget, objects, number, &[])
}

/// 正式ページの排他的所属を別途証明した親だけを、Word名の衝突検査から除く。
pub(super) fn scoped_context<'a>(
    budget: &DecodeBudget,
    objects: &Objects<'a>,
    number: u32,
    disjoint_page_owners: &[u32],
) -> Option<Context<'a>> {
    let &(generation, parent) = objects.get(&number)?;
    if generation != 0
        || !metadata::has_type(parent, b"Font")
        || !cid::name(parent, b"Subtype", b"Type0")
        || !cid::name(parent, b"Encoding", b"Identity-H")
        || !cid::unique(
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
    {
        return None;
    }
    cid::reference(parent, b"ToUnicode")?;
    let (body, child_number) = source::descendant(objects, parent)?;
    // ページ別名の新規経路では、別objectの子・descriptorを名前だけで同一視しない。
    if !disjoint_page_owners.is_empty() && child_number.is_some() {
        return None;
    }
    let descriptor = direct_descriptor(body)?;
    if !cid::name(body, b"CIDToGIDMap", b"Identity")
        || !cid::unique(
            body,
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
        || !cid::unique(
            descriptor,
            &[
                b"Type",
                b"FontName",
                b"Flags",
                b"FontFile",
                b"FontFile2",
                b"FontFile3",
            ],
        )
        || metadata::value(descriptor, b"FontFile").is_some()
        || metadata::value(descriptor, b"FontFile3").is_some()
    {
        return None;
    }
    let file = cid::reference(descriptor, b"FontFile2")?;
    let flags = metadata::value(descriptor, b"Flags").and_then(syntax::integer)?;
    let name = metadata::value(descriptor, b"FontName")?;
    if !matches!(flags & 36, 4 | 32)
        || !cid::same_name(metadata::value(parent, b"BaseFont")?, name)
        || !cid::same_name(metadata::value(body, b"BaseFont")?, name)
    {
        return None;
    }
    let mut owners = 0;
    for (&other, &(generation, candidate)) in objects.iter() {
        if budget.is_stopped() {
            return None;
        }
        if other != number && Some(other) != child_number && !disjoint_page_owners.contains(&other)
        {
            let other_name = if metadata::has_type(candidate, b"FontDescriptor") {
                metadata::value(candidate, b"FontName")
            } else if metadata::has_type(candidate, b"Font") {
                metadata::value(candidate, b"BaseFont")
            } else {
                None
            };
            if other_name.is_some_and(|other_name| cid::same_word_name(other_name, name))
                || direct_descriptor(candidate)
                    .and_then(|d| metadata::value(d, b"FontName"))
                    .is_some_and(|other_name| cid::same_word_name(other_name, name))
            {
                return None;
            }
        }
        if metadata::has_type(candidate, b"Font") && cid::name(candidate, b"Subtype", b"Type0") {
            let (target, _) = source::descendant(objects, candidate)?;
            if other != number
                && !disjoint_page_owners.contains(&other)
                && direct_descriptor(target)
                    .and_then(|d| metadata::value(d, b"FontName"))
                    .is_some_and(|other_name| cid::same_word_name(other_name, name))
            {
                return None;
            }
            if std::ptr::eq(target, body) {
                if generation != 0 || other != number {
                    return None;
                }
                owners += 1;
            }
        }
    }
    (owners == 1).then_some(Context {
        parent,
        descriptor,
        file,
    })
}

/// nativeの文字補完後も、直接descriptorのfontには実使用文字の輪郭検査を課す。
pub(crate) fn retain_actual(
    budget: &DecodeBudget,
    bytes: &[u8],
    fonts: &mut Vec<ParsedEmbeddedFont>,
    texts: &[ParsedTextElement],
) {
    let Some(source) = budget.parser_source(bytes) else {
        return;
    };
    if !has_direct(budget, &source) {
        return;
    }
    fonts.retain(|font| {
        if budget.is_stopped() {
            return false;
        }
        let direct = metadata::objects(&source, None).any(|object| {
            if budget.is_stopped() {
                return true;
            }
            source::direct_descriptors(budget, object.body).any(|descriptor| {
                metadata::value(descriptor, b"FontName").is_some_and(|value| {
                    let mut lexer = syntax::Lexer {
                        bytes: value,
                        cursor: 0,
                    };
                    let Some(syntax::Token::Name(raw)) = lexer.next() else {
                        return false;
                    };
                    lexer.next().is_none()
                        && metadata_names::name_bytes(raw).eq(font.font_name.bytes().map(Some))
                })
            })
        });
        !direct
            || crate::font_validation::complete_unicode_cmap_covers_actual_text(
                budget,
                &font.bytes,
                &font.font_name,
                texts,
            )
    });
}
