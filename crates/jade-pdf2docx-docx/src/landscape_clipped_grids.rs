//! 用紙の外まで続く縦罫線で伸びた行を補正し、左右の数値表を並べる。
use super::*;
use docx_rs::TableChild;
use landscape_positioned_page::{Plan, inside_page, positioned_table_at};

/// 整数に投影された表と、小数点の原本罫線との差を許す範囲（pt）。
const RULE_SLACK: f32 = 1.;

/// 片側の表が用紙端まで続く場合に、隣の表と区切り線から本来の上端を確認する。
pub(super) fn plan<'a>(
    source: &'a ParsedDocument,
    text: &StructuredTextPage,
    tables: &[PositionedTable],
    page_rules: &table_rule_topology::PageRules<'_>,
) -> Option<Plan<'a>> {
    let page = landscape_positioned_page::quarter_turn_page(source, text.page)?;
    let (width, height) = parsed_page_display_size_points(page);
    let mut on_page = tables.iter().filter(|table| table.page == text.page);
    let (first, second) = (on_page.next()?, on_page.next()?);
    if on_page.next().is_some() {
        return None;
    }
    let (left, right) = if first.bounds.x0 <= second.bounds.x0 {
        (first, second)
    } else {
        (second, first)
    };
    if left.bounds.x1 >= right.bounds.x0
        || [left, right]
            .iter()
            .any(|table| !inside_page(table.bounds, width, height) || !numeric_grid(table))
    {
        return None;
    }
    let rules = page_rules.rules(text.page);
    // 表の範囲は紙面の枠までに直してあることがあるので、原本の縦罫線で用紙の端まで続くかを見る。
    let clipped = |table: &PositionedTable| {
        rules.iter().filter_map(|rule| solid_rule(rule)).any(|b| {
            b.x0 == b.x1
                && b.x0 >= table.bounds.x0 - RULE_SLACK
                && b.x0 <= table.bounds.x1 + RULE_SLACK
                && b.y0 < table.bounds.y1
                && height - b.y1 <= RULE_SLACK
        })
    };
    let (edge, neighbor) = match (clipped(left), clipped(right)) {
        (true, false) => (left, right),
        (false, true) => (right, left),
        _ => return None,
    };
    let images = source
        .image_elements
        .iter()
        .enumerate()
        .filter(|(_, image)| image.page == text.page)
        .map(|(i, image)| image_anchor::matches_rotated_background(image, page).then_some(i))
        .collect::<Option<Vec<_>>>()?;
    if images.len() != 1 {
        return None;
    }
    let divider = divider_top(rules, left.bounds, right.bounds, neighbor.bounds.y1)?;
    let first_row = *edge.row_heights_twips.first()? / 20.;
    let row_rule = first_row_rule(rules, edge.bounds, edge.bounds.y1 - first_row)?;
    let new_height = divider - row_rule;
    if new_height <= 0. || prevents_clipping(source, edge, height, divider, row_rule).is_none() {
        return None;
    }
    let new_height_twips = native_line_pitch::height_twips(new_height)? as f32;
    let edge_bounds = ParsedBounds {
        y1: divider,
        ..edge.bounds
    };
    let mut paragraphs = landscape_positioned_page::paragraphs(
        &text.lines,
        width,
        height,
        &numeric_row_tabs::vertical_edges(rules.iter().copied()),
        |bounds| {
            source_image_rows::overlap(bounds, edge_bounds)
                || source_image_rows::overlap(bounds, neighbor.bounds)
        },
    )?;
    paragraphs.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    let mut tables = Vec::new();
    for table in [left, right] {
        let b = table.bounds;
        let x = left_rail(rules, b)?;
        let mut output = positioned_table_at(table, x, height - divider)?;
        if table.bounds == edge.bounds {
            let TableChild::TableRow(row) = output.rows.first_mut()?;
            row.property = std::mem::take(&mut row.property).row_height(new_height_twips);
        }
        tables.push((divider, output));
    }
    Some(Plan {
        page,
        images,
        paragraphs,
        tables,
    })
}

