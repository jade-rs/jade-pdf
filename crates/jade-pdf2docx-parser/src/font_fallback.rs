//! Rootなし互換入力の全体Font対応を作る。
use crate::decode::DecodeBudget;
use crate::font_references;
use crate::metadata_map::Map;

/// 対象Font参照の一時索引を固定のstack容量に収める。
const MAX_INDEXED_REFERENCES: usize = 2048;

/// fallbackの値を複製し、文字列payloadだけをmetadata予算へ数える。
pub(crate) trait Value {
    /// 保存する値を作り、共有CMapのpayloadは複製しない。
    fn saved(&self, budget: &DecodeBudget) -> Option<Self>
    where
        Self: Sized;
}
impl Value for String {
    /// UTF-8全byte容量を確保前に予約する。
    fn saved(&self, budget: &DecodeBudget) -> Option<Self> {
        crate::metadata_map::copy(budget, self)
    }
}
impl Value for crate::text::ToUnicodeCMap {
    /// 完成済みCMapの共有所有者だけを増やす。
    fn saved(&self, budget: &DecodeBudget) -> Option<Self> {
        (!budget.is_stopped()).then(|| self.clone())
    }
}

/// 値の入力順に互換参照を保存し、容量停止時は部分mapを全て破棄する。
pub(crate) fn build<V: Value>(
    budget: &DecodeBudget,
    source: &str,
    values: impl AsRef<[(u32, u16, V)]>,
) -> Map<String, V> {
    if budget.is_stopped() {
        return Map::default();
    }
    let values = values.as_ref();
    if values.len() > 1 && values.is_sorted_by_key(|(number, generation, _)| (*number, *generation))
    {
        return build_with_index(budget, source.as_bytes(), values);
    }
    build_by_scanning(budget, source.as_bytes(), values)
}

/// 対象のFontへの参照だけを一度選び、上限外では既存の逐次走査を使う。
fn build_with_index<V: Value>(
    budget: &DecodeBudget,
    source: &[u8],
    values: &[(u32, u16, V)],
) -> Map<String, V> {
    let mut references = [(&[][..], 0, 0); MAX_INDEXED_REFERENCES];
    let mut len = 0;
    for (raw, number, generation) in font_references::named(source) {
        if budget.is_stopped() {
            return Map::default();
        }
        if values
            .binary_search_by_key(&(number, generation), |&(number, generation, _)| {
                (number, generation)
            })
            .is_err()
        {
            continue;
        }
        let Some(slot) = references.get_mut(len) else {
            return build_by_scanning(budget, source, values);
        };
        *slot = (raw, number, generation);
        len += 1;
    }
    let references = &mut references[..len];
    // 同じ番号/世代の参照は本文の登場順を保ち、同じ別名の再保存も省かない。
    references.sort_unstable_by_key(|&(raw, number, generation)| {
        (number, generation, raw.as_ptr().addr())
    });
    let references = &*references;
    build_from_references(budget, values, |number, generation| {
        let key = (number, generation);
        let start = references.partition_point(|&(_, n, g)| (n, g) < key);
        let tail = &references[start..];
        let end = tail.partition_point(|&(_, n, g)| (n, g) == key);
        tail[..end].iter().map(|&(raw, _, _)| raw)
    })
}

/// 一件だけの値や大きな索引では、追加の保存なしで参照を検索する。
fn build_by_scanning<V: Value>(
    budget: &DecodeBudget,
    source: &[u8],
    values: &[(u32, u16, V)],
) -> Map<String, V> {
    build_from_references(budget, values, |number, generation| {
        font_references::named(source)
            .take_while(|_| !budget.is_stopped())
            .filter_map(move |(raw, n, g)| ((n, g) == (number, generation)).then_some(raw))
    })
}

/// 元のobject順と本文の参照順で保存し、同じ予算に達したら部分結果を破棄する。
fn build_from_references<'source, V: Value, I: Iterator<Item = &'source [u8]>>(
    budget: &DecodeBudget,
    values: &[(u32, u16, V)],
    names: impl Fn(u32, u16) -> I,
) -> Map<String, V> {
    let mut result = Map::default();
    for &(number, generation, ref value) in values {
        if budget.is_stopped() {
            return Map::default();
        }
        for raw in names(number, generation) {
            if let Some(name) = crate::metadata_names::resource_name(budget, raw)
                && result.prepare(budget, name.as_str()).is_some()
                && let Some(value) = value.saved(budget)
            {
                result.insert(budget, name, value);
            }
            if budget.is_stopped() {
                return Map::default();
            }
        }
    }
    if budget.is_stopped() {
        return Map::default();
    }
    result
}

#[cfg(test)]
#[path = "font_fallback_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "font_fallback_syntax_tests.rs"]
mod syntax_tests;
