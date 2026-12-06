//! 縦書きの表の原本罫線を用紙の座標へ戻し、編集可能なセルとして固定する。
use super::*;
use docx_rs::{BuildXML, CellMargins, TableChild, TableRowChild, TextDirectionType};

/// この経路で出力する DrawingML の ID を既存の図形と分ける。
const FIRST_DRAWING_ID: u32 = 1_140_000_000;
/// 本文で先頭から割り当てる縦中横の ID と分ける。
const FIRST_TATE_ID: u32 = 1_140_000_000;

/// 縦書きの表と本文の元の位置を、すべての段で照合できるページを確保する。
pub(super) fn plan(
    parsed: &ParsedDocument,
    pages: &[StructuredTextPage],
    tables: &[PositionedTable],
) -> source_chart_package::Drawings {
    if tables.len() < 2 {
        return BTreeMap::new();
    }
    let rules = table_rule_topology::PageRules::new(parsed);
    let mut next = FIRST_DRAWING_ID..;
    let mut next_tate_id = FIRST_TATE_ID;
    pages
        .iter()
        .filter(|page| !page.has_charts)
        .filter_map(|page| {
            let vertical = vertical_page(parsed, page.page)?;
            let tier_count = vertical_pages::tier_count(vertical);
            if tier_count <= 1 {
                return None;
            }
            let tables: Vec<_> = tables
                .iter()
                .filter(|table| table.page == page.page)
                .collect();
            let prose: Vec<_> = page
                .lines
                .iter()
                .filter(|line| !line.text.trim().is_empty())
                .collect();
            if tables.len() < tier_count || (prose.is_empty() && tables.len() != tier_count) {
                return None;
            }
            let rules = rules.rules(page.page);
            let mut tiers = BTreeSet::new();
            let mut placed = Vec::with_capacity(tables.len() + prose.len());
            let mut occupied = Vec::with_capacity(tables.len() + prose.len());
            for table in tables {
                let grid = source_grid(table, rules)?;
                let bounds = grid.bounds();
                let tier = vertical_pages::tier_of(vertical, bounds.y1);
                if vertical_pages::tier_of(vertical, bounds.y0) != tier {
                    return None;
                }
                let drawing = drawing(
                    table,
                    &grid,
                    vertical,
                    tier,
                    next.next()?,
                    &mut next_tate_id,
                )?;
                if !tiers.insert(tier) && prose.is_empty() {
                    return None;
                }
                placed.push((tier, bounds.y1, bounds.x0, drawing));
                occupied.push(bounds);
            }
            if tiers.len() != tier_count {
                return None;
            }
            for line in prose {
                let (bounds, drawing) =
                    prose_drawing(line, vertical, next.next()?, &mut next_tate_id)?;
                if occupied.iter().any(|other| intersects(bounds, *other)) {
                    return None;
                }
                placed.push((
                    vertical_pages::tier_of(vertical, bounds.y1),
                    bounds.y1,
                    bounds.x0,
                    drawing,
                ));
                occupied.push(bounds);
            }
            placed.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then(b.1.total_cmp(&a.1))
                    .then(a.2.total_cmp(&b.2))
            });
            Some((
                page.page,
                placed.into_iter().map(|placement| placement.3).collect(),
            ))
        })
        .collect()
}

/// 元の字面・表の内側が重なるときは、どちらかの所属が未確定とみなす。
fn intersects(a: ParsedBounds, b: ParsedBounds) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// 結合や子表のない矩形格子を、元の線分と列・行の個数で照合する。
fn source_grid(
    table: &PositionedTable,
    rules: &[&ParsedGraphicElement],
) -> Option<fractional_table_rules::Grid> {
    if !table.plain_source_grid
        || table.docx_table.is_some()
        || !table.nested_tables.is_empty()
        || table.vertical_notice.is_some()
        || !table.source_cell_runs.is_empty()
    {
        return None;
    }
    table.table.validate().ok()?;
    if table
        .table
        .spans
        .iter()
        .flatten()
        .any(|span| span.row_span != 1 || span.col_span != 1)
    {
        return None;
    }
    let bounds = positioned_table_layout_bounds(table);
    let xs = axis_edges(rules, bounds.x0, bounds.x1, bounds.y0, bounds.y1, true)?;
    let ys = axis_edges(rules, bounds.y0, bounds.y1, bounds.x0, bounds.x1, false)?;
    (xs.len() == table.column_widths_twips.len() + 1 && ys.len() == table.table.rows.len() + 1)
        .then_some(fractional_table_rules::Grid { xs, ys })
}

