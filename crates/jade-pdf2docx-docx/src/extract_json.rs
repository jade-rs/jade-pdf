//! 読み取った行・表・画像を、Adobe PDF Extract APIと同じ項目名のJSONで受け渡す。
use super::*;
use jade_pdf2docx_parser::{
    ExtractAttributes, ExtractDocument, ExtractElement, ExtractFont, ExtractMetadata, ExtractPage,
    ExtractVersion, read_extract_json, read_pdf_properties, write_extract_json,
};
use std::{
    fs::File,
    io::{BufWriter, Seek},
    path::Path,
};

/// PDFの行・表・画像を、構造の場所と位置を付けてJSONへ保存する。
/// 罫線や字間の細かい根拠は残らないので、同じDOCXを再現するには専用形式を使う。
pub fn export_pdf_to_extract_json(
    input: &Path,
    output: &Path,
    options: &ParseOptions,
) -> Result<QualityReport, ConvertError> {
    conversion_control::check(options)?;
    output::validate_distinct_paths(input, output)?;
    let (parsed, spacing) = parse_pdf_for_word_with_spacing(input, options)?;
    save(input, output, options, parsed, &spacing)
}

/// OCRが必要な範囲を認識し、認識した行も本文としてJSONへ保存する。
/// 認識の条件とcallbackの責任は、DOCXへ直接変換する関数と同じにする。
pub fn export_pdf_to_extract_json_with_bounded_region_ocr_content(
    input: &Path,
    output: &Path,
    options: &ParseOptions,
    limits: &PageOcrLimits,
    recognize: impl FnMut(PageOcrRaster) -> Result<OcrPageContent, String>,
) -> Result<QualityReport, ConvertError> {
    conversion_control::check(options)?;
    output::validate_distinct_paths(input, output)?;
    let source = page_ocr::recognize_source(input, options, Some(limits), true, true, recognize)?;
    let quality = source.quality();
    page_ocr::reject(&source.parsed, &quality, options)?;
    let mut parsed = source.parsed;
    parsed.quality = quality;
    for entry in &source.recognition {
        for line in &entry.lines {
            let Some(bounds) = line.bounds else { continue };
            parsed.text_elements.push(ParsedTextElement {
                source_background: None,
                baseline_y: None,
                page: entry.page,
                bounds,
                font_size: (bounds.y1 - bounds.y0).abs(),
                font_weight: None,
                fill_stroke_width: None,
                font_name: None,
                fill_color: None,
                text: line.text.clone(),
                underline: None,
                horizontal_scale: None,
            });
        }
    }
    save(input, output, options, parsed, &source.character_spacing)
}

/// 書き終えたJSONだけを公開する。
fn save(
    input: &Path,
    output: &Path,
    options: &ParseOptions,
    mut parsed: ParsedDocument,
    spacing: &SourceCharacterSpacing,
) -> Result<QualityReport, ConvertError> {
    let properties = read_pdf_properties(input, options)?;
    let document = ExtractDocument {
        version: ExtractVersion {
            schema: "1.1.0".into(),
        },
        extended_metadata: ExtractMetadata::new(&parsed, &properties),
        pages: parsed
            .pages
            .iter()
            .map(|page| ExtractPage {
                page_number: page.page_number,
                width: page.width,
                height: page.height,
                rotation: page.rotation,
            })
            .collect(),
        elements: elements(&mut parsed, spacing),
    };
    conversion_control::check(options)?;
    let mut file = tempfile::tempfile()?;
    write_extract_json(&document, BufWriter::new(&mut file)).map_err(ConvertError::DocumentJson)?;
    file.rewind()?;
    output::write_atomic_from_reader(output, file, |_: conversion_control::Stage| {
        conversion_control::check(options)
    })?;
    Ok(parsed.quality)
}

/// Extract形式のJSONからDOCXを作る。`input_pdf_path` にはJSONのパスを指定する。
pub fn convert_extract_json_to_docx(
    request: &MinimumPdfToDocxRequest,
    options: &ParseOptions,
) -> Result<MinimumConversionReport, ConvertError> {
    conversion_control::check(options)?;
    output::validate_distinct_paths(&request.input_pdf_path, &request.output_docx_path)?;
    let parsed = read_extract_json(File::open(&request.input_pdf_path)?, &options.limits)
        .map_err(ConvertError::DocumentJson)?;
    build_docx_from_source(request, options, (parsed, Default::default()), |_| {
        conversion_control::check(options)
    })
}

