//! 横長の対照表の隣に二段の本文がある紙面を原本の位置へ戻す。
use super::*;
use docx_rs::{TableChild, TableRowChild};
use landscape_positioned_page::{Plan, inside_page, line_bounds, positioned_table_at};

/// 丸められた表の座標と原本の罫線を比較する許容差（pt）。
const RULE_TOLERANCE: f32 = 1.0;

/// 画像だけの背景と、本文二段を分ける二本の実罫を確認した用紙。
struct Layout<'a> {
    /// 表示時の用紙。
    page: &'a ParsedPage,
    /// 背景画像の位置。
    background: usize,
    /// 対照表と本文二段を区切る横位置。
    dividers: [f32; 2],
    /// 回転後の用紙幅と高さ。
    size: (f32, f32),
}

/// 通常は除外される一列表でも、同じ高さと幅の対照相手なら保持する。
pub(super) fn recover_pair<'a>(
    parsed: &ParsedDocument,
    page: usize,
    candidates: &'a [PositionedTable],
    rules: &[ParsedGraphicElement],
    page_rules: &table_rule_topology::PageRules<'_>,
) -> Option<[&'a PositionedTable; 2]> {
    let mut supported = candidates
        .iter()
        .filter(|table| positioned_table_is_supported_graphic_table(table));
    let left = supported.next()?;
    if supported.next().is_some() || left.column_widths_twips.len() < 2 {
        return None;
    }
    let mut narrow = candidates.iter().filter(|table| {
        table.column_widths_twips.len() == 1
            && table.table.row_count() >= 3
            && table.bounds.x0 > left.bounds.x1
            && !positioned_table_is_supported_graphic_table(table)
    });
    let right = narrow.next()?;
    if narrow.next().is_some() {
        return None;
    }
    let layout = source_layout(parsed, page, rules)?;
    let pair = [left, right];
    (verified_pair(pair, &layout, rules) && final_rows(right, page_rules.rules(page)).is_some())
        .then_some(pair)
}

/// 対照表と残りの本文を別ページへ押し出さず、元の座標で組む。
pub(super) fn plan<'a>(
    parsed: &'a ParsedDocument,
    text: &StructuredTextPage,
    tables: &[PositionedTable],
    page_rules: &table_rule_topology::PageRules<'_>,
) -> Option<Plan<'a>> {
    landscape_positioned_page::quarter_turn_page(parsed, text.page)?;
    let mut tables = tables.iter().filter(|table| table.page == text.page);
    let (first, second) = (tables.next()?, tables.next()?);
    if tables.next().is_some() {
        return None;
    }
    let (left, right) = if first.bounds.x0 < second.bounds.x0 {
        (first, second)
    } else {
        (second, first)
    };
    let rules = table_rule_topology::page(parsed, text.page);
    let layout = source_layout(parsed, text.page, &rules)?;
    if !verified_pair([left, right], &layout, &rules) {
        return None;
    }
    let (width, height) = layout.size;
    let [middle, right_divider] = layout.dividers;
    let mut prose = [0; 2];
    for line in text.lines.iter().filter(|line| line.top_y <= height) {
        let b = line_bounds(line);
        if [middle, right_divider]
            .iter()
            .any(|&x| b.x0 < x - RULE_TOLERANCE && b.x1 > x + RULE_TOLERANCE)
        {
            return None;
        }
        if b.x0 >= right_divider - RULE_TOLERANCE {
            prose[1] += 1;
        } else if b.x0 >= middle - RULE_TOLERANCE {
            prose[0] += 1;
        }
    }
    if prose.iter().any(|&count| count < 2) {
        return None;
    }
    let paragraphs = landscape_positioned_page::paragraphs(
        &text.lines,
        width,
        height,
        &numeric_row_tabs::rule_edges(parsed, text.page),
        |b| {
            [left, right].iter().any(|table| {
                let frame = table.bounds;
                b.x0 < frame.x1 - RULE_TOLERANCE
                    && b.x1 > frame.x0 + RULE_TOLERANCE
                    && b.y0 < frame.y1 - RULE_TOLERANCE
                    && b.y1 > frame.y0 + RULE_TOLERANCE
            })
        },
    )?;
    let left_table = positioned_table_at(left, left.bounds.x0, height - left.bounds.y1)?;
    let right_table = positioned_table_at(right, right.bounds.x0, height - right.bounds.y1)?;
    Some(Plan {
        page: layout.page,
        images: vec![layout.background],
        paragraphs,
        tables: vec![
            (left.bounds.y1, left_table),
            (
                right.bounds.y1,
                join_final_rows(right, right_table, page_rules.rules(text.page))?,
            ),
        ],
    })
}

