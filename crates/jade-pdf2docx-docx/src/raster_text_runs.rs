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
}

impl Attachment {
    /// 段に振り分けた行が、画像と同じ原本行かを返す。
    pub(super) fn matches(&self, line: &StructuredTextLine) -> bool {
        self.left == line.left_x && self.right == line.right_x && self.top == line.top_y
    }

    /// 同じ本文行に複数の画像を割り当てていないか確かめる。
    pub(super) fn same_line(&self, other: &Self) -> bool {
        self.left == other.left && self.right == other.right && self.top == other.top
    }

    /// 本文と同じ行に画像を入れ、左端に画像がある行は画像から組む。
    pub(super) fn paragraph(
        self,
        line: &mut StructuredTextLine,
        parsed: &ParsedDocument,
        payloads: &mut Option<Vec<Vec<u8>>>,
    ) -> Paragraph {
        let mut image = parsed.image_elements[self.index].clone();
        if let Some(payloads) = payloads {
            image.png_bytes = std::mem::take(&mut payloads[self.index]);
        }
        let image_x = image.bounds.x0;
        image.floating = false;
        line.alignment = ParagraphAlignment::Left;
        let mut prefix = Paragraph::new();
        if self.before_run == 0 {
            line.left_x = image_x;
        } else {
            prefix = line.runs[..self.before_run].iter().fold(prefix, |p, run| {
                p.add_run(docx_run_from_structured_run(run))
            });
        }
        let paragraph = prefix.add_run(Run::new().add_image(image_anchor::picture(image, None)));
        line.runs[self.before_run..]
            .iter()
            .fold(paragraph, |p, run| {
                p.add_run(docx_run_from_structured_run(run))
            })
    }
}

/// 行の約物に接し、原本文字と重ならない小さな画像を一つの本文行に対応させる。
pub(super) fn locate(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    layout: &BandLayout,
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
        || bounds.x1 - bounds.x0 > 0.45 * (right - left)
    {
        return None;
    }
    let mut rows = page.lines.iter().enumerate().filter_map(|(i, line)| {
        if layout.above.contains(&i)
            || layout.below.contains(&i)
            || line.left_x < left - 1.
            || line.right_x > right - size
        {
            return None;
        }
        let before_run = insertion_index(parsed, page.page, line, bounds, size)?;
        Some(Attachment {
            index,
            left: line.left_x,
            right: line.right_x,
            top: line.top_y,
            before_run,
        })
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

/// 左右の文字の元位置と終端約物を照合し、浮動図を本文に取り違えない。
fn insertion_index(
    parsed: &ParsedDocument,
    page: usize,
    line: &StructuredTextLine,
    bounds: ParsedBounds,
    size: f32,
) -> Option<usize> {
    let font = structured_line_max_font_size(line);
    let final_run = line.runs.last()?;
    if !punctuation(&final_run.text)
        || (line.top_y - bounds.y1).abs() > 0.3 * font
        || !(0.65 * font..=1.25 * font).contains(&size)
        || (line.right_x - bounds.x1).abs() > 1.1 * font
        || line
            .runs
            .iter()
            .any(|run| run.style.ruby.is_some() || run.style.source_anchor.is_some())
    {
        return None;
    }
    let at = line.runs.len() - 1;
    if at == 0 {
        return ((line.left_x - bounds.x1).abs() <= 0.25 * font).then_some(0);
    }
    if line.left_x >= bounds.x0 {
        return None;
    }
    let mut touches_left = false;
    let mut touches_right = false;
    for text in &parsed.text_elements {
        let b = normalized_bounds(text.bounds);
        if text.page != page
            || text.text.trim().is_empty()
            || (b.y1 - line.top_y).abs() > 0.3 * font
            || b.x1 < line.left_x - 1.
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
    (touches_left && touches_right).then_some(at)
}

/// 画像の直後に置く句読点・閉じ括弧を識別する。
fn punctuation(text: &str) -> bool {
    let mut chars = text.trim().chars();
    matches!(
        chars.next(),
        Some(')' | '）' | ']' | '］' | '」' | '』' | ',' | '，' | '、' | '.' | '．' | '。')
    ) && chars.next().is_none()
}
