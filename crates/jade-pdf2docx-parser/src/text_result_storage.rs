//! 文字結果の属性コピー・結合領域を確保前のmetadata累積容量へ予約する。
use crate::ParsedTextElement;
use crate::decode::DecodeBudget;

#[cfg(test)]
#[path = "text_aggregate_budget_tests.rs"]
mod aggregate_budget_tests;

/// ページごとの予約済み文字を保ち、全件数が確定してから一度だけ集約する。
#[derive(Default)]
pub(crate) struct PageChunks {
    /// 一ページだけであれば確保し直さず移す既存の文字配列。
    first: Vec<ParsedTextElement>,
    /// 二ページだけならページ配列用の別slotを確保しない。
    second: Option<Vec<ParsedTextElement>>,
    /// ページ順の残りの文字配列。格納先のslotも共通予算で確保する。
    remaining: Vec<Vec<ParsedTextElement>>,
    /// 保持した全文字要素の数。後続ページの根拠のindexにも使う。
    len: usize,
}

impl PageChunks {
    /// 文字要素の総数を返す。
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// ページの各文字を複製せず、構築済み配列の所有権を引き継ぐ。
    pub(crate) fn push(
        &mut self,
        budget: &DecodeBudget,
        mut page: Vec<ParsedTextElement>,
    ) -> Option<()> {
        if budget.is_stopped() {
            return None;
        }
        if page.is_empty() {
            return Some(());
        }
        let len = self.len.checked_add(page.len())?;
        if self.first.is_empty() {
            self.first = page;
        } else if self.second.is_none() {
            if len <= self.first.capacity() {
                self.first.append(&mut page);
            } else {
                self.second = Some(page);
            }
        } else {
            crate::metadata_workspace::try_push(budget, &mut self.remaining, page)?;
        }
        self.len = len;
        Some(())
    }

    /// 予約可能な全件数が揃った場合だけ、元のページ順で集約結果を公開する。
    pub(crate) fn finish(mut self, budget: &DecodeBudget) -> Option<Vec<ParsedTextElement>> {
        if budget.is_stopped() {
            return None;
        }
        if self.len > self.first.capacity() {
            let mut exact = budget.metadata_vector(self.len)?;
            exact.append(&mut self.first);
            self.first = exact;
        }
        for mut page in self.second.into_iter().chain(self.remaining) {
            self.first.append(&mut page);
        }
        Some(self.first)
    }
}

/// 集約配列の新容量全体を予約し、文字列を複製せず結果を移動する。
pub(crate) fn append(
    budget: &DecodeBudget,
    values: &mut Vec<crate::ParsedTextElement>,
    mut addition: Vec<crate::ParsedTextElement>,
) -> Option<()> {
    if budget.is_stopped() {
        return None;
    }
    if values.capacity() == 0 {
        *values = addition;
        return Some(());
    }
    let needed = values.len().checked_add(addition.len())?;
    if needed > values.capacity() {
        let capacity = needed.max(values.capacity().saturating_mul(2));
        let mut replacement = budget.metadata_vector(capacity)?;
        replacement.append(values);
        *values = replacement;
    }
    values.append(&mut addition);
    Some(())
}

/// 保存が必要な属性だけを、要求byte全体の予約後に複製する。
pub(crate) fn copy(budget: &DecodeBudget, text: Option<&str>) -> Option<Option<String>> {
    let Some(text) = text else {
        return (!budget.is_stopped()).then_some(None);
    };
    let mut output = budget.metadata_vector(text.len())?;
    output.extend_from_slice(text.as_bytes());
    Some(Some(String::from_utf8(output).ok()?))
}

/// 足りない場合は倍増後の全領域を予約し、旧文字列を移動して結合する。
pub(crate) fn extend(budget: &DecodeBudget, text: &mut String, suffix: &str) -> Option<()> {
    if budget.is_stopped() {
        return None;
    }
    let needed = text.len().checked_add(suffix.len())?;
    if needed > text.capacity() {
        let capacity = needed.max(text.capacity().saturating_mul(2));
        let mut output = budget.metadata_vector(capacity)?;
        output.append(&mut std::mem::take(text).into_bytes());
        *text = String::from_utf8(output).ok()?;
    }
    text.push_str(suffix);
    Some(())
}