/// 周囲の記事表と区別し、数値が主で個別の行高を持つ格子だけを候補にする。
fn numeric_grid(table: &PositionedTable) -> bool {
    let rows = &table.table.rows;
    if rows.len() < 5
        || table.column_widths_twips.len() < 4
        || table.row_heights_twips.len() != rows.len()
        || table.row_heights_are_minimums
        || !table.nested_tables.is_empty()
        || table.vertical_notice.is_some()
        || table.table.validate().is_err()
    {
        return false;
    }
    let values = rows.iter().flatten().filter(|cell| !cell.trim().is_empty());
    let all = values.clone().count();
    let numeric = values
        .filter(|cell| cell.trim().parse::<f64>().is_ok_and(f64::is_finite))
        .count();
    all != 0 && numeric >= all - all / 4
}

/// 用紙端ではなく、隣の表の上端と一致する欄間の実線を使う。
fn divider_top(
    rules: &[&ParsedGraphicElement],
    left: ParsedBounds,
    right: ParsedBounds,
    top: f32,
) -> Option<f32> {
    coordinate(rules.iter().filter_map(|rule| {
        let b = solid_rule(rule)?;
        (b.x0 == b.x1
            && b.x0 > left.x1 + RULE_SLACK
            && b.x0 < right.x0 - RULE_SLACK
            && b.y0 <= left.y0.min(right.y0) + RULE_SLACK
            && (b.y1 - top).abs() <= RULE_SLACK)
            .then_some(b.y1)
    }))
}

/// 丸めた行高の第一境界を、同じ高さにある実際の横罫線へ戻す。
fn first_row_rule(
    rules: &[&ParsedGraphicElement],
    table: ParsedBounds,
    expected: f32,
) -> Option<f32> {
    coordinate(rules.iter().filter_map(|rule| {
        let b = solid_rule(rule)?;
        (b.y0 == b.y1
            && (b.y0 - expected).abs() <= RULE_SLACK
            && b.x0 >= table.x0 - RULE_SLACK
            && (b.x1 - table.x1).abs() <= RULE_SLACK
            && b.x1 - b.x0 >= 0.85 * (table.x1 - table.x0))
            .then_some(b.y0)
    }))
}

/// 表の左端を、整数化する前の原本縦罫線に照合する。
fn left_rail(rules: &[&ParsedGraphicElement], table: ParsedBounds) -> Option<f32> {
    coordinate(rules.iter().filter_map(|rule| {
        let b = solid_rule(rule)?;
        (b.x0 == b.x1
            && (b.x0 - table.x0).abs() <= RULE_SLACK
            && b.y0 < table.y1
            && b.y1 > table.y0)
            .then_some(b.x0)
    }))
}

/// 一番上の行にある原本文字が切り直した範囲に収まると確認する。
fn prevents_clipping(
    source: &ParsedDocument,
    table: &PositionedTable,
    page_height: f32,
    top: f32,
    bottom: f32,
) -> Option<()> {
    let b = table.bounds;
    let mut found = false;
    for text in source
        .text_elements
        .iter()
        .filter(|text| text.page == table.page && !text.text.trim().is_empty())
    {
        let t = normalized_bounds(text.bounds);
        let center_x = f32::midpoint(t.x0, t.x1);
        if center_x < b.x0 || center_x > b.x1 || t.y1 > page_height || t.y1 <= bottom {
            continue;
        }
        if t.y1 > top || t.y0 < bottom {
            return None;
        }
        found = true;
    }
    found.then_some(())
}

/// 罫線候補に使う、幅のある有限の実線区間。
fn solid_rule(rule: &ParsedGraphicElement) -> Option<ParsedBounds> {
    let b = normalized_bounds(rule.bounds);
    (!rule.dashed
        && rule.stroke_width.is_finite()
        && rule.stroke_width > 0.
        && [b.x0, b.y0, b.x1, b.y1].into_iter().all(f32::is_finite))
    .then_some(b)
}

/// 分割線が同じ座標を指したときだけ、その原本座標を確定する。
fn coordinate(mut positions: impl Iterator<Item = f32>) -> Option<f32> {
    let first = positions.next()?;
    positions
        .all(|position| (position - first).abs() <= 0.1)
        .then_some(first)
}
