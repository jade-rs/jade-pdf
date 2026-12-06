//! 横長ページの対照表と同じセルに描かれた図を、一つの用紙上に復元する。
use super::*;
use docx_rs::TablePositionProperty;

/// 罫線と行高を比較するときの許容差（pt）。
const GRID_TOLERANCE: f32 = 1.;

/// 同じsource pageの画像・本文フレーム・編集可能な表。
pub(super) struct Plan<'a> {
    /// 画像と表の表示座標に対応する原本用紙。
    page: &'a ParsedPage,
    /// 描画順で保持した原本画像のindex。
    images: Vec<usize>,
    /// 柱を含む本文段落と元の位置に固定した注記。
    paragraphs: Vec<(f32, Paragraph)>,
    /// 用紙原点から位置を指定した表。
    tables: Vec<(f32, Table)>,
}

/// 同じ罫線段を持つ左右の表に、図のセルが対応するページだけを組み直す。
pub(super) fn plan<'a>(
    parsed: &'a ParsedDocument,
    text: &StructuredTextPage,
    tables: &[PositionedTable],
) -> Option<Plan<'a>> {
    let page = parsed.pages.iter().find(|p| p.page_number == text.page)?;
    if !matches!(page.rotation.rem_euclid(360), 90 | 270)
        || parsed
            .quality
            .issues
            .contains(&jade_pdf2docx_parser::QualityIssue::PageResizedForWord { page: text.page })
    {
        return None;
    }
    let (width, height) = parsed_page_display_size_points(page);
    let mut tables = tables
        .iter()
        .filter(|table| table.page == text.page)
        .collect::<Vec<_>>();
    tables.sort_by(|a, b| {
        b.bounds
            .y1
            .total_cmp(&a.bounds.y1)
            .then(a.bounds.x0.total_cmp(&b.bounds.x0))
    });
    let [left, right, remaining @ ..] = tables.as_slice() else {
        return None;
    };
    let (a, b) = (left.bounds, right.bounds);
    if a.x1 >= b.x0
        || (a.y1 - b.y1).abs() > GRID_TOLERANCE
        || (a.y0 - b.y0).abs() > GRID_TOLERANCE
        || left.column_widths_twips != right.column_widths_twips
        || left.row_heights_twips != right.row_heights_twips
        || left.row_heights_twips.len() < 2
        || left.column_widths_twips.len() < 2
        || remaining.len() > 1
        || remaining.iter().any(|table| {
            table.bounds.y1 > a.y0.min(b.y0) || table.bounds.x0 > a.x0 || table.bounds.x1 < b.x1
        })
        || tables.iter().any(|table| {
            !table.nested_tables.is_empty()
                || table.vertical_notice.is_some()
                || table.table.validate().is_err()
                || !inside_page(table.bounds, width, height)
        })
    {
        return None;
    }
    let graphics = table_rule_topology::page(parsed, text.page);
    if !adjacent_source_tables::has_column_rule(left, right, &graphics) {
        return None;
    }
    let images = matching_illustrations(parsed, page, left, right)?;
    let mut paragraphs = Vec::new();
    for line in &text.lines {
        let size = structured_line_max_font_size(line);
        let bounds = ParsedBounds {
            x0: line.left_x,
            x1: line.right_x,
            y0: line.top_y - size,
            y1: line.top_y,
        };
        let paragraph = if line.top_y > height && bounds.y0 >= height - GRID_TOLERANCE {
            // 柱は横長ページの先頭に置く既存の変換を保つ。
            paragraph_from_structured_line(line, 0., Some(width), Some(0.))
                .line_spacing(native_line_pitch::spacing(size, 0, 0)?)
        } else {
            if !inside_page(bounds, width, height)
                || tables
                    .iter()
                    .any(|table| source_image_rows::overlap(bounds, table.bounds))
            {
                return None;
            }
            let right = (bounds.x1 + size * 3.).min(width);
            source_chart_labels::frame(
                structured_line_runs(line),
                bounds.x0,
                right,
                bounds.y1 - size * 0.8,
                size,
                height,
            )?
        };
        paragraphs.push((line.top_y, paragraph));
    }
    paragraphs.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    let tables = tables
        .into_iter()
        .map(|table| positioned_table(table, height).map(|output| (table.bounds.y1, output)))
        .collect::<Option<Vec<_>>>()?;
    Some(Plan {
        page,
        images,
        paragraphs,
        tables,
    })
}

/// 有限の正面積の矩形が表示用紙に収まるか確認する。
fn inside_page(b: ParsedBounds, width: f32, height: f32) -> bool {
    b.x0 >= 0. && b.x0 < b.x1 && b.x1 <= width && b.y0 >= 0. && b.y0 < b.y1 && b.y1 <= height
}

