//! 罫線のない本文帯の同期した表示行を、元の辺と文字位置を保つWord行へ分ける。
use super::*;
use crate::source_measured_table_fragments::release_schedule;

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
pub(super) fn refine(table: PositionedTable, parsed: &ParsedDocument) -> PositionedTable {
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
    let mut rows = Vec::new();
    let mut cells = Vec::new();
    let mut heights = Vec::new();
    let mut changed = false;
    let schedule = model.rows.len() == 3
        && model.rows[1].len() == 5
        && release_schedule::headings(model.rows[1][..4].iter().map(|cell| cell.text.as_str()))
        && model.rows[1][4].text.trim().is_empty();
    for (index, ((row, native), height)) in model
        .rows
        .iter()
        .zip(&table.native_cells)
        .zip(&table.row_heights_twips)
        .enumerate()
    {
        if let Some(split) = split(
            row,
            native,
            *height,
            table.plain_source_grid,
            (schedule && index == 2).then_some(parsed),
        ) {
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
    with_rows(table, model, cells, heights)
}

/// 元の表範囲と総高を保つ検証済みの行モデルを、本文・span・nativeセルへ一緒に反映する。
pub(super) fn with_rows(
    mut table: PositionedTable,
    model: DocxTableModel,
    cells: Vec<Vec<Option<Cell>>>,
    heights: Vec<f32>,
) -> PositionedTable {
    let Some(cols) = table.table.col_count() else {
        return table;
    };
    if model.rows.len() != cells.len()
        || model.rows.len() != heights.len()
        || model
            .rows
            .iter()
            .zip(&cells)
            .any(|(row, cells)| row.len() != cells.len())
        || heights.iter().any(|v| !v.is_finite() || *v <= 0.)
        || (heights.iter().sum::<f32>() - table.row_heights_twips.iter().sum::<f32>()).abs() > 0.01
    {
        return table;
    }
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
    schedule_source: Option<&ParsedDocument>,
) -> Option<Split> {
    let schedule = schedule_source.is_some();
    let schedule_notes = if schedule {
        Some(schedule_note_rows(native)?)
    } else {
        None
    };
    if row.len() != native.len()
        || row.iter().any(|cell| {
            cell.vertical_merge.is_some()
                || cell.borders.is_some_and(|b| {
                    b.diagonal_tl2br.is_some()
                        || b.diagonal_tr2bl.is_some()
                        || (!schedule
                            && (b.source_side_sizes[0].is_some()
                                || b.source_side_sizes[2].is_some()))
                })
        })
        || !height.is_finite()
        || height <= 0.0
    {
        return None;
    }
    let occupied = row
        .iter()
        .zip(native)
        .filter(|(cell, _)| !cell.text.trim().is_empty())
        .map(|(_, cell)| cell.as_ref())
        .collect::<Option<Vec<_>>>()?;
    if occupied.len() < 2 {
        return None;
    }
    let first = occupied[0];
    let count = occupied.iter().map(|cell| cell.lines.len()).max()?;
    let minimum = occupied.iter().map(|cell| cell.lines.len()).min()?;
    if !schedule
        && (minimum < 3
            || count - minimum > 1
            || occupied.iter().any(|cell| {
                count != minimum
                    && cell.lines.len() == count
                    && structured_line_max_font_size(&cell.lines[0])
                        >= structured_line_max_font_size(&cell.lines[1]) * 0.8
            }))
    {
        return None;
    }
    if !schedule && plain_grid && !has_item_columns(&occupied, minimum) {
        return None;
    }
    if occupied
        .iter()
        .any(|cell| cell.top != first.top || cell.bottom != first.bottom)
    {
        return None;
    }
    let index_in_cell = |cell: &Cell, column, row| {
        if let Some(notes) = &schedule_notes {
            if column == 4 {
                return notes.binary_search(&row).ok();
            }
            return Some(row);
        }
        row.checked_sub(count.checked_sub(cell.lines.len())?)
    };
    let mut edges = vec![first.top];
    for index in 0..count {
        let row_lines = || {
            native.iter().enumerate().filter_map(|(column, cell)| {
                if row[column].text.trim().is_empty() {
                    return None;
                }
                let cell = cell.as_ref()?;
                cell.lines.get(index_in_cell(cell, column, index)?)
            })
        };
        let top = row_lines()
            .map(|line| line.top_y)
            .fold(f32::NEG_INFINITY, f32::max);
        if !top.is_finite()
            || row_lines()
                .any(|line| !line.top_y.is_finite() || top - line.top_y > TEXT_ROW_Y_TOLERANCE_PT)
        {
            return None;
        }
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
        for (column, ((model, original), anchors)) in
            row.iter().zip(native).zip(&anchors).enumerate()
        {
            let mut model = DocxTableCellModel {
                text: String::new(),
                ..*model
            };
            if let Some(borders) = model.borders.as_mut() {
                borders.top &= index == 0;
                borders.bottom &= index + 1 == count;
                if schedule && index > 0 {
                    borders.source_side_sizes[0] = None;
                }
                if schedule && index + 1 < count {
                    borders.source_side_sizes[2] = None;
                }
            }
            let source = original.as_ref().and_then(|cell| {
                let source_index = index_in_cell(cell, column, index)?;
                Some((cell, source_index, cell.lines.get(source_index)?))
            });
            let cell = if let Some((original, source_index, line)) = source {
                let mut line = line.clone();
                let mut fitted_source_width =
                    fitted_mixed_run_width(&line, original.left, original.right);
                if column == 4
                    && let Some(parsed) = schedule_source
                    && let [run] = line.runs.as_mut_slice()
                    && let Some(spacing) =
                        release_schedule::remark_spacing(parsed, run, original.left, original.right)
                {
                    run.style.source_spacing = Some(spacing);
                    fitted_source_width = None;
                }
                let single_line_runs = line.runs.clone();
                model.text = line.text.clone();
                let cell = Cell {
                    background: original.background,
                    left: original.left,
                    right: original.right,
                    top: edges[index],
                    bottom: edges[index + 1],
                    lines: vec![line],
                    // 論理行の細分だけでは、原本の単一物理行の基線を証明しない。
                    single_source_baseline: None,
                    single_line_runs,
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
                    fitted_source_width,
                };
                // 本番と同じ容量・丸め規則を使い、検査で段落IDを生成しない。
                if !line_spacings(&cell)?.all(|spacing| spacing.is_some()) {
                    return None;
                }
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

/// 四つの日付欄が同じ表示行に並ぶときだけ、疎な備考を一意の行へ対応させる。
fn schedule_note_rows(native: &[Option<Cell>]) -> Option<Vec<usize>> {
    let [
        Some(month),
        Some(date),
        Some(other_month),
        Some(other_date),
        notes,
    ] = native
    else {
        return None;
    };
    let count = month.lines.len();
    if !(3..=256).contains(&count)
        || [month, other_month].iter().any(|cell| {
            cell.lines.len() != count
                || !cell
                    .lines
                    .iter()
                    .all(|line| release_schedule::survey_month(&line.text).is_some())
        })
        || [date, other_date].iter().any(|cell| {
            cell.lines.len() != count
                || !cell
                    .lines
                    .iter()
                    .all(|line| release_schedule::release_date(&line.text).is_some())
        })
    {
        return None;
    }
    let mut indices = Vec::new();
    if let Some(notes) = notes {
        for note in &notes.lines {
            if !note.text.trim_start().starts_with('※') {
                return None;
            }
            let mut candidates = month
                .lines
                .iter()
                .enumerate()
                .filter(|(_, line)| (line.top_y - note.top_y).abs() <= TEXT_ROW_Y_TOLERANCE_PT);
            let (index, _) = candidates.next()?;
            if candidates.next().is_some() || indices.last().is_some_and(|last| *last >= index) {
                return None;
            }
            indices.push(index);
        }
    }
    Some(indices)
}

/// 通常の閉じたセルでは、名称列、数値列、セル内に収まる文字位置を照合する。
fn has_item_columns(cells: &[&Cell], minimum: usize) -> bool {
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
            .filter(|line| native_numeric_alignment::numeric_token(&line.text))
            .count();
        let value_column = numbers == cell.lines.len()
            || (cell.lines.len() > minimum && has_month_day_values(&cell.lines[1..]));
        labels |= numbers == 0 && !value_column;
        values |= value_column;
    }
    labels && values
}

/// 小さい単位行に続く列の月・日を確認する。独立した二組の数字が実在する場合に限る。
fn has_month_day_values(lines: &[StructuredTextLine]) -> bool {
    let mut has_separated_date = false;
    for line in lines {
        let mut groups = line.text.split_ascii_whitespace();
        match (groups.next(), groups.next(), groups.next()) {
            (Some(month), Some(day), None)
                if valid_date_component(month, 12) && valid_date_component(day, 31) =>
            {
                has_separated_date = true;
            }
            (Some(compact), None, None)
                if (2..=4).contains(&compact.len())
                    && compact.bytes().all(|b| b.is_ascii_digit())
                    && (1..compact.len()).any(|i| {
                        let (month, day) = compact.split_at(i);
                        valid_date_component(month, 12) && valid_date_component(day, 31)
                    }) => {}
            _ => return false,
        }
    }
    has_separated_date
}

/// ASCIIの一桁か二桁だけを、月・日の範囲と照合する。
fn valid_date_component(text: &str, limit: u8) -> bool {
    text.len() <= 2
        && text.bytes().all(|b| b.is_ascii_digit())
        && text
            .parse::<u8>()
            .is_ok_and(|value| (1..=limit).contains(&value))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 月日が別々に読まれた行と、一緒に読まれた行を同じ列の証拠として使う。
    #[test]
    fn month_day_columns_require_all_valid_values_and_one_separated_date() {
        for (values, expected) in [
            (["11", "1 12", "1123"], true),
            (["11", "53", "1123"], false),
            (["11", "13 12", "1123"], false),
            (["11", "1 32", "1123"], false),
            (["11", "1 12 2", "1123"], false),
            (["11", "1 12", "1300"], false),
            (["11", "1 12", "元日"], false),
        ] {
            let lines = values.map(|text| StructuredTextLine {
                top_y: 0.,
                left_x: 0.,
                right_x: 1.,
                alignment: ParagraphAlignment::Left,
                runs: Vec::new(),
                tab_baseline: None,
                algorithm_marker_baseline: None,
                split_from_row: false,
                text: text.into(),
            });
            assert_eq!(has_month_day_values(&lines), expected, "{values:?}");
        }
    }
}
