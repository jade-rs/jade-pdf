//! 子表の親行に、編集で拡張できる原本由来の最小高を設定する。
use super::*;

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
