//! 横長の段組原本で、文字と同じ高さに挿入されたラスター文字を行内へ戻す。
use super::*;

/// 確認済みの本文行と、その行に挿入する画像の位置。
#[derive(Clone, Copy)]
pub(super) struct Attachment {
    /// 解析済みの画像と所有PNGに共通する番号。
    pub(super) index: usize,
    /// 段に分けても変わらない原本行の左端。
    left: f32,
    /// 原本行の右端。
    right: f32,
    /// 原本行の上端。
    top: f32,
    /// この番号の文字runの直前に描画runを入れる。
    before_run: usize,
    /// 表のセルに属する場合の、原本表と表示段落の位置。
    cell: Option<CellLine>,
}

/// 原本表のセルにある表示段落の位置。
#[derive(Clone, Copy)]
struct CellLine {
    /// 原本表の外接矩形。
    table: ParsedBounds,
    /// 原本表の行番号。
    row: usize,
    /// 行内のセル番号。
    column: usize,
    /// セル内の表示段落番号。
    paragraph: usize,
}

impl Attachment {
    /// 段に振り分けた行が、画像と同じ原本行かを返す。
    pub(super) fn matches(&self, line: &StructuredTextLine) -> bool {
        self.cell.is_none()
            && self.left == line.left_x
            && self.right == line.right_x
            && self.top == line.top_y
    }

    /// 同じ本文行に複数の画像を割り当てていないか確かめる。
    pub(super) fn same_line(&self, other: &Self) -> bool {
        self.left == other.left && self.right == other.right && self.top == other.top
    }

    /// 出力表の原本段落にもとからある書式を残し、文字runの間に画像を入れる。
    pub(super) fn add_to_table(
        self,
        source: &PositionedTable,
        output: &mut Table,
        parsed: &ParsedDocument,
        payloads: &mut Option<Vec<Vec<u8>>>,
    ) -> Result<(), ConvertError> {
        if let Some(cell) = self.cell.filter(|cell| cell.table == source.bounds) {
            let paragraph = cell
                .output_paragraph(output)
                .filter(|p| self.before_run < p.children.len())
                .ok_or_else(|| {
                    ConvertError::Pack("missing raster text paragraph in source table".into())
                })?;
            paragraph.children.insert(
                self.before_run,
                docx_rs::ParagraphChild::Run(Box::new(self.image_run(parsed, payloads))),
            );
            // 代替fontによる折り返しが増えても、セル末尾の画像と文字を切らない。
            let docx_rs::TableChild::TableRow(row) = &mut output.rows[cell.row];
            row.property = std::mem::take(&mut row.property).height_rule(HeightRule::AtLeast);
        }
        Ok(())
    }

    /// 元のPNGと表示寸法を使った行内画像runを組む。
    fn image_run(self, parsed: &ParsedDocument, payloads: &mut Option<Vec<Vec<u8>>>) -> Run {
        let mut image = parsed.image_elements[self.index].clone();
        if let Some(payloads) = payloads {
            image.png_bytes = std::mem::take(&mut payloads[self.index]);
        }
        image.floating = false;
        image.rotation_degrees = 0;
        Run::new().add_image(image_anchor::picture(image, None))
    }

    /// 本文と同じ行に画像を入れ、左端に画像がある行は画像から組む。
    pub(super) fn paragraph(
        self,
        line: &mut StructuredTextLine,
        parsed: &ParsedDocument,
        payloads: &mut Option<Vec<Vec<u8>>>,
    ) -> Paragraph {
        line.alignment = ParagraphAlignment::Left;
        let mut prefix = Paragraph::new();
        if self.before_run == 0 {
            line.left_x = parsed.image_elements[self.index].bounds.x0;
        } else {
            prefix = line.runs[..self.before_run].iter().fold(prefix, |p, run| {
                p.add_run(docx_run_from_structured_run(run))
            });
        }
        let paragraph = prefix.add_run(self.image_run(parsed, payloads));
        line.runs[self.before_run..]
            .iter()
            .fold(paragraph, |p, run| {
                p.add_run(docx_run_from_structured_run(run))
            })
    }
}

impl CellLine {
    /// 元のセルの表示段落だけを書き換える。
    fn output_paragraph(self, output: &mut Table) -> Option<&mut Paragraph> {
        let docx_rs::TableChild::TableRow(row) = output.rows.get_mut(self.row)?;
        let docx_rs::TableRowChild::TableCell(cell) = row.cells.get_mut(self.column)?;
        match cell.children.get_mut(self.paragraph)? {
            docx_rs::TableCellContent::Paragraph(paragraph) => Some(paragraph),
            _ => None,
        }
    }
}

