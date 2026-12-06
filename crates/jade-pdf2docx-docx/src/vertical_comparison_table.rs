//! 物理用紙より幅が広い縦書きの新旧対照表を、原本の向きで Word の表にする。
use super::*;
use docx_rs::{TableChild, TableRowChild, TextDirectionType};

/// [Word の実装仕様](https://learn.microsoft.com/en-us/openspecs/office_standards/ms-oi29500/232ad787-a044-4a52-851d-b4544c285aab)
/// で定められた一行のセル数上限。
const WORD_MAX_CELLS_PER_ROW: usize = 63;

/// 原本の各段を占める対照表・本文と、その前の用紙上の空きを求める。
pub(super) fn page_plan(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    tiers: &[(f32, f32)],
    margin: &PageMargin,
    rules: &table_rule_topology::PageRules<'_>,
) -> Option<Vec<(u32, Table)>> {
    let tier_count = vertical_pages::tier_count(page);
    if tier_count < 2
        || tiers.len() != tier_count
        || !blocks.iter().any(|block| {
            matches!(block, StructuredBlock::Table { table, .. } if table.tier_cut_edges != [None; 2])
        })
    {
        return None;
    }
    let page_width = page.height / tier_count as f32;
    let position = |y| pdf_points_to_twips(y).and_then(|twips| u32::try_from(twips).ok());
    let mut end = u32::try_from(margin.top).ok()?;
    let mut plan = Vec::with_capacity(tier_count);
    let tier_of = |block: &StructuredBlock| vertical_pages::tier_of(page, block.top_y());
    for (index, group) in blocks.chunk_by(|a, b| tier_of(a) == tier_of(b)).enumerate() {
        if tier_of(&group[0]) != index {
            return None;
        }
        let offset = page_width * (tier_count - 1 - index) as f32;
        let (top, height, table) = match group {
            [StructuredBlock::Table { table, .. }] => {
                let bounds = normalized_bounds(positioned_table_layout_bounds(table));
                let height =
                    u32::try_from(vertical_table_pairs::source_width(table, bounds)?).ok()?;
                let output = continued_table(
                    table,
                    bounds,
                    offset,
                    page_width,
                    margin.left as f32 / 20.0,
                    rules.rules(page.page_number),
                )?;
                (position(bounds.x0)?, height, output)
            }
            _ => {
                let next = position(tiers.get(index + 1)?.0)?;
                let top = if index == 0 {
                    u32::try_from(margin.top).ok()?
                } else {
                    position(tiers[index].0)?
                };
                // 縦書きの段組みと同じ余白を残し、段の文章は一つの縦書きセルに収める。
                let space = next
                    .saturating_sub(position(tiers[index].1)?)
                    .min(vertical_pages::MAX_COLUMN_SPACE_TWIPS as u32);
                let height = next.checked_sub(top)?.checked_sub(space)?;
                let table = prose_tier(group, top, height, offset, page_width, margin)?;
                (top, height, table)
            }
        };
        let gap = top.checked_sub(end)?;
        end = top.checked_add(height)?;
        plan.push((gap, table));
    }
    let bottom = u32::try_from(margin.bottom).ok()?;
    (plan.len() == tier_count && end.checked_add(bottom)? < position(page.width)?).then_some(plan)
}

/// 段を閉じる前の原本の罫線位置を使い、表を用紙座標に戻す。
fn continued_table(
    table: &PositionedTable,
    bounds: ParsedBounds,
    offset: f32,
    page_width: f32,
    left: f32,
    rules: &[&ParsedGraphicElement],
) -> Option<Table> {
    if bounds.y0 < offset
        || bounds.y1 > offset + page_width
        || !table.nested_tables.is_empty()
        || table.vertical_notice.is_some()
        || !vertical_table_pairs::has_source_ends(rules, bounds)
    {
        return None;
    }
    table.table.validate().ok()?;
    if table.docx_table.is_none()
        && table
            .table
            .spans
            .iter()
            .flatten()
            .any(|span| span.row_span != 1 || span.col_span != 1)
    {
        return None;
    }
    let physical = ParsedBounds {
        y0: (table.tier_cut_edges[0].unwrap_or(bounds.y0) - offset).max(left),
        y1: (table.tier_cut_edges[1].unwrap_or(bounds.y1) - offset).min(page_width),
        ..bounds
    };
    let output = docx_table_from_structured_table(table, bounds.x0, TablePlacement::Inline);
    if output.rows.len() == 1 {
        return transpose(
            &output,
            physical,
            page_width,
            left,
            table.docx_table.as_ref(),
            table.native_cells.first().map_or(&[], Vec::as_slice),
        );
    }
    // 複数行の表では罫線から測った各行の幅を保ち、元の本文を用紙の横へずらさない。
    let start = bounds.y0 - offset;
    let grid = table
        .row_heights_twips
        .iter()
        .rev()
        .map(|height| pdf_points_to_twips(*height / 20.))
        .collect::<Option<Vec<_>>>()?;
    let available = pdf_points_to_twips(page_width - start)?;
    if start < left
        || grid
            .iter()
            .try_fold(available, |remaining, &width| remaining.checked_sub(width))
            .is_none()
    {
        return None;
    }
    let indent = pdf_points_to_indent_twips(start - left)?;
    transpose_rectangular(&output, table.docx_table.as_ref(), grid, indent)
}