/// 同じ種類の要素に、2番目から番号を付ける。
fn numbered(name: &str, count: &mut usize) -> String {
    *count += 1;
    if *count == 1 {
        name.into()
    } else {
        format!("{name}[{count}]")
    }
}

/// ページごとに、行と表は上から、画像は最後に並べる。
fn elements(parsed: &mut ParsedDocument, spacing: &SourceCharacterSpacing) -> Vec<ExtractElement> {
    let tables = infer_positioned_tables_from_pdf_graphics_with_spacing(parsed, Some(spacing));
    let pages = text_lines_by_page_from_pdf_text_elements(parsed, &tables);
    let mut lines_by_page: BTreeMap<_, _> = pages
        .into_iter()
        .map(|page| (page.page, page.lines))
        .collect();
    let mut output = Vec::new();
    let (mut paragraphs, mut table_count, mut figures) = (0, 0, 0);
    for page in parsed.pages.iter().map(|page| page.page_number) {
        let first = output.len();
        let mut waiting: Vec<_> = tables.iter().filter(|table| table.page == page).collect();
        waiting.sort_by(|a, b| b.bounds.y1.total_cmp(&a.bounds.y1));
        let mut waiting = waiting.into_iter().peekable();
        for line in lines_by_page.remove(&page).unwrap_or_default() {
            while let Some(table) = waiting.next_if(|table| table.bounds.y1 >= line.top_y) {
                let path = format!("//Document/{}", numbered("Table", &mut table_count));
                add_table(parsed, table, &path, &mut output);
            }
            if let Some(element) = paragraph(page, &line) {
                output.push(ExtractElement {
                    path: format!("//Document/{}", numbered("P", &mut paragraphs)),
                    ..element
                });
            }
        }
        for table in waiting {
            let path = format!("//Document/{}", numbered("Table", &mut table_count));
            add_table(parsed, table, &path, &mut output);
        }
        for element in uncovered(parsed, page, &output[first..]) {
            output.push(ExtractElement {
                path: format!("//Document/{}", numbered("P", &mut paragraphs)),
                ..element
            });
        }
        for image in parsed
            .image_elements
            .iter_mut()
            .filter(|image| image.page == page)
        {
            output.push(ExtractElement {
                path: format!("//Document/{}", numbered("Figure", &mut figures)),
                page,
                bounds: Some(edges(image.bounds)),
                png: Some(std::mem::take(&mut image.png_bytes)),
                ..Default::default()
            });
        }
    }
    output
}

/// 左・下・右・上の順にそろえる。
fn edges(bounds: ParsedBounds) -> [f32; 4] {
    let bounds = normalized_bounds(bounds);
    [bounds.x0, bounds.y0, bounds.x1, bounds.y1]
}

/// 本文の一行を要素にする。空白だけの行は出さない。
fn paragraph(page: usize, line: &StructuredTextLine) -> Option<ExtractElement> {
    let style = &line
        .runs
        .iter()
        .find(|run| !run.text.trim().is_empty())?
        .style;
    let size = structured_line_max_font_size(line);
    Some(ExtractElement {
        page,
        bounds: Some([line.left_x, line.top_y - size, line.right_x, line.top_y]),
        text: Some(line.text.clone()),
        text_size: Some(size),
        font: style
            .font_name
            .as_deref()
            .map(|name| ExtractFont::new(name, style.font_weight)),
        ..Default::default()
    })
}

