//! 用紙上で左右に並ぶ縦書きの子表と見出しを、親セル内の一行へ配置する。
use super::*;
use docx_rs::TableCellContent;

/// 子表の所有と境界を確認し、原本の横並びを維持する。
pub(super) fn place(
    mut cell: TableCell,
    native: Option<&native_table_text::Cell>,
    children: &[&PositionedTable],
    parent: ParsedBounds,
    [width, height]: [usize; 2],
    rules: &[&ParsedGraphicElement],
) -> Option<TableCell> {
    let mut placements = children
        .iter()
        .map(|child| {
            let grid = source_grid(child, rules)?;
            let bounds = grid.edges.bounds();
            let table = transpose(child, &grid, rules)?;
            Some((bounds, table))
        })
        .collect::<Option<Vec<_>>>()?;
    placements.sort_by(|a, b| a.0.y0.total_cmp(&b.0.y0));
    let captions = source_captions(&cell, native, children)?;
    let to_twips = |points| usize::try_from(pdf_points_to_twips(points)?).ok();
    let mut next_x = 0;
    let mut lanes = Vec::new();
    let mut widths = Vec::new();
    for ((bounds, table), labels) in placements.into_iter().zip(captions.iter().rev()) {
        if bounds.y0 < parent.y0
            || bounds.y1 > parent.y1
            || bounds.x0 < parent.x0
            || bounds.x1 > parent.x1
        {
            return None;
        }
        let start = to_twips(bounds.y0 - parent.y0)?;
        let end = to_twips(bounds.y1 - parent.y0)?;
        if let Some((band, width)) = caption_band(labels, start.checked_sub(next_x)?)? {
            lanes.push(band);
            widths.push(width);
        }
        let child_width = end.checked_sub(start)?;
        let before = i32::try_from(to_twips(bounds.x0 - parent.x0)?).ok()?;
        let mut child = TableCell::new().width(child_width, WidthType::Dxa);
        if before > 0 {
            child = child.add_paragraph(
                page_end::empty_page(None).line_spacing(
                    LineSpacing::new()
                        .before(0)
                        .after(0)
                        .line(before)
                        .line_rule(docx_rs::LineSpacingType::Exact),
                ),
            );
        }
        lanes.push(
            child
                .add_table(table)
                .add_paragraph(page_end::empty_page(None)),
        );
        widths.push(child_width);
        next_x = end;
    }
    let gap = width.checked_sub(next_x)?;
    if let Some((band, width)) = caption_band(captions.first()?, gap)? {
        lanes.push(band);
        widths.push(width);
    }
    let lane = TableRow::new(lanes)
        .row_height(height as f32)
        .height_rule(HeightRule::Exact);
    let table = Table::without_borders(vec![lane])
        .width(width, WidthType::Dxa)
        .set_grid(widths)
        .layout(TableLayoutType::Fixed)
        .margins(TableCellMargins::new().margin(0, 0, 0, 0));
    cell.children.clear();
    Some(
        cell.add_table(table)
            .add_paragraph(page_end::empty_page(None)),
    )
}

/// 従来の子表と文字の照合を再利用し、見出しを右から左への順で取り出す。
fn source_captions(
    cell: &TableCell,
    native: Option<&native_table_text::Cell>,
    children: &[&PositionedTable],
) -> Option<Vec<Vec<Paragraph>>> {
    let has_captions = cell
        .children
        .iter()
        .any(|child| matches!(child, TableCellContent::Paragraph(para) if has_content(para)));
    if !has_captions {
        return Some(vec![Vec::new(); children.len() + 1]);
    }
    let groups = native_table_text::stacked::caption_groups(native?, children)?;
    Some(
        groups
            .leading
            .into_iter()
            .map(|(paragraphs, _)| paragraphs)
            .chain(std::iter::once(groups.trailing))
            .map(|paragraphs| paragraphs.into_iter().filter(has_content).collect())
            .collect(),
    )
}

/// 実際の文字や画像などを持つ段落だけを見出しとして数える。
fn has_content(para: &Paragraph) -> bool {
    para.children.iter().any(|child| match child {
        ParagraphChild::Run(run) => run.children.iter().any(|content| {
            if let docx_rs::RunChild::Text(text) = content {
                !text.text.trim().is_empty()
            } else {
                true
            }
        }),
        _ => true,
    })
}

/// 子表と子表の間を、罫線のない縦書きセルにする。
fn caption_band(labels: &[Paragraph], width: usize) -> Option<Option<(TableCell, usize)>> {
    if width == 0 {
        return labels.is_empty().then_some(None);
    }
    let mut cell = TableCell::new()
        .width(width, WidthType::Dxa)
        .text_direction(TextDirectionType::TbRlV);
    for mut label in labels.iter().cloned() {
        label.property.keep_next = None;
        cell = cell.add_paragraph(label);
    }
    if labels.is_empty() {
        cell = cell.add_paragraph(page_end::empty_page(None));
    }
    Some(Some((cell, width)))
}
