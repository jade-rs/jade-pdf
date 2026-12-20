//! 子表の親行に、編集で拡張できる原本由来の最小高を設定する。
use super::*;
use docx_rs::{TableCellContent, TableChild, TableRowChild};

/// 親行をページ間で分ける場合、子表の実測値を最小高として維持する。
/// 内側の行高を固定すると、改ページ位置によって子表の文字が欠ける。
pub(super) fn allow_nested_rows_to_grow(row: &mut TableRow) {
    for TableRowChild::TableCell(cell) in &mut row.cells {
        for child in &mut cell.children {
            let TableCellContent::Table(table) = child else {
                continue;
            };
            for TableChild::TableRow(row) in &mut table.rows {
                row.property = std::mem::take(&mut row.property).height_rule(HeightRule::AtLeast);
                allow_nested_rows_to_grow(row);
            }
        }
    }
}

/// 縦書きのページの表か（子表のセルも見る）。縦書きのページの表は原本の 1 ページに収まるので、
/// 親行がページで分かれても子表の行を伸ばす必要が無い。
pub(super) fn on_vertical_page(table: &PositionedTable) -> bool {
    table
        .native_cells
        .iter()
        .flatten()
        .flatten()
        .any(|cell| cell.on_vertical_page)
        || table.nested_tables.iter().any(on_vertical_page)
}

/// 原本の行境界から、Wordの行boxとは別に描画される上下罫線の厚みを引く。
pub(super) fn minimums(
    table: &PositionedTable,
    model: &DocxTableModel,
    is_page_table: bool,
) -> Option<Vec<f32>> {
    let measured = table.source_row_heights_twips.as_ref()?;
    if measured.len() != model.rows.len() {
        return None;
    }
    let mut boundaries = vec![0; measured.len() + 1];
    for (index, row) in model.rows.iter().enumerate() {
        for border in row.iter().filter_map(|cell| cell.borders) {
            if border.top {
                let width = border.source_side_sizes[0].unwrap_or(border.size_eighths_pt);
                boundaries[index] = boundaries[index].max(width);
            }
            if border.bottom {
                let width = border.source_side_sizes[2].unwrap_or(border.size_eighths_pt);
                boundaries[index + 1] = boundaries[index + 1].max(width);
            }
        }
    }
    // 原本がページ端で切っていた罫線もWordは描画するため、その外側の容量を予約する。
    let edge_allowance = if is_page_table {
        let bottom = positioned_table_layout_bounds(table).y0.max(0.0);
        (*boundaries.last()? as f32 * 2.5 - bottom * 20.0).max(0.0)
    } else {
        0.0
    };
    Some(
        measured
            .iter()
            .zip(boundaries.windows(2))
            .enumerate()
            .map(|(row, (height, widths))| {
                // 1/8pt単位の共有罫線二辺について、各罫線の半幅を行から引く。
                let border = (widths[0] + widths[1]) as f32 * 1.25;
                let reserve = if row + 1 == measured.len() {
                    edge_allowance
                } else {
                    0.0
                };
                (height - (border + reserve).ceil()).max(1.0)
            })
            .collect(),
    )
}
