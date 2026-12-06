//! 横書きの表と縦書きの公告を囲む、原本の横長の罫線範囲。
use super::*;

/// 枠線の端点の差として許容する幅（pt）。
const EDGE_TOLERANCE: f32 = 0.75;

/// 幅の大半を占め、同じ左右位置に並ぶ閉じた枠を上から順に返す。
pub(super) fn frames(parsed: &ParsedDocument, page: usize, width: f32) -> Vec<ParsedBounds> {
    let rules = parsed
        .graphics
        .iter()
        .filter(|g| g.page == page && !g.dashed)
        .map(|g| normalized_bounds(g.bounds))
        .collect::<Vec<_>>();
    let horizontal = rules
        .iter()
        .filter(|r| r.y1 - r.y0 <= EDGE_TOLERANCE && r.x1 - r.x0 >= width * 0.75)
        .collect::<Vec<_>>();
    let vertical = rules
        .iter()
        .filter(|r| r.x1 - r.x0 <= EDGE_TOLERANCE && r.y1 - r.y0 >= 40.)
        .collect::<Vec<_>>();
    let near = |a: f32, b: f32| (a - b).abs() <= EDGE_TOLERANCE;
    let mut frames = Vec::new();
    for top in &horizontal {
        for bottom in &horizontal {
            if top.y0 - bottom.y0 < 40. || !near(top.x0, bottom.x0) || !near(top.x1, bottom.x1) {
                continue;
            }
            if [top.x0, top.x1].into_iter().all(|x| {
                vertical
                    .iter()
                    .any(|r| near(r.x0, x) && near(r.y0, bottom.y0) && near(r.y1, top.y0))
            }) {
                frames.push(ParsedBounds {
                    x0: top.x0,
                    x1: top.x1,
                    y0: bottom.y0,
                    y1: top.y0,
                });
            }
        }
    }
    frames.sort_by(|a, b| b.y1.total_cmp(&a.y1).then(a.x0.total_cmp(&b.x0)));
    let mut outer: Vec<ParsedBounds> = Vec::new();
    for frame in frames {
        if !outer.iter().any(|b| contains(*b, frame, EDGE_TOLERANCE)) {
            outer.push(frame);
        }
    }
    if outer.len() < 2
        || outer.windows(2).any(|pair| {
            let [a, b] = [pair[0], pair[1]];
            !near(a.x0, b.x0)
                || !near(a.x1, b.x1)
                || (a.y1 - a.y0 - b.y1 + b.y0).abs() > 2.
                || b.y1 >= a.y0
                || a.y0 - b.y1 > 0.25 * (a.y1 - a.y0)
        })
    {
        outer.clear();
    }
    outer
}

/// 囲みの範囲に文字列や表が収まっているかを返す。
pub(super) fn contains(frame: ParsedBounds, item: ParsedBounds, tolerance: f32) -> bool {
    item.x0 >= frame.x0 - tolerance
        && item.x1 <= frame.x1 + tolerance
        && item.y0 >= frame.y0 - tolerance
        && item.y1 <= frame.y1 + tolerance
}

/// すべての枠の右側に、重ならない縦書きの公告が一つずつあるかを返す。
pub(super) fn has_one_right_notice(
    frames: &[ParsedBounds],
    notices: &[(ParsedBounds, Vec<usize>)],
) -> bool {
    frames.len() >= 2
        && frames.len() == notices.len()
        && frames.iter().all(|&frame| {
            notices
                .iter()
                .filter(|(bounds, _)| {
                    contains(frame, *bounds, 0.5)
                        && bounds.x0 >= f32::midpoint(frame.x0, frame.x1)
                        && bounds.x1 >= frame.x0 + 0.8 * (frame.x1 - frame.x0)
                })
                .count()
                == 1
        })
}

/// 一つの枠内で横書きの見出しと表を組む段。
pub(super) struct Horizontal<'a> {
    /// 段の左端・右端（原本座標、pt）。
    pub(super) sides: [f32; 2],
    /// 段に収まる本文の行。
    pub(super) lines: Vec<&'a StructuredTextLine>,
    /// 段の唯一の表。
    pub(super) table: &'a PositionedTable,
}

/// 同じ横長の枠に収まる横書きの段と右側の公告。
pub(super) struct Strip<'a> {
    /// 罫線で閉じた枠。
    pub(super) frame: ParsedBounds,
    /// 左から右への横書きの段。
    pub(super) horizontal: Vec<Horizontal<'a>>,
    /// 右側の縦書きのセルを持つ表。
    pub(super) notice: &'a PositionedTable,
}

/// 枠の上にある本文と、枠ごとにすべての行・表を含むページ構成。
pub(super) struct Plan<'a> {
    /// 最初の枠より上の行。
    pub(super) above: Vec<&'a StructuredTextLine>,
    /// 上から下への枠。
    pub(super) strips: Vec<Strip<'a>>,
}