/// 表全体に届く原本の線分だけを、座標を丸めずに集める。
fn axis_edges(
    rules: &[&ParsedGraphicElement],
    first: f32,
    last: f32,
    from: f32,
    to: f32,
    vertical: bool,
) -> Option<Vec<f32>> {
    let mut pieces = Vec::new();
    for rule in rules
        .iter()
        .filter(|rule| !rule.dashed && rule.stroke_width > 0.)
    {
        let b = normalized_bounds(rule.bounds);
        let (coordinate, other, start, end) = if vertical {
            (b.x0, b.x1, b.y0, b.y1)
        } else {
            (b.y0, b.y1, b.x0, b.x1)
        };
        if coordinate == other
            && coordinate >= first - 0.75
            && coordinate <= last + 0.75
            && start < to
            && end > from
        {
            pieces.push((coordinate, start, end));
        }
    }
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let edges: Vec<_> = pieces
        .chunk_by(|a, b| a.0 == b.0)
        .filter_map(|group| {
            let mut end = from + 0.75;
            for &(_, start, stop) in group {
                if start > end + 0.25 {
                    break;
                }
                end = end.max(stop);
            }
            (end >= to - 0.75).then_some(group[0].0)
        })
        .collect();
    (edges.len() >= 2
        && (edges[0] - first).abs() <= 0.75
        && (edges[edges.len() - 1] - last).abs() <= 0.75)
        .then_some(edges)
}

/// 表の行と列を用紙上の軸へ戻し、回り込みのない横向きの枠に入れる。
fn drawing(
    source: &PositionedTable,
    grid: &fractional_table_rules::Grid,
    page: &ParsedPage,
    tier: usize,
    id: u32,
    next_tate_id: &mut u32,
) -> Option<String> {
    let table = transpose(source, grid)?;
    drawing_for_table(table, grid.bounds(), page, tier, id, next_tate_id)
}

/// 字面の始点と行高を用紙座標に戻し、縦書き段落を独立した編集可能な枠にする。
fn prose_drawing(
    line: &StructuredTextLine,
    page: &ParsedPage,
    id: u32,
    next_tate_id: &mut u32,
) -> Option<(ParsedBounds, String)> {
    let size = structured_line_max_font_size(line);
    let bounds = ParsedBounds {
        x0: line.left_x,
        y0: line.top_y - size,
        x1: line.right_x,
        y1: line.top_y,
    };
    let tier = vertical_pages::tier_of(page, bounds.y1);
    if !contains_cjk(&line.text) || vertical_pages::tier_of(page, bounds.y0) != tier {
        return None;
    }
    let width = u32::try_from(pdf_points_to_twips(size)?).ok()?;
    // 字面に字送りの余裕を足し、送りがフォントの全角幅になる環境でも末字を切らない。
    let full_em_end = bounds.x0 + size * (line.text.chars().count() + 1) as f32;
    let height_end = (bounds.x1 + size).max(full_em_end).min(page.width);
    let height = u32::try_from(pdf_points_to_twips(height_end - bounds.x0)?).ok()?;
    if width == 0 || height == 0 {
        return None;
    }
    let line = structured_line_runs(line).line_spacing(
        LineSpacing::new()
            .before(0)
            .after(0)
            .line(width as i32)
            .line_rule(docx_rs::LineSpacingType::Exact),
    );
    let row = TableRow::new(vec![
        TableCell::new()
            .width(width as usize, WidthType::Dxa)
            .text_direction(TextDirectionType::TbRlV)
            .add_paragraph(line),
    ])
    .row_height(height as f32)
    .height_rule(HeightRule::Exact);
    let width = width as usize;
    let table = Table::without_borders(vec![row])
        .width(width, WidthType::Dxa)
        .set_grid(vec![width])
        .layout(TableLayoutType::Fixed)
        .margins(TableCellMargins::new().margin(0, 0, 0, 0));
    let frame = ParsedBounds {
        x1: height_end,
        ..bounds
    };
    Some((
        bounds,
        drawing_for_table(table, frame, page, tier, id, next_tate_id)?,
    ))
}

