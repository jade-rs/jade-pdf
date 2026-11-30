//! 数値TJの二断片だけを、確保予算と完全一致の所有確認を保って保存する。
use super::{Geometry, geometry};
use crate::{ParsedBounds, ParsedTextElement, decode::DecodeBudget};
use std::cmp::Ordering;

/// 正規化後の親へ一意に対応する数値対の索引。
#[derive(Default)]
pub(super) struct Index {
    /// 座標・本文・fontの完全一致キー順の記録。
    entries: Vec<Entry>,
}

/// 一つの親と、通常本文に重複追加しない元の二断片。
struct Entry {
    /// 近似や丸めなしで照合する元の座標。
    geometry: Geometry,
    /// 元の本文・座標・書式を保持する照合対象。
    owner: ParsedTextElement,
    /// 一em未満の正の間隔を隔てた二operand。
    pair: [ParsedTextElement; 2],
    /// 正規化された通常本文の同じキーの出現数。
    matches: usize,
}

impl Index {
    /// 親の書式も含めて変更されていない数値対だけを返す。
    pub(super) fn get(&self, owner: &ParsedTextElement) -> Option<&[ParsedTextElement; 2]> {
        let index = self.index(owner)?;
        let entry = &self.entries[index];
        (entry.owner == *owner).then_some(&entry.pair)
    }

    /// 正規化済みの親を予算内で複製し、二断片の所有を移す。
    pub(super) fn push(
        &mut self,
        budget: &DecodeBudget,
        owner: &ParsedTextElement,
        pair: [ParsedTextElement; 2],
    ) -> Option<()> {
        let Some(geometry) = geometry(owner) else {
            return Some(());
        };
        let owner = copy(budget, owner)?;
        crate::metadata_workspace::try_push(
            budget,
            &mut self.entries,
            Entry {
                geometry,
                owner,
                pair,
                matches: 0,
            },
        )
    }

    /// 通常本文の同じ座標・本文・fontが一つだけの場合に限定する。
    pub(super) fn keep_unique(&mut self, budget: &DecodeBudget, elements: &[ParsedTextElement]) {
        if self.entries.is_empty() {
            return;
        }
        self.sort();
        for element in elements {
            if budget.is_stopped() {
                return;
            }
            if let Some(index) = self.index(element) {
                self.entries[index].matches += 1;
            }
        }
        self.entries.retain(|entry| entry.matches == 1);
    }

    /// 確認済みのページ別名を親と二operandへ同時に適用する。
    pub(super) fn rename(
        &mut self,
        budget: &DecodeBudget,
        from: &str,
        to: &str,
        belongs: impl Fn(usize) -> bool,
    ) -> Option<bool> {
        let mut changed = false;
        for entry in &mut self.entries {
            if budget.is_stopped() {
                return None;
            }
            if belongs(entry.owner.page)
                && entry
                    .owner
                    .font_name
                    .as_deref()
                    .is_some_and(|name| name.eq_ignore_ascii_case(from) && name != to)
            {
                for element in std::iter::once(&mut entry.owner).chain(&mut entry.pair) {
                    element.font_name = Some(crate::metadata_map::copy(budget, to)?);
                }
                changed = true;
            }
        }
        Some(changed)
    }

    /// font別名変更の後にも完全一致で検索できる順序へ戻す。
    pub(super) fn sort(&mut self) {
        self.entries.sort_unstable_by(|a, b| {
            (
                a.geometry,
                a.owner.text.as_str(),
                a.owner.font_name.as_deref(),
            )
                .cmp(&(
                    b.geometry,
                    b.owner.text.as_str(),
                    b.owner.font_name.as_deref(),
                ))
        });
    }

    /// 検索時は本文や書式を複製しない。
    fn index(&self, owner: &ParsedTextElement) -> Option<usize> {
        let geometry = geometry(owner)?;
        self.entries
            .binary_search_by(|entry| compare(entry, geometry, owner))
            .ok()
    }
}

/// 書式の異なる重ね刷りも同じ所有キーとして数え、一意と誤認しない。
fn compare(entry: &Entry, geometry: Geometry, owner: &ParsedTextElement) -> Ordering {
    (
        entry.geometry,
        entry.owner.text.as_str(),
        entry.owner.font_name.as_deref(),
    )
        .cmp(&(geometry, owner.text.as_str(), owner.font_name.as_deref()))
}

/// 文字列の複製前に累積metadata容量を予約し、数値本文の解析件数は増やさない。
fn copy(budget: &DecodeBudget, element: &ParsedTextElement) -> Option<ParsedTextElement> {
    Some(ParsedTextElement {
        text: crate::text_result_storage::copy(budget, Some(&element.text))??,
        font_name: crate::text_result_storage::copy(budget, element.font_name.as_deref())?,
        fill_color: crate::text_result_storage::copy(budget, element.fill_color.as_deref())?,
        ..*element
    })
}

/// 表示原点の正規化前に、元の文字要素番号へ結び付けた断片。
#[derive(Default)]
pub(crate) struct Pending {
    /// 同じstream内では文字要素番号順に追加する。
    pub(crate) entries: Vec<(usize, [ParsedTextElement; 2])>,
}

impl Pending {
    /// 既存の数値対への三つ目の結合は破棄し、新しい二断片だけを予算内で記録する。
    pub(super) fn record(
        &mut self,
        budget: &DecodeBudget,
        index: usize,
        previous: &ParsedTextElement,
        text: &str,
        bounds: ParsedBounds,
        eligible: bool,
    ) -> Option<()> {
        if self.entries.last().is_some_and(|entry| entry.0 == index) {
            self.entries.pop();
            return Some(());
        }
        if !eligible
            || !crate::numeric_tj_gap::decimal(&previous.text)
            || !crate::numeric_tj_gap::decimal(text)
            || previous.text.trim() != previous.text
            || text.trim() != text
        {
            return Some(());
        }
        let first = copy(budget, previous)?;
        let second = ParsedTextElement {
            text: crate::text_result_storage::copy(budget, Some(text))??,
            bounds,
            ..copy(budget, previous)?
        };
        crate::metadata_workspace::try_push(budget, &mut self.entries, (index, [first, second]))
    }
}
