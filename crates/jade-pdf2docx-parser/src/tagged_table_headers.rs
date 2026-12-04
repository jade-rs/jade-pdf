//! 構造木で確認したTHだけ、実際に可視抽出した文字描画へ結び付ける。
use crate::{
    ParsedBounds, ParsedTableHeaderRow, ParsedTableHeaderSpan, ParsedTextElement,
    decode::DecodeBudget, metadata_workspace,
};
mod marked;
mod tree;

/// 一意なページMCIDと、可視描画から取得したセル断片。
struct PendingRow {
    /// 原本の表オブジェクト番号。
    table_object_number: u32,
    /// 見出し群での行番号。
    row_index: usize,
    /// 全ての表示断片が揃ったかを検査するための行数。
    row_count: usize,
    /// 正式なページ順。
    page: usize,
    /// TH順に確定したID。
    mcids: Vec<Vec<u32>>,
    /// 各THから読んだ結合寸法。
    spans: Vec<ParsedTableHeaderSpan>,
    /// 見出し行を確定する前に罫線だけであることを確かめる、TR直下の本文ID。
    border_mcids: Vec<u32>,
    /// 複製量を予約してから保存する文字断片。
    cells: Vec<Vec<ParsedTextElement>>,
    /// セル内の対応量が上限を越えた候補は部分的に公開しない。
    valid: bool,
}

/// 本文抽出が終わるまで、原本タグの候補と可視文字を一緒に保持する。
#[derive(Default)]
pub(crate) struct Headers {
    /// 上限を検査した先頭TR候補。
    rows: Vec<PendingRow>,
}

impl Headers {
    /// 正式Rootに構造木がない通常入力には追加配列を確保しない。
    pub(crate) fn read(budget: &DecodeBudget, bytes: &[u8], source: &[u8]) -> Self {
        let Some(groups) = tree::read(budget, bytes, source) else {
            return Self::default();
        };
        let count = groups.iter().map(|group| group.rows.len()).sum();
        let Some(mut pending) = budget.metadata_vector(count) else {
            return Self::default();
        };
        for group in groups {
            let row_count = group.rows.len();
            for (row_index, row) in group.rows.into_iter().enumerate() {
                let Some(mut cells) = budget.metadata_vector(row.mcids.len()) else {
                    return Self::default();
                };
                cells.resize_with(row.mcids.len(), Vec::new);
                pending.push(PendingRow {
                    table_object_number: group.table,
                    row_index,
                    row_count,
                    page: row.page,
                    mcids: row.mcids,
                    spans: row.spans,
                    border_mcids: row.border_mcids,
                    cells,
                    valid: true,
                });
            }
        }
        Self { rows: pending }
    }

    /// 候補ページだけを字句走査し、文字描画の命令位置をMCIDへ対応させる。
    pub(crate) fn page<'a>(
        &'a mut self,
        budget: &DecodeBudget,
        page: usize,
        content: &[u8],
    ) -> Option<PageText<'a>> {
        if !self.rows.iter().any(|row| row.page == page) {
            return None;
        }
        let intervals = marked::read(budget, content)?;
        for row in self.rows.iter_mut().filter(|row| row.page == page) {
            row.valid &= row.border_mcids.iter().all(|id| {
                intervals
                    .iter()
                    .find(|span| span.mcid == *id)
                    .is_some_and(|span| marked::filled_rule(budget, &content[span.start..span.end]))
            });
        }
        Some(PageText {
            page,
            rows: &mut self.rows,
            intervals,
        })
    }

    /// 全セルの描画を確認した行だけを、断片の所有権を移して公開する。
    pub(crate) fn finish(self, budget: &DecodeBudget) -> Vec<ParsedTableHeaderRow> {
        if self.rows.is_empty() {
            return Vec::new();
        }
        let Some(mut rows) = budget.metadata_vector(self.rows.len()) else {
            return Vec::new();
        };
        let mut pending = self.rows.into_iter();
        while let Some(first) = pending.next() {
            let group_count = first.row_count;
            let begin = rows.len();
            let mut complete = true;
            for row in std::iter::once(first).chain(pending.by_ref().take(group_count - 1)) {
                complete &= row.valid && row.cells.iter().all(|cell| !cell.is_empty());
                rows.push(ParsedTableHeaderRow {
                    table_object_number: row.table_object_number,
                    row_index: row.row_index,
                    row_count: row.row_count,
                    cells: row.cells,
                    spans: row.spans,
                });
            }
            if !complete {
                rows.truncate(begin);
            }
        }
        rows
    }
}

/// 一つのページの、重複も入れ子MCIDもない可視文字への対応。
pub(crate) struct PageText<'a> {
    /// 元のページ番号。
    page: usize,
    /// 対応した文字を格納する行候補。
    rows: &'a mut [PendingRow],
    /// 本文内の命令byte範囲とID。
    intervals: Vec<marked::Span>,
}

impl PageText<'_> {
    /// 抽出で可視性と座標を確認できた描画だけを、予算内で保存する。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &mut self,
        budget: &DecodeBudget,
        sequence: usize,
        bounds: ParsedBounds,
        baseline_y: Option<f32>,
        font_size: f32,
        text: &str,
    ) {
        if text.trim().is_empty() {
            return;
        }
        let Some(index) = self
            .intervals
            .partition_point(|span| span.start <= sequence)
            .checked_sub(1)
        else {
            return;
        };
        let span = &self.intervals[index];
        if sequence >= span.end {
            return;
        }
        let Some((row, column)) = self.rows.iter_mut().find_map(|row| {
            (row.page == self.page && row.valid)
                .then(|| {
                    row.mcids
                        .iter()
                        .position(|ids| ids.contains(&span.mcid))
                        .map(|column| (row, column))
                })
                .flatten()
        }) else {
            return;
        };
        if row.cells[column].len() >= 256 {
            row.valid = false;
            return;
        }
        let Some(Some(text)) = crate::text_result_storage::copy(budget, Some(text)) else {
            return;
        };
        let element = ParsedTextElement {
            source_background: None,
            baseline_y,
            page: self.page,
            bounds,
            font_size,
            font_weight: None,
            fill_stroke_width: None,
            font_name: None,
            fill_color: None,
            text,
        };
        let _ = metadata_workspace::try_push(budget, &mut row.cells[column], element);
    }
}
