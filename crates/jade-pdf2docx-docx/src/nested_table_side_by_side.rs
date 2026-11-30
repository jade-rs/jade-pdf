//! 子表の左右にある原本文字を、罫線のない一行の表で編集可能なまま配置する。
use docx_rs::TableBorders;

use super::*;

/// 子表の上・左右・下の各本文帯を元の表示行順に保持する。
#[derive(Default)]
struct TextBands {
    /// 子表より上の行。
    above: Vec<StructuredTextLine>,
    /// 子表の左に並ぶ行。
    left: Vec<StructuredTextLine>,
    /// 子表の右に並ぶ行。
    right: Vec<StructuredTextLine>,
    /// 子表より下の行。
    below: Vec<StructuredTextLine>,
}

/// 同じPDF行が複数の帯にまたがっていても、元のrun境界で分ける。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Band {
    /// 子表の上。
    Above,
    /// 子表の左。
    Left,
    /// 子表と同じ領域。
    Child,
    /// 子表の右。
    Right,
    /// 子表の下。
    Below,
}

impl Band {
    /// 原本のrun矩形が境界を横切る場合は配置を確定しない。
    fn from_bounds(run: ParsedBounds, child: ParsedBounds) -> Option<Self> {
        if run.y0 >= child.y1 {
            Some(Self::Above)
        } else if run.y1 <= child.y0 {
            Some(Self::Below)
        } else if run.x1 <= child.x0 {
            Some(Self::Left)
        } else if run.x0 >= child.x1 {
            Some(Self::Right)
        } else if run.x0 >= child.x0 - 1.
            && run.x1 <= child.x1 + 1.
            && run.y0 >= child.y0 - 1.
            && run.y1 <= child.y1 + 1.
        {
            Some(Self::Child)
        } else {
            None
        }
    }
}

impl TextBands {
    /// 子表へ渡した文字を全て照合し、残りを原本の段落位置で復元する。
    fn from_cell(cell: &Cell, child: &PositionedTable, bounds: ParsedBounds) -> Option<Self> {
        let mut result = Self::default();
        let mut inside = String::new();
        for source in &cell.lines {
            let (mut above, mut left, mut right, mut below) = (None, None, None, None);
            let mut previous = None;
            let mut spaces = Vec::new();
            for run in &source.runs {
                if run.text.trim().is_empty() {
                    spaces.push(run);
                    continue;
                }
                let b = source_run_bounds(run)?;
                if b.x0 < cell.left || b.x1 > cell.right || b.y0 < cell.bottom || b.y1 > cell.top {
                    return None;
                }
                let band = Band::from_bounds(b, bounds)?;
                let part = match band {
                    Band::Above => &mut above,
                    Band::Left => &mut left,
                    Band::Right => &mut right,
                    Band::Below => &mut below,
                    Band::Child => {
                        inside.push_str(&run.text);
                        spaces.clear();
                        previous = Some(band);
                        continue;
                    }
                };
                let line = part.get_or_insert_with(|| StructuredTextLine {
                    top_y: b.y1,
                    left_x: b.x0,
                    right_x: b.x1,
                    alignment: ParagraphAlignment::Left,
                    runs: Vec::new(),
                    tab_baseline: None,
                    algorithm_marker_baseline: None,
                    split_from_row: false,
                    text: String::new(),
                });
                let mut run = run.clone();
                if previous == Some(band) {
                    for space in spaces.drain(..) {
                        line.text.push_str(&space.text);
                        line.runs.push(space.clone());
                    }
                } else {
                    spaces.clear();
                    run.text = run.text.trim_start().to_string();
                }
                line.top_y = line.top_y.max(b.y1);
                line.left_x = line.left_x.min(b.x0);
                line.right_x = line.right_x.max(b.x1);
                line.text.push_str(&run.text);
                line.runs.push(run);
                previous = Some(band);
            }
            result.above.extend(above);
            result.left.extend(left);
            result.right.extend(right);
            result.below.extend(below);
        }
        (!result.left.is_empty() || !result.right.is_empty())
            .then_some(result)
            .filter(|_| nested_text_matches(child, &inside))
    }
}

