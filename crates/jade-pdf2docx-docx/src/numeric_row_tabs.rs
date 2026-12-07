//! 罫線のない数表の行で、離れた欄を原本の横位置のタブへ置く。
use super::*;
use docx_rs::TabValueType;

/// 欄の間とみなす、字の大きさに対する空隙の倍率。
const CELL_GAP_EMS: f32 = 1.5;
/// 数表の行とみなす、数値の欄の最小の数。
const MIN_NUMERIC_CELLS: usize = 2;

/// 行の中の一つの欄。runの範囲と原本の左右端を持つ。
struct Cell {
    first_run: usize,
    x0: f32,
    x1: f32,
    numeric: bool,
    /// Wordで組んだときの見積もり幅（pt）。
    width: f32,
}

/// 数値の欄が二つ以上並ぶ行だけを、数値は右タブ、ほかは左タブで組む。
pub(super) fn paragraph(
    line: &StructuredTextLine,
    origin_twips: f64,
    end_twips: f64,
) -> Option<Paragraph> {
    if line.alignment != ParagraphAlignment::Left || line.runs.len() < MIN_NUMERIC_CELLS {
        return None;
    }
    let mut cells: Vec<Cell> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for (index, run) in line.runs.iter().enumerate() {
        let style = &run.style;
        let rect = style.source_rect?;
        let (x0, x1) = (rect.x0.min(rect.x1), rect.x0.max(rect.x1));
        if style.ruby.is_some()
            || style.baseline_offset.is_some()
            || style.placement.is_some()
            || style.source_stretch.is_some()
            || !style.font_size.is_finite()
            || style.font_size <= 0.
        {
            return None;
        }
        let starts_cell = cells
            .last()
            .is_none_or(|cell| x0 - cell.x1 > style.font_size * CELL_GAP_EMS);
        if starts_cell {
            cells.push(Cell {
                first_run: index,
                x0,
                x1,
                numeric: false,
                width: 0.,
            });
            texts.push(String::new());
        }
        let cell = cells.last_mut()?;
        cell.x1 = cell.x1.max(x1);
        let text = texts.last_mut()?;
        let body = if starts_cell && style.synthetic_separator {
            run.text.strip_prefix(' ').unwrap_or(&run.text)
        } else {
            &run.text
        };
        text.push_str(body);
        cell.width += estimated_width(body, style);
    }
    for (cell, text) in cells.iter_mut().zip(&texts) {
        cell.numeric = numeric_value(text);
    }
    if cells.len() < MIN_NUMERIC_CELLS
        || cells.iter().filter(|cell| cell.numeric).count() < MIN_NUMERIC_CELLS
    {
        return None;
    }
    // 各欄が前の欄の見積もり右端より後ろから始まり、行の右端を越えないことを確かめる。
    let mut previous_end = f64::from(cells[0].x0) * 20. + f64::from(cells[0].width) * 20.;
    let mut stops = Vec::new();
    for cell in &cells[1..] {
        let (position, align, start) = if cell.numeric {
            let end = f64::from(cell.x1) * 20.;
            (end, TabValueType::Right, end - f64::from(cell.width) * 20.)
        } else {
            let start = f64::from(cell.x0) * 20.;
            (start, TabValueType::Left, start)
        };
        let relative = (position - origin_twips).round();
        if relative <= 0. || start < previous_end + 20. {
            return None;
        }
        previous_end = start + f64::from(cell.width) * 20.;
        if previous_end.max(position) > end_twips {
            return None;
        }
        stops.push((cell.first_run, relative as usize, align));
    }
    let mut paragraph = Paragraph::new();
    let mut stops = stops.into_iter().peekable();
    for (index, run) in line.runs.iter().enumerate() {
        if let Some((_, position, align)) = stops.next_if(|(first, _, _)| *first == index) {
            paragraph = source_cell_tab_stops::add_tab(paragraph, position, align);
            let mut trimmed = run.clone();
            if trimmed.style.synthetic_separator {
                trimmed.text = trimmed
                    .text
                    .strip_prefix(' ')
                    .unwrap_or(&run.text)
                    .to_owned();
                trimmed.style.synthetic_separator = false;
            }
            paragraph = paragraph.add_run(docx_run_from_structured_run(&trimmed));
        } else {
            paragraph = paragraph.add_run(docx_run_from_structured_run(run));
        }
    }
    Some(paragraph)
}