/// 行の約物に接し、原本文字と重ならない小さな画像を一つの本文行に対応させる。
pub(super) fn locate(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    layout: &BandLayout,
    tables: &[PositionedTable],
    index: usize,
    left: f32,
    right: f32,
) -> Option<Attachment> {
    let source = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page.page)?;
    let image = &parsed.image_elements[index];
    let bounds = image.bounds;
    let size = bounds.y1 - bounds.y0;
    if !matches!(source.rotation.rem_euclid(360), 90 | 270)
        || image.first_page_paint
        || image_anchor::upright_extent(image).is_none()
        || bounds.x0 <= left
        || bounds.x1 > right - 2.
        || bounds.x1 - bounds.x0 < 1.5 * size
    {
        return None;
    }
    let mut owners = tables.iter().filter(|table| {
        table.page == page.page
            && bounds_overlap_with_tolerance(normalized_bounds(table.bounds), bounds, 0.)
    });
    if let Some(table) = owners.next() {
        if owners.next().is_some()
            || !table.nested_tables.is_empty()
            || table.vertical_notice.is_some()
        {
            return None;
        }
        return locate_in_table(parsed, page.page, table, index, bounds, size);
    }

    let mut rows = page.lines.iter().enumerate().filter_map(|(i, line)| {
        if layout.above.contains(&i) || layout.below.contains(&i) || line.left_x < left - 1. {
            return None;
        }
        let before_run = insertion_index(parsed, page.page, line, bounds, size)?;
        let wide = bounds.x1 - bounds.x0 > 0.45 * (right - left);
        if wide {
            if before_run != 0
                || line.right_x > right - 2.
                || !page.lines.iter().any(|previous| {
                    (previous.left_x - bounds.x0).abs() <= 0.5
                        && previous.right_x < right
                        && (size..=2. * size).contains(&(previous.top_y - line.top_y))
                        && previous.text.trim_end().ends_with([':', '：'])
                })
            {
                return None;
            }
        } else if line.right_x > right - size {
            return None;
        }
        Some(attachment(index, line, before_run, None))
    });
    let attachment = rows.next()?;
    (rows.next().is_none()
        && page
            .lines
            .iter()
            .filter(|line| attachment.matches(line))
            .count()
            == 1)
        .then_some(attachment)
}

/// 同じ段の一つのセルだけに収まり、編集可能な表示段落があるラスター文字を探す。
fn locate_in_table(
    parsed: &ParsedDocument,
    page: usize,
    table: &PositionedTable,
    index: usize,
    bounds: ParsedBounds,
    size: f32,
) -> Option<Attachment> {
    let model = table.docx_table.as_ref()?;
    let mut candidates = table
        .native_cells
        .iter()
        .enumerate()
        .flat_map(|(row, cells)| {
            cells.iter().enumerate().filter_map(move |(column, cell)| {
                let model_cell = model.rows.get(row)?.get(column)?;
                if model_cell.vertical_merge.is_some() {
                    return None;
                }
                let mut rows = native_table_text::raster_lines(cell.as_ref()?, bounds)?
                    .iter()
                    .enumerate()
                    .filter_map(|(paragraph, line)| {
                        let before_run = insertion_index(parsed, page, line, bounds, size)?;
                        (before_run > 0).then_some(attachment(
                            index,
                            line,
                            before_run,
                            Some(CellLine {
                                table: table.bounds,
                                row,
                                column,
                                paragraph,
                            }),
                        ))
                    });
                let row = rows.next()?;
                rows.next().is_none().then_some(row)
            })
        });
    let candidate = candidates.next()?;
    candidates.next().is_none().then_some(candidate)
}

/// 同じ原本行を段に分けたあとにも照合できる情報を保存する。
fn attachment(
    index: usize,
    line: &StructuredTextLine,
    before_run: usize,
    cell: Option<CellLine>,
) -> Attachment {
    Attachment {
        index,
        left: line.left_x,
        right: line.right_x,
        top: line.top_y,
        before_run,
        cell,
    }
}

/// 左右の文字の元位置と終端約物を照合し、浮動図を本文に取り違えない。
fn insertion_index(
    parsed: &ParsedDocument,
    page: usize,
    line: &StructuredTextLine,
    bounds: ParsedBounds,
    size: f32,
) -> Option<usize> {
    let font = structured_line_max_font_size(line);
    let at = line.runs.iter().position(|run| {
        run.style
            .source_rect
            .is_some_and(|rect| rect.x0 >= bounds.x1 - 0.25 * font)
    })?;
    if !closing_punctuation(&line.runs[at].text)
        || (line.top_y - bounds.y1).abs() > 0.3 * font
        || !(0.65 * font..=1.25 * font).contains(&size)
        || line.runs[at..]
            .iter()
            .any(|run| !closing_punctuation(&run.text))
        || line
            .runs
            .iter()
            .any(|run| run.style.ruby.is_some() || run.style.source_anchor.is_some())
    {
        return None;
    }
    if at == 0 && (line.left_x - bounds.x1).abs() > 0.25 * font {
        return None;
    }
    if at > 0 && line.left_x >= bounds.x0 {
        return None;
    }
    let mut touches_left = false;
    let mut touches_right = false;
    for text in &parsed.text_elements {
        let b = normalized_bounds(text.bounds);
        if text.page != page
            || text.text.trim().is_empty()
            || (b.y1 - line.top_y).abs() > 0.3 * font
            || b.x1 < line.left_x.min(bounds.x0) - 1.
            || b.x0 > line.right_x + 1.
        {
            continue;
        }
        if b.x1 > bounds.x0 + 0.75 && b.x0 < bounds.x1 - 0.75 {
            return None;
        }
        touches_left |= (b.x1 - bounds.x0).abs() <= 0.6 * font;
        touches_right |= (b.x0 - bounds.x1).abs() <= 0.25 * font && punctuation(&text.text);
    }
    ((at == 0 || touches_left) && touches_right).then_some(at)
}

/// 閉じ括弧・句読点で始まる断片（「）⒞」など）を識別する。
fn closing_punctuation(text: &str) -> bool {
    text.trim()
        .chars()
        .next()
        .is_some_and(|first| punctuation(&first.to_string()))
}

/// 画像の直後に置く句読点・閉じ括弧を識別する。
fn punctuation(text: &str) -> bool {
    let mut chars = text.trim().chars();
    matches!(
        chars.next(),
        Some(')' | '）' | ']' | '］' | '」' | '』' | ',' | '，' | '、' | '.' | '．' | '。')
    ) && chars.next().is_none()
}
