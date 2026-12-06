//! 同じ高さの公告枠を原本の行ごとに横に並べる。
use super::*;

/// 原本枠に属する本文と表。
struct Panel<'a> {
    /// 罫線で閉じた枠。
    frame: ParsedBounds,
    /// 枠に収まる本文。
    lines: Vec<&'a StructuredTextLine>,
    /// 枠に収まる唯一の表。
    table: &'a PositionedTable,
}

/// 公告枠の行と、枠の上の本文。
pub(super) struct Plan<'a> {
    /// 原本の上端から下端への順序に並ぶ枠の行。
    rows: Vec<Vec<Panel<'a>>>,
    /// 最初の枠の上にある全幅の本文。
    above: Vec<&'a StructuredTextLine>,
}

/// 罫線で確認した各枠へ一つずつ表と本文を割り当てる。
pub(super) fn plan<'a>(
    parsed: &ParsedDocument,
    page: &'a StructuredTextPage,
    tables: &'a [PositionedTable],
) -> Option<Plan<'a>> {
    let tables = tables
        .iter()
        .filter(|table| table.page == page.page)
        .collect::<Vec<_>>();
    if tables.len() < 4
        || parsed
            .image_elements
            .iter()
            .any(|image| image.page == page.page && !is_page_sized_image(parsed, image))
        || tables
            .iter()
            .any(|table| table.vertical_notice.is_some() || !table.nested_tables.is_empty())
    {
        return None;
    }
    let mut frames = vertical_blocks::upright_boxes(parsed, page.page);
    if frames.len() != tables.len() {
        return None;
    }
    frames.sort_by(|a, b| b.y1.total_cmp(&a.y1));
    let groups = frames
        .chunk_by(|a, b| (a.y1 - b.y1).abs() <= 1. && (a.y0 - b.y0).abs() <= 1.)
        .collect::<Vec<_>>();
    if groups.len() < 2
        || groups.iter().any(|g| g.len() < 2)
        || groups.windows(2).all(|g| g[0].len() == g[1].len())
        || groups.windows(2).any(|g| g[0][0].y0 <= g[1][0].y1)
    {
        return None;
    }
    let mut remaining = tables;
    let mut rows = Vec::new();
    for group in groups {
        let mut panels = Vec::new();
        for &frame in group {
            let match_table = remaining
                .iter()
                .position(|table| ruled_notice_strips::contains(frame, table.bounds, 0.))?;
            panels.push(Panel {
                frame,
                lines: Vec::new(),
                table: remaining.remove(match_table),
            });
        }
        panels.sort_by(|a, b| a.frame.x0.total_cmp(&b.frame.x0));
        if panels
            .windows(2)
            .any(|pair| pair[0].frame.x1 >= pair[1].frame.x0)
        {
            return None;
        }
        rows.push(panels);
    }
    let top = rows.first()?.first()?.frame.y1;
    let mut above = Vec::new();
    for line in &page.lines {
        let bounds = ParsedBounds {
            x0: line.left_x,
            x1: line.right_x,
            y1: line.top_y,
            y0: line.top_y - structured_line_max_font_size(line),
        };
        if bounds.y0 > top {
            above.push(line);
            continue;
        }
        let mut owners = rows
            .iter_mut()
            .flatten()
            .filter(|panel| ruled_notice_strips::contains(panel.frame, bounds, 1.));
        let panel = owners.next()?;
        if owners.next().is_some() {
            return None;
        }
        panel.lines.push(line);
    }
    Some(Plan { rows, above })
}

