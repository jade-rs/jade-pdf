//! 原本THと復元セルの本文・位置が全て一致した先頭行だけ、梱包時の見出しへ渡す。
use super::*;
mod xml;

/// 原本との対応を済ませた、Word先頭行のセル順の照合値。
pub(super) struct Plan {
    /// 空白を除く全文字を保持する。出力文字列そのものは変更しない。
    texts: Vec<String>,
}

/// セル照合で空白のrun分割だけを無視し、可視文字の差を残す。
fn key(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

/// 原本THの全断片が同じページの復元先頭セルに収まり、全セル文字が一致するか読む。
fn matches(table: &PositionedTable, row: &jade_pdf2docx_parser::ParsedTableHeaderRow) -> bool {
    if !table.nested_tables.is_empty() || table.table.rows.len() < 2 {
        return false;
    }
    let Some(cells) = table.native_cells.first() else {
        return false;
    };
    if cells.len() != row.cells.len() || cells.len() < 2 {
        return false;
    }
    let merged = if let Some(model) = table.docx_table.as_ref() {
        model.rows.first().is_none_or(|r| {
            r.len() != cells.len()
                || r.iter()
                    .any(|c| c.grid_span != 1 || c.vertical_merge.is_some())
        })
    } else {
        table.table.spans.first().is_none_or(|spans| {
            spans.len() != cells.len()
                || spans
                    .iter()
                    .any(|span| span.row_span != 1 || span.col_span != 1)
        })
    };
    if merged {
        return false;
    }
    native_table_text::matches_tagged_header(cells, &row.cells, table.page)
}

/// 複数の表へ対応する曖昧な原本行は採用せず、一意な先頭行だけを梱包へ渡す。
pub(super) fn plans(parsed: &ParsedDocument, tables: &[PositionedTable]) -> Vec<Plan> {
    let mut plans = Vec::new();
    for row in &parsed.source_table_header_rows {
        let mut matching = tables.iter().filter(|table| matches(table, row));
        let Some(table) = matching.next() else {
            continue;
        };
        if matching.next().is_some() {
            continue;
        }
        plans.push(Plan {
            texts: table.table.rows[0].iter().map(|text| key(text)).collect(),
        });
    }
    plans
}

/// docx-rsが直接表せないtblHeaderだけを、一意に照合した行へ挿入する。
pub(super) fn apply(document: &mut Vec<u8>, plans: &[Plan]) -> Result<(), ConvertError> {
    xml::apply(document, plans)
}