/// 行と表のどちらにも入らなかった文字を返す。ページ番号のように、本文と別に扱う文字も省かない。
/// 回転した行は原本の文字と範囲がずれるので、位置だけでなく、まだ書いていない字かも確かめる。
fn uncovered(
    parsed: &ParsedDocument,
    page: usize,
    written: &[ExtractElement],
) -> Vec<ExtractElement> {
    let characters = |text: &str| {
        text.chars()
            .filter(|character| !character.is_whitespace())
            .collect::<Vec<_>>()
    };
    let mut remaining: BTreeMap<char, isize> = BTreeMap::new();
    let mut areas = Vec::new();
    for element in written {
        if let (Some(text), Some(bounds)) = (&element.text, element.bounds) {
            areas.push(bounds);
            for character in characters(text) {
                *remaining.entry(character).or_default() -= 1;
            }
        }
    }
    let sources: Vec<_> = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page && !text.text.trim().is_empty())
        .collect();
    for character in sources.iter().flat_map(|text| characters(&text.text)) {
        *remaining.entry(character).or_default() += 1;
    }
    let mut output = Vec::new();
    for text in sources {
        if areas.iter().any(|area| holds(*area, edges(text.bounds))) {
            continue;
        }
        let mut after = remaining.clone();
        for character in characters(&text.text) {
            *after.entry(character).or_default() -= 1;
        }
        if characters(&text.text)
            .iter()
            .any(|character| after[character] < 0)
        {
            continue;
        }
        remaining = after;
        output.push(ExtractElement {
            page,
            bounds: Some(edges(text.bounds)),
            text: Some(text.text.clone()),
            text_size: Some(text.font_size),
            font: text
                .font_name
                .as_deref()
                .map(|name| ExtractFont::new(name, text.font_weight)),
            ..Default::default()
        });
    }
    output
}

/// 内側の矩形の中心が、外側の矩形に入るか。
fn holds(outer: [f32; 4], [x0, y0, x1, y1]: [f32; 4]) -> bool {
    (outer[0]..=outer[2]).contains(&((x0 + x1) / 2.0))
        && (outer[1]..=outer[3]).contains(&((y0 + y1) / 2.0))
}

/// 表・行・セル・セル内の本文と子表を加える。結合で隠れるセルは出さない。
fn add_table(
    parsed: &ParsedDocument,
    table: &PositionedTable,
    path: &str,
    output: &mut Vec<ExtractElement>,
) {
    let cells = cells(table);
    let bounds = edges(table.bounds);
    output.push(ExtractElement {
        path: path.into(),
        page: table.page,
        bounds: Some(bounds),
        attributes: Some(ExtractAttributes {
            bbox: Some(bounds),
            num_row: Some(table.table.rows.len()),
            num_col: table.table.rows.first().map(Vec::len),
            ..Default::default()
        }),
        ..Default::default()
    });
    let (xs, ys) = grid(table);
    let (mut row, mut rows, mut columns) = (None, 0, 0);
    let mut row_path = String::new();
    for cell in cells {
        if row != Some(cell.row) {
            row = Some(cell.row);
            columns = 0;
            row_path = format!("{path}/{}", numbered("TR", &mut rows));
        }
        let cell_path = format!("{row_path}/{}", numbered("TD", &mut columns));
        let edge = |edges: &[f32], index: usize| edges[index.min(edges.len() - 1)];
        let bounds = [
            edge(&xs, cell.column),
            edge(&ys, cell.row + cell.row_span),
            edge(&xs, cell.column + cell.column_span),
            edge(&ys, cell.row),
        ];
        output.push(ExtractElement {
            path: cell_path.clone(),
            page: table.page,
            bounds: Some(bounds),
            attributes: Some(ExtractAttributes {
                bbox: Some(bounds),
                row_index: Some(cell.row),
                col_index: Some(cell.column),
                row_span: Some(cell.row_span),
                col_span: Some(cell.column_span),
                ..Default::default()
            }),
            ..Default::default()
        });
        let children: Vec<_> = table
            .nested_tables
            .iter()
            .filter(|child| holds(bounds, edges(child.bounds)))
            .collect();
        let source = table
            .native_cells
            .get(cell.row)
            .and_then(|row| row.get(cell.index)?.as_ref());
        let landscape = parsed
            .pages
            .iter()
            .any(|page| page.page_number == table.page && page.width > page.height);
        let own_text = if children.is_empty() {
            cell.text
        } else {
            cell_text_without_nested_tables(&cell.text, source, &children, landscape)
        };
        let mut child_count = 0;
        let child_paths: Vec<_> = children
            .iter()
            .map(|_| format!("{cell_path}/{}", numbered("Table", &mut child_count)))
            .collect();
        let inside = |text: &&ParsedTextElement| {
            text.page == table.page
                && !text.text.trim().is_empty()
                && holds(bounds, edges(text.bounds))
                && !children
                    .iter()
                    .any(|child| holds(edges(child.bounds), edges(text.bounds)))
        };
        if !own_text.trim().is_empty() {
            let sources: Vec<_> = parsed.text_elements.iter().filter(inside).collect();
            let area = sources
                .iter()
                .map(|text| edges(text.bounds))
                .reduce(|a, b| {
                    [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ]
                });
            let first = sources.first();
            output.push(ExtractElement {
                path: format!("{cell_path}/P"),
                page: table.page,
                bounds: area.or(Some(bounds)),
                text: Some(own_text),
                text_size: first.map(|text| text.font_size).or(table.font_size),
                font: first.and_then(|text| {
                    let name = text.font_name.as_deref()?;
                    Some(ExtractFont::new(name, text.font_weight))
                }),
                ..Default::default()
            });
        }
        for (child, path) in children.into_iter().zip(child_paths) {
            add_table(parsed, child, &path, output);
        }
    }
}

