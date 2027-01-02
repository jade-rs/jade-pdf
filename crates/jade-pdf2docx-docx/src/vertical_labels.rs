//! 表の細いセルに縦に組んだ見出し（貸借対照表の「資産の部」「負債及び純資産の部」など）を、
//! 1 列ごとに 1 つの文字片にまとめる。
//!
//! 見出しは 1 字ずつ、または縦に並んだ数字ずつの文字片で、2 列に折り返して組まれることが多い
//! （左の列「負債及び」、右の列「純資産の部」）。そのままでは同じ高さの字が横に 1 行として
//! 読まれ、「資の / 産部」のように崩れる。左右を縦罫線で閉じた幅 3.5 字以下のセルの中で、
//! 隣り合う列に縦に並んだ漢字・かなだけの文字片を、列ごとに上からつなぎ、左の列から並べる。
//! 列の範囲は [`native_table_text::vertical_label`] が縦に組むときに使う。

use super::*;

/// セルの幅の上限（字数）。
const MAX_CELL_EMS: f32 = 3.5;
/// 1 列の文字片の幅の上限（字数）。
const MAX_COLUMN_EMS: f32 = 1.25;
/// 縦に続く文字片の間の隙間の上限（字数）。
const MAX_GAP_EMS: f32 = 1.5;
/// 隣の列との隙間の上限（字数）。縦に組んだ列は字送りどおりに接している。
const MAX_COLUMN_GAP_EMS: f32 = 0.25;

fn is_label_char(ch: char) -> bool {
    matches!(ch as u32, 0x3041..=0x30FA | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF)
}

/// 縦に組んだ 1 列ぶんの文字片か（1 字、または字数ぶん縦に長い）。
fn is_vertical_piece(text: &ParsedTextElement) -> bool {
    is_column(&text.text, text.font_size, normalized_bounds(text.bounds))
}

/// 大きさ `font_size` の字 `text` が、範囲 `bounds` に縦に組んだ見出しの 1 列か。
pub(super) fn is_column(text: &str, font_size: f32, bounds: ParsedBounds) -> bool {
    let body = text.trim();
    let count = body.chars().count();
    let size = font_size.max(1.0);
    count > 0
        && body.chars().all(is_label_char)
        && bounds.x1 - bounds.x0 <= size * MAX_COLUMN_EMS
        && (count == 1 || bounds.y1 - bounds.y0 >= size * 0.8 * count as f32)
}

/// 文字片の中央の高さで、左右から最も近い縦罫線の x。
fn enclosing_rules(rules: &[ParsedBounds], bounds: &ParsedBounds) -> Option<(f32, f32)> {
    let y = (bounds.y0 + bounds.y1) / 2.0;
    let crossing = || rules.iter().filter(move |rule| rule.y0 < y && rule.y1 > y);
    let left = crossing()
        .map(|rule| rule.x0)
        .filter(|x| *x <= bounds.x0 + 0.5)
        .max_by(f32::total_cmp)?;
    let right = crossing()
        .map(|rule| rule.x0)
        .filter(|x| *x >= bounds.x1 - 0.5)
        .min_by(f32::total_cmp)?;
    Some((left, right))
}

/// 横書きのページの表の細いセルに縦に組んだ見出しを、1 列ごとに 1 つの文字片にまとめる。
pub(super) fn merge(parsed: &mut ParsedDocument) {
    merge_where(parsed, |_| true);
}

/// ページ `page` の範囲 `area` の中にある、縦に組んだ見出しだけをまとめる（縦書きのページの中の
/// 横書きの囲み。範囲の外の縦書きの本文の字は見出しの字として扱わない）。
pub(super) fn merge_within(parsed: &mut ParsedDocument, page: usize, area: ParsedBounds) {
    merge_where(parsed, |text| {
        let bounds = normalized_bounds(text.bounds);
        text.page == page
            && bounds.x0 >= area.x0
            && bounds.x1 <= area.x1
            && bounds.y0 >= area.y0
            && bounds.y1 <= area.y1
    });
}

