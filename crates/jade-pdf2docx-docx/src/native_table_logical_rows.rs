//! 罫線のない本文帯の同期した表示行を、元の辺と文字位置を保つWord行へ分ける。
use super::*;

/// 高さで対応させるとき、同じ行の字とみなす上端の差（字の大きさに対する比）。
const SAME_ROW_RATIO: f32 = 0.5;

/// 名称と金額の行で、金額の行を分けた行の上端へそろえるずれの上限（pt）。
const ITEM_ROW_NUDGE_PT: f32 = 1.0;

/// 一つの物理行から、照合できた表示行と同じ数だけ作ったWord行。
struct Split {
    /// 元の列幅と横結合を保つ行モデル。
    rows: Vec<Vec<DocxTableCellModel>>,
    /// 原本の表示行・font・原点に対応するセル。
    cells: Vec<Vec<Option<Cell>>>,
    /// 元の物理行の全高を保存するtwip行高。
    heights: Vec<f32>,
}

/// 原本との対応が完全な罫線表だけを対象に、本文行を局所的に細分する。
pub(super) fn refine(table: PositionedTable) -> PositionedTable {
    refine_rows(table, false)
}

/// `items_only` なら、名称と金額の行だけを分ける（囲みの表の中の子表）。
fn refine_rows(mut table: PositionedTable, items_only: bool) -> PositionedTable {
    // 囲みの表の中の子表（公告の枠の中の貸借対照表など）は、名称と金額の行だけ分ける。
    table.nested_tables = std::mem::take(&mut table.nested_tables)
        .into_iter()
        .map(|child| refine_rows(child, true))
        .collect();
    if !table.nested_tables.is_empty()
        || !table.source_cell_runs.is_empty()
        || !table.native_cells.iter().any(|row| {
            row.iter()
                .flatten()
                .filter(|cell| cell.lines.len() >= 3)
                .nth(1)
                .is_some()
        })
    {
        return table;
    }
    let fallback;
    let model = match table.docx_table.as_ref() {
        Some(model) => model,
        None if table.plain_source_grid => {
            let model = docx_table_model_from_ocr_table(&table.table);
            let model = docx_table_model_with_cell_underlines(&model, &table.cell_underlines);
            fallback = docx_table_model_with_cell_alignments(&model, &table.cell_alignments);
            &fallback
        }
        None => return table,
    };
    if model.rows.len() != table.native_cells.len()
        || model.rows.len() != table.row_heights_twips.len()
    {
        return table;
    }
    let Some(cols) = table.table.col_count() else {
        return table;
    };
    let mut rows = Vec::new();
    let mut cells = Vec::new();
    let mut heights = Vec::new();
    let mut changed = false;
    for ((row, native), height) in model
        .rows
        .iter()
        .zip(&table.native_cells)
        .zip(&table.row_heights_twips)
    {
        if let Some(split) = split(row, native, *height, table.plain_source_grid, items_only) {
            rows.extend(split.rows);
            cells.extend(split.cells);
            heights.extend(split.heights);
            changed = true;
        } else {
            rows.push(row.clone());
            cells.push(native.clone());
            heights.push(*height);
        }
    }
    if !changed {
        return table;
    }
    let model = DocxTableModel { rows };
    let mut text = vec![vec![String::new(); cols]; model.rows.len()];
    let mut underlines = vec![vec![false; cols]; model.rows.len()];
    let mut alignments = vec![vec![ParagraphAlignment::Left; cols]; model.rows.len()];
    for (index, row) in model.rows.iter().enumerate() {
        let mut col = 0;
        for cell in row {
            if col >= cols || col + cell.grid_span.max(1) > cols {
                return table;
            }
            text[index][col] = cell.text.clone();
            underlines[index][col] = cell.underlined;
            alignments[index][col] = cell.alignment;
            col += cell.grid_span.max(1);
        }
        if col != cols {
            return table;
        }
    }
    table.table = OcrTable::with_spans(
        text,
        ocr_spans_from_docx_table_model(&model, model.rows.len(), cols),
    );
    table.cell_underlines = underlines;
    table.cell_alignments = alignments;
    table.docx_table = Some(model);
    table.native_cells = cells;
    table.row_heights_twips = heights;
    // 元の物理gridは表全体の寸法・列位置として残す。
    // 分割後の行indexには使わず、対角線側も行数が同じ場合だけ元の行境界を照合する。
    table
}

