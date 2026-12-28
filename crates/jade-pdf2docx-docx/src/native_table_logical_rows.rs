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
                // 名称と金額の行は 2 行から分ける（小さい貸借対照表）。
                || [true, false].iter().all(|&amounts| {
                    row.iter().flatten().any(|cell| {
                        cell.lines.len() >= 2
                            && cell
                                .lines
                                .iter()
                                .all(|line| amount_token(&line.text) == amounts)
                    })
                })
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
    let plain = table.plain_source_grid;
    let split_rows = |model_rows: &[Vec<DocxTableCellModel>],
                      natives: &[Vec<Option<Cell>>],
                      row_heights: &[f32]| {
        let mut rows = Vec::new();
        let mut cells = Vec::new();
        let mut heights = Vec::new();
        let mut changed = false;
        for ((row, native), height) in model_rows.iter().zip(natives).zip(row_heights) {
            if let Some(split) = split(row, native, *height, plain, items_only) {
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
        (rows, cells, heights, changed)
    };
    let (mut rows, mut cells, mut heights, mut changed) =
        split_rows(&model.rows, &table.native_cells, &table.row_heights_twips);
    if unmerge_item_blocks(&mut rows, &mut cells) {
        changed = true;
        // 結合を分けた行（様式の科目の欄など）を、もう一度表示行ごとに分ける。
        let again = split_rows(&rows, &cells, &heights);
        (rows, cells, heights) = (again.0, again.1, again.2);
    }
    if !changed {
        return table;
    }
    let model = DocxTableModel { rows };
    let mut text = vec![vec![String::new(); cols]; model.rows.len()];
    let mut underlines = vec![vec![None; cols]; model.rows.len()];
    let mut alignments = vec![vec![ParagraphAlignment::Left; cols]; model.rows.len()];
    for (index, row) in model.rows.iter().enumerate() {
        let mut col = 0;
        for cell in row {
            if col >= cols || col + cell.grid_span.max(1) > cols {
                return table;
            }
            text[index][col] = cell.text.clone();
            underlines[index][col] = cell
                .underline
                .as_ref()
                .and_then(cell_underline::CellUnderline::line);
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
    let form = !item_columns && blank_form(&occupied);
    // 縦に結合したセルのある行は、名称と金額の行（と金額を書き入れる前の様式の行）だけ分ける
    // （折り返した本文の行は分けない）。
    if (items_only || plain_grid || row.iter().any(|cell| cell.vertical_merge.is_some()))
        && !item_columns
        && !form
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
    // 名称と金額の行では、字の行に合わせて枠を詰めたセル（結合を分けた行）も 1pt までそろえる。
    let slack = if item_columns { 1.0 } else { 0.0 };
    if occupied.iter().any(|cell| {
        (cell.top - first.top).abs() > slack || (cell.bottom - first.bottom).abs() > slack
    }) {
        return None;
    }
    // 分けた行ごとの、各セルの表示行の番号。
    let slots = indexed_slots(native, &positions, &occupied, item_columns).or_else(|| {
        item_columns
            .then(|| aligned_slots(native, &positions))
            .flatten()
    });
    // 金額を書き入れる前の様式の行も、名称と金額の行と同じく表示行の高さで分ける。
    let (slots, by_height) = match slots {
        Some(slots) => (slots, item_columns),
        None if form => (form_slots(native, &positions)?, true),
        None => return None,
    };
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
                .any(|line| {
                    // 高さで対応させた行は、折り返した名称の中ほどに置いた金額も同じ行の字。
                    let tolerance = if by_height {
                        TEXT_ROW_Y_TOLERANCE_PT.max(structured_line_max_font_size(&line))
                    } else {
                        TEXT_ROW_Y_TOLERANCE_PT
                    };
                    !line.top_y.is_finite() || top - line.top_y > tolerance
                })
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
                ..model.clone()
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
                    closes_at_tier_edge: original.closes_at_tier_edge,
                    on_vertical_page: original.on_vertical_page,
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
                if by_height && !line_spacings(&cell)?.all(|spacing| spacing.is_some()) {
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
                model.underline = None;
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
            // 罫線にかかる字（右寄せの金額の「△」など）は 1pt まで許す。行頭の「△」は半字まで
            // 罫線にかかることがある（長い金額の負号）。
            .any(|line| {
                let sign = line.text.trim_start().starts_with(['△', '▲']);
                let slack = if sign {
                    (structured_line_max_font_size(line) / 2.0).max(1.0)
                } else {
                    1.0
                };
                line.left_x < cell.left - slack || line.right_x > cell.right + 1.0
            })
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

/// 貸借対照表の区分の見出し（「資産の部」「（負債の部）」）か。
fn section_label(text: &str) -> bool {
    let text = text
        .trim()
        .trim_start_matches(['(', '（'])
        .trim_end_matches([')', '）']);
    text.ends_with("の部") && text.chars().count() <= 12
}

/// 金額の字（数字と桁区切り。会計の負の数の括弧・三角を含む。零の「－」も）か。
fn amount_token(text: &str) -> bool {
    let text = text.trim();
    // 金額の欄の「－」は零。
    if matches!(text, "－" | "-" | "―" | "‐" | "—" | "ー") {
        return true;
    }
    // 負の数の三角は括弧の外にも中にも置かれる（「△(1,234)」「(△1,234)」）。
    let body = text
        .trim_start_matches(['△', '▲', '(', '（', ' '])
        .trim_end_matches([')', '）', ' ']);
    // 括弧の中の零（「(－)」）。
    if body != text && matches!(body, "－" | "-" | "―" | "‐" | "—" | "ー") {
        return text.chars().filter(|ch| matches!(ch, '(' | '（')).count()
            == text.chars().filter(|ch| matches!(ch, ')' | '）')).count();
    }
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
    let rows = height_rows(native, positions)?;
    // 金額の無い行は、前の行の名称の折り返し（同じセルに前の行の字がある名称の欄の行だけ）。
    // 最初の行に金額が無ければ、折り返した本文なので分けない。
    let line = |position: usize, index: usize| native[position].as_ref()?.lines.get(index);
    let amounts = |slots: &[Option<usize>]| {
        slots
            .iter()
            .enumerate()
            .filter_map(|(position, slot)| slot.and_then(|index| line(position, index)))
            .map(|line| amount_token(&line.text))
            .collect::<Vec<_>>()
    };
    let has_amount = |slots: &[Vec<usize>]| {
        slots.iter().enumerate().any(|(position, slot)| {
            slot.iter()
                .filter_map(|&index| line(position, index))
                .any(|line| amount_token(&line.text))
        })
    };
    let mut rows = rows
        .into_iter()
        .map(|slots| {
            slots
                .into_iter()
                .map(|slot| slot.into_iter().collect::<Vec<_>>())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    // 2 行に折り返した名称の高さの中ほどに置いた金額（「その他有価証券評価 / 差額金」の横の
    // 「454」）は、金額だけの行になる。上下の名称だけの行と一つの行にまとめる。
    let mut index = 1;
    while index + 1 < rows.len() {
        let kinds = |row: &[Vec<usize>]| {
            amounts(
                &row.iter()
                    .map(|slot| slot.first().copied())
                    .collect::<Vec<_>>(),
            )
        };
        let only_amounts = kinds(&rows[index]).iter().all(|&amount| amount);
        let names_only = |row: &[Vec<usize>]| kinds(row).iter().all(|&amount| !amount);
        let same_cells = rows[index - 1]
            .iter()
            .zip(&rows[index + 1])
            .all(|(above, below)| above.is_empty() == below.is_empty());
        if only_amounts
            && names_only(&rows[index - 1])
            && names_only(&rows[index + 1])
            && same_cells
            && rows[index - 1]
                .iter()
                .zip(&rows[index])
                .all(|(name, amount)| name.is_empty() || amount.is_empty())
        {
            let below = rows.remove(index + 1);
            let middle = rows.remove(index);
            for ((slot, middle), below) in rows[index - 1].iter_mut().zip(middle).zip(below) {
                slot.extend(middle);
                slot.extend(below);
            }
        }
        index += 1;
    }
    // 区分の見出し（「（資産の部）」）だけの行は、金額が無くても一つの行（前の科目の折り返し
    // ではない）。
    let section_only = |slots: &[Vec<usize>]| {
        let mut lines = slots
            .iter()
            .enumerate()
            .flat_map(|(position, slot)| {
                slot.iter().filter_map(move |&index| line(position, index))
            })
            .peekable();
        lines.peek().is_some() && lines.all(|line| section_label(&line.text))
    };
    let mut joined: Vec<Vec<Vec<usize>>> = Vec::new();
    for slots in rows {
        if has_amount(&slots) || section_only(&slots) {
            joined.push(slots);
            continue;
        }
        let previous = joined.last_mut()?;
        for (position, slot) in slots.iter().enumerate() {
            if slot.is_empty() {
                continue;
            }
            // 続きの字は、前の行に名称（金額でない字）のあるセルだけに置ける。
            let named = previous[position]
                .last()
                .and_then(|&last| line(position, last))
                .is_some_and(|line| !amount_token(&line.text));
            if !named {
                return None;
            }
            previous[position].extend(slot.iter().copied());
        }
    }
    (joined.len() >= 2).then_some(joined)
}

/// 金額の欄に「△」などの符号だけを刷った欄か。
fn sign_only(cell: &Cell) -> bool {
    cell.lines
        .iter()
        .all(|line| matches!(line.text.trim(), "△" | "▲"))
}

/// 金額を書き入れる前の様式（科目だけが並び、金額の欄は空か符号だけ）の行か。4 行以上の科目の
/// 欄が二つ以上ある行（左右に並べた資産と負債の科目）。句読点のある行や、セルの右端まで届く行
/// が 4 行に 1 行を超える欄は、折り返した本文なので様式の科目としない。
fn blank_form(occupied: &[&Cell]) -> bool {
    let reaches_edge = |cell: &Cell, line: &StructuredTextLine| {
        cell.right - line.right_x < structured_line_max_font_size(line)
    };
    let names = occupied
        .iter()
        .filter(|cell| !sign_only(cell))
        .collect::<Vec<_>>();
    names.len() >= 2
        && names.iter().all(|cell| {
            cell.lines.len() >= 4
                && cell
                    .lines
                    .iter()
                    .filter(|line| reaches_edge(cell, line))
                    .count()
                    * 4
                    <= cell.lines.len()
                && cell.lines.iter().all(|line| {
                    !amount_token(&line.text) && !line.text.contains(['、', '。', '，', '．'])
                })
        })
}

/// 様式の行を表示行の高さで分ける。分けた行の半分以上で二つの科目の欄の字の高さがそろうか、
/// 科目の欄が同じ行送りで並ぶ場合だけ。
fn form_slots(native: &[Option<Cell>], positions: &[usize]) -> Option<Vec<Vec<Vec<usize>>>> {
    let rows = height_rows(native, positions)?;
    let shared = rows
        .iter()
        .filter(|slots| {
            slots
                .iter()
                .zip(native)
                .filter(|(slot, cell)| {
                    slot.is_some() && cell.as_ref().is_some_and(|cell| !sign_only(cell))
                })
                .nth(1)
                .is_some()
        })
        .count();
    // 左右の欄が半行ずれて組まれた様式（純資産の部の欄など）は高さがそろわない。それぞれの欄が
    // 同じ行送りで並んでいれば様式とする。
    let pitches = positions
        .iter()
        .filter_map(|&position| native[position].as_ref())
        .filter(|cell| !sign_only(cell))
        .map(|cell| {
            let gaps = cell
                .lines
                .windows(2)
                .map(|pair| pair[0].top_y - pair[1].top_y)
                .collect::<Vec<_>>();
            let smallest = gaps.iter().copied().fold(f32::INFINITY, f32::min);
            let largest = gaps.iter().copied().fold(0.0f32, f32::max);
            (smallest > 0.0 && largest <= smallest * 1.15).then_some((smallest + largest) / 2.0)
        })
        .collect::<Option<Vec<_>>>();
    let even = pitches.is_some_and(|pitches| {
        let low = pitches.iter().copied().fold(f32::INFINITY, f32::min);
        let high = pitches.iter().copied().fold(0.0f32, f32::max);
        high <= low * 1.1
    });
    (shared * 2 >= rows.len() || even).then(|| {
        rows.into_iter()
            .map(|slots| {
                slots
                    .into_iter()
                    .map(|slot| slot.into_iter().collect())
                    .collect()
            })
            .collect()
    })
}

/// 各セルの表示行を、上端の高さで行にまとめる（同じ高さに同じセルの行が二つあれば `None`）。
fn height_rows(native: &[Option<Cell>], positions: &[usize]) -> Option<Vec<Vec<Option<usize>>>> {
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
    // 行の上端・行の字の最小の大きさ・各セルの表示行。
    let mut rows: Vec<(f32, f32, Vec<Option<usize>>)> = Vec::new();
    for (position, index, line) in lines {
        let size = structured_line_max_font_size(line);
        match rows.last_mut() {
            Some((top, least, slots)) if *top - line.top_y <= SAME_ROW_RATIO * size => {
                *least = least.min(size);
                if slots[position].replace(index).is_some() {
                    return None;
                }
            }
            _ => {
                let mut slots = vec![None; native.len()];
                slots[position] = Some(index);
                rows.push((line.top_y, size, slots));
            }
        }
    }
    Some(
        overlapping_pairs_joined(rows)
            .into_iter()
            .map(|(_, _, slots)| slots)
            .collect(),
    )
}

/// 字の高さが重なる（上端の差が字の大きさより小さい）隣の行どうしで、どちらも 2 つ以上のセルに
/// 字があり、字のあるセルが重ならないものを一つの行にする。左右に並べた欄（資産と負債など）の
/// 科目と金額の組が半行ずれた行（官報 1038）。1 つのセルだけの行（折り返した科目の中ほどの金額）
/// は別の行のまま。
fn overlapping_pairs_joined(
    rows: Vec<(f32, f32, Vec<Option<usize>>)>,
) -> Vec<(f32, f32, Vec<Option<usize>>)> {
    let filled = |slots: &[Option<usize>]| slots.iter().filter(|slot| slot.is_some()).count();
    let mut joined: Vec<(f32, f32, Vec<Option<usize>>)> = Vec::with_capacity(rows.len());
    for row in rows {
        if let Some(previous) = joined.last_mut()
            && previous.0 - row.0 < previous.1.min(row.1)
            && filled(&previous.2) >= 2
            && filled(&row.2) >= 2
            && previous
                .2
                .iter()
                .zip(&row.2)
                .all(|(above, below)| above.is_none() || below.is_none())
        {
            previous.1 = previous.1.min(row.1);
            for (slot, below) in previous.2.iter_mut().zip(row.2) {
                if below.is_some() {
                    *slot = below;
                }
            }
            continue;
        }
        joined.push(row);
    }
    joined
}

/// 行の各セルの、表の列の位置。
fn grid_columns(row: &[DocxTableCellModel]) -> Vec<usize> {
    row.iter()
        .scan(0, |col, cell| {
            let at = *col;
            *col += cell.grid_span.max(1);
            Some(at)
        })
        .collect()
}

/// 隣の欄の行に合わせて縦に結合された名称と金額のセル（左に資産、右に負債を並べた貸借対照表で、
/// 負債の欄が長いとき）を、表示行の高さで、結合した各行へ分ける。結合の範囲が同じセルに金額だけの
/// セルがあり、どのセルの表示行もそれぞれ別の行に収まる場合だけ分ける。
fn unmerge_item_blocks(
    rows: &mut [Vec<DocxTableCellModel>],
    cells: &mut [Vec<Option<Cell>>],
) -> bool {
    let mut changed = false;
    for start in 0..rows.len() {
        let columns = grid_columns(&rows[start]);
        // (位置, 結合の行数) の、表示行が二つ以上ある結合の開始セル。
        let restarts = rows[start]
            .iter()
            .enumerate()
            .filter(|(index, cell)| {
                cell.vertical_merge == Some(DocxVerticalMerge::Restart)
                    && cells[start]
                        .get(*index)
                        .and_then(Option::as_ref)
                        // 金額の欄に刷った「△」だけのセルは 1 行でも（様式の結合）。
                        .is_some_and(|native| native.lines.len() >= 2 || sign_only(native))
            })
            .map(|(index, cell)| {
                let col = columns[index];
                let span = rows[start + 1..]
                    .iter()
                    .take_while(|row| {
                        let at = grid_columns(row);
                        row.iter().zip(at).any(|(other, other_col)| {
                            other_col == col
                                && other.grid_span == cell.grid_span
                                && other.vertical_merge == Some(DocxVerticalMerge::Continue)
                        })
                    })
                    .count();
                (index, span)
            })
            .filter(|(_, span)| *span > 0)
            .collect::<Vec<_>>();
        let mut spans = restarts.iter().map(|(_, span)| *span).collect::<Vec<_>>();
        spans.sort_unstable();
        spans.dedup();
        for span in spans {
            let group = restarts
                .iter()
                .filter(|(_, other)| *other == span)
                .map(|(index, _)| *index)
                .collect::<Vec<_>>();
            if unmerge_group(rows, cells, start, span, &group) {
                changed = true;
            }
        }
    }
    changed
}

/// 行 `start` から `span` 行続く結合の開始セル `group` を、表示行ごとの行へ分ける。
fn unmerge_group(
    rows: &mut [Vec<DocxTableCellModel>],
    cells: &mut [Vec<Option<Cell>>],
    start: usize,
    span: usize,
    group: &[usize],
) -> bool {
    let natives = group
        .iter()
        .filter_map(|&index| cells[start][index].clone())
        .collect::<Vec<_>>();
    let item_block = natives
        .iter()
        .any(|native| native.lines.iter().all(|line| amount_token(&line.text)))
        && natives
            .iter()
            .any(|native| native.lines.iter().all(|line| !amount_token(&line.text)));
    // 金額を書き入れる前の様式で、科目の欄が右の欄の区分（負債・純資産）をまたいで結合したもの。
    let form_block = {
        let names = natives
            .iter()
            .filter(|native| !sign_only(native))
            .collect::<Vec<_>>();
        !names.is_empty()
            && names.iter().all(|native| {
                native.lines.len() >= 4
                    && native.lines.iter().all(|line| {
                        !amount_token(&line.text) && !line.text.contains(['、', '。', '，', '．'])
                    })
            })
    };
    if natives.len() != group.len() || !(item_block || form_block) {
        return false;
    }
    // 各行の高さの範囲（結合していない字のあるセルから）。
    let bands = (start..=start + span)
        .map(|row| {
            rows[row]
                .iter()
                .zip(&cells[row])
                .filter(|(model, _)| model.vertical_merge.is_none())
                .find_map(|(_, native)| native.as_ref().map(|cell| (cell.bottom, cell.top)))
        })
        .collect::<Option<Vec<_>>>();
    let Some(bands) = bands else {
        return false;
    };
    // 各セルの各表示行が入る行。
    let mut placements = Vec::with_capacity(natives.len());
    for native in &natives {
        let mut rows_of = Vec::with_capacity(native.lines.len());
        for line in &native.lines {
            let y = line.top_y - structured_line_max_font_size(line) / 2.0;
            let Some(row) = bands
                .iter()
                .position(|(bottom, top)| y > *bottom && y <= *top)
            else {
                return false;
            };
            rows_of.push(row);
        }
        placements.push(rows_of);
    }
    for ((&index, native), rows_of) in group.iter().zip(&natives).zip(&placements) {
        let anchors =
            native_numeric_alignment::right_anchors(&native.lines, native.left, native.right);
        let restart = rows[start][index].clone();
        let col = grid_columns(&rows[start])[index];
        for (offset, (bottom, top)) in bands.iter().enumerate() {
            let row = start + offset;
            let Some(position) = grid_columns(&rows[row])
                .iter()
                .position(|other| *other == col)
            else {
                return false;
            };
            let mut model = DocxTableCellModel {
                text: String::new(),
                vertical_merge: None,
                ..restart.clone()
            };
            if let Some(borders) = model.borders.as_mut() {
                borders.top &= offset == 0;
                borders.bottom &= offset == span;
            }
            // 行の数より表示行が多い結合（左右の欄で行の数が違う）は、同じ行に入る表示行を
            // 一つのセルにまとめる。
            let sources = rows_of
                .iter()
                .enumerate()
                .filter(|(_, placed)| **placed == offset)
                .map(|(line, _)| line)
                .collect::<Vec<_>>();
            let cell = match sources[..] {
                [] => None,
                [source] => {
                    let line = &native.lines[source];
                    let mut cell = Cell {
                        background: native.background,
                        closes_at_tier_edge: native.closes_at_tier_edge,
                        on_vertical_page: native.on_vertical_page,
                        left: native.left,
                        right: native.right,
                        top: *top,
                        bottom: *bottom,
                        lines: vec![line.clone()],
                        single_line_runs: line.runs.clone(),
                        fallback_runs: Vec::new(),
                        logical_row_right_anchor: anchors.get(source).copied(),
                        source_tabs: None,
                        fitted_source_width: fitted_mixed_run_width(
                            line,
                            native.left,
                            native.right,
                        ),
                    };
                    if !line_spacings(&cell)
                        .is_some_and(|mut spacings| spacings.all(|s| s.is_some()))
                    {
                        cell.top = line.top_y;
                        cell.bottom = line.top_y - structured_line_max_font_size(line);
                    }
                    model.text = line.text.clone();
                    Some(cell)
                }
                _ => {
                    let lines = sources
                        .iter()
                        .map(|&source| native.lines[source].clone())
                        .collect::<Vec<_>>();
                    model.text = lines
                        .iter()
                        .map(|line| line.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    let mut cell = Cell {
                        background: native.background,
                        closes_at_tier_edge: native.closes_at_tier_edge,
                        on_vertical_page: native.on_vertical_page,
                        left: native.left,
                        right: native.right,
                        top: *top,
                        bottom: *bottom,
                        lines,
                        single_line_runs: Vec::new(),
                        fallback_runs: Vec::new(),
                        logical_row_right_anchor: None,
                        source_tabs: None,
                        fitted_source_width: None,
                    };
                    if !line_spacings(&cell)
                        .is_some_and(|mut spacings| spacings.all(|s| s.is_some()))
                    {
                        let first = &cell.lines[0];
                        let last = &cell.lines[cell.lines.len() - 1];
                        cell.top = first.top_y;
                        cell.bottom = last.top_y - structured_line_max_font_size(last);
                    }
                    Some(cell)
                }
            };
            rows[row][position] = model;
            cells[row][position] = cell;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 区分の見出しは括弧の有無によらず「…の部」。科目名や長い本文は見出しにしない。
    #[test]
    fn section_labels_are_the_parts_of_a_balance_sheet() {
        for label in ["（資産の部）", "(純資産の部)", "負債の部"] {
            assert!(section_label(label), "{label}");
        }
        for text in [
            "流動資産",
            "負債の部合計",
            "この公告の部分に記載した事項の一部",
        ] {
            assert!(!section_label(text), "{text}");
        }
    }

    /// 左右に並べた資産と負債の欄で、片側の科目と金額の行が字の大きさの半分を超えて（4.8pt）
    /// ずれていても、字の高さが重なる組は同じ行にする（官報 1038。別の行にすると行の高さが 96・
    /// 140 twips になり、8pt の行の下半分が切れていた）。1 つのセルだけの行（折り返した科目の
    /// 中ほどの金額）と、字の大きさ以上離れた行は別の行。
    #[test]
    fn lines_overlapping_in_height_share_a_row() {
        let cell = |tops: &[f32]| {
            let lines = tops
                .iter()
                .map(|&top_y| {
                    let mut runs = vec![StructuredTextRun {
                        text: "科目".into(),
                        style: Default::default(),
                    }];
                    runs[0].style.font_size = 8.0;
                    StructuredTextLine {
                        top_y,
                        left_x: 0.0,
                        right_x: 10.0,
                        alignment: ParagraphAlignment::Left,
                        runs,
                        tab_baseline: None,
                        algorithm_marker_baseline: None,
                        split_from_row: false,
                        text: "科目".into(),
                    }
                })
                .collect();
            Some(Cell {
                background: None,
                left: 0.0,
                right: 50.0,
                top: 120.0,
                bottom: 60.0,
                lines,
                single_line_runs: Vec::new(),
                fallback_runs: Vec::new(),
                logical_row_right_anchor: None,
                source_tabs: None,
                fitted_source_width: None,
                closes_at_tier_edge: false,
                on_vertical_page: false,
            })
        };
        let left = [110.0, 98.2];
        let right = [105.2, 93.4];
        let native = [cell(&left), cell(&left), cell(&right), cell(&right)];
        assert_eq!(
            height_rows(&native, &[0, 1, 2, 3]),
            Some(vec![vec![Some(0); 4], vec![Some(1); 4]])
        );
        let single = [cell(&[110.0, 101.0]), cell(&[105.2])];
        assert_eq!(
            height_rows(&single, &[0, 1]),
            Some(vec![
                vec![Some(0), None],
                vec![None, Some(0)],
                vec![Some(1), None]
            ])
        );
        let apart = [
            cell(&[110.0]),
            cell(&[110.0]),
            cell(&[102.0]),
            cell(&[102.0]),
        ];
        assert_eq!(
            height_rows(&apart, &[0, 1, 2, 3]).map(|rows| rows.len()),
            Some(2)
        );
    }

    /// 負の金額の三角は括弧の内外どちらでも、零の「－」も金額。
    #[test]
    fn accounting_amounts_are_amount_tokens() {
        for amount in [
            "△9,946,950,988",
            "(△36)",
            "△(1,234)",
            "－",
            "(－)",
            "12,327",
        ] {
            assert!(amount_token(amount), "{amount}");
        }
        for text in ["手形貸付2,669,298", "△", "(注)"] {
            assert!(!amount_token(text), "{text}");
        }
    }
}