/// 行に含まれる公告枠を編集可能な表と同じ行へ置く。
#[allow(clippy::too_many_arguments)]
pub(super) fn render<C: StructuredPageContainer>(
    mut container: C,
    plan: Plan<'_>,
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    tables: &[PositionedTable],
    image_payloads: &mut Option<Vec<Vec<u8>>>,
    image_rows: &source_image_rows::Source<'_>,
    rules: &table_rule_topology::PageRules<'_>,
    section_end: Option<&SectionProperty>,
) -> Result<C, ConvertError> {
    let origin = structured_page_left_x(parsed, tables, page, rules.left_x(page.page));
    let top = plan.rows[0][0].frame.y1;
    container = add_structured_page_blocks(
        container,
        parsed,
        &subpage(page.page, &plan.above),
        &[],
        None,
        StructuredPageSectionRefs {
            band: Some(BandRange {
                x0: f32::NEG_INFINITY,
                x1: f32::INFINITY,
                y0: top,
                y1: f32::INFINITY,
                left: origin,
                flat: true,
            }),
            ..Default::default()
        },
        None,
        image_payloads,
        false,
        image_rows,
        rules,
    )?;
    let mut bottom = plan
        .above
        .iter()
        .map(|line| line.top_y - structured_line_max_font_size(line))
        .reduce(f32::min)
        .unwrap_or(top);
    for row in plan.rows {
        let top = row[0].frame.y1;
        if let Some(before) = pdf_vertical_blank_gap_between_y(bottom, top).filter(|&v| v > 0) {
            container = container.add_structured_paragraph(vertical_table_lanes::gap(before));
        }
        let left = row[0].frame.x0;
        let mut widths = Vec::new();
        let mut cells = Vec::new();
        for (i, panel) in row.iter().enumerate() {
            let frame = panel.frame;
            let right = row.get(i + 1).map_or(frame.x1, |p| p.frame.x0);
            let width = pdf_points_to_twips(right - frame.x0).unwrap_or(1);
            let first_top = panel
                .lines
                .iter()
                .map(|line| line.top_y)
                .reduce(f32::max)
                .unwrap_or(panel.table.bounds.y1);
            let mut cell = TableCell::new()
                .width(width, WidthType::Dxa)
                .vertical_align(VAlignType::Top)
                .clear_all_border();
            cell.property = cell.property.margin_top(
                pdf_points_to_twips((top - first_top).max(0.)).unwrap_or(0),
                WidthType::Dxa,
            );
            let BandCell(cell) = add_structured_page_blocks(
                BandCell(cell),
                parsed,
                &subpage(page.page, &panel.lines),
                std::slice::from_ref(panel.table),
                None,
                StructuredPageSectionRefs {
                    band: Some(BandRange {
                        x0: frame.x0,
                        x1: right,
                        y0: frame.y0,
                        y1: frame.y1,
                        left: frame.x0,
                        flat: true,
                    }),
                    ruled_strip_cell: true,
                    ..Default::default()
                },
                None,
                &mut None,
                false,
                image_rows,
                rules,
            )?;
            cells.push(cell.add_paragraph(page_end::empty_page(None)));
            widths.push(width);
        }
        bottom = row[0].frame.y0;
        let height = pdf_points_to_twips(top - bottom).unwrap_or(1) as f32;
        container = container.add_structured_table(
            Table::without_borders(vec![
                TableRow::new(cells)
                    .row_height(height)
                    .height_rule(HeightRule::AtLeast),
            ])
            .indent(pdf_points_to_indent_twips(left - origin).unwrap_or(0))
            .width(widths.iter().sum(), WidthType::Dxa)
            .set_grid(widths)
            .layout(TableLayoutType::Fixed)
            .margins(TableCellMargins::new().margin(0, 0, 0, 0)),
        );
    }
    if let Some(boundary) = page_end::after_table(section_end, true) {
        container = container.add_structured_paragraph(boundary);
    }
    Ok(container)
}

/// 座標で囲みに割り当てた本文行を通常の組版へ渡す。
fn subpage(page: usize, lines: &[&StructuredTextLine]) -> StructuredTextPage {
    let mut lines = lines.iter().map(|&line| line.clone()).collect::<Vec<_>>();
    lines.sort_by(|a, b| b.top_y.total_cmp(&a.top_y));
    StructuredTextPage {
        page,
        lines,
        band_split_lines: None,
        landscape_prose: None,
        column_rule_x: None,
        has_charts: false,
        positioned_report: false,
    }
}