/// 三行以上の同期した本文と、任意の小さい単位行が原本の帯に収まる場合だけ分割する。
fn split(
    row: &[DocxTableCellModel],
    native: &[Option<Cell>],
    height: f32,
    plain_grid: bool,
    items_only: bool,
) -> Option<Split> {
    if row.len() != native.len()
        || row.iter().any(|cell| {
            cell.borders.is_some_and(|b| {
                b.diagonal_tl2br.is_some()
                    || b.diagonal_tr2bl.is_some()
                    || b.source_side_sizes[0].is_some()
                    || b.source_side_sizes[2].is_some()
            })
        })
        || !height.is_finite()
        || height <= 0.0
    {
        return None;
    }
    // 縦に結合したセル（区分の名前など）は、分けた最初の行に置き、残りの行へ結合を続ける。
    let occupied = row
        .iter()
        .zip(native)
        .filter(|(cell, _)| cell.vertical_merge.is_none() && !cell.text.trim().is_empty())
        .map(|(_, cell)| cell.as_ref())
        .collect::<Option<Vec<_>>>()?;
    if occupied.len() < 2 {
        return None;
    }
    let item_columns = has_item_columns(&occupied);
    // 縦に結合したセルのある行は、名称と金額の行だけ分ける（折り返した本文の行は分けない）。
    if (items_only || plain_grid || row.iter().any(|cell| cell.vertical_merge.is_some()))
        && !item_columns
    {
        return None;
    }
    let first = occupied[0];
    let positions = row
        .iter()
        .enumerate()
        .filter(|(_, cell)| cell.vertical_merge.is_none() && !cell.text.trim().is_empty())
        .map(|(position, _)| position)
        .collect::<Vec<_>>();
    if occupied
        .iter()
        .any(|cell| cell.top != first.top || cell.bottom != first.bottom)
    {
        return None;
    }
    // 分けた行ごとの、各セルの表示行の番号。
    let slots = indexed_slots(native, &positions, &occupied, item_columns).or_else(|| {
        item_columns
            .then(|| aligned_slots(native, &positions))
            .flatten()
    })?;
    let count = slots.len();
    // 分けた行のセルの表示行（折り返した名称は前の行へつないだ一行）。
    let line_at = |position: usize, index: usize| -> Option<StructuredTextLine> {
        let cell = native.get(position)?.as_ref()?;
        let indices = slots.get(index)?.get(position)?;
        let mut lines = indices.iter().filter_map(|&line| cell.lines.get(line));
        let mut joined = lines.next()?.clone();
        for line in lines {
            joined.text.push_str(&line.text);
            joined.runs.extend(line.runs.iter().cloned());
            joined.left_x = joined.left_x.min(line.left_x);
            joined.right_x = joined.right_x.max(line.right_x);
        }
        Some(joined)
    };
    let mut edges = vec![first.top];
    // 分けた各行で、最も上にある字の上端（金額の行のずれをそろえる先）。
    let mut line_tops = Vec::with_capacity(count);
    for index in 0..count {
        let top = positions
            .iter()
            .filter_map(|&position| line_at(position, index).map(|line| line.top_y))
            .fold(f32::NEG_INFINITY, f32::max);
        if !top.is_finite()
            || positions
                .iter()
                .filter_map(|&position| line_at(position, index))
                .any(|line| !line.top_y.is_finite() || top - line.top_y > TEXT_ROW_Y_TOLERANCE_PT)
        {
            return None;
        }
        line_tops.push(top);
        if index > 0 {
            edges.push(top);
        }
    }
    edges.push(first.bottom);
    // 原本行の薄罫線補正は、上辺のある最初の論理行から後続の位置へ持ち越す。
    let leading_extra = if plain_grid && row.iter().all(|cell| cell.borders.is_some_and(|b| b.top))
    {
        (height - ((first.top - first.bottom) * 20.0).round()).max(0.0)
    } else {
        0.0
    };
    let mut rows = Vec::new();
    let mut cells = Vec::new();
    let mut heights = Vec::new();
    let mut used = 0.0;
    let anchors = native
        .iter()
        .map(|cell| {
            cell.as_ref().map(|cell| {
                native_numeric_alignment::right_anchors(&cell.lines, cell.left, cell.right)
            })
        })
        .collect::<Vec<_>>();
    for index in 0..count {
        let row_height = if index + 1 == count {
            height - used
        } else {
            let cumulative = ((first.top - edges[index + 1]) * 20.0).round() + leading_extra;
            cumulative - used
        };
        if !row_height.is_finite() || row_height <= 0.0 {
            return None;
        }
        used += row_height;
        let mut next_row = Vec::new();
        let mut next_cells = Vec::new();
        for (position, ((model, original), anchors)) in
            row.iter().zip(native).zip(&anchors).enumerate()
        {
            if model.vertical_merge.is_some() {
                let mut model = model.clone();
                if index > 0 {
                    model.text = String::new();
                    model.vertical_merge = Some(DocxVerticalMerge::Continue);
                }
                next_row.push(model);
                next_cells.push(if index == 0 { original.clone() } else { None });
                continue;
            }
            let mut model = DocxTableCellModel {
                text: String::new(),
                ..*model
            };
            if let Some(borders) = model.borders.as_mut() {
                borders.top &= index == 0;
                borders.bottom &= index + 1 == count;
            }
            let line = line_at(position, index);
            // 字送りと字の大きさが同じ行では、金額の行が名称の行より 1pt 足らず下にずれていても
            // 同じ行の字（分けた行の上端にそろえる）。
            let line = line.map(|line| {
                let offset = line_tops[index] - line.top_y;
                if item_columns && offset > 0.0 && offset <= ITEM_ROW_NUDGE_PT {
                    StructuredTextLine {
                        top_y: line_tops[index],
                        ..line
                    }
                } else {
                    line
                }
            });
            let cell = if let Some(line) = line.as_ref() {
                let original = original.as_ref()?;
                let source_index = *slots[index][position].first()?;
                let mut cell = Cell {
                    background: original.background,
                    left: original.left,
                    right: original.right,
                    top: edges[index],
                    bottom: edges[index + 1],
                    lines: vec![line.clone()],
                    single_line_runs: line.runs.clone(),
                    fallback_runs: Vec::new(),
                    logical_row_right_anchor: Some(*anchors.as_ref()?.get(source_index)?),
                    source_tabs: original
                        .source_tabs
                        .as_ref()
                        .filter(|tabs| tabs.alignment == docx_rs::TabValueType::Right)
                        .and_then(|tabs| {
                            Some(source_cell_tab_stops::CellTabs {
                                rows: vec![tabs.rows.get(source_index)?.clone()],
                                alignment: tabs.alignment,
                            })
                        }),
                    fitted_source_width: fitted_mixed_run_width(
                        line,
                        original.left,
                        original.right,
                    ),
                };
                // 名称と金額の行は、原本が字の大きさより詰めて組んでいても（分けた行の高さが字の
                // 大きさに足りなくても）分け、字の行の高さだけの枠で行間を決める。
                if item_columns && !line_spacings(&cell)?.all(|spacing| spacing.is_some()) {
                    cell.top = line.top_y;
                    cell.bottom = line.top_y - structured_line_max_font_size(line);
                }
                // 本番と同じ容量・丸め規則を使い、検査で段落IDを生成しない。
                if !line_spacings(&cell)?.all(|spacing| spacing.is_some()) {
                    return None;
                }
                model.text = line.text.clone();
                Some(cell)
            } else {
                model.underlined = false;
                original
                    .as_ref()
                    .filter(|cell| cell.lines.is_empty())
                    .cloned()
            };
            next_row.push(model);
            next_cells.push(cell);
        }
        rows.push(next_row);
        cells.push(next_cells);
        heights.push(row_height);
    }
    Some(Split {
        rows,
        cells,
        heights,
    })
}