/// ページ背景と、用紙余白から離れた原本の長い実罫を検査する。
fn source_layout<'a>(
    parsed: &'a ParsedDocument,
    page: usize,
    rules: &[ParsedGraphicElement],
) -> Option<Layout<'a>> {
    let page = landscape_positioned_page::quarter_turn_page(parsed, page)?;
    let size = parsed_page_display_size_points(page);
    let (width, height) = size;
    let mut images = parsed
        .image_elements
        .iter()
        .enumerate()
        .filter(|(_, image)| image.page == page.page_number);
    let (background, image) = images.next()?;
    if images.next().is_some() || !image_anchor::matches_rotated_background(image, page) {
        return None;
    }
    let mut dividers = rules
        .iter()
        .filter_map(|rule| {
            let b = normalized_bounds(rule.bounds);
            (!rule.dashed
                && rule.stroke_width.is_finite()
                && rule.stroke_width > 0.
                && is_vertical_line(&b)
                && (width * 0.375..=width * 0.875).contains(&b.x0)
                && b.y0 >= 0.
                && b.y1 <= height
                && b.y0 <= height * 0.15
                && b.y1 >= height * 0.85)
                .then_some(b.x0)
        })
        .collect::<Vec<_>>();
    dividers.sort_by(f32::total_cmp);
    dividers.dedup_by(|a, b| (*a - *b).abs() <= 0.1);
    let [middle, right] = dividers.as_slice() else {
        return None;
    };
    Some(Layout {
        page,
        background,
        dividers: [*middle, *right],
        size,
    })
}

/// 左右の表が同じ罫線の高さを使い、実罫で互いに分かれることを確認する。
fn verified_pair(
    [left, right]: [&PositionedTable; 2],
    layout: &Layout<'_>,
    rules: &[ParsedGraphicElement],
) -> bool {
    let a = left.bounds;
    let b = right.bounds;
    let (width, height) = layout.size;
    inside_page(a, width, height)
        && inside_page(b, width, height)
        && b.x1 < layout.dividers[0] - RULE_TOLERANCE
        && (a.y1 - b.y1).abs() <= RULE_TOLERANCE
        && (a.y0 - b.y0).abs() <= RULE_TOLERANCE
        && ((a.x1 - a.x0) - (b.x1 - b.x0)).abs() <= 3. * RULE_TOLERANCE
        && left.column_widths_twips.len() >= 2
        && right.column_widths_twips.len() == 1
        && left.table.validate().is_ok()
        && right.table.validate().is_ok()
        && left.nested_tables.is_empty()
        && right.nested_tables.is_empty()
        && adjacent_source_tables::has_column_rule(left, right, rules)
        && adjacent_source_tables::framed(right, rules)
}

/// 表の横罫がない末尾二行に限り、結合後の高さとセルの罫線を求める。
fn final_rows(
    table: &PositionedTable,
    rules: &[&ParsedGraphicElement],
) -> Option<(f32, DocxCellBorders)> {
    if table.row_heights_are_minimums || !table.source_cell_runs.is_empty() {
        return None;
    }
    let rows = &table.docx_table.as_ref()?.rows;
    let [_, middle @ .., first, last] = rows.as_slice() else {
        return None;
    };
    if table.row_heights_twips.len() != middle.len() + 3 {
        return None;
    }
    let [head] = first.as_slice() else {
        return None;
    };
    let [tail] = last.as_slice() else {
        return None;
    };
    if head.grid_span != 1
        || tail.grid_span != 1
        || head.vertical_merge.is_some()
        || tail.vertical_merge.is_some()
    {
        return None;
    }
    let count = table.row_heights_twips.len();
    let first_height = table.row_heights_twips[count - 2];
    let last_height = table.row_heights_twips[count - 1];
    let height = first_height + last_height;
    let b = table.bounds;
    let boundary = b.y0 + last_height / 20.;
    if !height.is_finite()
        || first_height <= 0.
        || last_height <= 0.
        || !(b.y0..b.y1).contains(&boundary)
        || rules.iter().any(|rule| {
            let r = normalized_bounds(rule.bounds);
            let outside_frame =
                rule.dashed && r.x0 < b.x0 - RULE_TOLERANCE && r.x1 > b.x1 + RULE_TOLERANCE;
            // 外枠から両側にはみ出す破線は、表の行間を区切る罫線に含めない。
            !outside_frame
                && is_horizontal_line(&r)
                && (r.y0 - boundary).abs() <= RULE_TOLERANCE
                && r.x1.min(b.x1) - r.x0.max(b.x0) >= (b.x1 - b.x0) / 2.
        })
    {
        return None;
    }
    let (mut borders, trailing) = (head.borders?, tail.borders?);
    borders.bottom = trailing.bottom;
    borders.source_side_sizes[2] = trailing.source_side_sizes[2];
    borders.source_side_dashes[2] = trailing.source_side_dashes[2];
    borders.source_side_doubles[2] = trailing.source_side_doubles[2];
    borders.size_eighths_pt = table_border_size_for_pdf_rule(table.stroke_width);
    Some((height, borders))
}

/// 行の段落と底辺を保ち、原本の一つのセルへ戻す。
fn join_final_rows(
    table: &PositionedTable,
    mut output: Table,
    rules: &[&ParsedGraphicElement],
) -> Option<Table> {
    let (height, borders) = final_rows(table, rules)?;
    let TableChild::TableRow(mut tail) = output.rows.pop()?;
    let TableChild::TableRow(head) = output.rows.last_mut()?;
    let [TableRowChild::TableCell(before)] = head.cells.as_mut_slice() else {
        return None;
    };
    let [TableRowChild::TableCell(after)] = tail.cells.as_mut_slice() else {
        return None;
    };
    before.children.append(&mut after.children);
    before.has_numbering |= after.has_numbering;
    head.has_numbering |= tail.has_numbering;
    before.property = std::mem::take(&mut before.property).set_borders(table_cell_borders(borders));
    head.property = std::mem::take(&mut head.property).row_height(height);
    Some(output)
}