/// 原本の枠と、同じページの本文・表から組版を決める。
pub(super) fn page_plan<'a>(
    parsed: &ParsedDocument,
    page: &'a StructuredTextPage,
    tables: &'a [PositionedTable],
) -> Option<Plan<'a>> {
    if tables
        .iter()
        .filter(|t| t.page == page.page && t.vertical_notice.is_some())
        .take(2)
        .count()
        < 2
        || parsed
            .image_elements
            .iter()
            .any(|image| image.page == page.page && !is_page_sized_image(parsed, image))
    {
        return None;
    }
    let source = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page.page)?;
    let frames = frames(parsed, page.page, parsed_page_display_size_points(source).0);
    plan(&frames, page, tables)
}

/// 枠ごとに表・公告・本文を一意に割り当てられるかを検証する。
fn plan<'a>(
    frames: &[ParsedBounds],
    page: &'a StructuredTextPage,
    tables: &'a [PositionedTable],
) -> Option<Plan<'a>> {
    let first = frames.first()?;
    let mut plan = Plan {
        above: Vec::new(),
        strips: Vec::new(),
    };
    let mut table_seen = vec![false; tables.len()];
    let mut line_seen = vec![false; page.lines.len()];
    for &frame in frames {
        let mut items = Vec::new();
        for (index, table) in tables.iter().enumerate().filter(|(_, t)| {
            t.page == page.page && contains(frame, positioned_table_layout_bounds(t), 1.)
        }) {
            if std::mem::replace(&mut table_seen[index], true) {
                return None;
            }
            items.push(table);
        }
        items.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
        let notice = items.pop()?;
        notice.vertical_notice.as_ref()?;
        if items.is_empty() || items.iter().any(|t| t.vertical_notice.is_some()) {
            return None;
        }
        let mut horizontal = Vec::new();
        let mut left = frame.x0;
        for (i, &table) in items.iter().enumerate() {
            let bounds = positioned_table_layout_bounds(table);
            let right = if let Some(next) = items.get(i + 1) {
                f32::midpoint(bounds.x1, next.bounds.x0)
            } else {
                notice.bounds.x0
            };
            if bounds.x0 < left || bounds.x1 > right || right <= left {
                return None;
            }
            let mut lines = Vec::new();
            for (index, line) in page.lines.iter().enumerate().filter(|(_, line)| {
                line.top_y <= frame.y1 + 0.5
                    && line.top_y - structured_line_max_font_size(line) >= frame.y0 - 0.5
                    && line.left_x >= left
                    && line.right_x <= right + 0.5
            }) {
                if std::mem::replace(&mut line_seen[index], true) {
                    return None;
                }
                lines.push(line);
            }
            horizontal.push(Horizontal {
                sides: [left, right],
                lines,
                table,
            });
            left = right;
        }
        plan.strips.push(Strip {
            frame,
            horizontal,
            notice,
        });
    }
    // 先頭の枠には幅の広い表を置ける。続く枠が別の段数に切り替わるページは従来の組版に任せる。
    if let [first, second, rest @ ..] = plan.strips.as_slice()
        && (first.horizontal.len() > second.horizontal.len()
            || rest
                .iter()
                .any(|strip| strip.horizontal.len() != second.horizontal.len()))
    {
        return None;
    }
    for (index, line) in page
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.top_y - structured_line_max_font_size(line) > first.y1 + 0.5)
    {
        if std::mem::replace(&mut line_seen[index], true) {
            return None;
        }
        plan.above.push(line);
    }
    (tables
        .iter()
        .zip(table_seen)
        .all(|(table, seen)| table.page != page.page || seen)
        && line_seen.into_iter().all(|seen| seen))
    .then_some(plan)
}

