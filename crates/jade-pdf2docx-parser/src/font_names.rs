//! FontのBaseFont・Encodingを番号順の容量制限付き配列へ保存する。
use crate::{decode::DecodeBudget, page_attributes::Objects, resource_resolver::ResourceResolver};

/// object番号順のFont名索引。文字列とslotの全確保をmetadata予算に含める。
#[derive(Default)]
pub(crate) struct Names {
    /// 全object件数を予約した番号/世代/名前の配列。非Fontや無効名のslotも数える。
    entries: Vec<(u32, u16, String)>,
}

impl Names {
    /// 保存済み名を二分探索し、文字列を複製せず借用する。
    pub(crate) fn get(&self, number: &u32) -> Option<&String> {
        let position = self
            .entries
            .binary_search_by_key(number, |entry| entry.0)
            .ok()?;
        Some(&self.entries[position].2)
    }
}

impl AsRef<[(u32, u16, String)]> for Names {
    /// fallbackで照合する番号・世代と名前を、object番号順に借用する。
    fn as_ref(&self) -> &[(u32, u16, String)] {
        &self.entries
    }
}

/// 既知object件数のslotを予約し、有効Font名の保存失敗時は部分索引を捨てる。
pub(super) fn read(budget: &DecodeBudget, objects: &Objects<'_>, key: &[u8]) -> Names {
    read_with_fallback(budget, objects, key, |_, _| None)
}

/// 通常名を優先し、欠落した表示名だけを同じobject graphの根拠から補う。
pub(super) fn read_with_fallback<'bytes>(
    budget: &DecodeBudget,
    objects: &Objects<'bytes>,
    key: &[u8],
    mut fallback: impl FnMut(&'bytes [u8], &mut ResourceResolver<'_, 'bytes>) -> Option<String>,
) -> Names {
    let Some(mut entries) = budget.metadata_vector(objects.iter().count()) else {
        return Names::default();
    };
    let mut resolver = ResourceResolver::new(objects, budget);
    for (&number, (generation, dictionary)) in objects.iter() {
        if super::is_font_dictionary(&mut resolver, dictionary)
            && let Some(name) = crate::metadata_names::name(budget, dictionary, key)
                .or_else(|| fallback(dictionary, &mut resolver))
        {
            entries.push((number, *generation, name));
        }
        if budget.is_stopped() {
            return Names::default();
        }
    }
    Names { entries }
}