/// 通常の閉じたセルでは、名称列、数値列、セル内に収まる文字位置を照合する。
fn has_item_columns(cells: &[&Cell]) -> bool {
    let mut labels = false;
    let mut values = false;
    for cell in cells {
        if cell
            .lines
            .iter()
            .any(|line| line.left_x < cell.left || line.right_x > cell.right)
        {
            return false;
        }
        let numbers = cell
            .lines
            .iter()
            .filter(|line| amount_token(&line.text))
            .count();
        labels |= numbers == 0;
        values |= numbers == cell.lines.len();
    }
    labels && values
}

/// 金額の字（数字と桁区切り。会計の負の数の括弧・三角を含む）か。
fn amount_token(text: &str) -> bool {
    let text = text.trim();
    let body = text
        .trim_start_matches(['△', '▲'])
        .trim_start()
        .trim_start_matches(['(', '（'])
        .trim_end_matches([')', '）']);
    native_numeric_alignment::numeric_token(body)
        && text.chars().filter(|ch| matches!(ch, '(' | '（')).count()
            == text.chars().filter(|ch| matches!(ch, ')' | '）')).count()
}

/// 表示行の数がそろうセルを、行の順で対応させる（単位行を持たない列は先頭を空ける）。
fn indexed_slots(
    native: &[Option<Cell>],
    positions: &[usize],
    occupied: &[&Cell],
    item_columns: bool,
) -> Option<Vec<Vec<Vec<usize>>>> {
    let count = occupied.iter().map(|cell| cell.lines.len()).max()?;
    let minimum = occupied.iter().map(|cell| cell.lines.len()).min()?;
    // 名称の列と数値だけの列が並ぶ行（貸借対照表の科目と金額など）は 2 行から分ける。
    let least = if item_columns && count == minimum {
        2
    } else {
        3
    };
    if minimum < least
        || count - minimum > 1
        || occupied.iter().any(|cell| {
            count != minimum
                && cell.lines.len() == count
                && structured_line_max_font_size(&cell.lines[0])
                    >= structured_line_max_font_size(&cell.lines[1]) * 0.8
        })
    {
        return None;
    }
    Some(
        (0..count)
            .map(|index| {
                (0..native.len())
                    .map(|position| {
                        let cell = native[position].as_ref()?;
                        if !positions.contains(&position) {
                            return None;
                        }
                        index.checked_sub(count.checked_sub(cell.lines.len())?)
                    })
                    .map(|slot: Option<usize>| slot.into_iter().collect())
                    .collect()
            })
            .collect(),
    )
}