/// 半角は半em、ほかは一emとして、原本の字間を加えた幅を見積もる。
fn estimated_width(text: &str, style: &StructuredTextStyle) -> f32 {
    let spacing = style.source_spacing.unwrap_or(0).max(0) as f32 / 20.;
    text.chars()
        .map(|c| {
            let em = if c.is_ascii() || ('\u{ff61}'..='\u{ff9f}').contains(&c) {
                0.5
            } else {
                1.
            };
            em * style.font_size + spacing
        })
        .sum()
}

/// 数字を含み、数字・桁区切り・符号・括弧だけからなる欄の値。
fn numeric_value(text: &str) -> bool {
    let body = text.trim();
    let digit = |c: char| c.is_ascii_digit() || ('０'..='９').contains(&c);
    body.chars().any(digit)
        && body.chars().all(|c| {
            digit(c)
                || c.is_whitespace()
                || matches!(
                    c,
                    ',' | '，'
                        | '.'
                        | '．'
                        | '△'
                        | '▲'
                        | '-'
                        | '－'
                        | '('
                        | ')'
                        | '（'
                        | '）'
                        | '%'
                        | '％'
                )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    fn run(text: &str, x0: f32, x1: f32, separator: bool) -> StructuredTextRun {
        StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_size: 8.,
                source_rect: Some(ParsedBounds {
                    x0,
                    y0: 100.,
                    x1,
                    y1: 108.,
                }),
                synthetic_separator: separator,
                ..StructuredTextStyle::default()
            },
        }
    }

    fn line(runs: Vec<StructuredTextRun>) -> StructuredTextLine {
        StructuredTextLine {
            top_y: 100.,
            left_x: runs[0].style.source_rect.unwrap().x0,
            right_x: runs.last().unwrap().style.source_rect.unwrap().x1,
            alignment: ParagraphAlignment::Left,
            text: runs.iter().map(|run| run.text.as_str()).collect(),
            runs,
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
        }
    }

    fn xml(paragraph: Paragraph) -> String {
        String::from_utf8(paragraph.build()).unwrap()
    }

    #[test]
    fn numbers_of_a_ruleless_table_row_go_to_right_tabs_at_their_source_ends() {
        let row = line(vec![
            run("割引料等", 40., 72., false),
            run(" 692", 150., 162., true),
            run(" 579", 210., 222., true),
            run(" 1,985", 270., 290., true),
        ]);
        let paragraph = xml(paragraph(&row, 800., 16_000.).unwrap());
        for end in [162., 222., 290.] {
            let position = (end * 20. - 800.) as usize;
            assert!(
                paragraph.contains(&format!(r#"<w:tab w:val="right" w:pos="{position}""#)),
                "{paragraph}"
            );
        }
        assert!(!paragraph.contains("> 692<"), "{paragraph}");
    }

    #[test]
    fn prose_with_a_few_numbers_keeps_its_runs() {
        let row = line(vec![
            run("令和8年", 40., 72., false),
            run(" 9月", 150., 162., true),
            run(" 2日", 210., 222., true),
        ]);
        assert!(paragraph(&row, 800., 16_000.).is_none());
    }

    #[test]
    fn columns_too_close_for_their_text_are_not_tabbed() {
        let row = line(vec![
            run("計", 40., 48., false),
            run(" 12,345,678", 70., 80., true),
            run(" 1", 95., 99., true),
            run(" 2", 120., 124., true),
        ]);
        assert!(paragraph(&row, 800., 16_000.).is_none());
    }
}
