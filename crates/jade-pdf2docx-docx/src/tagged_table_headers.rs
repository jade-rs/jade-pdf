//! 原本THと復元セルの本文・位置が全て一致した先頭行群を、梱包時の見出しへ渡す。
use super::*;
use jade_pdf2docx_parser::ParsedTableHeaderRow;
mod xml;

/// 原本との対応を済ませた、Word先頭行のセル順の照合値。
pub(super) struct Plan {
    /// 空白を除く全文字を保持する。出力文字列そのものは変更しない。
    texts: Vec<Vec<String>>,
}

/// セル照合で空白のrun分割だけを無視し、可視文字の差を残す。
fn key(text: &str) -> String {
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

/// 原本THの全断片が同じページの復元先頭セルに収まり、全セル文字が一致するか読む。
fn matches(table: &PositionedTable, row: &ParsedTableHeaderRow) -> bool {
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
    native_table_text::matches_tagged_header(
        cells.iter().map(Option::as_ref),
        &row.cells,
        table.page,
    )
}

/// 結合セルを含む先頭行群を、Wordで実際に出力するセル順と照合する。
fn multirow_texts(table: &PositionedTable, rows: &[ParsedTableHeaderRow]) -> Option<Plan> {
    let model = table.docx_table.as_ref()?;
    let body = model.rows.get(rows.len())?;
    if !table.nested_tables.is_empty()
        || body
            .iter()
            .any(|cell| cell.vertical_merge == Some(DocxVerticalMerge::Continue))
    {
        return None;
    }
    let mut texts = Vec::with_capacity(rows.len());
    for (index, source) in rows.iter().enumerate() {
        let cells = &model.rows[index];
        let native = table.native_cells.get(index)?;
        if cells.len() != native.len() || source.spans.len() != source.cells.len() {
            return None;
        }
        let mut column = 0;
        let mut source_cells = Vec::with_capacity(source.cells.len());
        for (cell, native_cell) in cells.iter().zip(native) {
            let start_column = column;
            column += cell.grid_span.max(1);
            if cell.vertical_merge == Some(DocxVerticalMerge::Continue) {
                if index == 0 || !cell.text.is_empty() {
                    return None;
                }
                continue;
            }
            let span = source.spans.get(source_cells.len())?;
            let row_span = if cell.vertical_merge == Some(DocxVerticalMerge::Restart) {
                vertical_merge_row_span(model, index, start_column, model.rows.len())
            } else {
                1
            };
            if span.rows.is_some_and(|expected| expected != row_span)
                || span
                    .columns
                    .is_some_and(|expected| expected != cell.grid_span)
            {
                return None;
            }
            source_cells.push(native_cell.as_ref());
        }
        if source_cells.len() != source.cells.len()
            || !native_table_text::matches_tagged_header(
                source_cells.into_iter(),
                &source.cells,
                table.page,
            )
        {
            return None;
        }
        texts.push(cells.iter().map(|cell| key(&cell.text)).collect());
    }
    Some(Plan { texts })
}

/// 複数の表へ対応する曖昧な原本行群は採用せず、一意に対応させて梱包へ渡す。
pub(super) fn plans(parsed: &ParsedDocument, tables: &[PositionedTable]) -> Vec<Plan> {
    let mut plans = Vec::new();
    for rows in parsed
        .source_table_header_rows
        .chunk_by(|a, b| a.table_object_number == b.table_object_number)
    {
        if !rows
            .iter()
            .enumerate()
            .all(|(index, row)| row.row_index == index && row.row_count == rows.len())
        {
            continue;
        }
        let mut matching = tables.iter().filter_map(|table| {
            if rows.len() == 1 {
                return matches(table, &rows[0]).then(|| Plan {
                    texts: vec![table.table.rows[0].iter().map(|text| key(text)).collect()],
                });
            }
            multirow_texts(table, rows)
        });
        if let Some(plan) = matching.next()
            && matching.next().is_none()
        {
            plans.push(plan);
        }
    }
    plans
}

/// docx-rsが直接表せないtblHeaderだけを、一意に照合した行へ挿入する。
pub(super) fn apply(document: &mut Vec<u8>, plans: &[Plan]) -> Result<(), ConvertError> {
    xml::apply(document, plans)
}