/// 同じ用紙上に表または縦書き段落の内容を固定する。
fn drawing_for_table(
    table: Table,
    bounds: ParsedBounds,
    page: &ParsedPage,
    tier: usize,
    id: u32,
    next_tate_id: &mut u32,
) -> Option<String> {
    let mut content = table.build();
    content.extend(page_end::empty_page(None).build());
    let content = vertical_punctuation::compress(std::str::from_utf8(&content).ok()?, next_tate_id);
    let count = vertical_pages::tier_count(page);
    let width = page.height / count as f32;
    let shift = width * (count - 1 - tier) as f32;
    let (left, right) = (bounds.y0 - shift, bounds.y1 - shift);
    let (top, bottom) = (bounds.x0, bounds.x1);
    if !(0. <= left
        && left < right
        && right <= width
        && 0. <= top
        && top < bottom
        && bottom <= page.width)
    {
        return None;
    }
    // 縦書き本文のアンカー軸が回る環境でも同じ位置に置けるよう、外枠を左右対称にする。
    let anchor = left.min(width - right).min(top);
    let offset = pdf_points_to_emu(anchor)?;
    let size = [
        pdf_points_to_emu(width - 2. * anchor)?,
        pdf_points_to_emu((bottom + 4.).min(page.width) - anchor)?,
    ];
    Some(upright_table_frames::anchored_box(
        id,
        [offset; 2],
        size,
        [
            pdf_points_to_emu(left - anchor)?,
            pdf_points_to_emu(top - anchor)?,
            pdf_points_to_emu(width - anchor - right)?,
        ],
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln>"#,
        &content,
    ))
}

/// 回転座標で組んだ段落と書式を、原本の物理的なセルへ移す。
fn transpose(source: &PositionedTable, grid: &fractional_table_rules::Grid) -> Option<Table> {
    let input = docx_table_from_structured_table(source, grid.xs[0], TablePlacement::Inline);
    let heights = grid.widths();
    let widths: Vec<_> = grid
        .heights(0.)?
        .into_iter()
        .rev()
        .map(|width| width as usize)
        .collect();
    let mut columns = vec![Vec::with_capacity(widths.len()); heights.len()];
    if input.rows.len() != widths.len() || heights.contains(&0) || widths.contains(&0) {
        return None;
    }
    for (index, TableChild::TableRow(row)) in input.rows.into_iter().enumerate().rev() {
        if row.cells.len() != heights.len() {
            return None;
        }
        let width = widths[widths.len() - 1 - index];
        for (column, TableRowChild::TableCell(mut cell)) in row.cells.into_iter().enumerate() {
            let text = source.table.rows.get(index)?.get(column)?;
            let direction = if contains_cjk(text) {
                TextDirectionType::TbRlV
            } else {
                TextDirectionType::TbRl
            };
            cell.property = cell.property.margins(
                CellMargins::new()
                    .margin_top(0, WidthType::Dxa)
                    .margin_bottom(0, WidthType::Dxa)
                    .margin_left(0, WidthType::Dxa)
                    .margin_right(0, WidthType::Dxa),
            );
            for child in &mut cell.children {
                if let docx_rs::TableCellContent::Paragraph(paragraph) = child {
                    paragraph.property.keep_next = None;
                    fit_inline_length(paragraph, heights[column]);
                } else {
                    return None;
                }
            }
            columns[column].push(cell.width(width, WidthType::Dxa).text_direction(direction));
        }
    }
    let rows = columns
        .into_iter()
        .zip(heights)
        .map(|(cells, height)| {
            TableRow::new(cells)
                .row_height(height as f32)
                .height_rule(HeightRule::Exact)
        })
        .collect();
    Some(
        Table::without_borders(rows)
            .width(widths.iter().sum(), WidthType::Dxa)
            .set_grid(widths)
            .layout(TableLayoutType::Fixed)
            .margins(TableCellMargins::new().margin(0, 0, 0, 0)),
    )
}

