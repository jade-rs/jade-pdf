//! 確認済みvector gridでは、raster bboxの薄罫線余白を原本行間へ重ねない。
use super::*;

/// 原本軸と全セルの文字容量を確認し、端数座標が確定した結合セルにも原本行高を使う。
pub(super) fn apply(
    table: &mut PositionedTable,
    graphics: &[ParsedGraphicElement],
    xs: &[i32],
    ys: &[i32],
) {
    let fractional = table.source_rule_grid.as_ref();
    // 単一の質問枠や一方向の帯は、原本行数とWordの実際の折返し行数が一致するとは限らない。
    if table.table.row_count() < 2
        || table.table.col_count().is_none_or(|cols| cols < 2)
        || !source_grid_selection::verified(table)
        || fractional.is_none()
            && table.docx_table.as_ref().is_some_and(|model| {
                model.rows.iter().flatten().any(|cell| {
                    cell.grid_span != 1
                        || cell.vertical_merge.is_some()
                        || cell
                            .borders
                            .is_none_or(|b| !(b.top && b.left && b.bottom && b.right))
                })
            })
    {
        return;
    }
    let fallback;
    let grid = if let Some(grid) = fractional {
        grid
    } else {
        let Some(grid) = fractional_table_rules::physical_grid(graphics, xs, ys, Some(table.page))
        else {
            return;
        };
        fallback = grid;
        &fallback
    };
    let Some(heights) = grid.heights(0.) else {
        return;
    };
    // 上下のWord罫線の半幅ずつを予約し、center間隔の全高を文字の内側容量にしない。
    let border_twips = table_border_size_for_pdf_rule(table.stroke_width) as f32 * 2.5;
    if heights.len() != table.native_cells.len() || heights == table.row_heights_twips {
        return;
    }
    let fits = if let Some(model) = table.docx_table.as_ref().filter(|_| fractional.is_some()) {
        model_cells_fit(model, &table.native_cells, &heights, border_twips)
    } else {
        heights
            .iter()
            .zip(&table.native_cells)
            .all(|(height, row)| {
                row.iter()
                    .flatten()
                    .all(|cell| native_table_text::fits_height_twips(cell, *height - border_twips))
            })
    };
    if fits {
        let previous = std::mem::replace(&mut table.row_heights_twips, heights);
        table.legacy_source_grid_row_heights.get_or_insert(previous);
    }
}

/// 出力モデルの物理行を足し合わせ、結合開始セルも新しい行高と罫線内に収まるかを確認する。
pub(super) fn model_cells_fit(
    model: &DocxTableModel,
    native_cells: &[Vec<Option<native_table_text::Cell>>],
    heights: &[f32],
    border_twips: f32,
) -> bool {
    model
        .rows
        .iter()
        .zip(native_cells)
        .enumerate()
        .all(|(index, (row, cells))| {
            let mut column = 0;
            row.iter().zip(cells).all(|(cell, native)| {
                let start = column;
                column += cell.grid_span.max(1);
                let Some(native) = native else { return true };
                let span = if cell.vertical_merge == Some(DocxVerticalMerge::Restart) {
                    vertical_merge_row_span(model, index, start, model.rows.len())
                } else {
                    1
                };
                heights.get(index..index + span).is_some_and(|span| {
                    let height = span.iter().copied().sum::<f32>();
                    native_table_text::fits_height_twips(native, height - border_twips)
                })
            })
        })
}

/// 子表の容量は文字行の証明に含まれないため、親だけ精密化前の高さへ戻す。
pub(super) fn finish_nested(tables: &mut [PositionedTable]) {
    for table in tables {
        finish_nested(&mut table.nested_tables);
        if let Some(previous) = table.legacy_source_grid_row_heights.take() {
            if !table.nested_tables.is_empty() {
                table.row_heights_twips = previous;
            }
        }
    }
}
