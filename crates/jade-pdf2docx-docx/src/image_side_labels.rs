//! 縦長の紙を 270 度回して横長に見せるページ（官報の号外の表紙など）で、図の横に横倒しで
//! 組んだ添え書き（題字の横の「発行 内閣府」など）を、図と同じ行の btLr のセルに置く。
//!
//! 添え書きは表示の向きでは下から上へ読む細い列なので、本文の行にすると図の下に積まれ、
//! 図の横の高さが本文の前の空きに足される（官報 第1775号の目次がページの下を越える）。

use super::*;
use docx_rs::{LineSpacingType, TextDirectionType};

/// 図の横の添え書き。列は原本の左から、列の中の字は下から並べる。
pub(super) struct Labels {
    /// 下から上へ読む列ごとの字。
    columns: Vec<Vec<ParsedTextElement>>,
    /// 添え書きの字全体の範囲。
    bounds: ParsedBounds,
}

impl Labels {
    /// 添え書きの下端の y 座標。
    pub(super) fn bottom(&self) -> f32 {
        self.bounds.y0
    }
}

/// 添え書きとみなす、図の右端から列の左端までの空きの上限（字の大きさに対する比）。
const MAX_GAP_EMS: f32 = 2.0;

/// 270 度回したページの図ごとに、その右に並ぶ横倒しの行を本文から外し、添え書きとして返す。
pub(super) fn take(
    blocks: &mut Vec<StructuredBlock>,
    parsed: &ParsedDocument,
    page: usize,
) -> BTreeMap<usize, Labels> {
    let rotated = parsed
        .pages
        .iter()
        .any(|source| source.page_number == page && source.rotation.rem_euclid(360) == 270);
    let mut taken = BTreeMap::new();
    if !rotated {
        return taken;
    }
    let images = blocks
        .iter()
        .filter_map(|block| match block {
            StructuredBlock::Image {
                image, image_index, ..
            } => Some((*image_index, normalized_bounds(image.bounds))),
            _ => None,
        })
        .collect::<Vec<_>>();
    for (image_index, image) in images {
        let paragraph_lines = || {
            blocks
                .iter()
                .enumerate()
                .filter_map(|(index, block)| match block {
                    StructuredBlock::Paragraph { line, .. } if within_height(line, &image) => {
                        Some((index, line))
                    }
                    _ => None,
                })
        };
        // 図の右の近くに、横倒しに積んだ字の列がある。
        let columns = paragraph_lines()
            .filter(|(_, line)| {
                let size = structured_line_max_font_size(line).max(1.0);
                sideways_chars(line) >= MIN_LABEL_CHARS
                    && narrow(line)
                    && line.left_x >= image.x1 - 0.5
                    && line.left_x - image.x1 <= MAX_GAP_EMS * size
            })
            .collect::<Vec<_>>();
        if columns.is_empty() {
            continue;
        }
        let left = columns
            .iter()
            .map(|(_, line)| line.left_x)
            .fold(f32::INFINITY, f32::min);
        let right = columns
            .iter()
            .map(|(_, line)| line.right_x)
            .fold(f32::NEG_INFINITY, f32::max);
        // 列の端に添えた括弧などの 1・2 字の行は、列の横の範囲に重なるものだけ。
        let (beside, lines): (Vec<_>, Vec<_>) = paragraph_lines()
            .filter(|(_, line)| {
                columns
                    .iter()
                    .any(|(_, column)| std::ptr::eq(*column, *line))
                    || (sideways_chars(line) <= 2 && line.left_x < right && line.right_x > left)
            })
            .unzip();
        let Some(labels) = collect(parsed, page, &lines) else {
            continue;
        };
        for index in beside.into_iter().rev() {
            blocks.remove(index);
        }
        taken.insert(image_index, labels);
    }
    taken
}

/// 添え書きの列とみなす行の字数の下限。括弧だけの行は列に添えたものに限る。
const MIN_LABEL_CHARS: usize = 4;

/// 行が図の高さの中（上下に 1 字分の余裕）にあるか。行の上端は図の上端から 1 字分の上まで、
/// 行の下端（上端から 1 字分の下）は図の下端から 1 字分の下まで。
fn within_height(line: &StructuredTextLine, image: &ParsedBounds) -> bool {
    let size = structured_line_max_font_size(line).max(1.0);
    line.top_y <= image.y1 + size && line.top_y >= image.y0
}

/// 行の幅が、字数を横に並べた長さよりずっと狭い（横倒しの字を縦に積んだ）か。
fn narrow(line: &StructuredTextLine) -> bool {
    let size = structured_line_max_font_size(line).max(1.0);
    line.right_x - line.left_x <= MAX_SIDEWAYS_WIDTH_RATIO * sideways_chars(line) as f32 * size
}