/// 背景が一枚で、左右の表の同じセルにそれぞれ一枚の図があるか検査する。
fn matching_illustrations(
    parsed: &ParsedDocument,
    page: &ParsedPage,
    left: &PositionedTable,
    right: &PositionedTable,
) -> Option<Vec<usize>> {
    let mut background = None;
    let mut illustrations = Vec::new();
    let mut left_cells = BTreeSet::new();
    let mut right_cells = BTreeSet::new();
    for (index, image) in parsed
        .image_elements
        .iter()
        .enumerate()
        .filter(|(_, image)| image.page == page.page_number)
    {
        if image_anchor::matches_rotated_background(image, page) {
            if background.replace(index).is_some() {
                return None;
            }
            continue;
        }
        if !image.floating || image_anchor::upright_extent(image).is_none() {
            return None;
        }
        let inserted = if let Some(cell) = owned_cell(left, image.bounds) {
            left_cells.insert(cell)
        } else {
            right_cells.insert(owned_cell(right, image.bounds)?)
        };
        if !inserted {
            return None;
        }
        illustrations.push(index);
    }
    if left_cells.is_empty() || left_cells != right_cells {
        return None;
    }
    illustrations.insert(0, background?);
    Some(illustrations)
}

/// 図全体が入るセルの行と列。図が罫線に掛かる場合は未確認扱いにする。
fn owned_cell(table: &PositionedTable, image: ParsedBounds) -> Option<(usize, usize)> {
    let b = table.bounds;
    if image.x0 <= b.x0 || image.x1 >= b.x1 || image.y0 <= b.y0 || image.y1 >= b.y1 {
        return None;
    }
    let mut top = b.y1;
    let row = table.row_heights_twips.iter().position(|height| {
        let bottom = top - height / 20.;
        let inside = image.y0 >= bottom + GRID_TOLERANCE && image.y1 <= top - GRID_TOLERANCE;
        top = bottom;
        inside
    })?;
    let mut left = b.x0;
    let column = table.column_widths_twips.iter().position(|width| {
        let right = left + *width as f32 / 20.;
        let inside = image.x0 >= left + GRID_TOLERANCE && image.x1 <= right - GRID_TOLERANCE;
        left = right;
        inside
    })?;
    Some((row, column))
}

/// 行とセルの書式を変えず、表の左上を表示用紙原点から指定する。
fn positioned_table(table: &PositionedTable, page_height: f32) -> Option<Table> {
    let b = positioned_table_layout_bounds(table);
    let x = pdf_points_to_indent_twips(b.x0)?;
    let y = pdf_points_to_indent_twips(page_height - b.y1)?;
    Some(
        docx_table_from_structured_table(table, table.bounds.x0, TablePlacement::Floating)
            .position(
                TablePositionProperty::new()
                    .vertical_anchor("page")
                    .horizontal_anchor("page")
                    .position_x(x)
                    .position_y(y)
                    .left_from_text(0)
                    .right_from_text(0),
            ),
    )
}

impl Plan<'_> {
    /// 図のアンカーをページ先頭にまとめ、表と注記で後続ページを押し下げない。
    pub(super) fn render<C: StructuredPageContainer>(
        self,
        mut container: C,
        parsed: &ParsedDocument,
        image_payloads: &mut Option<Vec<Vec<u8>>>,
        section_end: Option<&SectionProperty>,
    ) -> C {
        let mut anchors = page_end::empty_page(None);
        for index in self.images {
            let mut image = parsed.image_elements[index].clone();
            if let Some(payloads) = image_payloads.as_mut() {
                image.png_bytes = std::mem::take(&mut payloads[index]);
            }
            let background = image.first_page_paint;
            image.floating = true;
            let mut picture = image_anchor::picture(image, Some(self.page));
            if background {
                picture = picture.relative_height(vertical_pages::FLOATING_PICTURE_MARK);
            }
            anchors = anchors.add_run(Run::new().add_image(picture));
        }
        container = container.add_structured_paragraph(anchors);
        let mut paragraphs = self.paragraphs.into_iter().peekable();
        for (top, table) in self.tables {
            while let Some((_, paragraph)) = paragraphs.next_if(|(y, _)| *y >= top) {
                container = container.add_structured_paragraph(paragraph);
            }
            container = container.add_structured_table(table);
        }
        for (_, paragraph) in paragraphs {
            container = container.add_structured_paragraph(paragraph);
        }
        if let Some(section) = section_end {
            container = container.add_structured_paragraph(page_end::empty_page(Some(section)));
        }
        container
    }
}