/// `eligible` を満たす文字片のうち、細いセルに縦に組んだ見出しを、1 列ごとに 1 つの文字片に
/// まとめる。
fn merge_where(parsed: &mut ParsedDocument, eligible: impl Fn(&ParsedTextElement) -> bool) {
    let mut rules = BTreeMap::<usize, Vec<ParsedBounds>>::new();
    let mut floors = BTreeMap::<usize, Vec<ParsedBounds>>::new();
    for graphic in &parsed.graphics {
        let bounds = normalized_bounds(graphic.bounds);
        if is_vertical_line(&bounds) {
            rules.entry(graphic.page).or_default().push(bounds);
        } else if is_horizontal_line(&bounds) {
            floors.entry(graphic.page).or_default().push(bounds);
        }
    }
    // (ページ, 左の罫線, 右の罫線) ごとの、縦に組んだ文字片の添字。
    let mut cells = BTreeMap::<(usize, i32, i32), Vec<usize>>::new();
    for (index, text) in parsed.text_elements.iter().enumerate() {
        if !is_vertical_piece(text) || !eligible(text) {
            continue;
        }
        let Some(page_rules) = rules.get(&text.page) else {
            continue;
        };
        let bounds = normalized_bounds(text.bounds);
        let Some((left, right)) = enclosing_rules(page_rules, &bounds) else {
            continue;
        };
        if right - left > text.font_size.max(1.0) * MAX_CELL_EMS {
            continue;
        }
        cells
            .entry((text.page, (left * 10.0) as i32, (right * 10.0) as i32))
            .or_default()
            .push(index);
    }
    let mut merged = Vec::new();
    let mut absorbed = BTreeSet::new();
    for ((page, left, right), mut members) in cells {
        let (left, right) = (left as f32 / 10.0, right as f32 / 10.0);
        let elements = &parsed.text_elements;
        let bounds = |index: usize| normalized_bounds(elements[index].bounds);
        members.sort_by(|a, b| bounds(*b).y1.total_cmp(&bounds(*a).y1));
        // 縦に続く文字片のまとまり。
        let mut stacks: Vec<Vec<usize>> = Vec::new();
        for index in members {
            let size = elements[index].font_size.max(1.0);
            let top = bounds(index).y1;
            match stacks.last_mut().filter(|stack| {
                let bottom = stack
                    .iter()
                    .map(|member| bounds(*member).y0)
                    .fold(f32::INFINITY, f32::min);
                // セルを横切る横罫線があれば、別のセルの見出し。
                let divided = floors.get(&page).is_some_and(|floors| {
                    floors.iter().any(|floor| {
                        floor.y0 > top
                            && floor.y0 < bottom
                            && floor.x0 <= left + 1.0
                            && floor.x1 >= right - 1.0
                    })
                });
                top >= bottom - size * MAX_GAP_EMS && !divided
            }) {
                Some(stack) => stack.push(index),
                None => stacks.push(vec![index]),
            }
        }
        for stack in stacks {
            let Some(columns) = label(elements, &stack, page, left, right) else {
                continue;
            };
            absorbed.extend(stack);
            merged.extend(columns);
        }
    }
    if merged.is_empty() {
        return;
    }
    let mut kept = std::mem::take(&mut parsed.text_elements)
        .into_iter()
        .enumerate()
        .filter(|(index, _)| !absorbed.contains(index))
        .map(|(_, text)| text)
        .collect::<Vec<_>>();
    kept.extend(merged);
    parsed.text_elements = kept;
}