/// 行の空白でない字の数。
fn sideways_chars(line: &StructuredTextLine) -> usize {
    line.text.chars().filter(|ch| !ch.is_whitespace()).count()
}

/// 行の範囲にある原本の字を、x の近い字ごとの列にまとめる。
fn collect(parsed: &ParsedDocument, page: usize, lines: &[&StructuredTextLine]) -> Option<Labels> {
    let left = lines
        .iter()
        .map(|line| line.left_x)
        .fold(f32::INFINITY, f32::min);
    let right = lines
        .iter()
        .map(|line| line.right_x)
        .fold(f32::NEG_INFINITY, f32::max);
    let top = lines
        .iter()
        .map(|line| line.top_y)
        .fold(f32::NEG_INFINITY, f32::max);
    let bottom = lines
        .iter()
        .map(|line| line.top_y - structured_line_max_font_size(line))
        .fold(f32::INFINITY, f32::min);
    let mut texts = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page && !text.text.trim().is_empty())
        .filter(|text| {
            let bounds = normalized_bounds(text.bounds);
            let (x, y) = ((bounds.x0 + bounds.x1) / 2.0, (bounds.y0 + bounds.y1) / 2.0);
            (left - 0.5..=right + 0.5).contains(&x) && (bottom - 0.5..=top + 0.5).contains(&y)
        })
        .cloned()
        .collect::<Vec<_>>();
    if texts.is_empty() {
        return None;
    }
    texts.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
    let mut columns: Vec<Vec<ParsedTextElement>> = Vec::new();
    for text in texts {
        match columns.last_mut() {
            Some(column) if text.bounds.x0 - column[0].bounds.x0 <= 0.5 * text.font_size => {
                column.push(text);
            }
            _ => columns.push(vec![text]),
        }
    }
    for column in &mut columns {
        column.sort_by(|a, b| a.bounds.y0.total_cmp(&b.bounds.y0));
    }
    let bounds = columns
        .iter()
        .flatten()
        .map(|text| normalized_bounds(text.bounds))
        .reduce(|a, b| ParsedBounds {
            x0: a.x0.min(b.x0),
            y0: a.y0.min(b.y0),
            x1: a.x1.max(b.x1),
            y1: a.y1.max(b.y1),
        })?;
    Some(Labels { columns, bounds })
}

/// 図の段落と添え書きの btLr のセルを並べた 1 行の表を作る。図のセルは段の左端から
/// 添え書きの左端まで、行の高さは図と添え書きを合わせた高さ。
pub(super) fn table(
    picture: Paragraph,
    image: &ParsedBounds,
    labels: &Labels,
    origin_x: f32,
) -> Table {
    let twips = |points: f32| (points.max(0.0) * 20.0).round() as usize;
    let mut label_width = 0;
    let paragraphs = labels
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            let size = column.iter().map(|text| text.font_size).fold(0.0, f32::max);
            let pitch = labels
                .columns
                .get(index + 1)
                .map_or(size, |next| next[0].bounds.x0 - column[0].bounds.x0);
            let line = twips(pitch.max(size));
            label_width += line;
            let row = column.iter().collect::<Vec<_>>();
            structured_text_runs_from_row(&row, &[])
                .iter()
                .fold(Paragraph::new(), |paragraph, run| {
                    paragraph.add_run(docx_run_from_structured_run(run))
                })
                .line_spacing(
                    LineSpacing::new()
                        .before(0)
                        .after(0)
                        .line(line as i32)
                        .line_rule(LineSpacingType::Exact),
                )
        })
        .collect::<Vec<_>>();
    let image_width = twips(labels.bounds.x0 - origin_x);
    let height = twips(image.y1.max(labels.bounds.y1) - image.y0.min(labels.bounds.y0));
    let label_cell = paragraphs.into_iter().fold(
        TableCell::new()
            .width(label_width, WidthType::Dxa)
            .text_direction(TextDirectionType::BtLr)
            .clear_all_border(),
        TableCell::add_paragraph,
    );
    Table::without_borders(vec![
        TableRow::new(vec![
            TableCell::new()
                .width(image_width, WidthType::Dxa)
                .clear_all_border()
                .add_paragraph(picture),
            label_cell,
        ])
        .row_height(height as f32)
        .height_rule(HeightRule::Exact),
    ])
    .set_grid(vec![image_width, label_width])
    .width(image_width + label_width, WidthType::Dxa)
    .layout(TableLayoutType::Fixed)
    .margins(TableCellMargins::new().margin(0, 0, 0, 0))
}