/// 字送りの丸めで余分な列を作らないよう、収まらないと確認した行だけを詰める。
fn fit_inline_length(paragraph: &mut Paragraph, height: usize) {
    let margin = paragraph.property.indent.as_ref().map_or(0, |indent| {
        indent.start.unwrap_or(0).max(0) as usize + indent.end.unwrap_or(0).max(0) as usize
    });
    let available = height.saturating_sub(margin + 40);
    if available == 0 {
        return;
    }
    let Some((count, advance)) =
        paragraph
            .children
            .iter()
            .try_fold((0usize, 0usize), |(count, advance), child| {
                let ParagraphChild::Run(run) = child else {
                    return None;
                };
                let (chars, width) = nominal_vertical_text_advance(run)?;
                Some((count.checked_add(chars)?, advance.checked_add(width)?))
            })
    else {
        return;
    };
    if count < 2 || advance <= available {
        return;
    }
    let saving = (advance - available).div_ceil(count - 1);
    // 原本の行のまま収められる範囲の送りだけを補正する。字の大きさは変更しない。
    if saving > advance / count / 4 {
        return;
    }
    for child in &mut paragraph.children {
        if let ParagraphChild::Run(run) = child {
            run.run_property.character_spacing =
                Some(docx_rs::CharacterSpacing::new(-(saving as i32)));
        }
    }
}

/// ルビの読みを除いた、Word の標準サイズでの保守的な送りを見積もる。
fn nominal_vertical_text_advance(run: &Run) -> Option<(usize, usize)> {
    if run.run_property.character_spacing.is_some()
        || run.run_property.fit_text.is_some()
        || run.run_property.stretch.is_some()
    {
        return None;
    }
    let mut count = 0;
    for child in &run.children {
        let docx_rs::RunChild::Text(text) = child else {
            return None;
        };
        let mut text = quick_xml::escape::unescape(&text.text).ok()?.into_owned();
        vertical_punctuation::unmark(&mut text);
        count += ruby::split_annotations(&text)?
            .iter()
            .map(|(base, _)| base.chars().count())
            .sum::<usize>();
    }
    if count == 0 {
        return Some((0, 0));
    }
    let size = run.run_property.sz.as_ref()?.build();
    let size = vertical_punctuation::half_points(std::str::from_utf8(&size).ok()?)?;
    Some((count, size.checked_mul(10)?.checked_mul(count)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 字下げを含むと長すぎる行だけを詰め、もとの字の大きさは維持する。
    #[test]
    fn fixed_grid_preserves_the_last_upright_character() {
        let text = "行政手続に係る申請書類の提出先及び提出期限";
        let mut paragraph = Paragraph::new()
            .indent(Some(400), None, None, None)
            .add_run(Run::new().size(16).add_text(text));
        let mut short = Paragraph::new().add_run(Run::new().size(16).add_text("行政手続"));
        let original = short.clone();
        fit_inline_length(&mut paragraph, 3360);
        fit_inline_length(&mut short, 3360);
        let xml = String::from_utf8(paragraph.build()).unwrap();
        assert!(xml.contains("<w:spacing w:val=\"-"), "{xml}");
        assert!(xml.contains(r#"<w:sz w:val="16" />"#));
        assert!(xml.contains(text));
        assert_eq!(short, original);
    }
}
