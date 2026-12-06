//! 二段で対応する比較表と、その前後の本文を原本と同じ位置へ組む。
use super::*;

/// 比較表の前後で、それぞれの段に属する本文行。
#[derive(Default)]
struct ColumnProse<'a> {
    /// 表より先に読む本文。
    before: Vec<&'a StructuredTextLine>,
    /// 表の次に読む本文。
    after: Vec<&'a StructuredTextLine>,
}

/// 原本の二つの比較表と、それぞれの前後で送り位置のそろう本文を一行の表にする。
pub(super) fn plan(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
    origin: f32,
) -> Option<Plan> {
    let mut tables = blocks.iter().enumerate().filter_map(|(index, block)| {
        if let StructuredBlock::Table { table, .. } = block {
            Some((index, table))
        } else {
            None
        }
    });
    let (first, upper_table) = tables.next()?;
    let (second, lower_table) = tables.next()?;
    if second != first + 1 || tables.next().is_some() {
        return None;
    }
    let [a, b] =
        vertical_table_pairs::source_pair(upper_table, lower_table, page, page_rules, origin)?;
    if vertical_table_pairs::source_width(upper_table, a)?
        != vertical_table_pairs::source_width(lower_table, b)?
        || upper_table.row_heights_twips.len() != lower_table.row_heights_twips.len()
        || upper_table.row_heights_twips.is_empty()
        || upper_table
            .row_heights_twips
            .iter()
            .zip(&lower_table.row_heights_twips)
            .any(|(upper, lower)| (upper - lower).abs() > 2.0)
    {
        return None;
    }
    upper_table.table.validate().ok()?;
    lower_table.table.validate().ok()?;

    let divider = f32::midpoint(a.x1, b.x0);
    let mut upper = ColumnProse::default();
    let mut lower = ColumnProse::default();
    let mut right = b.x1;
    for block in blocks[..first].iter().chain(&blocks[second + 1..]) {
        let StructuredBlock::Paragraph {
            line, tabs: None, ..
        } = block
        else {
            return None;
        };
        let font_size = structured_line_max_font_size(line);
        let (column, bounds) =
            if line.left_x >= origin && line.right_x + 0.25 * font_size <= divider {
                (&mut upper, a)
            } else if line.left_x >= divider && line.right_x + font_size <= page.width {
                right = right.max(line.right_x + font_size);
                (&mut lower, b)
            } else {
                return None;
            };
        if block.bottom_y() >= bounds.y1 {
            column.before.push(line);
        } else if block.top_y() <= bounds.y0 {
            column.after.push(line);
        } else {
            return None;
        }
    }
    if !aligned(&upper.before, &lower.before) || !aligned(&upper.after, &lower.after) {
        return None;
    }
    let widths = [
        pdf_points_to_twips(divider - origin)?,
        pdf_points_to_twips(right - divider)?,
    ];
    let top = upper.before[0].top_y.max(lower.before[0].top_y);
    let cells = vec![
        with_comparison(upper, upper_table, a, widths[0], origin, top)?,
        with_comparison(lower, lower_table, b, widths[1], divider, top)?,
    ];
    Some(Plan {
        first: 0,
        before: 0,
        table: vertical_table_pairs::without_borders(cells, widths.to_vec(), 0),
    })
}

/// 二段とも複数の行があり、短い段の三分の二以上の行で送り位置が対応するか確認する。
fn aligned(upper: &[&StructuredTextLine], lower: &[&StructuredTextLine]) -> bool {
    let required = upper.len().min(lower.len()).saturating_mul(2).div_ceil(3);
    let required = required.max(2);
    let mut lower = lower.iter().peekable();
    let mut matches = 0;
    for upper in upper {
        while lower
            .next_if(|line| line.top_y > upper.top_y + 0.5)
            .is_some()
        {}
        if lower
            .next_if(|line| (line.top_y - upper.top_y).abs() <= 0.5)
            .is_some()
        {
            matches += 1;
            if matches == required {
                return true;
            }
        }
    }
    false
}

/// 一段分の本文と表を、原本行間と同じ送り幅でつなぐ。
fn with_comparison(
    column: ColumnProse<'_>,
    table: &PositionedTable,
    bounds: ParsedBounds,
    width: usize,
    origin: f32,
    top: f32,
) -> Option<TableCell> {
    let cell = TableCell::new().width(width, WidthType::Dxa);
    let (mut cell, bottom) = prose(cell, &column.before, origin, top)?;
    if let Some(before) = pdf_vertical_blank_gap_between_y(bottom, bounds.y1)
        && before > 0
    {
        cell = cell.add_paragraph(gap(before));
    }
    let cell = cell.add_table(docx_table_from_structured_table(
        table,
        origin,
        TablePlacement::Inline,
    ));
    prose(cell, &column.after, origin, bounds.y0).map(|(cell, _)| cell)
}
