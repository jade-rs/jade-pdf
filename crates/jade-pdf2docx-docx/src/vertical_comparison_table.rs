//! 物理用紙より幅が広い縦書きの新旧対照表を、原本の向きで Word の表にする。
use super::*;
use docx_rs::{TableChild, TableRowChild, TextDirectionType, VMergeType};
use std::ops::Range;

#[path = "vertical_comparison_full_height.rs"]
mod full_height;
#[path = "vertical_comparison_mixed_tier.rs"]
mod mixed_tier;
#[path = "vertical_comparison_nested.rs"]
mod nested;
pub(super) use full_height::region_plan;

/// 完結した表の、セルの長さを超えて折り返す行のあるセルの行に取る余裕。
const COMPLETE_TABLE_ROW_CLEARANCE_TWIPS: u32 = 120;

/// 原本の各段を占める対照表・本文と、その前の用紙上の空きを求める。
pub(super) fn page_plan(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    tiers: &[(f32, f32)],
    margin: &PageMargin,
    rules: &table_rule_topology::PageRules<'_>,
    split_at_gap: bool,
) -> Option<Vec<(u32, Table)>> {
    let tier_count = vertical_pages::tier_count(page);
    if tier_count < 2 || tiers.len() != tier_count {
        return None;
    }
    let page_width = page.height / tier_count as f32;
    let has_continuation = blocks.iter().any(|block| {
        matches!(block, StructuredBlock::Table { table, .. } if table.tier_cut_edges != [None; 2])
    });
    let position = |y| pdf_points_to_twips(y).and_then(|twips| u32::try_from(twips).ok());
    let mut end = u32::try_from(margin.top).ok()?;
    let bottom = u32::try_from(margin.bottom).ok()?;
    let page_end = position(page.width)?.checked_sub(bottom)?.checked_sub(1)?;
    let mut plan = Vec::with_capacity(tier_count);
    let tier_of = |block: &StructuredBlock| vertical_pages::tier_of(page, block.top_y());
    let mut groups = blocks
        .chunk_by(|a, b| tier_of(a) == tier_of(b))
        .enumerate()
        .peekable();
    if !has_continuation
        && ((!split_at_gap && blocks.len() != tier_count)
            || !aligned_complete_tables(
                groups.clone().map(|(_, group)| group),
                tier_count,
                page_width,
            ))
    {
        return None;
    }
    let mut previous = None;
    while let Some((index, group)) = groups.next() {
        if tier_of(&group[0]) != index {
            return None;
        }
        let offset = page_width * (tier_count - 1 - index) as f32;
        let (top, height, table) = match group {
            [StructuredBlock::Table { table, .. }] => {
                let bounds = normalized_bounds(positioned_table_layout_bounds(table));
                let mut height =
                    u32::try_from(vertical_table_pairs::source_width(table, bounds)?).ok()?;
                let mut output = continued_table(
                    table,
                    bounds,
                    offset,
                    page_width,
                    margin.left as f32 / 20.0,
                    rules.rules(page.page_number),
                    split_at_gap && !has_continuation,
                )?;
                let top = position(bounds.x0)?;
                if !has_continuation {
                    let limit = match groups.peek() {
                        Some((_, [StructuredBlock::Table { table: next, .. }])) => {
                            position(normalized_bounds(positioned_table_layout_bounds(next)).x0)?
                        }
                        None => page_end,
                        Some((index, _)) => position(tiers[*index].0)?,
                    };
                    height = complete_table_row_clearance(
                        &mut output,
                        &table.column_widths_twips,
                        height,
                        limit.checked_sub(top)?,
                        &overlong_columns(table),
                    )?;
                }
                (top, height, output)
            }
            _ => {
                let top = if index == 0 {
                    u32::try_from(margin.top).ok()?
                } else {
                    position(tiers[index].0)?
                };
                let bottom = position(tiers[index].1)?;
                let (height, table) = if group
                    .iter()
                    .any(|block| matches!(block, StructuredBlock::Table { .. }))
                {
                    let next = groups.peek().map(|(_, group)| *group);
                    if has_continuation && !mixed_tier::has_partner(group, previous, next) {
                        return None;
                    }
                    let height = bottom.checked_sub(top)?;
                    let table = mixed_tier::assemble(
                        group,
                        top..bottom,
                        offset,
                        page_width,
                        margin,
                        rules.rules(page.page_number),
                        if has_continuation {
                            mixed_tier::Mode::Continued
                        } else {
                            mixed_tier::Mode::Complete
                        },
                    )?;
                    (height, table)
                } else {
                    // 縦書きの段組みと同じ余白を残し、段の文章は一つの縦書きセルに収める。
                    let next = position(tiers.get(index + 1)?.0)?;
                    let space = next
                        .saturating_sub(bottom)
                        .min(vertical_pages::MAX_COLUMN_SPACE_TWIPS as u32);
                    let height = next.checked_sub(top)?.checked_sub(space)?;
                    let table = prose_tier(group, top, height, offset, page_width, margin)?;
                    (height, table)
                };
                (top, height, table)
            }
        };
        let gap = top.checked_sub(end)?;
        end = top.checked_add(height)?;
        plan.push((gap, table));
        previous = Some(group);
    }
    (plan.len() == tier_count && end <= page_end).then_some(plan)
}

/// 次の表までの実測の空き（`available` まで）を使い、表の開始位置を動かさずに、長すぎる行のある行
/// `overlong` へ余裕を移す。
fn complete_table_row_clearance(
    table: &mut Table,
    source_columns: &[usize],
    source_height: u32,
    available: u32,
    overlong: &[bool],
) -> Option<u32> {
    if source_columns.len() != table.rows.len() || overlong.len() != table.rows.len() {
        return None;
    }
    let cleared = u32::try_from(overlong.iter().filter(|&&long| long).count()).ok()?;
    let clearance_per_row = available
        .checked_sub(source_height)?
        .checked_div(cleared)
        .unwrap_or(0)
        .min(COMPLETE_TABLE_ROW_CLEARANCE_TWIPS);
    let height = source_height.checked_add(cleared * clearance_per_row)?;
    for ((TableChild::TableRow(row), &source), &long) in
        table.rows.iter_mut().zip(source_columns).zip(overlong)
    {
        let clearance = if long { clearance_per_row } else { 0 };
        row.property =
            std::mem::take(&mut row.property).row_height(source as f32 + clearance as f32);
    }
    Some(height)
}

/// 用紙の向きに直した表の行（原本の列）ごとの、余裕の要る長すぎる行があるか。セルの行は終わりの
/// 字下げで 1 字まで折り返さずに収まるので、罫線を原本の位置に置くために余裕を取らない（官報 0097・
/// 0497）。原本が約物を詰めた行などで字の数がそれを超えるときだけ、その行にだけ余裕を取る
/// （官報 0498）。余裕を取ると後の行の罫線が下がるので、ほかの行には取らない。
fn overlong_columns(table: &PositionedTable) -> Vec<bool> {
    (0..table.column_widths_twips.len())
        .map(|column| {
            table
                .native_cells
                .iter()
                .filter_map(|row| row.get(column)?.as_ref())
                .any(native_table_text::has_overlong_line)
        })
        .collect()
}

/// 用紙の上の余白の後の、表の上端までの原本の空き（twips）。
pub(super) fn leading_gap(bounds: ParsedBounds, margin: &PageMargin) -> Option<u32> {
    let top = i32::try_from(pdf_points_to_twips(bounds.x0)?).ok()?;
    u32::try_from(top.checked_sub(margin.top)?)
        .ok()
        .filter(|gap| *gap > 0)
}

