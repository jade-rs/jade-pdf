//! 縦書きの表の原本罫線を用紙の座標へ戻し、編集可能なセルとして固定する。
use super::*;
use docx_rs::{
    BuildXML, CellMargins, TableCellBorderPosition, TableChild, TableRowChild, TextDirectionType,
};

#[path = "vertical_grid_children.rs"]
mod children;

#[path = "vertical_page_separators.rs"]
mod separators;

/// この経路で出力する DrawingML の ID を既存の図形と分ける。
const FIRST_DRAWING_ID: u32 = 1_140_000_000;
/// 本文で先頭から割り当てる縦中横の ID と分ける。
const FIRST_TATE_ID: u32 = 1_140_000_000;

/// 縦書きの表と本文の元の位置を、すべての段で照合できるページを確保する。
pub(super) fn plan(
    parsed: &ParsedDocument,
    pages: &[StructuredTextPage],
    tables: &[PositionedTable],
    analysis_edges: &BTreeMap<usize, Vec<ParsedBounds>>,
    spacing: &SourceCharacterSpacing,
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
            let source_rules = analysis_edges.get(&page.page).map(|synthetic| {
                rules
                    .iter()
                    .copied()
                    .filter(|rule| !synthetic.contains(&rule.bounds))
                    .collect::<Vec<_>>()
            });
            let mut tiers = BTreeSet::new();
            let mut placed = Vec::with_capacity(tables.len() + prose.len());
            let mut occupied = Vec::with_capacity(tables.len() + prose.len());
            for table in tables {
                let rules = if table.nested_tables.is_empty() {
                    rules
                } else {
                    source_rules.as_deref().unwrap_or(rules)
                };
                let grid = source_grid(table, rules)?;
                let bounds = grid.edges.bounds();
                let tier = vertical_pages::tier_of(vertical, bounds.y1);
                if vertical_pages::tier_of(vertical, bounds.y0) != tier {
                    return None;
                }
                let drawing = drawing(
                    table,
                    &grid,
                    rules,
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
            let can_draw_separators = !spacing.body_rules().is_empty()
                && !parsed.quality.issues.contains(
                    &jade_pdf2docx_parser::QualityIssue::PageResizedForWord { page: page.page },
                );
            let mut prose_bounds = Vec::new();
            for line in prose {
                let (bounds, drawing) =
                    prose_drawing(line, vertical, next.next()?, &mut next_tate_id)?;
                if occupied.iter().any(|other| intersects(bounds, *other)) {
                    return None;
                }
                if can_draw_separators {
                    prose_bounds.push(bounds);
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
            let mut drawing = String::new();
            if can_draw_separators {
                occupied.extend(prose_bounds);
                separators::draw(
                    vertical,
                    spacing.body_rules(),
                    &occupied,
                    &mut next,
                    &mut drawing,
                );
            }
            drawing.extend(placed.into_iter().map(|placement| placement.3));
            Some((page.page, drawing))
        })
        .collect()
}

/// 元の字面・表の内側が重なるときは、どちらかの所属が未確定とみなす。
fn intersects(a: ParsedBounds, b: ParsedBounds) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// 用紙座標の表を組み直すために確認した罫線。
struct SourceGrid {
    /// 回転座標での、原本罫線の位置。
    edges: fractional_table_rules::Grid,
    /// 原本の用紙左辺が開いているか。
    open_left: bool,
}

/// 結合のない表の格子を、元の線分と列・行の個数で照合する。
fn source_grid(table: &PositionedTable, rules: &[&ParsedGraphicElement]) -> Option<SourceGrid> {
    if !table.plain_source_grid
        || table.docx_table.is_some()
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
    let mut ys = axis_edges(rules, bounds.y0, bounds.y1, bounds.x0, bounds.x1, false)?;
    if xs.len() != table.column_widths_twips.len() + 1
        || (xs[0] - bounds.x0).abs() > 0.75
        || (*xs.last()? - bounds.x1).abs() > 0.75
        || (*ys.last()? - bounds.y1).abs() > 0.75
    {
        return None;
    }
    let open_left = (ys[0] - bounds.y0).abs() > 0.75;
    if open_left {
        // 比較表の左端だけ開いている場合、横罫線すべての共通端を左端にする。
        if table.nested_tables.is_empty() || ys.len() != table.table.rows.len() {
            return None;
        }
        let edge = open_left_edge(rules, &xs, bounds)?;
        if edge >= ys[0] {
            return None;
        }
        ys.insert(0, edge);
    }
    (ys.len() == table.table.rows.len() + 1).then_some(SourceGrid {
        edges: fractional_table_rules::Grid { xs, ys },
        open_left,
    })
}

/// 左辺が他の罫線の共通端であり、そこに罫線の一部もないことを確認する。
fn open_left_edge(
    rules: &[&ParsedGraphicElement],
    across: &[f32],
    bounds: ParsedBounds,
) -> Option<f32> {
    let mut common = None;
    for &x in across {
        let end = rules
            .iter()
            .filter(|rule| !rule.dashed && rule.stroke_width > 0.)
            .map(|rule| normalized_bounds(rule.bounds))
            .filter(|b| b.x0 == x && b.x1 == x && (b.y0 - bounds.y0).abs() <= 1.25)
            .map(|b| b.y0)
            .min_by(f32::total_cmp)?;
        if common.is_some_and(|previous: f32| (previous - end).abs() > 0.1) {
            return None;
        }
        common = Some(end);
    }
    let end = common?;
    (!rules.iter().any(|rule| {
        let b = normalized_bounds(rule.bounds);
        b.y0 == b.y1
            && (b.y0 - end).abs() < 0.75
            && b.x0 < bounds.x1 - 0.75
            && b.x1 > bounds.x0 + 0.75
    }))
    .then_some(end)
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
    (edges.len() >= 2).then_some(edges)
}

/// 表の行と列を用紙上の軸へ戻し、回り込みのない横向きの枠に入れる。
fn drawing(
    source: &PositionedTable,
    grid: &SourceGrid,
    rules: &[&ParsedGraphicElement],
    page: &ParsedPage,
    tier: usize,
    id: u32,
    next_tate_id: &mut u32,
) -> Option<String> {
    let table = transpose(source, grid, rules)?;
    drawing_for_table(table, grid.edges.bounds(), page, tier, id, next_tate_id)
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
fn transpose(
    source: &PositionedTable,
    source_grid: &SourceGrid,
    rules: &[&ParsedGraphicElement],
) -> Option<Table> {
    let grid = &source_grid.edges;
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
    let owners = nested_table_ownership::Ownership::new(source);
    let mut placed_children = 0;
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
            if source_grid.open_left && index == widths.len() - 1 {
                cell = cell.clear_border(TableCellBorderPosition::Left);
            }
            let children = owners.for_cell(index, column, 1);
            let native = source
                .native_cells
                .get(index)
                .and_then(|row| row.get(column))
                .and_then(Option::as_ref);
            if !children.is_empty() {
                let row = widths.len() - 1 - index;
                let bounds = ParsedBounds {
                    x0: grid.xs[column],
                    x1: grid.xs[column + 1],
                    y0: grid.ys[row],
                    y1: grid.ys[row + 1],
                };
                cell = children::place(
                    cell,
                    native,
                    &children,
                    bounds,
                    [width, heights[column]],
                    rules,
                )?;
                placed_children += children.len();
                columns[column].push(cell.width(width, WidthType::Dxa));
                continue;
            }
            for child in &mut cell.children {
                if let docx_rs::TableCellContent::Paragraph(paragraph) = child {
                    paragraph.property.keep_next = None;
                    if !source.nested_tables.is_empty()
                        && let Some((spaces, size)) =
                            native.and_then(native_table_text::fullwidth_caption_gap)
                    {
                        restore_caption_spacing(paragraph, spaces, size);
                    }
                    fit_inline_length(paragraph, heights[column]);
                } else {
                    return None;
                }
            }
            columns[column].push(cell.width(width, WidthType::Dxa).text_direction(direction));
        }
    }
    if placed_children != source.nested_tables.len() {
        return None;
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

/// 全角空白を使って、縦書き見出しの原本の字送りを再現する。
fn restore_caption_spacing(paragraph: &mut Paragraph, spaces: usize, size: usize) {
    if paragraph.children.len() < 2 || !paragraph.children.iter().all(|child| {
        matches!(child, ParagraphChild::Run(run) if matches!(
            run.children.as_slice(),
            [docx_rs::RunChild::Text(text)] if text.text.chars().count() == 1 && contains_cjk(&text.text)
        ))
    }) {
        return;
    }
    for index in (1..paragraph.children.len()).rev() {
        let run = Run::new().size(size).add_text("　".repeat(spaces));
        paragraph
            .children
            .insert(index, ParagraphChild::Run(Box::new(run)));
    }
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

    /// 罫線から認識した縦書き用の表を合成する。
    fn ruled_table(xs: &[f32], ys: &[f32], rows: Vec<Vec<&str>>) -> PositionedTable {
        let grid = fractional_table_rules::Grid {
            xs: xs.to_vec(),
            ys: ys.to_vec(),
        };
        PositionedTable {
            page: 0,
            bounds: grid.bounds(),
            stroke_width: 0.36,
            font_name: None,
            font_embedded: false,
            embedded_face: None,
            font_size: Some(8.),
            column_widths_twips: grid.widths(),
            source_rule_grid: None,
            row_heights_twips: grid.heights(0.).unwrap(),
            legacy_source_grid_row_heights: None,
            source_row_heights_twips: None,
            table: OcrTable::new(
                rows.into_iter()
                    .map(|row| row.into_iter().map(str::to_owned).collect())
                    .collect(),
            ),
            cell_underlines: Vec::new(),
            cell_alignments: Vec::new(),
            plain_source_grid: true,
            row_heights_are_minimums: false,
            docx_table: None,
            native_cells: Vec::new(),
            source_cell_runs: Vec::new(),
            nested_tables: Vec::new(),
            vertical_notice: None,
        }
    }

    /// 合成表の横線と縦線を用意し、必要に応じて用紙の左辺だけ開ける。
    fn rules(xs: &[f32], ys: &[f32], open_left: bool) -> Vec<ParsedGraphicElement> {
        let stroke = |x0, y0, x1, y1| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        xs.iter()
            .map(|&x| stroke(x, ys[0], x, *ys.last().unwrap()))
            .chain(
                ys.iter()
                    .skip(usize::from(open_left))
                    .map(|&y| stroke(xs[0], y, *xs.last().unwrap(), y)),
            )
            .collect()
    }

    /// 左が開いた比較表でも、離れた子表を原本通り一行で横に置く。
    #[test]
    fn keeps_open_comparison_grid_and_side_by_side_editable_children() {
        let mut parent = ruled_table(
            &[20., 80., 150.],
            &[20., 140., 160.],
            vec![vec!["改正後", "改正前"], vec!["左表 右表", ""]],
        );
        let left = ruled_table(&[28., 70.], &[35., 60.], vec![vec!["左表"]]);
        let right = ruled_table(&[28., 70.], &[80., 115.], vec![vec!["右表"]]);
        parent.nested_tables = vec![right, left];
        let mut strokes = rules(&[20., 80., 150.], &[20., 140., 160.], true);
        strokes.extend(rules(&[28., 70.], &[35., 60.], false));
        strokes.extend(rules(&[28., 70.], &[80., 115.], false));
        let strokes: Vec<_> = strokes.iter().collect();
        let grid = source_grid(&parent, &strokes).expect("原本の比較表を照合する");
        assert_eq!(grid.edges.bounds(), parent.bounds);
        assert!(grid.open_left);
        let table = transpose(&parent, &grid, &strokes).expect("子表を横に配置する");
        let xml = String::from_utf8(table.build()).unwrap();
        assert_eq!(xml.matches("<w:tbl>").count(), 4);
        assert!(xml.find("左表").unwrap() < xml.find("右表").unwrap());
        assert_eq!(xml.matches("左表").count(), 1);
        assert_eq!(xml.matches("右表").count(), 1);
    }

    /// 原本の全角送りを、同じ大きさの編集可能な和文空白で保つ。
    #[test]
    fn vertical_caption_keeps_measured_fullwidth_gaps() {
        let mut paragraph = ["改", "正", "後"]
            .into_iter()
            .fold(Paragraph::new(), |paragraph, text| {
                paragraph.add_run(Run::new().size(16).add_text(text))
            });
        restore_caption_spacing(&mut paragraph, 4, 16);
        let xml = String::from_utf8(paragraph.build()).unwrap();
        assert_eq!(xml.matches("　　　　").count(), 2);
        assert_eq!(xml.matches(r#"<w:sz w:val="16" />"#).count(), 5);
    }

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
