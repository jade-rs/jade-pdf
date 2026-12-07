//! 縦書き対照表のセルで、子表と親セル本文を原本の左右に並べる。
use super::*;
use docx_rs::{TableBorders, TableCellContent};

/// 左端が確認できた一つの子表を、親セルの物理座標に配置する。
pub(super) fn transpose(
    parent: &PositionedTable,
    output: &Table,
    grid: Vec<usize>,
    bounds: ParsedBounds,
    rules: &[&ParsedGraphicElement],
) -> Option<Table> {
    let [child] = parent.nested_tables.as_slice() else {
        return None;
    };
    let child_bounds = normalized_bounds(positioned_table_layout_bounds(child));
    if !child.nested_tables.is_empty()
        || child.vertical_notice.is_some()
        || !vertical_table_pairs::has_source_ends(rules, child_bounds)
    {
        return None;
    }
    let source_rows = child.source_row_heights_twips.as_ref()?;
    let child_grid = source_rows
        .iter()
        .rev()
        .map(|height| pdf_points_to_twips(*height / 20.0))
        .collect::<Option<Vec<_>>>()?;
    let model = parent.docx_table.as_ref()?;
    let ownership = nested_table_ownership::Ownership::new(parent);
    let mut placed = false;
    let mut left_edges = vec![bounds.y0];
    for &width in &grid {
        left_edges.push(left_edges.last()? + width as f32 / 20.0);
    }
    let mut top_edges = vec![bounds.x0];
    for &height in &output.grid {
        top_edges.push(top_edges.last()? + height as f32 / 20.0);
    }
    let total_columns = grid.len();
    let table = transpose_with_cell(output, Some(model), grid, 0, |cell, width| {
        let owned = ownership.for_cell(cell.rows.start, cell.columns.start, cell.columns.len());
        if owned.is_empty() {
            if cell
                .content
                .children
                .iter()
                .any(|child| matches!(child, TableCellContent::Table(_)))
            {
                return None;
            }
            return Some(
                cell.content
                    .clone()
                    .text_direction(TextDirectionType::TbRlV),
            );
        }
        if placed || cell.columns.len() != 1 || cell.rows.len() != 1 {
            return None;
        }
        let left = left_edges[total_columns - cell.rows.end];
        if (child_bounds.y0 - left).abs() > 1.0 {
            return None;
        }
        let top = top_edges[cell.columns.start];
        let inset = pdf_points_to_twips(child_bounds.x0 - top)?;
        let height = *output.grid.get(cell.columns.start)?;
        let source_index = model.rows[cell.rows.start]
            .iter()
            .scan(0, |column, source| {
                let start = *column;
                *column += source.grid_span;
                Some(start)
            })
            .position(|start| start == cell.columns.start)?;
        let source = parent
            .native_cells
            .get(cell.rows.start)
            .and_then(|row| row.get(source_index))
            .and_then(Option::as_ref);
        let positioned = place(
            cell.content,
            child,
            &child_grid,
            (width, height),
            inset,
            source,
        )?;
        placed = true;
        Some(positioned)
    })?;
    placed.then_some(table)
}

/// 尺寸を固定した行の左に子表、右に編集可能な縦書き段落を置く。
fn place(
    cell: &TableCell,
    child: &PositionedTable,
    child_grid: &[usize],
    size: (usize, usize),
    inset: usize,
    source: Option<&native_table_text::Cell>,
) -> Option<TableCell> {
    let (width, height) = size;
    let child_width = child_grid.iter().sum::<usize>();
    let right_width = width.checked_sub(child_width).filter(|&width| width > 0)?;
    let row_height = height.checked_sub(1)?;
    let child_height = child.column_widths_twips.iter().sum::<usize>();
    if inset.checked_add(child_height)?.checked_add(1)? > row_height {
        return None;
    }
    let mut nested = None;
    let mut right = TableCell::new()
        .width(right_width, WidthType::Dxa)
        .text_direction(TextDirectionType::TbRlV);
    for element in &cell.children {
        match element {
            TableCellContent::Paragraph(paragraph) if !paragraph.raw_text().trim().is_empty() => {
                if nested.is_some() {
                    return None;
                }
                right = right.add_paragraph(paragraph.as_ref().clone());
            }
            TableCellContent::Paragraph(_) => {}
            TableCellContent::Table(table) if nested.is_none() => nested = Some(table.as_ref()),
            _ => return None,
        }
    }
    if right.children.is_empty() {
        right = right.add_paragraph(vertical_table_lanes::gap(1));
    } else {
        let (_, below) = native_table_text::paragraphs_around_nested_table(source?, child, false)?;
        if !below.is_empty() {
            return None;
        }
    }
    let nested = transpose_rectangular(nested?, child.docx_table.as_ref(), child_grid.to_vec(), 0)?;
    let mut left = TableCell::new().width(child_width, WidthType::Dxa);
    if inset > 0 {
        left = left.add_paragraph(vertical_table_lanes::gap(u32::try_from(inset).ok()?));
    }
    left = left
        .add_table(nested)
        .add_paragraph(vertical_table_lanes::gap(1));
    let row = TableRow::new(vec![left, right])
        .row_height(row_height as f32)
        .height_rule(HeightRule::Exact)
        .cant_split();
    let lanes = Table::without_borders(vec![row])
        .set_borders(TableBorders::new().clear_all())
        .layout(TableLayoutType::Fixed)
        .margins(TableCellMargins::new().margin(0, 0, 0, 0))
        .width(width, WidthType::Dxa)
        .set_grid(vec![child_width, right_width]);
    // 外枠は section の横書きを継承する。セルに lr を明記すると Writer の PDF 出力が失敗する。
    let mut cell = cell.clone();
    cell.children.clear();
    Some(
        cell.add_table(lanes)
            .add_paragraph(vertical_table_lanes::gap(1)),
    )
}