/// 各段に完結した表が一つずつあり、原本の左右の罫線位置がそろうことを確かめる。
fn aligned_complete_tables<'a>(
    groups: impl Iterator<Item = &'a [StructuredBlock]>,
    tiers: usize,
    page_width: f32,
) -> bool {
    let mut first = None;
    let mut count = 0;
    for (index, group) in groups.enumerate() {
        let Some(table) = single_complete_table(group) else {
            return false;
        };
        let bounds = normalized_bounds(positioned_table_layout_bounds(table));
        let start = first.get_or_insert(bounds);
        let offset = page_width * index as f32;
        if (bounds.y0 + offset - start.y0).abs() > 1.0
            || (bounds.y1 + offset - start.y1).abs() > 1.0
        {
            return false;
        }
        count += 1;
    }
    count == tiers
}

/// 同じ段の本文を許し、表が複数ある段や図を含む段を除く。
fn single_complete_table(group: &[StructuredBlock]) -> Option<&PositionedTable> {
    let mut result = None;
    for block in group {
        match block {
            StructuredBlock::Table { table, .. } if result.is_none() => result = Some(table),
            StructuredBlock::Paragraph { .. } => {}
            _ => return None,
        }
    }
    result
}

/// 段を閉じる前の原本の罫線位置を使い、表を用紙座標に戻す。
fn continued_table(
    table: &PositionedTable,
    bounds: ParsedBounds,
    offset: f32,
    page_width: f32,
    left: f32,
    rules: &[&ParsedGraphicElement],
    allow_open_tail: bool,
) -> Option<Table> {
    if !table.nested_tables.is_empty()
        || !has_physical_bounds(table, bounds, offset, page_width, rules, allow_open_tail)
    {
        return None;
    }
    let physical = ParsedBounds {
        y0: (table.tier_cut_edges[0].unwrap_or(bounds.y0) - offset).max(left),
        y1: (table.tier_cut_edges[1].unwrap_or(bounds.y1) - offset).min(page_width),
        ..bounds
    };
    let output = docx_table_from_structured_table(table, bounds.x0, TablePlacement::Transposed);
    if output.rows.len() == 1 {
        return transpose(
            &output,
            physical,
            page_width,
            left,
            table.docx_table.as_ref(),
            table.native_cells.first().map_or(&[], Vec::as_slice),
        );
    }
    // 複数行の表では罫線から測った各行の位置を保つ。
    let start = bounds.y0 - offset;
    let indent = pdf_points_to_indent_twips(start - left)?;
    let (grid, _) = physical_grid(table, start, offset, page_width)?;
    transpose_rectangular(&output, table.docx_table.as_ref(), grid, indent)
}

/// 原本の各行を物理列へ写し、段が途中で閉じられたときは最後の列を原本の右端まで取る。
fn physical_grid(
    table: &PositionedTable,
    start: f32,
    offset: f32,
    page_width: f32,
) -> Option<(Vec<usize>, usize)> {
    let mut grid = table
        .row_heights_twips
        .iter()
        .rev()
        .map(|height| pdf_points_to_twips(*height / 20.))
        .collect::<Option<Vec<_>>>()?;
    let available = pdf_points_to_twips(page_width - start)?;
    let remaining = grid
        .iter()
        .try_fold(available, |remaining, &width| remaining.checked_sub(width))?;
    let mut width = available - remaining;
    if let Some(cut) = table.tier_cut_edges[1] {
        // 段を閉じる前の右端まで最後の列だけを広げ、隣の列の位置は保つ。
        let source_width = pdf_points_to_twips((cut - offset).min(page_width) - start)?;
        *grid.last_mut()? += source_width.saturating_sub(width);
        width = width.max(source_width);
    }
    Some((grid, width))
}

/// 枠の出典と既存セル構造を確認し、段の外にある表は通常の組み方へ戻す。
fn has_physical_bounds(
    table: &PositionedTable,
    bounds: ParsedBounds,
    offset: f32,
    page_width: f32,
    rules: &[&ParsedGraphicElement],
    allow_open_tail: bool,
) -> bool {
    bounds.y0 >= offset
        && bounds.y1 <= offset + page_width
        && table.vertical_notice.is_none()
        && (vertical_table_pairs::has_source_ends(rules, bounds)
            || (allow_open_tail && has_ruled_open_tail(table, bounds, rules)))
        && table.table.validate().is_ok()
        && (table.docx_table.is_some()
            || table
                .table
                .spans
                .iter()
                .flatten()
                .all(|span| span.row_span == 1 && span.col_span == 1))
}

/// 空欄を閉じる破線と内側の実線があり、本文のある表は両側で閉じているか確かめる。
fn has_ruled_open_tail(
    table: &PositionedTable,
    bounds: ParsedBounds,
    rules: &[&ParsedGraphicElement],
) -> bool {
    let Some([cell]) = table
        .docx_table
        .as_ref()
        .and_then(|table| table.rows.last().map(Vec::as_slice))
    else {
        return false;
    };
    let Some(height) = table
        .source_row_heights_twips
        .as_ref()
        .and_then(|rows| rows.last())
    else {
        return false;
    };
    if !(cell.text.trim().is_empty()
        && cell.grid_span == table.column_widths_twips.len()
        && cell.vertical_merge.is_none()
        && cell.borders.is_some_and(|borders| {
            borders.top
                && borders.bottom
                && !borders.left
                && !borders.right
                && borders.source_side_dashes[2]
                && borders.diagonal_tl2br.is_none()
                && borders.diagonal_tr2bl.is_none()
        }))
    {
        return false;
    }
    let shoulder = bounds.y0 + height / 20.0;
    let rail = |y: f32, dashed: bool, reach: f32| {
        rules.iter().any(|rule| {
            let rule_bounds = normalized_bounds(rule.bounds);
            rule.dashed == dashed
                && (rule_bounds.y0 - y).abs() <= 1.0
                && (rule_bounds.y1 - rule_bounds.y0) <= 0.25
                && (rule_bounds.x0 - bounds.x0).abs() <= reach
                && (rule_bounds.x1 - bounds.x1).abs() <= reach
        })
    };
    bounds.y0 < shoulder
        && shoulder < bounds.y1
        && rail(shoulder, false, 1.0)
        && rail(bounds.y0, true, 2.5)
        && vertical_table_pairs::has_source_ends(
            rules,
            ParsedBounds {
                y0: shoulder,
                ..bounds
            },
        )
}

/// 回した座標の行を原本の右から左へ並べ、横の結合は物理表の縦の結合に戻す。
fn transpose_rectangular(
    output: &Table,
    model: Option<&DocxTableModel>,
    grid: Vec<usize>,
    indent: i32,
) -> Option<Table> {
    transpose_with_cell(output, model, grid, indent, |cell, _| {
        Some(
            cell.content
                .clone()
                .text_direction(TextDirectionType::TbRlV),
        )
    })
}