/// 左の横書き表と右の縦書き公告を、一行の表に並べて枠の幅と高さを保つ。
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
    let first = plan.strips[0].frame;
    let origin = structured_page_left_x(parsed, tables, page, rules.left_x(page.page));
    let first_top = plan
        .above
        .iter()
        .map(|line| line.top_y)
        .reduce(f32::max)
        .unwrap_or(first.y1);
    if let Some(((_, height), margin)) =
        structured_page_layout(parsed, tables, page, &RepeatedPageChrome::default(), rules)
        && let Some(before) =
            pdf_vertical_blank_gap_between_y((height as f32 - margin.top as f32) / 20., first_top)
                .filter(|&v| v > 0)
    {
        container = container.add_structured_paragraph(vertical_table_lanes::gap(before));
    }
    let mut previous_bottom = first_top;
    if !plan.above.is_empty() {
        previous_bottom = plan
            .above
            .iter()
            .map(|line| line.top_y - structured_line_max_font_size(line))
            .reduce(f32::min)
            .unwrap_or(first.y1);
        container = add_structured_page_blocks(
            container,
            parsed,
            &subpage(page.page, &plan.above),
            tables,
            None,
            StructuredPageSectionRefs {
                band: Some(BandRange {
                    x0: f32::NEG_INFINITY,
                    x1: f32::INFINITY,
                    y0: first.y1,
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
    }
    for strip in plan.strips {
        let frame = strip.frame;
        if let Some(before) =
            pdf_vertical_blank_gap_between_y(previous_bottom, frame.y1).filter(|&v| v > 0)
        {
            container = container.add_structured_paragraph(vertical_table_lanes::gap(before));
        }
        let mut cells = Vec::new();
        let mut widths = Vec::new();
        for slot in strip.horizontal {
            let [left, right] = slot.sides;
            let width = pdf_points_to_twips(right - left).unwrap_or(1);
            let first_top = slot
                .lines
                .iter()
                .map(|line| line.top_y)
                .reduce(f32::max)
                .unwrap_or(slot.table.bounds.y1);
            let mut cell = TableCell::new()
                .width(width, WidthType::Dxa)
                .vertical_align(VAlignType::Top);
            cell.property = cell.property.margin_top(
                pdf_points_to_twips((frame.y1 - first_top).max(0.)).unwrap_or(0),
                WidthType::Dxa,
            );
            let BandCell(cell) = add_structured_page_blocks(
                BandCell(cell),
                parsed,
                &subpage(page.page, &slot.lines),
                std::slice::from_ref(slot.table),
                None,
                StructuredPageSectionRefs {
                    band: Some(BandRange {
                        x0: left,
                        x1: right,
                        y0: frame.y0,
                        y1: frame.y1,
                        left,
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
        let notice = strip
            .notice
            .vertical_notice
            .as_deref()
            .expect("planned vertical notice");
        let docx_rs::TableChild::TableRow(notice_row) = &notice.rows[0];
        let n = strip.notice.bounds;
        let width = pdf_points_to_twips(frame.x1 - n.x0).unwrap_or(1);
        let docx_rs::TableRowChild::TableCell(notice_cell) = &notice_row.cells[0];
        let mut cell = notice_cell.clone().width(width, WidthType::Dxa);
        cell.property = cell
            .property
            .margin_top(
                pdf_points_to_twips((frame.y1 - n.y1).max(0.)).unwrap_or(0),
                WidthType::Dxa,
            )
            .margin_right(
                pdf_points_to_twips((frame.x1 - n.x1).max(0.)).unwrap_or(0),
                WidthType::Dxa,
            );
        let border_size = parsed
            .graphics
            .iter()
            .find(|rule| {
                let b = normalized_bounds(rule.bounds);
                rule.page == page.page
                    && !rule.dashed
                    && (b.x0 - frame.x0).abs() <= EDGE_TOLERANCE
                    && (b.x1 - frame.x1).abs() <= EDGE_TOLERANCE
                    && (b.y0 - frame.y1).abs() <= EDGE_TOLERANCE
                    && (b.y1 - frame.y1).abs() <= EDGE_TOLERANCE
            })
            .map_or(6, |rule| table_border_size_for_pdf_rule(rule.stroke_width));
        for side in [
            TableCellBorderPosition::Top,
            TableCellBorderPosition::Bottom,
            TableCellBorderPosition::Right,
        ] {
            cell = cell.set_border(TableCellBorder::new(side).size(border_size).color("000000"));
        }
        cells.push(cell);
        widths.push(width);
        let height = pdf_points_to_twips(frame.y1 - frame.y0).unwrap_or(1);
        let indent = pdf_points_to_indent_twips(frame.x0 - origin).unwrap_or(0);
        let mut borders = docx_rs::TableBorders::new().clear_all();
        for side in [
            docx_rs::TableBorderPosition::Top,
            docx_rs::TableBorderPosition::Bottom,
            docx_rs::TableBorderPosition::Left,
            docx_rs::TableBorderPosition::Right,
        ] {
            borders = borders.set(
                docx_rs::TableBorder::new(side)
                    .size(border_size)
                    .color("000000"),
            );
        }
        let table = Table::without_borders(vec![
            TableRow::new(cells)
                .row_height(height as f32)
                .height_rule(HeightRule::AtLeast),
        ])
        .set_borders(borders)
        .indent(indent)
        .width(widths.iter().sum(), WidthType::Dxa)
        .set_grid(widths)
        .layout(TableLayoutType::Fixed)
        .margins(TableCellMargins::new().margin(0, 0, 0, 0));
        container = container.add_structured_table(table);
        previous_bottom = frame.y0;
    }
    if let Some(boundary) = page_end::after_table(section_end, true) {
        container = container.add_structured_paragraph(boundary);
    }
    Ok(container)
}

/// 枠や段ごとに、そこにある本文だけを通常の組版へ渡す。
fn subpage(page: usize, lines: &[&StructuredTextLine]) -> StructuredTextPage {
    let mut lines = lines.iter().map(|&line| line.clone()).collect::<Vec<_>>();
    lines.sort_by(|a, b| {
        b.top_y
            .total_cmp(&a.top_y)
            .then(a.left_x.total_cmp(&b.left_x))
    });
    StructuredTextPage {
        page,
        lines,
        column_rule_x: None,
        band_split_lines: None,
        landscape_prose: None,
        has_charts: false,
        positioned_report: false,
    }
}
