//! 罫線のない長い一覧を、各行で反復する短いセルから確認する。
use super::{
    ParsedDocument, PositionedTable, layout_space, positioned_table_from_text_grid,
    table_rule_topology, text_grid_limits, text_grid_row_cells, vertical_prose,
};

/// 通常の反復列で扱える行数を超える一覧だけに適用する。
const MIN_ROWS: usize = text_grid_limits::MAX_ROWS + 1;
/// 一覧として調べる最大行数。
const MAX_ROWS: usize = 64;
/// 一覧候補として調べる原本断片の最大数。
const MAX_FRAGMENTS: usize = 384;
/// 一覧と認める列数。二列の本文段組や極端に細かい断片配置を除く。
const COLUMNS: std::ops::RangeInclusive<usize> = 3..=8;
/// 各列の左端と先頭行の列左端との差の上限（pt）。
const ANCHOR_TOLERANCE_PT: f32 = 3.0;
/// 一覧内の個々のセルで確認する最大文字数。
const MAX_CELL_CHARS: usize = 16;
/// 一覧全体で許容する、セルあたりの平均文字数。
const MAX_AVERAGE_CHARS: usize = 10;

/// 多数の行が同じ短い列を持つ場合に、罫線を付けず編集可能なWord表にする。
pub(super) fn infer(parsed: &ParsedDocument, page: usize) -> Option<PositionedTable> {
    let mut texts: Vec<_> = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page && !text.text.trim().is_empty())
        .take(MAX_FRAGMENTS + 1)
        .collect();
    if !(MIN_ROWS * *COLUMNS.start()..=MAX_FRAGMENTS).contains(&texts.len()) {
        return None;
    }
    texts.sort_by(|a, b| b.bounds.y0.total_cmp(&a.bounds.y0));
    let rows = text_grid_row_cells(text_grid_limits::rows_with_limit(
        texts.iter().copied(),
        MAX_ROWS,
    )?);
    let first = rows.first()?;
    if rows.len() < MIN_ROWS || !COLUMNS.contains(&first.len()) {
        return None;
    }
    let anchors: Vec<_> = first.iter().map(|cell| cell.x0).collect();
    let mut characters = 0;
    for row in &rows {
        if row.len() != anchors.len() {
            return None;
        }
        for (cell, anchor) in row.iter().zip(&anchors) {
            let length = cell.text.chars().take(MAX_CELL_CHARS + 1).count();
            if (cell.x0 - anchor).abs() > ANCHOR_TOLERANCE_PT || length > MAX_CELL_CHARS {
                return None;
            }
            characters += length;
        }
    }
    let cell_count = rows.len() * anchors.len();
    if characters > MAX_AVERAGE_CHARS * cell_count {
        return None;
    }
    // 一字のセルが水平にそろって見える場合は、既存の縦書き本文判定を優先する。
    if characters == cell_count
        && let Some(source_page) = parsed
            .pages
            .iter()
            .find(|source| source.page_number == page)
        && vertical_prose::Page::detect(
            source_page,
            &texts,
            &parsed.embedded_fonts,
            &layout_space::family(&parsed.embedded_fonts, &parsed.text_elements),
        )
        .is_some()
    {
        return None;
    }
    let graphics = table_rule_topology::page(parsed, page);
    positioned_table_from_text_grid(parsed, page, rows, &anchors, &graphics, MIN_ROWS, true)
}