/// 回した座標の結合のない複数行を、原本の右から左へ並んだ物理列へ戻す。
fn transpose_rectangular(
    output: &Table,
    model: Option<&DocxTableModel>,
    grid: Vec<usize>,
    indent: i32,
) -> Option<Table> {
    let column_count = output.grid.len();
    if column_count < 2
        || output.grid.contains(&0)
        || grid.is_empty()
        || grid.len() > WORD_MAX_CELLS_PER_ROW
        || grid.contains(&0)
        || output.rows.len() != grid.len()
        || output
            .rows
            .iter()
            .any(|TableChild::TableRow(row)| row.cells.len() != column_count)
    {
        return None;
    }
    if model.is_some_and(|model| {
        model.rows.len() != grid.len()
            || model.rows.iter().any(|row| {
                row.len() != column_count
                    || row
                        .iter()
                        .any(|cell| cell.grid_span != 1 || cell.vertical_merge.is_some())
            })
    }) {
        return None;
    }
    // 回した座標の左は原本の上、上は原本の右。物理行は旧列の順、物理列は旧行の逆順にする。
    let rows = output
        .grid
        .iter()
        .enumerate()
        .map(|(column, &height)| {
            let cells = output
                .rows
                .iter()
                .enumerate()
                .rev()
                .zip(&grid)
                .map(|((row_index, TableChild::TableRow(row)), &width)| {
                    let TableRowChild::TableCell(cell) = &row.cells[column];
                    let mut physical = cell
                        .clone()
                        .width(width, WidthType::Dxa)
                        .text_direction(TextDirectionType::TbRlV);
                    if let Some(borders) =
                        model.and_then(|model| model.rows[row_index][column].borders)
                    {
                        physical =
                            physical.set_borders(table_cell_borders(physical_borders(borders)));
                    }
                    physical
                })
                .collect();
            TableRow::new(cells)
                .row_height(height as f32)
                .height_rule(HeightRule::Exact)
                .cant_split()
        })
        .collect();
    let width = grid.iter().sum();
    let mut table = Table::new(rows).set_grid(grid);
    table.property = output
        .property
        .clone()
        .width(width, WidthType::Dxa)
        .indent(indent);
    Some(table)
}

