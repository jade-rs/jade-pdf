//! 表示用紙を原点として、図・編集可能な本文・表を一枚に組む。
use super::*;
use docx_rs::TablePositionProperty;

/// 同じsource pageの画像・本文フレーム・編集可能な表。
pub(super) struct Plan<'a> {
    /// 画像と表の表示座標に対応する原本用紙。
    pub(super) page: &'a ParsedPage,
    /// 描画順で保持した原本画像のindex。
    pub(super) images: Vec<usize>,
    /// 柱を含む本文段落と元の位置に固定した注記。
    pub(super) paragraphs: Vec<(f32, Paragraph)>,
    /// 用紙原点から位置を指定した表。
    pub(super) tables: Vec<(f32, Table)>,
}

/// 表示用紙の寸法と直角回転が確認できた横長ページを返す。
pub(super) fn quarter_turn_page(
    parsed: &ParsedDocument,
    page_number: usize,
) -> Option<&ParsedPage> {
    let page = parsed.pages.iter().find(|p| p.page_number == page_number)?;
    if !matches!(page.rotation.rem_euclid(360), 90 | 270)
        || parsed
            .quality
            .issues
            .contains(&jade_pdf2docx_parser::QualityIssue::PageResizedForWord { page: page_number })
    {
        return None;
    }
    Some(page)
}

/// 指定ページにある画像が、確認済みの全面背景一枚だけであることを確かめる。
pub(super) fn single_background(parsed: &ParsedDocument, page: &ParsedPage) -> Option<usize> {
    let mut images = parsed
        .image_elements
        .iter()
        .enumerate()
        .filter(|(_, image)| image.page == page.page_number);
    let (index, image) = images.next()?;
    (images.next().is_none() && image_anchor::matches_rotated_background(image, page))
        .then_some(index)
}

/// 有限の正面積の矩形が表示用紙に収まるか確認する。
pub(super) fn inside_page(b: ParsedBounds, width: f32, height: f32) -> bool {
    b.x0 >= 0. && b.x0 < b.x1 && b.x1 <= width && b.y0 >= 0. && b.y0 < b.y1 && b.y1 <= height
}

/// 原本行の表示位置と、段落に使うem高から矩形を求める。
pub(super) fn line_bounds(line: &StructuredTextLine) -> ParsedBounds {
    ParsedBounds {
        x0: line.left_x,
        x1: line.right_x,
        y0: line.top_y - structured_line_max_font_size(line),
        y1: line.top_y,
    }
}

/// 1 行の枠が折り返さないように、原本の行の右端の先に足す幅（pt）。
///
/// 枠は 1 行ずつ原本の位置に置くので、折り返した語は次の行の字と重なる。和文の字送りは字の
/// 大きさで決まるが、欧文の字幅は代わりの書体で変わり、行が長いほど延びる（官報 0640 の所在地の
/// 行の「Russia」）。字の半分以上が欧文の行は、延びる分を行の長さから見積もる。
fn wrap_slack(line: &StructuredTextLine, size: f32) -> f32 {
    let latin = line
        .text
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .count();
    let minimum = size * 3.;
    if latin * 2 >= line.text.chars().filter(|ch| !ch.is_whitespace()).count() {
        minimum.max((line.right_x - line.left_x) * LATIN_GROWTH)
    } else {
        minimum
    }
}

/// 代わりの書体で欧文の行が延びる割合の上限。
const LATIN_GROWTH: f32 = 0.2;

/// 既存の文字runを保持し、柱以外の行を元の位置へ置く。`rule_edges` はページの縦罫線の x。
pub(super) fn paragraphs(
    lines: &[StructuredTextLine],
    width: f32,
    height: f32,
    rule_edges: &[f32],
    obstructed: impl Fn(ParsedBounds) -> bool,
) -> Option<Vec<(f32, Paragraph)>> {
    let mut paragraphs = Vec::new();
    // 帯の罫線を引いた帯。同じ帯の別の行（「公」「告」）の枠には重ねて引かない。
    let mut drawn_bands = Vec::new();
    let table_page = numeric_row_tabs::is_table_page(lines.iter());
    for line in lines {
        let size = structured_line_max_font_size(line);
        let bounds = line_bounds(line);
        // 柱は上端だけをページの上端の上に出し、本文の上の余白に下ろすことがある（官報 1059）。
        let paragraph = if line.top_y > height {
            // 柱は横長ページの先頭に置く既存の変換を保つ。
            paragraph_from_structured_line(line, 0., Some(width), Some(0.))
                .line_spacing(native_line_pitch::spacing(size, 0, 0)?)
        } else {
            if !inside_page(bounds, width, height) || obstructed(bounds) {
                return None;
            }
            let band = ruled_bands::line_band(line)
                .filter(|band| !drawn_bands.contains(band))
                .and_then(|band| {
                    Some((band, ruled_bands::indents(&band, line, band.x0, band.x1)?))
                });
            if let Some((band, indents)) = band {
                // 枠を帯の左右の端に合わせ、上の罫線が広げる分だけ枠を上げて字の位置を保つ。
                drawn_bands.push(band);
                let raise = band.top.extent_twips() as f32 / 20.;
                source_chart_labels::frame(
                    ruled_bands::bordered(structured_line_runs(line), &band, indents),
                    band.x0,
                    band.x1,
                    bounds.y1 - size * 0.8 + raise,
                    size,
                    height,
                )?
            } else {
                let right = (bounds.x1 + wrap_slack(line, size)).min(width);
                let paragraph = numeric_row_tabs::paragraph(
                    line,
                    f64::from(bounds.x0) * 20.,
                    f64::from(right) * 20.,
                    table_page,
                    rule_edges,
                );
                source_chart_labels::frame(
                    paragraph.unwrap_or_else(|| structured_line_runs(line)),
                    bounds.x0,
                    right,
                    bounds.y1 - size * 0.8,
                    size,
                    height,
                )?
            }
        };
        paragraphs.push((line.top_y, paragraph));
    }
    Some(paragraphs)
}

/// 行とセルの書式を保ち、表の左上を表示用紙の原点から指定する。
pub(super) fn positioned_table_at(table: &PositionedTable, left: f32, top: f32) -> Option<Table> {
    let x = pdf_points_to_indent_twips(left)?;
    let y = pdf_points_to_indent_twips(top)?;
    Some(
        docx_table_with_nested_captions(table, table.bounds.x0, TablePlacement::Floating, true)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 長い欧文の行の枠は、代わりの書体で延びる分まで広げる（官報 0640 の所在地の行）。短い行と
    /// 和文の行は、字の大きさの 3 倍だけ広げる。
    #[test]
    fn long_latin_lines_get_room_for_a_wider_font() {
        let line = |text: &str, length: f32| StructuredTextLine {
            top_y: 300.,
            left_x: 81.,
            right_x: 81. + length,
            alignment: ParagraphAlignment::Left,
            runs: Vec::new(),
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
            text: text.into(),
        };
        let address = "所在地：Office 1, Building 1, 61 Lenin Street, Tarusa, Kaluga region";
        assert_eq!(wrap_slack(&line(address, 300.), 8.), 60.);
        assert_eq!(wrap_slack(&line("Garantex", 32.), 8.), 24.);
        assert_eq!(wrap_slack(&line("株式会社プロムテフ", 300.), 8.), 24.);
    }
}
