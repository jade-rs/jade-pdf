//! 標準CMapの書字方向だけを確認し、UnicodeをCID幅表の添字として扱わない。
use crate::{decode::DecodeBudget, metadata, resource_resolver::ResourceResolver, syntax};

/// 一意なType0とUniJIS-UTF16-Hの宣言だけを受け入れ、字幅やglyph対応は推定しない。
pub(super) fn unijis_horizontal<'a>(
    resolver: &mut ResourceResolver<'_, 'a>,
    dictionary: &'a [u8],
    budget: &DecodeBudget,
) -> bool {
    if budget.is_stopped() || !metadata::dictionary_entries_complete(dictionary) {
        return false;
    }
    let (mut subtype, mut encoding) = (None, None);
    let Some(entries) = metadata::entries(dictionary) else {
        return false;
    };
    for (index, (name, value)) in entries.enumerate() {
        if budget.is_stopped() || index >= 64 {
            return false;
        }
        if syntax::name_is(name, b"Subtype") && subtype.replace(value).is_some() {
            return false;
        }
        if syntax::name_is(name, b"Encoding") && encoding.replace(value).is_some() {
            return false;
        }
    }
    let subtype = subtype.and_then(|value| resolver.resolve(value));
    let encoding = encoding.and_then(|value| resolver.resolve(value));
    subtype.is_some_and(|(value, _)| metadata::is_name(value, b"Type0"))
        && encoding.is_some_and(|(value, _)| metadata::is_name(value, b"UniJIS-UTF16-H"))
}