/// 原本の左・子表・右の幅を固定し、左右の段落と子表を一緒に編集できるようにする。
pub(crate) fn layout(
    cell: &Cell,
    child: &PositionedTable,
) -> Option<(Vec<Paragraph>, Table, Vec<Paragraph>)> {
    child.source_row_heights_twips.as_ref()?;
    let b = normalized_bounds(positioned_table_layout_bounds(child));
    if !(cell.left <= b.x0
        && b.x0 < b.x1
        && b.x1 <= cell.right
        && cell.bottom <= b.y0
        && b.y0 < b.y1
        && b.y1 <= cell.top)
    {
        return None;
    }
    let text = TextBands::from_cell(cell, child, b)?;
    let mut top = b.y1;
    let mut bottom = b.y0;
    for line in text.left.iter().chain(&text.right) {
        top = top.max(line.top_y);
        bottom = bottom.min(line.top_y - structured_line_max_font_size(line));
    }
    if top > cell.top
        || bottom < cell.bottom
        || text
            .above
            .iter()
            .any(|line| line.top_y - structured_line_max_font_size(line) < top)
        || text.below.iter().any(|line| line.top_y > bottom)
    {
        return None;
    }
    let before = positioned_caption_paragraphs(
        &text.above.iter().collect::<Vec<_>>(),
        cell.left,
        cell.top,
        Some(top),
    )?;
    let after = positioned_caption_paragraphs(
        &text.below.iter().collect::<Vec<_>>(),
        cell.left,
        bottom,
        None,
    )?;
    let start = pdf_points_to_twips(b.x0 - cell.left)?;
    let end = pdf_points_to_twips(b.x1 - cell.left)?;
    let width = pdf_points_to_twips(cell.right - cell.left)?;
    if start >= end
        || (!text.left.is_empty() && start == 0)
        || (!text.right.is_empty() && end == width)
    {
        return None;
    }
    let mut widths = Vec::new();
    let mut cells = Vec::new();
    if start > 0 {
        widths.push(start);
        cells.push(side_cell(start, &text.left, cell.left, top)?);
    }
    let middle = lane_cell(end - start);
    let middle = positioned_caption_paragraphs(&[], b.x0, top, Some(b.y1))?
        .into_iter()
        .fold(middle, TableCell::add_paragraph)
        .add_table(docx_table_from_structured_table(
            child,
            b.x0,
            TablePlacement::Nested,
        ))
        .add_paragraph(page_end::empty_page(None));
    widths.push(end - start);
    cells.push(middle);
    if end < width {
        widths.push(width - end);
        cells.push(side_cell(width - end, &text.right, b.x1, top)?);
    }
    let table = Table::without_borders(vec![TableRow::new(cells).cant_split()])
        .set_borders(TableBorders::new().clear_all())
        .layout(TableLayoutType::Fixed)
        .margins(TableCellMargins::new().margin(0, 0, 0, 0))
        .width(width, WidthType::Dxa)
        .set_grid(widths);
    Some((before, table, after))
}

/// 一列内に原本の段落位置を保ち、空の列にも正規の段落を置く。
fn side_cell(
    width: usize,
    lines: &[StructuredTextLine],
    origin: f32,
    top: f32,
) -> Option<TableCell> {
    let cell = lane_cell(width);
    if lines.is_empty() {
        return Some(cell.add_paragraph(page_end::empty_page(None)));
    }
    let paragraphs =
        positioned_caption_paragraphs(&lines.iter().collect::<Vec<_>>(), origin, top, None)?;
    Some(paragraphs.into_iter().fold(cell, TableCell::add_paragraph))
}

/// 原本位置に対応する固定幅の列を、余白のない上寄せセルにする。
fn lane_cell(width: usize) -> TableCell {
    TableCell::new()
        .width(width, WidthType::Dxa)
        .vertical_align(VAlignType::Top)
}
