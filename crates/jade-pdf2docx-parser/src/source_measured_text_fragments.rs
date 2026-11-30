//! 結合したTj/TJの実測断片を、通常IRに追加せず完全一致の親へ対応させる。
use super::{Geometry, geometry};
use crate::{ParsedBounds, ParsedTextElement, decode::DecodeBudget};

/// 正規化済みの原本で、一意な親と照合する断片の索引。
#[derive(Default)]
pub(super) struct Index {
    /// 元の座標・本文・fontのキー順に並べる記録。
    entries: Vec<Entry>,
}

/// 同じ文字objectで実測された部分列と、結合後の本文との対応。
struct Entry {
    /// 丸めずに照合する元の表示座標。
    geometry: Geometry,
    /// 書式を含む完全一致の照合対象。
    owner: ParsedTextElement,
    /// 推定字幅やliteral内の文字分割を含まない二〜六十四断片。
    fragments: Vec<ParsedTextElement>,
    /// 正規化後の通常本文にある同じキーの数。
    matches: usize,
}

impl Index {
    /// 所有する元の本文と書式が変わっていない断片だけを返す。
    pub(super) fn get(&self, owner: &ParsedTextElement) -> Option<&[ParsedTextElement]> {
        let entry = &self.entries[self.index(owner)?];
        (entry.owner == *owner).then_some(entry.fragments.as_slice())
    }

    /// 断片の所有を移し、親の複製も共有metadata予算内で確保する。
    pub(super) fn push(
        &mut self,
        budget: &DecodeBudget,
        owner: &ParsedTextElement,
        fragments: Vec<ParsedTextElement>,
    ) -> Option<()> {
        let Some(geometry) = geometry(owner) else {
            return Some(());
        };
        if !(2..=64).contains(&fragments.len()) {
            return Some(());
        }
        let owner = copy(budget, owner, (&owner.text, owner.bounds, owner.baseline_y))?;
        crate::metadata_workspace::try_push(
            budget,
            &mut self.entries,
            Entry {
                geometry,
                owner,
                fragments,
                matches: 0,
            },
        )
    }

    /// 書式違いの重ね刷りも同じ座標キーとして数え、一意な親だけを残す。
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
        self.entries.retain(|e| e.matches == 1);
    }

    /// ページごとに確認したfont別名を、親と各断片へ同時に適用する。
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
                for element in std::iter::once(&mut entry.owner).chain(&mut entry.fragments) {
                    element.font_name = Some(crate::metadata_map::copy(budget, to)?);
                }
                changed = true;
            }
        }
        Some(changed)
    }

    /// font別名変更の後にも座標・本文・fontの完全一致索引へ戻す。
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

    /// 検索時は原本の文字列や書式を複製しない。
    fn index(&self, owner: &ParsedTextElement) -> Option<usize> {
        let geometry = geometry(owner)?;
        self.entries
            .binary_search_by(|entry| {
                (
                    entry.geometry,
                    entry.owner.text.as_str(),
                    entry.owner.font_name.as_deref(),
                )
                    .cmp(&(
                        geometry,
                        owner.text.as_str(),
                        owner.font_name.as_deref(),
                    ))
            })
            .ok()
    }
}

/// 実測した本文・矩形・基線を、同じ書式から予算内で一度だけ複製する。
fn copy(
    budget: &DecodeBudget,
    style: &ParsedTextElement,
    draw: (&str, ParsedBounds, Option<f32>),
) -> Option<ParsedTextElement> {
    Some(ParsedTextElement {
        text: crate::text_result_storage::copy(budget, Some(draw.0))??,
        bounds: draw.1,
        baseline_y: draw.2,
        font_name: crate::text_result_storage::copy(budget, style.font_name.as_deref())?,
        fill_color: crate::text_result_storage::copy(budget, style.fill_color.as_deref())?,
        ..*style
    })
}

/// 表示原点の正規化前に、通常IRの要素番号順で保持する補助情報。
#[derive(Default)]
pub(crate) struct Pending {
    /// 上限超過や不明な結合があった親はNoneのまま記録し、後続断片で復活させない。
    pub(crate) entries: Vec<(usize, Option<Vec<ParsedTextElement>>)>,
}

impl Pending {
    /// 安全な実測描画の結合だけを蓄積し、途中欠落や上限超過から部分的な根拠を返さない。
    pub(super) fn record(
        &mut self,
        budget: &DecodeBudget,
        index: usize,
        previous: &ParsedTextElement,
        draw: (&str, ParsedBounds, Option<f32>),
        eligible: bool,
    ) -> Option<()> {
        if let Some((_, fragments)) = self.entries.last_mut().filter(|entry| entry.0 == index) {
            if !eligible || fragments.as_ref().is_some_and(|v| v.len() >= 64) {
                *fragments = None;
            } else if let Some(fragments) = fragments {
                let next = copy(budget, previous, draw)?;
                crate::metadata_workspace::try_push(budget, fragments, next)?;
            }
            return Some(());
        }
        if !eligible {
            return Some(());
        }
        let mut fragments = budget.metadata_vector(2)?;
        fragments.push(copy(
            budget,
            previous,
            (&previous.text, previous.bounds, previous.baseline_y),
        )?);
        fragments.push(copy(budget, previous, draw)?);
        crate::metadata_workspace::try_push(budget, &mut self.entries, (index, Some(fragments)))
    }
}
