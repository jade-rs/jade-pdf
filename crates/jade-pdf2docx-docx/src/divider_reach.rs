//! 全幅の表の下を左右に分ける縦罫線が、分ける高さより上へ伸びるときの扱い。
//!
//! 官報の横長のページでは、二つの欄に流した表を一度だけ描いて clip で切るので、下の部分の
//! 区切りの縦罫線が、表の脇の空白へ見えないまま上へ伸びていることがある（官報 0324）。
//! 上へ伸びた部分が上の部分の中身を左右に分けていなければ、下の部分だけの区切りとみなせる。

use super::*;

/// 分ける高さ `cut` から罫線の上端 `top` までの、x = `edge` の上へ伸びた部分が、上の部分の
/// 行（`upper`）と表のどれもまたがず、そのすべてが片側だけにあるか（上の部分を分けていないか）。
pub(super) fn clear_above(
    page: &StructuredTextPage,
    upper: &[usize],
    positioned_tables: &[PositionedTable],
    range: Option<BandRange>,
    edge: f32,
    cut: f32,
    top: f32,
) -> bool {
    let lines = upper.iter().map(|&index| {
        let line = &page.lines[index];
        let size = structured_line_max_font_size(line);
        (line.left_x, line.right_x, line.top_y - size, line.top_y)
    });
    let tables = positioned_tables
        .iter()
        .filter(|table| table.page == page.page)
        .map(|table| normalized_bounds(table.bounds))
        .filter(|bounds| range.is_none_or(|range| range.holds_table(bounds)))
        .map(|bounds| (bounds.x0, bounds.x1, bounds.y0, bounds.y1));
    let (mut left, mut right) = (false, false);
    for (x0, x1, y0, y1) in lines.chain(tables) {
        if y1 <= cut || y0 >= top {
            continue;
        }
        if x1 <= edge + SIDE_SLACK_PT {
            left = true;
        } else if x0 >= edge - SIDE_SLACK_PT {
            right = true;
        } else {
            return false;
        }
    }
    !(left && right)
}

/// 罫線の片側にあるとみなす、行や表の端の罫線からのはみ出しの上限（pt）。
const SIDE_SLACK_PT: f32 = 1.0;