/// 表の位置と結合を保ち、物理座標に合わせてセル本文を組み替える。
fn transpose_with_cell(
    output: &Table,
    model: Option<&DocxTableModel>,
    grid: Vec<usize>,
    indent: i32,
    mut physical_cell: impl FnMut(&LogicalCell<'_>, usize) -> Option<TableCell>,
) -> Option<Table> {
    let column_count = output.grid.len();
    if column_count == 0
        || output.grid.contains(&0)
        || grid.is_empty()
        || grid.len() > WORD_MAX_CELLS_PER_ROW
        || grid.contains(&0)
        || output.rows.len() != grid.len()
        || model.is_some_and(|model| model.rows.len() != grid.len())
    {
        return None;
    }
    let mut physical_rows = (0..column_count)
        .map(|_| Vec::with_capacity(grid.len()))
        .collect::<Vec<_>>();
    let mut cells = logical_cells(output, model)?;
    cells.sort_unstable_by(|a, b| b.rows.end.cmp(&a.rows.end));
    for cell in cells {
        let columns = (grid.len() - cell.rows.end)..(grid.len() - cell.rows.start);
        let width = grid[columns.clone()].iter().sum();
        let row_span = cell.columns.len();
        let borders = cell.borders.map(physical_borders);
        let first = physical_cell(&cell, width)?;
        let continuations = (1..row_span).map(|_| {
            TableCell::new()
                .add_paragraph(page_end::empty_page(None))
                .text_direction(TextDirectionType::TbRlV)
        });
        let parts = std::iter::once(first).chain(continuations);
        for (part, (row, physical)) in physical_rows[cell.columns]
            .iter_mut()
            .zip(parts)
            .enumerate()
        {
            let mut physical = physical.width(width, WidthType::Dxa);
            if columns.len() > 1 || part == 0 && row_span > 1 {
                physical = physical.grid_span(columns.len());
            }
            if row_span > 1 {
                physical = physical.vertical_merge(if part == 0 {
                    VMergeType::Restart
                } else {
                    VMergeType::Continue
                });
            }
            if let Some(mut borders) = borders {
                borders.top &= part == 0;
                borders.bottom &= part + 1 == row_span;
                physical = physical.set_borders(table_cell_borders(borders));
            }
            row.push(physical);
        }
    }
    let rows = physical_rows
        .into_iter()
        .zip(&output.grid)
        .map(|(cells, &height)| {
            TableRow::new(cells)
                .row_height(height as f32)
                .height_rule(HeightRule::Exact)
                .cant_split()
        })
        .collect();
    let width = grid.iter().sum();
    let mut table = Table::new(rows).set_grid(grid);
    table.property = output
        .property
        .clone()
        .width(width, WidthType::Dxa)
        .indent(indent)
        // 回す前の表の上の余白は、行の積み重なる向き（用紙の右）の余白。縦書きのセルの上は行の
        // 始まりなので、残すと、行のどのセルの字も余白の分だけ下がる（官報 0480）。
        .cell_margin_top(0, WidthType::Dxa);
    Some(table)
}

/// 結合セルを一つの矩形として扱うための、回転座標での範囲と本文。
struct LogicalCell<'a> {
    /// 回転座標の行範囲。物理表では列になる。
    rows: Range<usize>,
    /// 回転座標の列範囲。物理表では行になる。
    columns: Range<usize>,
    /// 結合の先頭セルにある本文と書式。
    content: &'a TableCell,
    /// 枠を囲む、回転座標での罫線。
    borders: Option<DocxCellBorders>,
}

/// 行ごとの縦結合を閉じ、重複しない長方形セルの範囲を求める。
fn logical_cells<'a>(
    output: &'a Table,
    model: Option<&DocxTableModel>,
) -> Option<Vec<LogicalCell<'a>>> {
    let mut open = vec![None::<usize>; output.grid.len()];
    let mut cells = Vec::<LogicalCell>::new();
    for (index, TableChild::TableRow(row)) in output.rows.iter().enumerate() {
        let source_row = model.map(|model| &model.rows[index]);
        if source_row.is_some_and(|cells| cells.len() != row.cells.len()) {
            return None;
        }
        let mut column = 0usize;
        for (cell_index, TableRowChild::TableCell(content)) in row.cells.iter().enumerate() {
            let source = source_row.map(|row| &row[cell_index]);
            let span = source.map_or(1, |cell| cell.grid_span);
            if span == 0 {
                return None;
            }
            let end = column.checked_add(span)?;
            let columns = column..end;
            let continuation = open.get_mut(columns.clone())?;
            let previous = continuation[0];
            continuation.fill(None);
            let merge = source.and_then(|cell| cell.vertical_merge);
            let borders = source.and_then(|cell| cell.borders);
            if merge == Some(DocxVerticalMerge::Continue) {
                let anchor = previous?;
                let cell = &mut cells[anchor];
                if cell.columns != columns
                    || cell.rows.end != index
                    || source.is_some_and(|cell| !cell.text.trim().is_empty())
                {
                    return None;
                }
                cell.rows.end += 1;
                if let (Some(first), Some(last)) = (&mut cell.borders, borders) {
                    first.bottom = last.bottom;
                    first.source_side_sizes[2] = last.source_side_sizes[2];
                    first.source_side_dashes[2] = last.source_side_dashes[2];
                    first.source_side_doubles[2] = last.source_side_doubles[2];
                }
                continuation[0] = Some(anchor);
            } else {
                if merge == Some(DocxVerticalMerge::Restart) {
                    continuation[0] = Some(cells.len());
                }
                cells.push(LogicalCell {
                    rows: index..index + 1,
                    columns,
                    content,
                    borders,
                });
            }
            column = end;
        }
        if column != open.len() {
            return None;
        }
    }
    Some(cells)
}

