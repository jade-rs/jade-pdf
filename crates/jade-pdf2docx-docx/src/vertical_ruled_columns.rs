//! 原本の段間罫線が区切る末尾の本文と表を、同じ送り範囲に置く。
use super::*;

/// 全幅の表に続く段間罫線が、末尾の二段を区切る場合の配置。
pub(super) fn plan(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
    origin: f32,
) -> Option<Plan> {
    let rules = page_rules.rules(page.page_number);
    blocks.iter().enumerate().rev().find_map(|(index, block)| {
        let StructuredBlock::Table { table, .. } = block else {
            return None;
        };
        let tail = &blocks[index + 1..];
        let Some(StructuredBlock::Paragraph { .. }) = tail.first() else {
            return None;
        };
        let previous = normalized_bounds(positioned_table_layout_bounds(table));
        let top = previous.y0;
        let bottom = tail
            .iter()
            .map(StructuredBlock::bottom_y)
            .fold(top, f32::min);
        if previous.x1 - previous.x0 < page.width * 0.75 || top - bottom < 40.0 {
            return None;
        }

        rules.iter().find_map(|rule| {
            let line = normalized_bounds(rule.bounds);
            if rule.dashed
                || line.x1 - line.x0 > 0.25
                || line.x0 <= previous.x0
                || line.x0 >= previous.x1
                || (line.y0 - bottom).abs() > 2.0
                || line.y1 > top + 0.5
                || line.y1 < top - 4.0
            {
                return None;
            }
            columns(
                tail,
                [origin, line.x0, page.width],
                top,
                rules,
                rule.stroke_width,
            )
            .map(|table| Plan {
                first: index + 1,
                before: 0,
                table,
            })
        })
    })
}

/// 段間罫線をまたがない本文行と上段の表を、それぞれのセルで組む。
fn columns(
    blocks: &[StructuredBlock],
    [origin, divider, page_width]: [f32; 3],
    top: f32,
    rules: &[&ParsedGraphicElement],
    stroke_width: f32,
) -> Option<Table> {
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    let mut end_table = None;
    for block in blocks {
        if block.top_y() > top {
            return None;
        }
        match block {
            StructuredBlock::Paragraph {
                line, tabs: None, ..
            } => {
                let font = structured_line_max_font_size(line);
                if line.left_x >= origin
                    && line.right_x + 0.25 * font <= divider
                    && end_table.is_none()
                {
                    upper.push(line);
                } else if line.left_x >= divider && line.right_x + font <= page_width {
                    lower.push(line);
                } else {
                    return None;
                }
            }
            StructuredBlock::Table { table, .. } if end_table.is_none() => {
                let bounds = normalized_bounds(positioned_table_layout_bounds(table));
                if bounds.x0 < origin
                    || bounds.x1 >= divider
                    || !table.nested_tables.is_empty()
                    || table.vertical_notice.is_some()
                    || !vertical_table_pairs::has_source_ends(rules, bounds)
                {
                    return None;
                }
                vertical_table_pairs::source_width(table, bounds)?;
                table.table.validate().ok()?;
                end_table = Some((table, bounds));
            }
            _ => return None,
        }
    }
    let (table, bounds) = end_table?;
    if upper.len() < 2 || lower.len() < 2 {
        return None;
    }
    let right = lower
        .iter()
        .map(|line| line.right_x + structured_line_max_font_size(line))
        .fold(divider, f32::max);
    let widths = [
        pdf_points_to_twips(divider - origin)?,
        pdf_points_to_twips(right - divider)?,
    ];
    if widths.contains(&0) {
        return None;
    }

    let [upper_width, lower_width] = widths;
    let border = TableCellBorder::new(TableCellBorderPosition::Right)
        .size(table_border_size_for_pdf_rule(stroke_width));
    let upper_cell = TableCell::new()
        .width(upper_width, WidthType::Dxa)
        .set_borders(TableCellBorders::with_empty().set(border));
    let (mut upper_cell, bottom) = prose(upper_cell, &upper, origin, top)?;
    if bottom < bounds.y1 {
        return None;
    }
    if let Some(before) = pdf_vertical_blank_gap_between_y(bottom, bounds.y1)
        && before > 0
    {
        upper_cell = upper_cell.add_paragraph(gap(before));
    }
    let upper_cell = with_table(upper_cell, table, origin);
    let lower_cell = tabbed_prose(
        TableCell::new().width(lower_width, WidthType::Dxa),
        lower,
        divider,
        top,
    )?;
    Some(vertical_table_pairs::without_borders(
        vec![upper_cell, lower_cell],
        widths.to_vec(),
        0,
    ))
}

/// 同じ高さの断片を、その段の原点からのタブで一行に置く。
fn tabbed_prose(
    mut cell: TableCell,
    lines: Vec<&StructuredTextLine>,
    origin: f32,
    mut bottom: f32,
) -> Option<TableCell> {
    let mut lines = lines.into_iter().peekable();
    while let Some(line) = lines.next() {
        if line.top_y > bottom {
            return None;
        }
        let size = structured_line_max_font_size(line);
        let before = pdf_vertical_blank_gap_between_y(bottom, line.top_y).unwrap_or(0);
        let spacing = native_line_pitch::spacing(size, before, 0)?;
        let mut line = line.clone();
        line.alignment = ParagraphAlignment::Left;
        let mut paragraph =
            position_structured_paragraph(structured_line_runs(&line), &line, origin, None, None);
        let mut seen_right = line.right_x;
        while let Some(fragment) = lines.next_if(|next| (line.top_y - next.top_y).abs() <= 0.05) {
            if fragment.left_x < seen_right + size
                || structured_line_max_font_size(fragment) != size
            {
                return None;
            }
            let stop = pdf_points_to_twips(fragment.left_x - origin)?;
            paragraph = source_cell_tab_stops::add_tab(paragraph, stop, TabValueType::Left);
            paragraph
                .children
                .extend(structured_line_runs(fragment).children);
            seen_right = fragment.right_x;
        }
        cell = cell.add_paragraph(paragraph.line_spacing(spacing));
        bottom = line.top_y - size;
    }
    Some(cell)
}
