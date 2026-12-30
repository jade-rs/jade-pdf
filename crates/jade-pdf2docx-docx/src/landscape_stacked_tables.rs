//! 横長の用紙で、上下に離れた罫線表を原本の位置へ戻す。
use super::*;
use landscape_positioned_page::{Plan, inside_page, positioned_table_at, quarter_turn_page};

/// 原本の罫線と、整数に投影した推定表の差を許す範囲（pt）。
const RULE_TOLERANCE: f32 = 1.;

/// 背景が一枚の用紙で、表の占有位置と本文の非交差を確認して配置する。
pub(super) fn plan<'a>(
    parsed: &'a ParsedDocument,
    text: &StructuredTextPage,
    tables: &[PositionedTable],
    page_rules: &table_rule_topology::PageRules<'_>,
) -> Option<Plan<'a>> {
    let page = quarter_turn_page(parsed, text.page)?;
    let mut tables: Vec<_> = tables
        .iter()
        .filter(|table| table.page == text.page)
        .collect();
    if tables.len() < 2 {
        return None;
    }
    let background = landscape_positioned_page::single_background(parsed, page)?;
    let (width, height) = parsed_page_display_size_points(page);
    let rules = page_rules.rules(text.page);
    tables.sort_by(|a, b| b.bounds.y1.total_cmp(&a.bounds.y1));
    let boxes: Vec<_> = tables
        .iter()
        .map(|table| {
            let source = positioned_table_layout_bounds(table);
            if !inside_page(source, width, height) || !has_source_corner(rules, source) {
                return None;
            }
            let occupied = occupied_bounds(table, source)?;
            inside_page(occupied, width, height).then_some(occupied)
        })
        .collect::<Option<_>>()?;
    if !is_stack(&boxes) {
        return None;
    }
    let mut paragraphs = landscape_positioned_page::paragraphs(
        &text.lines,
        width,
        height,
        &numeric_row_tabs::rule_edges(parsed, text.page),
        |line| {
            boxes
                .iter()
                .any(|&table| source_image_rows::overlap(line, table))
        },
    )?;
    paragraphs.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    let tables = tables
        .into_iter()
        .zip(boxes)
        .map(|(table, bounds)| {
            Some((
                bounds.y1,
                positioned_table_at(table, bounds.x0, height - bounds.y1)?,
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Plan {
        page,
        images: vec![background],
        paragraphs,
        tables,
    })
}

/// 配置後の列幅と固定行高を含めて、表が占有する矩形を求める。
fn occupied_bounds(table: &PositionedTable, source: ParsedBounds) -> Option<ParsedBounds> {
    if table.row_heights_are_minimums
        || table.vertical_notice.is_some()
        || !table.nested_tables.is_empty()
        || table.column_widths_twips.is_empty()
        || table.table.validate().is_err()
    {
        return None;
    }
    let row_count = table
        .docx_table
        .as_ref()
        .map_or(table.table.rows.len(), |model| model.rows.len());
    if row_count < 2 {
        return None;
    }
    let default_height = positioned_table_row_height_twips(table)?;
    let height = (0..row_count).try_fold(0., |height, index| {
        let row = table
            .row_heights_twips
            .get(index)
            .copied()
            .unwrap_or(default_height);
        (row.is_finite() && row > 0.).then_some(height + row)
    })? / 20.;
    let width = table
        .column_widths_twips
        .iter()
        .map(|&value| value as f32)
        .sum::<f32>()
        / 20.;
    Some(ParsedBounds {
        x1: source.x1.max(source.x0 + width),
        y0: source.y0.min(source.y1 - height),
        ..source
    })
}

/// 上から順に、横位置が重なる表同士が縦方向では互いに離れているかを確認する。
fn is_stack(boxes: &[ParsedBounds]) -> bool {
    boxes.windows(2).all(|pair| {
        let (upper, lower) = (pair[0], pair[1]);
        upper.y0 > lower.y1 && upper.x0.max(lower.x0) < upper.x1.min(lower.x1)
    })
}

/// 一方の外側縦罫と、そこまで届く原本の端の横罫を確認する。
fn has_source_corner(rules: &[&ParsedGraphicElement], bounds: ParsedBounds) -> bool {
    let mut left_rail = false;
    let mut right_rail = false;
    let mut left_end = false;
    let mut right_end = false;
    for rule in rules
        .iter()
        .filter(|rule| !rule.dashed && rule.stroke_width.is_finite() && rule.stroke_width > 0.)
    {
        let line = normalized_bounds(rule.bounds);
        if is_vertical_line(&line)
            && line.y0 <= bounds.y0 + RULE_TOLERANCE
            && line.y1 >= bounds.y1 - RULE_TOLERANCE
        {
            left_rail |= (line.x0 - bounds.x0).abs() <= RULE_TOLERANCE;
            right_rail |= (line.x0 - bounds.x1).abs() <= RULE_TOLERANCE;
        }
        if is_horizontal_line(&line)
            && ((line.y0 - bounds.y0).abs() <= RULE_TOLERANCE
                || (line.y0 - bounds.y1).abs() <= RULE_TOLERANCE)
            && line.x0 <= bounds.x0 + RULE_TOLERANCE
            && line.x1 >= bounds.x1 - RULE_TOLERANCE
        {
            left_end |= (line.x0 - bounds.x0).abs() <= RULE_TOLERANCE;
            right_end |= (line.x1 - bounds.x1).abs() <= RULE_TOLERANCE;
        }
    }
    (left_rail && left_end) || (right_rail && right_end)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 外罫とつながる端の罫線を要求し、同じ罫線の隣にある別の表とは区別する。
    #[test]
    fn requires_a_connected_source_corner() {
        let bounds = ParsedBounds {
            x0: 50.,
            y0: 60.,
            x1: 250.,
            y1: 160.,
        };
        let rail = ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 249.5,
                x1: 249.5,
                ..bounds
            },
            stroke_width: 0.25,
            dashed: false,
        };
        let mut end = ParsedGraphicElement {
            bounds: ParsedBounds {
                x0: 30.,
                y0: 159.5,
                x1: 249.5,
                y1: 159.5,
            },
            ..rail.clone()
        };
        assert!(has_source_corner(&[&rail, &end], bounds));
        end.bounds.x1 = 275.;
        assert!(!has_source_corner(&[&rail, &end], bounds));
        end.bounds.x1 = 249.5;
        end.dashed = true;
        assert!(!has_source_corner(&[&rail, &end], bounds));
    }

    /// 行高・列幅を反映した表が重なったり、横に並んだりする場合は除く。
    #[test]
    fn requires_vertical_clearance_and_overlapping_columns() {
        let upper = ParsedBounds {
            x0: 50.,
            y0: 200.,
            x1: 250.,
            y1: 300.,
        };
        let lower = ParsedBounds {
            x0: 70.,
            y0: 40.,
            x1: 210.,
            y1: 160.,
        };
        assert!(is_stack(&[upper, lower]));
        assert!(!is_stack(&[upper, ParsedBounds { y1: 205., ..lower }]));
        assert!(!is_stack(&[
            upper,
            ParsedBounds {
                x0: 260.,
                x1: 390.,
                ..lower
            }
        ]));
    }
}