/// 表と別の段にある本文を、隣の段と独立して編集できる縦書きセルに入れる。
fn prose_tier(
    blocks: &[StructuredBlock],
    top: u32,
    height: u32,
    offset: f32,
    page_width: f32,
    margin: &PageMargin,
) -> Option<Table> {
    let origin = top as f32 / 20.0;
    let limit = origin + height as f32 / 20.0;
    let right = page_width - margin.right as f32 / 20.0;
    let left = margin.left as f32 / 20.0;
    let width = pdf_points_to_twips(right - left).filter(|width| *width > 0)?;
    let lines = blocks
        .iter()
        .map(|block| match block {
            StructuredBlock::Paragraph {
                line, tabs: None, ..
            } if line.left_x >= origin && line.right_x <= limit => Some(line),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let cell = TableCell::new()
        .width(width, WidthType::Dxa)
        .text_direction(TextDirectionType::TbRlV);
    // 段を送るための空きは表の外にあり、セル内の最後の段落に足さない。
    let (cell, bottom) =
        vertical_table_lanes::prose_within(cell, &lines, origin, limit, offset + right)?;
    if bottom < offset + left {
        return None;
    }
    let row = TableRow::new(vec![cell])
        .row_height(height as f32)
        .height_rule(HeightRule::Exact)
        .cant_split();
    Some(
        Table::without_borders(vec![row])
            .set_grid(vec![width])
            .width(width, WidthType::Dxa)
            .layout(TableLayoutType::Fixed)
            .margins(TableCellMargins::new().margin(0, 0, 0, 0)),
    )
}

/// 縦書きはセルに指定し、表だけの section は物理用紙の向きに戻す。
pub(super) fn apply_section_directions(document: &mut Vec<u8>, sections: &BTreeSet<usize>) {
    if sections.is_empty() {
        return;
    }
    let Ok(xml) = std::str::from_utf8(document) else {
        return;
    };
    let direction = r#"w:textDirection w:val="tbRl""#;
    let mut vertical_index = 0;
    let mut rewritten = String::with_capacity(xml.len());
    for chunk in xml.split_inclusive("</w:sectPr>") {
        if let Some(section) = chunk.rfind("<w:sectPr")
            && let Some(relative) = chunk[section..].find(direction)
        {
            if sections.contains(&vertical_index) {
                rewritten.push_str(&chunk[..section]);
                let mut physical = chunk[section..].to_owned();
                physical.replace_range(
                    relative..relative + direction.len(),
                    r#"w:textDirection w:val="lrTb""#,
                );
                reset_columns(&mut physical);
                rewritten.push_str(&physical);
            } else {
                rewritten.push_str(chunk);
            }
            vertical_index += 1;
        } else {
            rewritten.push_str(chunk);
        }
    }
    *document = rewritten.into_bytes();
}

/// 用紙座標に並べ直した表を、元の組段でもう一度分割しない。
fn reset_columns(section: &mut String) {
    let Some(start) = section.find("<w:cols") else {
        return;
    };
    let Some(close_tag) = section[start..].find('>') else {
        return;
    };
    let start_tag = &section[start..start + close_tag + 1];
    if !start_tag.contains("w:num=") || start_tag.contains(r#"w:num="1""#) {
        return;
    }
    let end = if start_tag.ends_with("/>") {
        start + close_tag + 1
    } else {
        let Some(close) = section[start..].find("</w:cols>") else {
            return;
        };
        start + close + "</w:cols>".len()
    };
    section.replace_range(start..end, r#"<w:cols w:num="1" />"#);
}

/// 回転後の表を、縦書きセルを持つ原本の向きの表にする。
pub(super) fn restore(
    output: &Table,
    bounds: ParsedBounds,
    page_width: f32,
    left_margin: f32,
    model: Option<&DocxTableModel>,
    native: &[Option<native_table_text::Cell>],
) -> Option<Table> {
    if bounds.x1 - bounds.x0 <= page_width
        || model.is_some_and(|model| {
            model
                .rows
                .iter()
                .flatten()
                .any(|cell| cell.vertical_merge.is_some())
        })
    {
        return None;
    }
    transpose(output, bounds, page_width, left_margin, model, native)
}

/// 表の列を物理用紙上の行に変え、セルに縦書き指定を移す。
fn transpose(
    output: &Table,
    bounds: ParsedBounds,
    page_width: f32,
    left_margin: f32,
    model: Option<&DocxTableModel>,
    native: &[Option<native_table_text::Cell>],
) -> Option<Table> {
    if output.grid.len() < 2 || bounds.y0 < left_margin || bounds.y1 > page_width {
        return None;
    }
    let width = native
        .iter()
        .flatten()
        .filter_map(native_table_text::continued_cell_min_width)
        .fold(bounds.y1 - bounds.y0, f32::max)
        .min(page_width - bounds.y0);
    let width = pdf_points_to_twips(width).filter(|width| *width > 0)?;
    let indent = pdf_points_to_indent_twips(bounds.y0 - left_margin)?;
    transpose_rectangular(output, model, vec![width], indent)
}

/// 回した座標の上・左・下・右の罫線を、物理用紙の辺へ戻す。
fn physical_borders(borders: DocxCellBorders) -> DocxCellBorders {
    let physical = [1, 2, 3, 0];
    DocxCellBorders {
        top: borders.left,
        left: borders.bottom,
        bottom: borders.right,
        right: borders.top,
        diagonal_tl2br: borders.diagonal_tr2bl,
        diagonal_tr2bl: borders.diagonal_tl2br,
        source_side_sizes: physical.map(|index| borders.source_side_sizes[index]),
        source_side_dashes: physical.map(|index| borders.source_side_dashes[index]),
        source_side_doubles: physical.map(|index| borders.source_side_doubles[index]),
        ..borders
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    /// 対照表だけの section の向きを変え、前後の本文とセルの指定を保つ。
    #[test]
    fn only_the_comparison_table_section_uses_physical_flow() {
        let vertical = r#"<w:sectPr><w:textDirection w:val="tbRl" /></w:sectPr>"#;
        let horizontal = r#"<w:sectPr><w:textDirection w:val="lrTb" /></w:sectPr>"#;
        let cell = r#"<w:tcPr><w:textDirection w:val="tbRlV" /></w:tcPr>"#;
        let source = format!("{vertical}{horizontal}{cell}{vertical}{vertical}");
        let mut output = source.into_bytes();
        apply_section_directions(&mut output, &BTreeSet::from([1]));
        assert_eq!(
            String::from_utf8(output).unwrap(),
            format!("{vertical}{horizontal}{cell}{horizontal}{vertical}"),
        );
    }

    /// 対照表ページの段組みは、物理用紙の向きへ戻すときに1段にする。
    #[test]
    fn a_physical_comparison_page_uses_one_column() {
        let source = r#"<w:sectPr><w:cols w:num="2" w:equalWidth="0"><w:col w:w="7670" w:space="40"/><w:col w:w="8110" w:space="0"/></w:cols><w:textDirection w:val="tbRl" /></w:sectPr>"#;
        let mut output = source.as_bytes().to_vec();
        apply_section_directions(&mut output, &BTreeSet::from([0]));
        assert_eq!(
            String::from_utf8(output).unwrap(),
            r#"<w:sectPr><w:cols w:num="1" /><w:textDirection w:val="lrTb" /></w:sectPr>"#,
        );
    }

    /// 余裕は長すぎる行のある列にだけ取り、ほかの行の高さは原本のまま残す（官報 0497・0498）。
    #[test]
    fn only_rows_with_an_overlong_line_are_cleared() {
        let row = || TableRow::new(vec![TableCell::new()]);
        let mut table = Table::new(vec![row(), row(), row()]);
        let columns = [2240, 2400, 1920];
        let clear = |table: &mut Table, available, overlong: [bool; 3]| {
            let height = complete_table_row_clearance(table, &columns, 6560, available, &overlong);
            let xml = String::from_utf8(table.build()).unwrap();
            let rows = xml
                .split("<w:trHeight w:val=\"")
                .skip(1)
                .map(|rest| rest.split('"').next().unwrap().parse::<u32>().unwrap())
                .collect::<Vec<_>>();
            (height, rows)
        };
        let none = clear(&mut table, 9000, [false; 3]);
        assert_eq!(none, (Some(6560), vec![2240, 2400, 1920]));
        let middle = clear(&mut table, 9000, [false, true, false]);
        assert_eq!(middle, (Some(6680), vec![2240, 2520, 1920]));
        let tight = clear(&mut table, 6600, [false, true, false]);
        assert_eq!(tight, (Some(6600), vec![2240, 2440, 1920]));
    }

    /// 端で切れた二段の対照表と、その両側の原本罫線を作る。
    fn comparison_fixture() -> (ParsedDocument, Vec<StructuredBlock>) {
        let mut parsed = source_grid_selection_tests::source();
        let sample = infer_positioned_tables_from_pdf_graphics(&parsed).remove(0);
        parsed.pages[0].width = 842.0;
        parsed.pages[0].height = 1190.0;
        parsed.pages[0].rotation = vertical_pages::MARK + 720;
        parsed.graphics.clear();
        let mut blocks = vec![];
        for (bounds, ends) in [
            (
                ParsedBounds {
                    x0: 69.5,
                    x1: 412.5,
                    y0: 617.0,
                    y1: 1144.0,
                },
                [Some(595.0), None],
            ),
            (
                ParsedBounds {
                    x0: 437.5,
                    x1: 780.5,
                    y0: 45.0,
                    y1: 546.0,
                },
                [None, Some(595.0)],
            ),
        ] {
            for x in [bounds.x0, bounds.x1] {
                parsed.graphics.push(ParsedGraphicElement {
                    page: 0,
                    bounds: ParsedBounds {
                        x0: x,
                        x1: x,
                        ..bounds
                    },
                    stroke_width: 0.36,
                    dashed: false,
                });
            }
            let mut table = sample.clone();
            table.bounds = bounds;
            table.tier_cut_edges = ends;
            table.source_rule_grid = None;
            table.docx_table = None;
            table.native_cells.clear();
            table.table = OcrTable::new(vec![vec!["改正後".into(), "改正前".into()]]);
            table.column_widths_twips = vec![3420, 3440];
            table.row_heights_twips = vec![10000.0];
            blocks.push(StructuredBlock::Table {
                table,
                top_y: bounds.y1,
                order_index: 0,
                band_rank: (false, 0),
            });
        }
        (parsed, blocks)
    }

    /// 上下の表と、両段にまたがる横の本文を同じ用紙座標に収める。
    #[test]
    fn paired_tables_keep_the_full_height_prose_on_the_same_page() {
        let (mut parsed, mut blocks) = comparison_fixture();
        parsed.pages[0].height = 1785.0;
        parsed.pages[0].rotation = vertical_pages::MARK + 1080;
        parsed.graphics.clear();
        for (index, block) in blocks.iter_mut().enumerate() {
            let StructuredBlock::Table { table, top_y, .. } = block else {
                unreachable!();
            };
            let offset = 595.0 * (2 - index) as f32;
            table.bounds.y0 = offset + 110.0;
            table.bounds.y1 = offset + 540.0;
            *top_y = table.bounds.y1;
            table.tier_cut_edges = [None; 2];
            table.row_heights_twips = vec![4300.0, 4300.0];
            table.table = OcrTable::new(vec![
                vec!["対象".into(), "件数".into()],
                vec!["報告".into(), "一".into()],
            ]);
            for x in [table.bounds.x0, table.bounds.x1] {
                parsed.graphics.push(ParsedGraphicElement {
                    page: 0,
                    bounds: ParsedBounds {
                        x0: x,
                        x1: x,
                        ..table.bounds
                    },
                    stroke_width: 0.36,
                    dashed: false,
                });
            }
        }
        blocks.push(StructuredBlock::Paragraph {
            flow_index: 0,
            top_y: 580.0,
            line: StructuredTextLine {
                top_y: 580.0,
                left_x: 82.0,
                right_x: 464.0,
                alignment: ParagraphAlignment::Left,
                runs: vec![StructuredTextRun {
                    text: "両段にまたがる本文".into(),
                    style: StructuredTextStyle {
                        font_size: 8.0,
                        ..StructuredTextStyle::default()
                    },
                }],
                tab_baseline: None,
                algorithm_marker_baseline: None,
                split_from_row: false,
                text: "両段にまたがる本文".into(),
            },
            tabs: None,
        });
        let margin = PageMargin::new().top(1140).right(108).bottom(0).left(0);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let region = vertical_pages::FullHeightRegion {
            rule_x: 425.0,
            rows: (110.0, 549.0),
            first: false,
            frame: None,
            tier_frame: None,
        };
        let layout = region_plan(&blocks, &parsed.pages[0], &margin, &rules, region)
            .expect("both tables and the full-height prose fit on one physical page");
        assert_eq!(layout.len(), 1);
        assert_eq!(layout[0].1.grid, [2200, 9592]);
        let xml = String::from_utf8(layout[0].1.build()).unwrap();
        assert_eq!(xml.matches("対象").count(), 2);
        assert_eq!(xml.matches("両段にまたがる本文").count(), 1);
        assert!(xml.contains(r#"w:val="tbRlV""#));
    }

    /// 全高の領域の横で上下の段を原本の枠（上端は 61.5pt、下端は 784pt）が囲む対照表と、
    /// 両段にまたがる本文。
    fn framed_region_fixture() -> (
        ParsedDocument,
        Vec<StructuredBlock>,
        PageMargin,
        vertical_pages::FullHeightRegion,
    ) {
        let (mut parsed, mut blocks) = comparison_fixture();
        parsed.pages[0].height = 1785.0;
        parsed.pages[0].rotation = vertical_pages::MARK + 1080;
        parsed.graphics.clear();
        for (index, block) in blocks.iter_mut().enumerate() {
            let StructuredBlock::Table { table, top_y, .. } = block else {
                unreachable!();
            };
            let offset = 595.0 * (2 - index) as f32;
            table.bounds.y0 = offset + 120.0;
            table.bounds.y1 = offset + 540.0;
            *top_y = table.bounds.y1;
            table.tier_cut_edges = [None; 2];
            table.row_heights_twips = vec![4200.0, 4200.0];
            table.table = OcrTable::new(vec![
                vec!["対象".into(), "件数".into()],
                vec!["報告".into(), "一".into()],
            ]);
            for x in [table.bounds.x0, table.bounds.x1] {
                parsed.graphics.push(ParsedGraphicElement {
                    page: 0,
                    bounds: ParsedBounds {
                        x0: x,
                        x1: x,
                        ..table.bounds
                    },
                    stroke_width: 0.36,
                    dashed: false,
                });
            }
        }
        let rule = |x0: f32, x1: f32, y0: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, x1, y0, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        // 段の側（表示の横 110〜549）の上端は上の段、区切りと下端は下の段の座標に描かれる。
        // 57 と 793 は段ごとに切られた柱と欄外の罫線。
        parsed.graphics.extend([
            rule(57.0, 57.0, 1300.0, 1739.0),
            rule(61.5, 61.5, 1300.0, 1739.0),
            rule(425.0, 425.0, 705.0, 1144.0),
            rule(784.0, 784.0, 705.0, 1144.0),
            rule(793.0, 793.0, 705.0, 1144.0),
            rule(61.5, 784.0, 705.0, 705.0),
        ]);
        blocks.push(StructuredBlock::Paragraph {
            flow_index: 0,
            top_y: 580.0,
            line: StructuredTextLine {
                top_y: 580.0,
                left_x: 82.0,
                right_x: 464.0,
                alignment: ParagraphAlignment::Left,
                runs: vec![StructuredTextRun {
                    text: "両段にまたがる本文".into(),
                    style: StructuredTextStyle {
                        font_size: 8.0,
                        ..StructuredTextStyle::default()
                    },
                }],
                tab_baseline: None,
                algorithm_marker_baseline: None,
                split_from_row: false,
                text: "両段にまたがる本文".into(),
            },
            tabs: None,
        });
        let margin = PageMargin::new().top(1140).right(108).bottom(0).left(0);
        let region = vertical_pages::FullHeightRegion {
            rule_x: 425.0,
            rows: (110.0, 549.0),
            first: false,
            frame: None,
            tier_frame: None,
        };
        (parsed, blocks, margin, region)
    }

    /// 下の段の側の段の表（下の段の表）の行の高さ（twips）。
    fn lower_tier_height(layout: &[(u32, Table)]) -> String {
        let TableChild::TableRow(row) = &layout[0].1.rows[0];
        let TableRowChild::TableCell(split) = &row.cells[1];
        let lower = split
            .children
            .iter()
            .filter_map(|child| match child {
                docx_rs::TableCellContent::Table(table) => Some(table.as_ref()),
                _ => None,
            })
            .nth(1)
            .expect("the split side keeps a lower tier");
        let xml = String::from_utf8(lower.build()).unwrap();
        let start = xml.find("<w:trHeight w:val=\"").unwrap() + 19;
        xml[start..start + xml[start..].find('"').unwrap()].to_string()
    }

    /// 下の段の行が枠の下端ちょうどで終わるとき（官報 1323 の 27 ページ。行の終わり 781pt、枠
    /// 780.5pt）は、最後の字が折り返さないよう、段を行の終わりから字の大きさの半分先まで
    /// 広げる（下の罫線もそこに引く）。行の終わりが枠より半字以上手前なら枠の位置のまま。
    #[test]
    fn a_lower_line_ending_at_the_frame_keeps_room_for_its_last_character() {
        let lower_line = |right_x: f32| StructuredBlock::Paragraph {
            flow_index: 0,
            top_y: 1170.0,
            line: StructuredTextLine {
                top_y: 1170.0,
                left_x: 450.0,
                right_x,
                alignment: ParagraphAlignment::Left,
                runs: vec![StructuredTextRun {
                    text: "下の段の行".into(),
                    style: StructuredTextStyle {
                        font_size: 8.0,
                        ..StructuredTextStyle::default()
                    },
                }],
                tab_baseline: None,
                algorithm_marker_baseline: None,
                split_from_row: false,
                text: "下の段の行".into(),
            },
            tabs: None,
        };
        let height = |right_x: f32| {
            let (parsed, mut blocks, margin, region) = framed_region_fixture();
            blocks.insert(1, lower_line(right_x));
            let rules = table_rule_topology::PageRules::new(&parsed);
            let layout = region_plan(&blocks, &parsed.pages[0], &margin, &rules, region)
                .expect("the framed tiers fit beside the full-height prose");
            lower_tier_height(&layout)
        };
        // 枠の下端は 784pt（15680）、段の区切りは 425pt（8500）。
        assert_eq!(height(784.0), (15680 + 80 - 8500).to_string());
        assert_eq!(height(776.0), (15680 - 8500).to_string());
    }

    /// 全高の領域の横で上下の段を囲む原本の枠（上端・段の区切り・下端・境の縦の罫線）を、
    /// 段の表のセルの罫線として原本の位置に引く。柱と欄外の罫線は枠にしない。
    #[test]
    fn a_region_draws_the_source_frame_around_the_split_tiers() {
        let (parsed, blocks, margin, region) = framed_region_fixture();
        let rules = table_rule_topology::PageRules::new(&parsed);
        let layout = region_plan(&blocks, &parsed.pages[0], &margin, &rules, region)
            .expect("the framed tiers fit beside the full-height prose");
        let TableChild::TableRow(row) = &layout[0].1.rows[0];
        let TableRowChild::TableCell(split) = &row.cells[1];
        let tiers = split
            .children
            .iter()
            .filter_map(|child| match child {
                docx_rs::TableCellContent::Table(table) => Some(table.as_ref()),
                _ => None,
            })
            .collect::<Vec<_>>();
        let [upper, lower] = tiers.as_slice() else {
            panic!("the split side keeps an upper and a lower tier");
        };
        let xml = |table: &Table| String::from_utf8(table.build()).unwrap();
        let first_cell = |table: &Table| {
            let TableChild::TableRow(row) = &table.rows[0];
            let TableRowChild::TableCell(cell) = &row.cells[0];
            String::from_utf8(cell.build()).unwrap()
        };
        // 枠の上端（61.5pt）までの空きを置き、上の段は枠の上端から区切りまで、下の段は枠の下端まで。
        let docx_rs::TableCellContent::Paragraph(lead) = &split.children[0] else {
            panic!("the split side starts with the space above the frame");
        };
        assert!(
            String::from_utf8(lead.build())
                .unwrap()
                .contains(r#"w:line="90""#)
        );
        assert!(xml(upper).contains(r#"<w:trHeight w:val="7269" w:hRule="exact" />"#));
        assert!(xml(lower).contains(r#"<w:trHeight w:val="7180" w:hRule="exact" />"#));
        let upper_cell = first_cell(upper);
        let lower_cell = first_cell(lower);
        for border in ["top", "left", "bottom"] {
            assert!(upper_cell.contains(&format!(r#"<w:{border} w:val="single""#)));
        }
        for border in ["left", "bottom"] {
            assert!(lower_cell.contains(&format!(r#"<w:{border} w:val="single""#)));
        }
        assert!(!lower_cell.contains(r#"<w:top w:val="single""#));
        assert!(!upper_cell.contains(r#"<w:right w:val="single""#));
    }

    /// 子表は縦書きセルの中で横倒しにせず、原本の左端から正しい向きに置く。
    #[test]
    fn a_region_preserves_the_position_and_direction_of_a_nested_table() {
        let (mut parsed, mut blocks) = comparison_fixture();
        let StructuredBlock::Table { table, .. } = &mut blocks[0] else {
            unreachable!();
        };
        table.bounds.y0 = 30.0;
        table.bounds.y1 = 170.0;
        table.tier_cut_edges = [None; 2];
        table.row_heights_twips = vec![2800.0];
        table.table = OcrTable::new(vec![vec![String::new(), "本文".into()]]);
        table.docx_table = Some(docx_table_model_from_ocr_table(&table.table));
        let mut child = table.clone();
        child.bounds = ParsedBounds {
            x0: table.bounds.x0 + 12.0,
            x1: table.bounds.x0 + 82.0,
            y0: table.bounds.y0,
            y1: table.bounds.y0 + 30.0,
        };
        child.table = OcrTable::new(vec![vec!["内側".into()], vec!["外側".into()]]);
        child.docx_table = Some(docx_table_model_from_ocr_table(&child.table));
        child.column_widths_twips = vec![1400];
        child.row_heights_twips = vec![300.0, 300.0];
        child.source_row_heights_twips = Some(vec![300.0, 300.0]);
        child.source_rule_grid = Some(fractional_table_rules::Grid {
            xs: vec![child.bounds.x0, child.bounds.x1],
            ys: vec![child.bounds.y0, child.bounds.y0 + 15.0, child.bounds.y1],
        });
        parsed.graphics = [table.bounds, child.bounds]
            .into_iter()
            .flat_map(|bounds| {
                [bounds.x0, bounds.x1].map(|x| ParsedGraphicElement {
                    page: 0,
                    bounds: ParsedBounds {
                        x0: x,
                        x1: x,
                        ..bounds
                    },
                    stroke_width: 0.36,
                    dashed: false,
                })
            })
            .collect();
        table.nested_tables.push(child);
        let layout = mixed_tier::assemble(
            &blocks[..1],
            1140..8499,
            0.0,
            595.0,
            &PageMargin::new().left(0),
            &parsed.graphics.iter().collect::<Vec<_>>(),
            mixed_tier::Mode::Region,
        )
        .expect("the ruled child fits inside its physical parent cell");
        let xml = String::from_utf8(layout.build()).unwrap();
        assert!(xml.contains(
            r#"<w:gridCol w:w="300" w:type="dxa" /><w:gridCol w:w="300" w:type="dxa" />"#
        ));
        assert!(xml.contains(r#"w:line="240" w:lineRule="exact""#));
        assert!(!xml.contains(r#"<w:textDirection w:val="lr""#));
        assert_eq!(xml.matches("本文").count(), 1);
        assert!(xml.find("外側").unwrap() < xml.find("内側").unwrap());
    }

    /// 段の外側の空行は、内側を閉じる原本罫線までに限って除く。
    #[test]
    fn the_fixed_region_can_trim_an_empty_row_outside_its_ruled_edge() {
        let (mut parsed, mut blocks) = comparison_fixture();
        blocks.truncate(1);
        let StructuredBlock::Table { table, .. } = &mut blocks[0] else {
            unreachable!();
        };
        table.bounds.y0 = 10.0;
        table.bounds.y1 = 180.0;
        table.tier_cut_edges = [None; 2];
        table.row_heights_twips = vec![3000.0, 400.0];
        table.table = OcrTable::new(vec![
            vec!["項目".into(), "一".into()],
            vec![String::new(), String::new()],
        ]);
        parsed.graphics = [table.bounds.x0, table.bounds.x1]
            .map(|x| ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: x,
                    x1: x,
                    ..table.bounds
                },
                stroke_width: 0.36,
                dashed: false,
            })
            .to_vec();
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                y0: 30.0,
                y1: 30.0,
                ..table.bounds
            },
            stroke_width: 0.36,
            dashed: false,
        });
        let margin = PageMargin::new().left(600);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let ranges = 1140..8500;
        let output = mixed_tier::assemble(
            &blocks,
            ranges,
            0.0,
            595.0,
            &margin,
            rules.rules(0),
            mixed_tier::Mode::Region,
        )
        .expect("the confirmed inner rule leaves one populated physical column");
        assert_eq!(output.grid, [3000]);
        assert!(String::from_utf8(output.build()).unwrap().contains("項目"));
    }

    /// 上下に並ぶ二つの完結した表も、原本の左右端がそろっていれば用紙座標に戻す。
    #[test]
    fn aligned_complete_tables_stay_on_the_same_physical_page() {
        let (parsed, mut blocks) = comparison_fixture();
        for (index, block) in blocks.iter_mut().enumerate() {
            let StructuredBlock::Table { table, .. } = block else {
                unreachable!();
            };
            let offset = 595.0 * (1 - index) as f32;
            table.bounds.y0 = offset + 45.0;
            table.bounds.y1 = offset + 546.0;
            table.tier_cut_edges = [None; 2];
            table.row_heights_twips = vec![5000.0, 5020.0];
            table.table = OcrTable::new(vec![
                vec!["対象".into(), "件数".into()],
                vec!["報告".into(), "一".into()],
            ]);
        }
        let margin = PageMargin::new().top(1140).bottom(0).left(0);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let tiers = [(69.5, 412.5), (437.5, 780.5)];
        let layout = page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules, false).unwrap();
        assert_eq!(layout.len(), 2);
        assert!(layout.iter().all(|(_, table)| table.grid == [5020, 5000]));
        // 行は原本の高さのままにし、下の段の表を原本の位置に置く（官報 0497）。
        assert_eq!(layout[1].0, 500);
        assert!(
            String::from_utf8(layout[0].1.build())
                .unwrap()
                .contains(r#"<w:trHeight w:val="3420""#)
        );

        let StructuredBlock::Table { table, .. } = &mut blocks[0] else {
            unreachable!();
        };
        table.table.rows[1][0].clear();
        table.table.spans[0][0].row_span = 2;
        table.docx_table = Some(docx_table_model_from_ocr_table(&table.table));
        let layout = page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules, false).unwrap();
        let xml = String::from_utf8(layout[0].1.build()).unwrap();
        assert_eq!(xml.matches("対象").count(), 1);
        assert!(xml.contains(r#"<w:gridSpan w:val="2""#));
        assert!(!xml.contains("<w:vMerge"));
    }

    /// 完結した上下の表のわきに本文がある段も、本文を残して用紙上の位置を保つ。
    #[test]
    fn aligned_complete_tables_keep_prose_beside_the_table() {
        let (parsed, mut blocks) = comparison_fixture();
        for (index, block) in blocks.iter_mut().enumerate() {
            let StructuredBlock::Table { table, top_y, .. } = block else {
                unreachable!();
            };
            let offset = 595.0 * (1 - index) as f32;
            table.bounds.y0 = offset + 85.0;
            table.bounds.y1 = offset + 546.0;
            *top_y = table.bounds.y1;
            table.tier_cut_edges = [None; 2];
            table.row_heights_twips = vec![4600.0, 4620.0];
            table.table = OcrTable::new(vec![
                vec!["対象".into(), "件数".into()],
                vec!["報告".into(), "一".into()],
            ]);
        }
        blocks.insert(
            1,
            StructuredBlock::Paragraph {
                flow_index: 0,
                top_y: 657.0,
                line: StructuredTextLine {
                    top_y: 657.0,
                    left_x: 82.0,
                    right_x: 114.0,
                    alignment: ParagraphAlignment::Left,
                    runs: vec![StructuredTextRun {
                        text: "上段の本文".into(),
                        style: StructuredTextStyle {
                            font_size: 8.0,
                            ..StructuredTextStyle::default()
                        },
                    }],
                    tab_baseline: None,
                    algorithm_marker_baseline: None,
                    split_from_row: false,
                    text: "上段の本文".into(),
                },
                tabs: None,
            },
        );
        let margin = PageMargin::new().top(1140).bottom(0).left(0);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let tiers = [(57.0, 421.0), (437.5, 793.0)];
        assert!(page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules, false).is_none());
        let layout = page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules, true).unwrap();
        let xml = String::from_utf8(layout[0].1.build()).unwrap();
        assert_eq!(layout.len(), 2);
        assert_eq!(xml.matches("上段の本文").count(), 1);
        assert_eq!(xml.matches("対象").count(), 1);
        assert!(xml.contains(r#"<w:trHeight w:val="3420""#));
        assert_eq!(layout[1].0, 330);
    }

    /// 仕切りの実線と段末の破線で囲まれた空欄は、側面が開いていても原本の形で残す。
    #[test]
    fn complete_table_can_keep_a_ruled_open_tail() {
        let (mut parsed, mut blocks) = comparison_fixture();
        let StructuredBlock::Table { table, .. } = &mut blocks[1] else {
            unreachable!();
        };
        let bounds = table.bounds;
        table.tier_cut_edges = [None; 2];
        table.row_heights_twips = vec![9600.0, 420.0];
        table.source_row_heights_twips = Some(table.row_heights_twips.clone());
        table.table = OcrTable::new(vec![
            vec!["対象".into(), "件数".into()],
            vec!["".into(), "".into()],
        ]);
        table.table.spans[1][0].col_span = 2;
        let mut model = docx_table_model_from_ocr_table(&table.table);
        let mut borders = DocxCellBorders::all();
        borders.left = false;
        borders.right = false;
        borders.source_side_dashes[2] = true;
        model.rows[1][0].borders = Some(borders);
        table.docx_table = Some(model);
        let shoulder = bounds.y0 + 21.0;
        for rule in &mut parsed.graphics[2..] {
            rule.bounds.y0 = shoulder;
        }
        for (y, dashed) in [(bounds.y0, true), (shoulder, false)] {
            parsed.graphics.push(ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    y0: y,
                    y1: y,
                    ..bounds
                },
                stroke_width: 0.36,
                dashed,
            });
        }
        let rules = table_rule_topology::PageRules::new(&parsed);
        assert!(has_physical_bounds(
            table,
            bounds,
            0.0,
            595.0,
            rules.rules(0),
            true
        ));
    }

    /// 上下に並ぶ表は別々の段として回転を戻し、補った罫線より先の原本の端まで使う。
    #[test]
    fn stacked_comparison_tables_preserve_the_source_gap_and_page_edge() {
        let (parsed, blocks) = comparison_fixture();
        let margin = PageMargin::new().top(1140).bottom(0).left(0);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let tiers = [(69.5, 412.5), (437.5, 780.5)];
        let output = page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules, false).unwrap();
        assert_eq!(output[0].0, 250);
        assert_eq!(output[1].0, 500);
        assert_eq!(output[0].1.grid, vec![10980]);
        assert_eq!(output[1].1.grid, vec![11000]);
    }

    /// 下段の対照表とは別の段にある本文は、段の空きと文字を保ったままセルに入れる。
    #[test]
    fn prose_above_a_continued_table_uses_its_own_physical_tier() {
        let (parsed, mut blocks) = comparison_fixture();
        blocks[0] = StructuredBlock::Paragraph {
            flow_index: 0,
            top_y: 1130.0,
            line: StructuredTextLine {
                top_y: 1130.0,
                left_x: 82.0,
                right_x: 114.0,
                alignment: ParagraphAlignment::Left,
                runs: vec![StructuredTextRun {
                    text: "上段の本文".into(),
                    style: StructuredTextStyle {
                        font_size: 8.0,
                        ..StructuredTextStyle::default()
                    },
                }],
                tab_baseline: None,
                algorithm_marker_baseline: None,
                split_from_row: false,
                text: "上段の本文".into(),
            },
            tabs: None,
        };
        let margin = PageMargin::new().top(1140).right(980).bottom(0).left(0);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let tiers = [(69.5, 412.5), (437.5, 780.5)];
        let output = page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules, false).unwrap();
        let xml = String::from_utf8(output[0].1.build()).unwrap();
        assert!(xml.contains("上段の本文"));
        assert!(xml.contains(r#"w:val="tbRlV""#));
        assert!(xml.contains(r#"w:after="0""#));
        assert_eq!(output[0].0, 0);
        assert_eq!(output[1].0, 40);
        assert_eq!(output[1].1.grid, vec![11000]);
    }

    /// 回転座標で上にある行は用紙の右列になり、元の二欄は上下に並ぶ。
    #[test]
    fn a_multiline_comparison_uses_source_rows_as_right_to_left_columns() {
        let cell = |text| TableCell::new().add_paragraph(Paragraph::new().add_run(text_run(text)));
        let source = Table::new(vec![
            TableRow::new(vec![cell("上段右"), cell("下段右")]),
            TableRow::new(vec![cell("上段左"), cell("下段左")]),
        ])
        .set_grid(vec![3420, 3440]);
        let output = transpose_rectangular(&source, None, vec![6000, 4000], 900).unwrap();
        assert_eq!(output.grid, vec![6000, 4000]);
        assert_eq!(output.rows.len(), 2);
        let xml = String::from_utf8(output.build()).unwrap();
        assert_eq!(xml.matches(r#"w:val="tbRlV""#).count(), 4);
        // 表の上の余白が残ると、縦書きのセルの字がその分だけ下がる（官報 0480）。
        assert!(xml.contains(r#"<w:tblCellMar><w:top w:w="0" w:type="dxa" />"#));
        assert!(xml.find("上段左").unwrap() < xml.find("上段右").unwrap());
        assert!(xml.find("上段右").unwrap() < xml.find("下段左").unwrap());
        assert!(xml.find("下段左").unwrap() < xml.find("下段右").unwrap());
    }

    /// Word が読み込める行ごとのセル数の範囲内でだけ表を回す。
    #[test]
    fn a_transposed_row_obeys_the_word_cell_limit() {
        let row = TableRow::new(vec![TableCell::new(), TableCell::new()]);
        let at_limit = Table::new(vec![row.clone(); 63]).set_grid(vec![100, 100]);
        let over_limit = Table::new(vec![row; 64]).set_grid(vec![100, 100]);
        assert!(transpose_rectangular(&at_limit, None, vec![100; 63], 0).is_some());
        assert!(transpose_rectangular(&over_limit, None, vec![100; 64], 0).is_none());
    }

    /// 縦結合を維持する必要がある表は、OCR の格子から直接作る場合も回さない。
    #[test]
    fn an_ocr_comparison_with_merged_cells_keeps_its_source_layout() {
        let (parsed, mut blocks) = comparison_fixture();
        let StructuredBlock::Table { table, .. } = &mut blocks[1] else {
            unreachable!();
        };
        table.table = OcrTable::new(vec![
            vec!["上段".into(), "下段右".into()],
            vec!["".into(), "下段左".into()],
        ]);
        table.table.spans[0][0].row_span = 2;
        table.row_heights_twips = vec![3000.0, 7000.0];
        let margin = PageMargin::new().top(1140).bottom(0).left(0);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let tiers = [(69.5, 412.5), (437.5, 780.5)];
        assert!(page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules, false).is_none());
    }

    /// 同じ段の本文と表が左右に並ぶ場合も、続き表の段へ送らない。
    #[test]
    fn a_mixed_tier_places_the_table_and_prose_side_by_side() {
        let (parsed, mut blocks) = comparison_fixture();
        let StructuredBlock::Table { table, .. } = &mut blocks[0] else {
            unreachable!();
        };
        table.bounds.y0 = 950.0;
        table.tier_cut_edges = [Some(595.0), Some(1167.0)];
        table.row_heights_twips = vec![3880.0];
        blocks.insert(
            0,
            StructuredBlock::Paragraph {
                flow_index: 0,
                top_y: 1185.0,
                line: StructuredTextLine {
                    top_y: 1185.0,
                    left_x: 82.0,
                    right_x: 116.0,
                    alignment: ParagraphAlignment::Left,
                    runs: vec![StructuredTextRun {
                        text: "対照表の説明".into(),
                        style: StructuredTextStyle {
                            font_size: 8.0,
                            ..StructuredTextStyle::default()
                        },
                    }],
                    tab_baseline: None,
                    algorithm_marker_baseline: None,
                    split_from_row: false,
                    text: "対照表の説明".into(),
                },
                tabs: None,
            },
        );
        let margin = PageMargin::new().top(1140).bottom(0).left(0);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let tiers = [(69.5, 412.5), (437.5, 780.5)];
        let bands = page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules, false).unwrap();
        let xml = String::from_utf8(bands[0].1.build()).unwrap();
        assert_eq!(bands[0].1.rows.len(), 1);
        assert_eq!(bands[0].1.grid, vec![7100, 4340, 200, 160]);
        assert!(xml.contains("対照表の説明"));
        assert!(xml.contains("改正前"));
        assert!(xml.find("改正前").unwrap() < xml.find("対照表の説明").unwrap());

        // 異なる幅で分けられた表の段は、対照表の段として組み直さない。
        for block in blocks.iter_mut() {
            if let StructuredBlock::Table { table, .. } = block {
                table.column_widths_twips = vec![4620, 2240];
            }
        }
        assert!(page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules, false).is_none());
    }

    /// 回転座標で二欄にまたがるセルは、物理表の上下の結合セルに戻す。
    #[test]
    fn a_horizontal_span_becomes_a_vertical_merge() {
        let source = Table::new(vec![TableRow::new(vec![
            TableCell::new()
                .grid_span(2)
                .add_paragraph(Paragraph::new().add_run(text_run("欄外注記"))),
        ])])
        .set_grid(vec![3420, 3440]);
        let mut ocr = OcrTable::new(vec![vec!["欄外注記".into(), "".into()]]);
        ocr.spans[0][0].col_span = 2;
        let model = docx_table_model_from_ocr_table(&ocr);
        let output = transpose_rectangular(&source, Some(&model), vec![6000], 900).unwrap();
        let xml = String::from_utf8(output.build()).unwrap();
        assert_eq!(output.rows.len(), 2);
        assert_eq!(xml.matches("欄外注記").count(), 1);
        assert_eq!(xml.matches("<w:vMerge").count(), 2);
        assert!(!xml.contains(r#"w:gridSpan w:val="2""#));
    }

    /// 段を閉じる前まで続いていた複数行の表では、端の列だけを原本の右端まで確保する。
    #[test]
    fn a_continued_matrix_reaches_the_original_cut_at_the_page_edge() {
        let (parsed, mut blocks) = comparison_fixture();
        let StructuredBlock::Table { table, .. } = &mut blocks[1] else {
            unreachable!();
        };
        table.table = OcrTable::new(vec![
            vec!["上段右".into(), "下段右".into()],
            vec!["上段左".into(), "下段左".into()],
        ]);
        table.row_heights_twips = vec![3000.0, 7000.0];
        let margin = PageMargin::new().top(1140).bottom(0).left(0);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let tiers = [(69.5, 412.5), (437.5, 780.5)];
        let bands = page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules, false).unwrap();
        assert_eq!(bands[1].1.grid, vec![7000, 4000]);
    }

    /// 回した座標の 2 欄を、縦書きの上段・下段として物理用紙の中に置く。
    #[test]
    fn a_wide_comparison_table_uses_vertical_cells_in_source_order() {
        let source = Table::new(vec![TableRow::new(vec![
            TableCell::new().add_paragraph(Paragraph::new().add_run(text_run("改正後"))),
            TableCell::new().add_paragraph(Paragraph::new().add_run(text_run("改正前"))),
        ])])
        .set_grid(vec![7100, 7120]);
        let bounds = ParsedBounds {
            x0: 69.5,
            y0: 45.5,
            x1: 780.5,
            y1: 546.0,
        };
        let table = restore(&source, bounds, 595.0, 0.0, None, &[]).expect("縦書きの対照表");
        assert_eq!(table.grid, vec![10010]);
        let xml = String::from_utf8(table.build()).expect("表の XML");
        assert_eq!(xml.matches("w:val=\"tbRlV\"").count(), 2);
        assert!(xml.find("改正後").unwrap() < xml.find("改正前").unwrap());
        assert!(restore(&source, bounds, 842.0, 0.0, None, &[]).is_none());
        // 本文領域の上端（57pt）から表の上端までの原本の空きを、表の前に置く（官報 0347）。
        assert_eq!(leading_gap(bounds, &PageMargin::new().top(1140)), Some(250));
        assert_eq!(leading_gap(bounds, &PageMargin::new().top(1390)), None);
    }
}