/// 縦に続く文字片のまとまりが、隣り合う列に組んだ見出しなら、列ごとに上から読んだ文字片を
/// 左の列から返す。セルの中にほかの文字があれば、見出しとはみなさない。
fn label(
    elements: &[ParsedTextElement],
    stack: &[usize],
    page: usize,
    left: f32,
    right: f32,
) -> Option<Vec<ParsedTextElement>> {
    let bounds = |index: usize| normalized_bounds(elements[index].bounds);
    let first = &elements[*stack.first()?];
    let size = first.font_size.max(1.0);
    let top = stack.iter().map(|i| bounds(*i).y1).fold(f32::MIN, f32::max);
    let bottom = stack.iter().map(|i| bounds(*i).y0).fold(f32::MAX, f32::min);
    let others = elements.iter().enumerate().any(|(index, text)| {
        let b = normalized_bounds(text.bounds);
        let x = (b.x0 + b.x1) / 2.0;
        let y = (b.y0 + b.y1) / 2.0;
        text.page == page
            && !stack.contains(&index)
            && !text.text.trim().is_empty()
            && x > left
            && x < right
            && y > bottom
            && y < top
    });
    if others {
        return None;
    }
    // 列（x0 の近い文字片）に分ける。
    let mut columns: Vec<Vec<usize>> = Vec::new();
    let mut ordered = stack.to_vec();
    ordered.sort_by(|a, b| bounds(*a).x0.total_cmp(&bounds(*b).x0));
    for index in ordered {
        match columns
            .last_mut()
            .filter(|column| (bounds(column[0]).x0 - bounds(index).x0).abs() <= 1.0)
        {
            Some(column) => column.push(index),
            None => columns.push(vec![index]),
        }
    }
    // 1 列だけなら、字数ぶん縦に長い文字片（「及び」「純資産」）を含む、区分の見出し（…の部）。
    let tall = stack
        .iter()
        .any(|&index| elements[index].text.trim().chars().count() >= 2);
    let mut top_down = stack.to_vec();
    top_down.sort_by(|a, b| bounds(*b).y1.total_cmp(&bounds(*a).y1));
    let reading = top_down
        .iter()
        .map(|&index| elements[index].text.trim())
        .collect::<String>();
    // 1 字ずつ縦に並べた見出しは、「…の部」と読めるものだけ（「資 / 産 / の / 部」）。
    let section =
        reading.ends_with('部') && (tall || (reading.ends_with("の部") && stack.len() >= 4));
    if columns.len() < 2 && !(section && stack.len() >= 2) {
        return None;
    }
    let column_right = |column: &[usize]| {
        column
            .iter()
            .map(|i| bounds(*i).x1)
            .fold(f32::MIN, f32::max)
    };
    let adjacent = columns.windows(2).all(|pair| {
        let gap = bounds(pair[1][0]).x0 - column_right(&pair[0]);
        gap >= -size * 0.2 && gap <= size * MAX_COLUMN_GAP_EMS
    });
    // 隣の列と高さが重ならなければ、同じ見出しの折り返しではない。
    let overlapping = columns.windows(2).all(|pair| {
        let span = |column: &[usize]| {
            (
                column
                    .iter()
                    .map(|i| bounds(*i).y0)
                    .fold(f32::MAX, f32::min),
                column
                    .iter()
                    .map(|i| bounds(*i).y1)
                    .fold(f32::MIN, f32::max),
            )
        };
        let (a0, a1) = span(&pair[0]);
        let (b0, b1) = span(&pair[1]);
        a0 < b1 && b0 < a1
    });
    if !adjacent || !overlapping {
        return None;
    }
    Some(
        columns
            .into_iter()
            .map(|mut column| {
                column.sort_by(|a, b| bounds(*b).y1.total_cmp(&bounds(*a).y1));
                let mut area = bounds(column[0]);
                for &index in &column {
                    let own = bounds(index);
                    area.x0 = area.x0.min(own.x0);
                    area.y0 = area.y0.min(own.y0);
                    area.x1 = area.x1.max(own.x1);
                    area.y1 = area.y1.max(own.y1);
                }
                ParsedTextElement {
                    bounds: area,
                    text: column.iter().map(|&i| elements[i].text.trim()).collect(),
                    baseline_y: None,
                    ..first.clone()
                }
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(text: &str, x0: f32, y0: f32, height: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0,
                x1: x0 + 7.7,
                y1: y0 + height,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: text.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    fn rule(x: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0: 600.0,
                x1: x,
                y1: 720.0,
            },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    fn document(texts: Vec<ParsedTextElement>) -> ParsedDocument {
        ParsedDocument {
            quality: Default::default(),
            path: "sheet.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![jade_pdf2docx_parser::ParsedPage {
                page_number: 0,
                width: 595.0,
                height: 842.0,
                rotation: 0,
            }],
            graphics: vec![rule(230.5), rule(255.8), rule(320.0)],
            fills: Vec::new(),
            text_elements: texts,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        }
    }

    fn texts(parsed: &ParsedDocument) -> Vec<&str> {
        parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect()
    }

    /// 2 列に折り返した縦の見出しは、列ごとに上から順に読み、左の列から並べる。列の範囲は残す。
    #[test]
    fn a_label_wrapped_into_two_columns_reads_column_by_column() {
        let mut parsed = document(vec![
            glyph("負", 235.0, 667.3, 7.5),
            glyph("債", 235.0, 651.4, 7.5),
            glyph("及", 235.0, 635.4, 7.5),
            glyph("び", 235.0, 619.9, 7.5),
            glyph("純資産", 243.0, 643.5, 31.3),
            glyph("の", 243.0, 631.8, 7.5),
            glyph("部", 243.0, 619.5, 7.5),
            glyph("流動負債", 258.2, 675.9, 7.4),
        ]);
        merge(&mut parsed);
        assert_eq!(texts(&parsed), ["流動負債", "負債及び", "純資産の部"]);
        let columns = parsed.text_elements[1..]
            .iter()
            .map(|text| (text.bounds.x0, text.bounds.y0, text.bounds.y1))
            .collect::<Vec<_>>();
        assert_eq!(columns, [(235.0, 619.9, 674.8), (243.0, 619.5, 674.8)]);
    }

    /// 1 列に縦に組んだ区分の見出し（縦に長い「及び」「純資産」を含む）もつなぐ。
    #[test]
    fn a_section_label_in_one_column_is_joined() {
        let mut parsed = document(vec![
            glyph("負債", 235.0, 690.0, 15.5),
            glyph("及び", 235.0, 672.0, 15.5),
            glyph("純資産", 235.0, 646.0, 23.5),
            glyph("の", 235.0, 636.0, 7.5),
            glyph("部", 235.0, 626.0, 7.5),
        ]);
        merge(&mut parsed);
        assert_eq!(texts(&parsed), ["負債及び純資産の部"]);
    }

    /// 1 字ずつ縦に並べた「…の部」もつなぐ。
    #[test]
    fn a_section_label_one_letter_per_line_is_joined() {
        let mut parsed = document(vec![
            glyph("資", 235.0, 690.0, 7.5),
            glyph("産", 235.0, 676.0, 7.5),
            glyph("の", 235.0, 662.0, 7.5),
            glyph("部", 235.0, 648.0, 7.5),
        ]);
        merge(&mut parsed);
        assert_eq!(texts(&parsed), ["資産の部"]);
    }

    /// 官報 0012：縦書きのページの中の横書きの囲み（決算公告）の表の見出し「負債及び純資産の部」は、
    /// 囲みの範囲の中だけでつなぐ。範囲の外の縦の字（縦書きの本文）はそのままにする。
    #[test]
    fn a_label_inside_the_area_is_joined_and_letters_outside_are_kept() {
        let mut parsed = document(vec![
            glyph("負", 235.0, 667.3, 7.5),
            glyph("債", 235.0, 651.4, 7.5),
            glyph("及", 235.0, 635.4, 7.5),
            glyph("び", 235.0, 619.9, 7.5),
            glyph("純資産", 243.0, 643.5, 31.3),
            glyph("の", 243.0, 631.8, 7.5),
            glyph("部", 243.0, 619.5, 7.5),
            glyph("資", 235.0, 710.0, 7.5),
            glyph("産", 235.0, 700.0, 7.5),
            glyph("の", 235.0, 690.0, 7.5),
            glyph("部", 235.0, 680.0, 7.5),
        ]);
        let area = ParsedBounds {
            x0: 225.0,
            y0: 600.0,
            x1: 330.0,
            y1: 676.0,
        };
        merge_within(&mut parsed, 0, area);
        assert_eq!(
            texts(&parsed),
            ["資", "産", "の", "部", "負債及び", "純資産の部"]
        );
    }

    /// 縦罫線で閉じた細いセルにない字や、1 列だけの字はそのままにする。
    #[test]
    fn letters_outside_a_narrow_cell_are_kept() {
        let mut parsed = document(vec![
            glyph("資", 260.0, 667.3, 7.5),
            glyph("産", 268.0, 667.3, 7.5),
            glyph("負", 260.0, 651.4, 7.5),
            glyph("債", 268.0, 651.4, 7.5),
            glyph("甲", 235.0, 667.3, 7.5),
            glyph("乙", 235.0, 651.4, 7.5),
        ]);
        merge(&mut parsed);
        assert_eq!(texts(&parsed), ["資", "産", "負", "債", "甲", "乙"]);
    }
}