/// 表と別の段にある本文を、隣の段と独立して編集できる縦書きセルに入れる。
fn prose_tier(
    blocks: &[StructuredBlock],
    top: u32,
    height: u32,
    offset: f32,
    page_width: f32,
    margin: &PageMargin,
) -> Option<Table> {
    let origin = top as f32 / 20.0;
    let limit = origin + height as f32 / 20.0;
    let right = page_width - margin.right as f32 / 20.0;
    let left = margin.left as f32 / 20.0;
    let width = pdf_points_to_twips(right - left).filter(|width| *width > 0)?;
    let lines = blocks
        .iter()
        .map(|block| match block {
            StructuredBlock::Paragraph {
                line, tabs: None, ..
            } if line.left_x >= origin && line.right_x <= limit => Some(line),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let cell = TableCell::new()
        .width(width, WidthType::Dxa)
        .text_direction(TextDirectionType::TbRlV);
    // 段を送るための空きは表の外にあり、セル内の最後の段落に足さない。
    let (cell, bottom) = vertical_table_lanes::prose(cell, &lines, origin, offset + right)?;
    if bottom < offset + left {
        return None;
    }
    let row = TableRow::new(vec![cell])
        .row_height(height as f32)
        .height_rule(HeightRule::Exact)
        .cant_split();
    Some(
        Table::without_borders(vec![row])
            .set_grid(vec![width])
            .width(width, WidthType::Dxa)
            .layout(TableLayoutType::Fixed)
            .margins(TableCellMargins::new().margin(0, 0, 0, 0)),
    )
}

/// 縦書きはセルに指定し、表だけの section は物理用紙の向きに戻す。
pub(super) fn apply_section_directions(document: &mut Vec<u8>, sections: &BTreeSet<usize>) {
    if sections.is_empty() {
        return;
    }
    let Ok(xml) = std::str::from_utf8(document) else {
        return;
    };
    let direction = r#"w:textDirection w:val="tbRl""#;
    let mut vertical_index = 0;
    let mut rewritten = String::with_capacity(xml.len());
    for chunk in xml.split_inclusive("</w:sectPr>") {
        if let Some(section) = chunk.rfind("<w:sectPr")
            && let Some(relative) = chunk[section..].find(direction)
        {
            if sections.contains(&vertical_index) {
                rewritten.push_str(&chunk[..section]);
                let mut physical = chunk[section..].to_owned();
                physical.replace_range(
                    relative..relative + direction.len(),
                    r#"w:textDirection w:val="lrTb""#,
                );
                reset_columns(&mut physical);
                rewritten.push_str(&physical);
            } else {
                rewritten.push_str(chunk);
            }
            vertical_index += 1;
        } else {
            rewritten.push_str(chunk);
        }
    }
    *document = rewritten.into_bytes();
}

/// 用紙座標に並べ直した表を、元の組段でもう一度分割しない。
fn reset_columns(section: &mut String) {
    let Some(start) = section.find("<w:cols") else {
        return;
    };
    let Some(close_tag) = section[start..].find('>') else {
        return;
    };
    let start_tag = &section[start..start + close_tag + 1];
    if !start_tag.contains("w:num=") || start_tag.contains(r#"w:num="1""#) {
        return;
    }
    let end = if start_tag.ends_with("/>") {
        start + close_tag + 1
    } else {
        let Some(close) = section[start..].find("</w:cols>") else {
            return;
        };
        start + close + "</w:cols>".len()
    };
    section.replace_range(start..end, r#"<w:cols w:num="1" />"#);
}

/// 回転後の表を、縦書きセルを持つ原本の向きの表にする。
pub(super) fn restore(
    output: &Table,
    bounds: ParsedBounds,
    page_width: f32,
    left_margin: f32,
    model: Option<&DocxTableModel>,
    native: &[Option<native_table_text::Cell>],
) -> Option<Table> {
    if bounds.x1 - bounds.x0 <= page_width {
        return None;
    }
    transpose(output, bounds, page_width, left_margin, model, native)
}

/// 表の列を物理用紙上の行に変え、セルに縦書き指定を移す。
fn transpose(
    output: &Table,
    bounds: ParsedBounds,
    page_width: f32,
    left_margin: f32,
    model: Option<&DocxTableModel>,
    native: &[Option<native_table_text::Cell>],
) -> Option<Table> {
    if bounds.y0 < left_margin || bounds.y1 > page_width {
        return None;
    }
    let width = native
        .iter()
        .flatten()
        .filter_map(native_table_text::continued_cell_min_width)
        .fold(bounds.y1 - bounds.y0, f32::max)
        .min(page_width - bounds.y0);
    let width = pdf_points_to_twips(width).filter(|width| *width > 0)?;
    let indent = pdf_points_to_indent_twips(bounds.y0 - left_margin)?;
    transpose_rectangular(output, model, vec![width], indent)
}

/// 回した座標の上・左・下・右の罫線を、物理用紙の辺へ戻す。
fn physical_borders(borders: DocxCellBorders) -> DocxCellBorders {
    let physical = [1, 2, 3, 0];
    DocxCellBorders {
        top: borders.left,
        left: borders.bottom,
        bottom: borders.right,
        right: borders.top,
        diagonal_tl2br: borders.diagonal_tr2bl,
        diagonal_tr2bl: borders.diagonal_tl2br,
        source_side_sizes: physical.map(|index| borders.source_side_sizes[index]),
        source_side_dashes: physical.map(|index| borders.source_side_dashes[index]),
        source_side_doubles: physical.map(|index| borders.source_side_doubles[index]),
        ..borders
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    /// 対照表だけの section の向きを変え、前後の本文とセルの指定を保つ。
    #[test]
    fn only_the_comparison_table_section_uses_physical_flow() {
        let vertical = r#"<w:sectPr><w:textDirection w:val="tbRl" /></w:sectPr>"#;
        let horizontal = r#"<w:sectPr><w:textDirection w:val="lrTb" /></w:sectPr>"#;
        let cell = r#"<w:tcPr><w:textDirection w:val="tbRlV" /></w:tcPr>"#;
        let source = format!("{vertical}{horizontal}{cell}{vertical}{vertical}");
        let mut output = source.into_bytes();
        apply_section_directions(&mut output, &BTreeSet::from([1]));
        assert_eq!(
            String::from_utf8(output).unwrap(),
            format!("{vertical}{horizontal}{cell}{horizontal}{vertical}"),
        );
    }

    /// 対照表ページの段組みは、物理用紙の向きへ戻すときに1段にする。
    #[test]
    fn a_physical_comparison_page_uses_one_column() {
        let source = r#"<w:sectPr><w:cols w:num="2" w:equalWidth="0"><w:col w:w="7670" w:space="40"/><w:col w:w="8110" w:space="0"/></w:cols><w:textDirection w:val="tbRl" /></w:sectPr>"#;
        let mut output = source.as_bytes().to_vec();
        apply_section_directions(&mut output, &BTreeSet::from([0]));
        assert_eq!(
            String::from_utf8(output).unwrap(),
            r#"<w:sectPr><w:cols w:num="1" /><w:textDirection w:val="lrTb" /></w:sectPr>"#,
        );
    }

    /// 端で切れた二段の対照表と、その両側の原本罫線を作る。
    fn comparison_fixture() -> (ParsedDocument, Vec<StructuredBlock>) {
        let mut parsed = source_grid_selection_tests::source();
        let sample = infer_positioned_tables_from_pdf_graphics(&parsed).remove(0);
        parsed.pages[0].width = 842.0;
        parsed.pages[0].height = 1190.0;
        parsed.pages[0].rotation = vertical_pages::MARK + 720;
        parsed.graphics.clear();
        let mut blocks = vec![];
        for (bounds, ends) in [
            (
                ParsedBounds {
                    x0: 69.5,
                    x1: 412.5,
                    y0: 617.0,
                    y1: 1144.0,
                },
                [Some(595.0), None],
            ),
            (
                ParsedBounds {
                    x0: 437.5,
                    x1: 780.5,
                    y0: 45.0,
                    y1: 546.0,
                },
                [None, Some(595.0)],
            ),
        ] {
            for x in [bounds.x0, bounds.x1] {
                parsed.graphics.push(ParsedGraphicElement {
                    page: 0,
                    bounds: ParsedBounds {
                        x0: x,
                        x1: x,
                        ..bounds
                    },
                    stroke_width: 0.36,
                    dashed: false,
                });
            }
            let mut table = sample.clone();
            table.bounds = bounds;
            table.tier_cut_edges = ends;
            table.source_rule_grid = None;
            table.docx_table = None;
            table.native_cells.clear();
            table.table = OcrTable::new(vec![vec!["改正後".into(), "改正前".into()]]);
            table.column_widths_twips = vec![3420, 3440];
            table.row_heights_twips = vec![10000.0];
            blocks.push(StructuredBlock::Table {
                table,
                top_y: bounds.y1,
                order_index: 0,
                band_rank: (false, 0),
            });
        }
        (parsed, blocks)
    }

    /// 上下に並ぶ表は別々の段として回転を戻し、補った罫線より先の原本の端まで使う。
    #[test]
    fn stacked_comparison_tables_preserve_the_source_gap_and_page_edge() {
        let (parsed, blocks) = comparison_fixture();
        let margin = PageMargin::new().top(1140).bottom(0).left(0);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let tiers = [(69.5, 412.5), (437.5, 780.5)];
        let output = page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules).unwrap();
        assert_eq!(output[0].0, 250);
        assert_eq!(output[1].0, 500);
        assert_eq!(output[0].1.grid, vec![10980]);
        assert_eq!(output[1].1.grid, vec![11000]);
    }

    /// 下段の対照表とは別の段にある本文は、段の空きと文字を保ったままセルに入れる。
    #[test]
    fn prose_above_a_continued_table_uses_its_own_physical_tier() {
        let (parsed, mut blocks) = comparison_fixture();
        blocks[0] = StructuredBlock::Paragraph {
            flow_index: 0,
            top_y: 1130.0,
            line: StructuredTextLine {
                top_y: 1130.0,
                left_x: 82.0,
                right_x: 114.0,
                alignment: ParagraphAlignment::Left,
                runs: vec![StructuredTextRun {
                    text: "上段の本文".into(),
                    style: StructuredTextStyle {
                        font_size: 8.0,
                        ..StructuredTextStyle::default()
                    },
                }],
                tab_baseline: None,
                algorithm_marker_baseline: None,
                split_from_row: false,
                text: "上段の本文".into(),
            },
            tabs: None,
        };
        let margin = PageMargin::new().top(1140).right(980).bottom(0).left(0);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let tiers = [(69.5, 412.5), (437.5, 780.5)];
        let output = page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules).unwrap();
        let xml = String::from_utf8(output[0].1.build()).unwrap();
        assert!(xml.contains("上段の本文"));
        assert!(xml.contains(r#"w:val="tbRlV""#));
        assert!(xml.contains(r#"w:after="0""#));
        assert_eq!(output[0].0, 0);
        assert_eq!(output[1].0, 40);
        assert_eq!(output[1].1.grid, vec![11000]);
    }

    /// 回転座標で上にある行は用紙の右列になり、元の二欄は上下に並ぶ。
    #[test]
    fn a_multiline_comparison_uses_source_rows_as_right_to_left_columns() {
        let cell = |text| TableCell::new().add_paragraph(Paragraph::new().add_run(text_run(text)));
        let source = Table::new(vec![
            TableRow::new(vec![cell("上段右"), cell("下段右")]),
            TableRow::new(vec![cell("上段左"), cell("下段左")]),
        ])
        .set_grid(vec![3420, 3440]);
        let output = transpose_rectangular(&source, None, vec![6000, 4000], 900).unwrap();
        assert_eq!(output.grid, vec![6000, 4000]);
        assert_eq!(output.rows.len(), 2);
        let xml = String::from_utf8(output.build()).unwrap();
        assert_eq!(xml.matches(r#"w:val="tbRlV""#).count(), 4);
        assert!(xml.find("上段左").unwrap() < xml.find("上段右").unwrap());
        assert!(xml.find("上段右").unwrap() < xml.find("下段左").unwrap());
        assert!(xml.find("下段左").unwrap() < xml.find("下段右").unwrap());
    }

    /// Word が読み込める行ごとのセル数の範囲内でだけ表を回す。
    #[test]
    fn a_transposed_row_obeys_the_word_cell_limit() {
        let row = TableRow::new(vec![TableCell::new(), TableCell::new()]);
        let at_limit = Table::new(vec![row.clone(); 63]).set_grid(vec![100, 100]);
        let over_limit = Table::new(vec![row; 64]).set_grid(vec![100, 100]);
        assert!(transpose_rectangular(&at_limit, None, vec![100; 63], 0).is_some());
        assert!(transpose_rectangular(&over_limit, None, vec![100; 64], 0).is_none());
    }

    /// 縦結合を維持する必要がある表は、OCR の格子から直接作る場合も回さない。
    #[test]
    fn an_ocr_comparison_with_merged_cells_keeps_its_source_layout() {
        let (parsed, mut blocks) = comparison_fixture();
        let StructuredBlock::Table { table, .. } = &mut blocks[1] else {
            unreachable!();
        };
        table.table = OcrTable::new(vec![
            vec!["上段".into(), "下段右".into()],
            vec!["".into(), "下段左".into()],
        ]);
        table.table.spans[0][0].row_span = 2;
        table.row_heights_twips = vec![3000.0, 7000.0];
        let margin = PageMargin::new().top(1140).bottom(0).left(0);
        let rules = table_rule_topology::PageRules::new(&parsed);
        let tiers = [(69.5, 412.5), (437.5, 780.5)];
        assert!(page_plan(&blocks, &parsed.pages[0], &tiers, &margin, &rules).is_none());
    }

    /// 回した座標の 2 欄を、縦書きの上段・下段として物理用紙の中に置く。
    #[test]
    fn a_wide_comparison_table_uses_vertical_cells_in_source_order() {
        let source = Table::new(vec![TableRow::new(vec![
            TableCell::new().add_paragraph(Paragraph::new().add_run(text_run("改正後"))),
            TableCell::new().add_paragraph(Paragraph::new().add_run(text_run("改正前"))),
        ])])
        .set_grid(vec![7100, 7120]);
        let bounds = ParsedBounds {
            x0: 69.5,
            y0: 45.5,
            x1: 780.5,
            y1: 546.0,
        };
        let table = restore(&source, bounds, 595.0, 0.0, None, &[]).expect("縦書きの対照表");
        assert_eq!(table.grid, vec![10010]);
        let xml = String::from_utf8(table.build()).expect("表の XML");
        assert_eq!(xml.matches("w:val=\"tbRlV\"").count(), 2);
        assert!(xml.find("改正後").unwrap() < xml.find("改正前").unwrap());
        assert!(restore(&source, bounds, 842.0, 0.0, None, &[]).is_none());
    }
}
