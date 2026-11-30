//! Font objectのCMap索引を容量制限付き番号順配列へ保存する。
use super::{DecodeBudget, StreamOffsets, ToUnicodeCMap};

/// 完成CMapの共有所有者を保存する索引。
#[derive(Default)]
pub(super) struct Index {
    /// 全object候補slotを予約した番号/世代/CMapの番号順配列。
    entries: Vec<(u32, u16, ToUnicodeCMap)>,
}
impl Index {
    /// CMapを複製せず番号で借用する。
    pub(super) fn get(&self, number: &u32) -> Option<&ToUnicodeCMap> {
        let position = self
            .entries
            .binary_search_by_key(number, |entry| entry.0)
            .ok()?;
        Some(&self.entries[position].2)
    }
    /// 保存したCMapがないことを検査する。
    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
impl AsRef<[(u32, u16, ToUnicodeCMap)]> for Index {
    /// fallbackで照合する番号・世代と共有CMapを、object番号順に借用する。
    fn as_ref(&self) -> &[(u32, u16, ToUnicodeCMap)] {
        &self.entries
    }
}

/// 全候補slotを作成前に予約し、解析途中の停止時は部分索引を捨てる。
pub(super) fn read(
    budget: &DecodeBudget,
    bytes: &[u8],
    objects: &crate::page_attributes::Objects<'_>,
    offsets: &StreamOffsets,
) -> Index {
    let Some(mut entries) = budget.metadata_vector(objects.iter().count()) else {
        return Index::default();
    };
    let mut resolver = crate::resource_resolver::ResourceResolver::new(objects, budget);
    // 通常の構造用本文はliteralを隠す。候補があるときだけ元の登録文字列を読む。
    let registered_source = objects
        .iter()
        .any(|(_, (_, dictionary))| {
            crate::metadata::value(dictionary, b"Subtype")
                .and_then(|value| resolver.resolve(value))
                .is_some_and(|(value, _)| crate::metadata::is_name(value, b"Type0"))
                && crate::metadata::value(dictionary, b"Encoding")
                    .and_then(|value| resolver.resolve(value))
                    .is_some_and(|(value, _)| crate::metadata::is_name(value, b"Identity-H"))
                && crate::metadata::value(dictionary, b"ToUnicode").is_none()
        })
        .then(|| super::parser_source_preserving_strings(budget, bytes));
    let registered_objects = registered_source
        .as_ref()
        .and_then(|source| crate::object_index::build(budget, source));
    let mut registered_resolver = registered_objects
        .as_ref()
        .map(|objects| crate::resource_resolver::ResourceResolver::new(objects, budget));
    for (&number, (generation, dictionary)) in objects.iter() {
        if super::is_font_dictionary(&mut resolver, dictionary)
            && let Some(cmap) = crate::type1_font::read(
                budget,
                bytes,
                dictionary,
                Some(number),
                &mut resolver,
                offsets,
            )
            .map(|mapping| mapping.cmap)
            .or_else(|| {
                reference(objects, dictionary).and_then(|stream| {
                    super::font_cmap_for_object_number(budget, bytes, stream, offsets)
                })
            })
            .or_else(|| {
                let (actual, dictionary) = registered_objects.as_ref()?.get(&number)?;
                if actual != generation {
                    return None;
                }
                crate::registered_cid::read(budget, dictionary, registered_resolver.as_mut()?)
                    .map(ToUnicodeCMap::for_registered)
            })
            && !cmap.is_empty()
        {
            entries.push((
                number,
                *generation,
                with_font_code_space(budget, cmap, dictionary, &mut resolver),
            ));
        }
        if budget.is_stopped() {
            return Index::default();
        }
    }
    Index { entries }
}

/// pure経路で、Identity-H の Type0 Font にある矛盾した ToUnicode の桁幅を補う。
pub(super) fn with_font_code_space<'bytes>(
    budget: &DecodeBudget,
    cmap: ToUnicodeCMap,
    dictionary: &'bytes [u8],
    resolver: &mut crate::resource_resolver::ResourceResolver<'_, 'bytes>,
) -> ToUnicodeCMap {
    cmap.with_identity_code_space(|| {
        // Pdfium経路は既に文字を確定でき、原本との空白照合を含む既存の配置を使う。
        !budget.uses_pdfium_text
            && crate::metadata::value(dictionary, b"Encoding")
                .and_then(|value| resolver.resolve(value))
                .is_some_and(|(value, _)| crate::metadata::is_name(value, b"Identity-H"))
            && crate::metadata::value(dictionary, b"Subtype")
                .and_then(|value| resolver.resolve(value))
                .is_some_and(|(value, _)| crate::metadata::is_name(value, b"Type0"))
    })
}

/// ToUnicode参照を借用解析し、存在する最新objectと世代が一致する場合だけ返す。
pub(super) fn reference(
    objects: &crate::page_attributes::Objects<'_>,
    dictionary: &[u8],
) -> Option<u32> {
    let (number, generation) = crate::metadata::value(dictionary, b"ToUnicode")
        .and_then(crate::metadata::reference_with_generation)?;
    let &(actual, _) = objects.get(&number)?;
    (actual == generation).then_some(number)
}