/// 結合を解決した一つのセル。
struct Cell {
    /// 0始まりの先頭行。
    row: usize,
    /// 0始まりの先頭列。
    column: usize,
    /// 行の中で何番目のセルか。
    index: usize,
    /// 縦に結合した行数。
    row_span: usize,
    /// 横に結合した列数。
    column_span: usize,
    /// 本文。
    text: String,
}

/// DOCXへ出す結合情報があれば使い、先頭のセルだけを行順に返す。
fn cells(table: &PositionedTable) -> Vec<Cell> {
    let mut output: Vec<Cell> = Vec::new();
    let Some(model) = &table.docx_table else {
        for (row, texts) in table.table.rows.iter().enumerate() {
            for (column, text) in texts.iter().enumerate() {
                output.push(Cell {
                    row,
                    column,
                    index: column,
                    row_span: 1,
                    column_span: 1,
                    text: text.clone(),
                });
            }
        }
        return output;
    };
    for (row, cells) in model.rows.iter().enumerate() {
        let mut column = 0;
        for (index, cell) in cells.iter().enumerate() {
            if cell.vertical_merge == Some(DocxVerticalMerge::Continue) {
                if let Some(start) = output
                    .iter_mut()
                    .rev()
                    .find(|start| start.column == column && start.row + start.row_span == row)
                {
                    start.row_span += 1;
                }
            } else {
                output.push(Cell {
                    row,
                    column,
                    index,
                    row_span: 1,
                    column_span: cell.grid_span.max(1),
                    text: cell.text.clone(),
                });
            }
            column += cell.grid_span.max(1);
        }
    }
    output
}

/// 左から右の列境界と、上から下の行境界を返す。
fn grid(table: &PositionedTable) -> (Vec<f32>, Vec<f32>) {
    let rows = table.table.rows.len();
    let columns = table.table.rows.first().map_or(0, Vec::len);
    if let Some(grid) = &table.source_rule_grid
        && grid.xs.len() == columns + 1
        && grid.ys.len() == rows + 1
    {
        return (grid.xs.clone(), grid.ys.iter().rev().copied().collect());
    }
    let [x0, y0, x1, y1] = edges(table.bounds);
    let widths: Vec<_> = table
        .column_widths_twips
        .iter()
        .map(|w| *w as f32)
        .collect();
    let xs = divide(x0, x1, &widths, columns);
    let ys = divide(y1, y0, &table.row_heights_twips, rows);
    (xs, ys)
}

/// 区間を比で分ける。比の数が合わなければ等分する。
fn divide(start: f32, end: f32, weights: &[f32], count: usize) -> Vec<f32> {
    let total: f32 = weights.iter().sum();
    let mut sum = 0.0;
    let mut output = vec![start];
    for index in 0..count {
        sum += if weights.len() == count && total > 0.0 {
            weights[index] / total
        } else {
            1.0 / count as f32
        };
        output.push(start + (end - start) * sum);
    }
    output
}