/// 名称と金額の行で、表示行の数がそろわないセル（左右に並べた資産と負債の欄、折り返した科目
/// など）を、表示行の高さで対応させる。同じ高さに同じセルの行が二つある行は分けない。金額の
/// 無い行は前の行の名称の折り返しとしてつなぐ。
fn aligned_slots(native: &[Option<Cell>], positions: &[usize]) -> Option<Vec<Vec<Vec<usize>>>> {
    let mut lines = positions
        .iter()
        .flat_map(|&position| {
            native[position].iter().flat_map(move |cell| {
                cell.lines
                    .iter()
                    .enumerate()
                    .map(move |(index, line)| (position, index, line))
            })
        })
        .collect::<Vec<_>>();
    lines.sort_by(|a, b| b.2.top_y.total_cmp(&a.2.top_y));
    let mut rows: Vec<(f32, Vec<Option<usize>>)> = Vec::new();
    for (position, index, line) in lines {
        let size = structured_line_max_font_size(line);
        match rows.last_mut() {
            Some((top, slots)) if *top - line.top_y <= SAME_ROW_RATIO * size => {
                if slots[position].replace(index).is_some() {
                    return None;
                }
            }
            _ => {
                let mut slots = vec![None; native.len()];
                slots[position] = Some(index);
                rows.push((line.top_y, slots));
            }
        }
    }
    // 金額の無い行は、前の行の名称の折り返し（同じセルに前の行の字がある名称の欄の行だけ）。
    // 最初の行に金額が無ければ、折り返した本文なので分けない。
    let line = |position: usize, index: usize| native[position].as_ref()?.lines.get(index);
    let has_amount = |slots: &[Option<usize>]| {
        slots.iter().enumerate().any(|(position, slot)| {
            slot.and_then(|index| line(position, index))
                .is_some_and(|line| amount_token(&line.text))
        })
    };
    let mut joined: Vec<Vec<Vec<usize>>> = Vec::new();
    for (_, slots) in rows {
        if has_amount(&slots) {
            joined.push(
                slots
                    .iter()
                    .map(|slot| slot.iter().copied().collect())
                    .collect(),
            );
            continue;
        }
        let previous = joined.last_mut()?;
        for (position, slot) in slots.iter().enumerate() {
            let Some(index) = slot else { continue };
            // 続きの字は、前の行に名称（金額でない字）のあるセルだけに置ける。
            let named = previous[position]
                .last()
                .and_then(|&last| line(position, last))
                .is_some_and(|line| !amount_token(&line.text));
            if !named {
                return None;
            }
            previous[position].push(*index);
        }
    }
    (joined.len() >= 2).then_some(joined)
}
