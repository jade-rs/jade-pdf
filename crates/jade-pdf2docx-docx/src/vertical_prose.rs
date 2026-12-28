//! 一字ずつ描かれた日本語本文を縦方向の編集可能な段落へ戻す。
use super::*;
use docx_rs::LineSpacingType;

/// 原本ページ内で独立した縦書き本文と水平の見出し。
pub(super) struct Page<'a> {
    /// ページの表示幅と表示高さ（pt）。
    size: [f32; 2],
    /// 縦書き本文の最上端（PDF座標）。
    top: f32,
    /// 右端から左端への本文列。各列の要素は上から下へ並ぶ。
    columns: Vec<Vec<&'a ParsedTextElement>>,
    /// 縦組み領域と重ならない水平の見出しと脚注。
    chrome: RepeatedPageChrome,
}

impl<'a> Page<'a> {
    /// 回転のないページで、すべての非空白テキストの所属を確認する。
    pub(super) fn detect(
        page: &ParsedPage,
        texts: &[&'a ParsedTextElement],
        fonts: &[ParsedEmbeddedFont],
        space_family: &str,
    ) -> Option<Self> {
        if page.rotation.rem_euclid(360) != 0
            || texts
                .iter()
                .filter(|text| upright_glyph(text))
                .take(3)
                .count()
                < 3
        {
            return None;
        }
        parsed_page_size_twips(page)?;
        if texts.iter().any(|text| {
            let b = text.bounds;
            !(b.x0 >= 0.
                && b.x1 >= b.x0
                && b.x1 <= page.width
                && b.y0 >= 0.
                && b.y1 >= b.y0
                && b.y1 <= page.height)
        }) {
            return None;
        }
        let (mut glyphs, margin_text): (Vec<_>, Vec<_>) =
            texts.iter().copied().partition(|text| upright_glyph(text));
        if has_horizontal_neighbors(&mut glyphs) {
            return None;
        }
        glyphs.sort_by(|a, b| center_x(b).total_cmp(&center_x(a)));
        let mut columns: Vec<Vec<&ParsedTextElement>> = Vec::new();
        for glyph in glyphs {
            match columns.last_mut() {
                Some(column) if center_x(column[0]) - center_x(glyph) <= 0.3 * glyph.font_size => {
                    column.push(glyph);
                }
                _ => columns.push(vec![glyph]),
            }
        }
        for column in &mut columns {
            column.sort_by(|a, b| center_y(b).total_cmp(&center_y(a)));
            if column.len() < 3
                || !column
                    .windows(2)
                    .all(|pair| vertical_neighbors(pair[0], pair[1]))
            {
                return None;
            }
        }
        let top = columns
            .iter()
            .map(|column| column[0].bounds.y1)
            .fold(0., f32::max);
        let bottom = columns
            .iter()
            .map(|column| column.last().unwrap().bounds.y0)
            .fold(page.height, f32::min);
        let (mut heading, mut footnote) = (Vec::new(), Vec::new());
        for text in margin_text {
            if text.bounds.y0 >= top && text.bounds.y1 > page.height * 0.85 {
                heading.push(text);
            } else if text.bounds.y1 <= bottom && text.bounds.y0 < page.height * 0.15 {
                footnote.push(text);
            } else {
                return None;
            }
        }
        Some(Self {
            size: [page.width, page.height],
            top,
            columns,
            chrome: RepeatedPageChrome {
                header: margin_line(page, heading, fonts, space_family, true)?,
                footer: margin_line(page, footnote, fonts, space_family, false)?,
                ..Default::default()
            },
        })
    }

    /// 共有の見出し抽出にも参加させるため、水平の行だけを返す。
    pub(super) fn margin_lines(&self) -> Vec<StructuredTextLine> {
        [&self.chrome.header, &self.chrome.footer]
            .into_iter()
            .flatten()
            .map(|line| line.line.clone())
            .collect()
    }

    /// 縦書き余白と水平のヘッダー・フッターを既存セクションへ登録する。
    pub(super) fn apply_layout(&self, mut docx: Docx) -> Docx {
        let rightmost = self.columns[0][0];
        let section = &mut docx.document.section_property;
        let [width, height] = self.size;
        section.text_direction = "tbRl".into();
        section.page_margin = PageMargin::new()
            .top(twips(height - self.top))
            .right(twips(
                width - center_x(rightmost) - rightmost.font_size / 2.,
            ))
            .left(0)
            .bottom(0)
            .header(
                self.chrome
                    .header
                    .as_ref()
                    .map_or(0, |line| line.edge_distance_twips),
            )
            .footer(
                self.chrome
                    .footer
                    .as_ref()
                    .map_or(0, |line| line.edge_distance_twips),
            )
            .gutter(0);
        add_repeated_page_chrome_to_docx(docx, &self.chrome)
    }

    /// 物理的な列の順序と開始位置を、編集できる段落として出力する。
    pub(super) fn add_paragraphs(
        &self,
        mut docx: Docx,
        fonts: &[ParsedEmbeddedFont],
        page_end: Option<&SectionProperty>,
    ) -> Docx {
        for (index, column) in self.columns.iter().enumerate() {
            let first = column[0];
            let after = self.columns.get(index + 1).map_or(0., |next| {
                center_x(first) - center_x(next[0]) - (first.font_size + next[0].font_size) / 2.
            });
            let mut paragraph = Paragraph::new()
                .indent(Some(twips(self.top - first.bounds.y1)), None, None, None)
                .line_spacing(
                    LineSpacing::new()
                        .before(0)
                        .after(twips(after) as u32)
                        .line(twips(first.font_size))
                        .line_rule(LineSpacingType::Exact),
                );
            // 描画が一字ずつでも同じ書式のテキストは一続きのrunとして編集できる。
            for run in column.chunk_by(|a, b| same_style(a, b)) {
                let first = run[0];
                let embedded = first
                    .font_name
                    .as_ref()
                    .and_then(|name| fonts.iter().find(|font| &font.font_name == name));
                let style = StructuredTextStyle {
                    font_weight: first.font_weight,
                    fill_stroke_width: first.fill_stroke_width,
                    font_size: first.font_size,
                    font_name: first.font_name.clone(),
                    font_embedded: embedded.is_some(),
                    embedded_face: embedded.and_then(|font| embedded_face::Face::read(&font.bytes)),
                    fill_color: first.fill_color.clone(),
                    underline: first.underline,
                    ..Default::default()
                };
                let text = run.iter().map(|glyph| glyph.text.as_str()).collect();
                paragraph = paragraph.add_run(docx_run_from_structured_run(&StructuredTextRun {
                    text,
                    style,
                }));
            }
            if index + 1 == self.columns.len()
                && let Some(section) = page_end
            {
                paragraph = paragraph.section_property(section.clone());
            }
            docx = docx.add_paragraph(paragraph);
        }
        docx
    }
}

/// 通常の日本語本文に使う一字の正立グリフを候補とする。
fn upright_glyph(text: &ParsedTextElement) -> bool {
    let mut chars = text.text.chars();
    matches!(
        chars.next(),
        Some('\u{3001}'..='\u{3002}' | '\u{3041}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}')
    ) && chars.next().is_none()
        && text.font_size.is_finite()
        && text.font_size > 0.
        && (0.45..=1.35).contains(&((text.bounds.y1 - text.bounds.y0) / text.font_size))
        && (0.1..=1.35).contains(&((text.bounds.x1 - text.bounds.x0) / text.font_size))
}

/// 字の真横に同じ行の文字が詰まっていれば、横書き由来の格子とみなす。
fn has_horizontal_neighbors(glyphs: &mut [&ParsedTextElement]) -> bool {
    glyphs.sort_by(|a, b| native_baseline::line_y(b).total_cmp(&native_baseline::line_y(a)));
    let mut remaining = glyphs;
    while let Some(first) = remaining.first() {
        let line_y = native_baseline::line_y(first);
        let end = remaining.partition_point(|glyph| {
            line_y - native_baseline::line_y(glyph) <= 0.18 * first.font_size
        });
        let (line, rest) = remaining.split_at_mut(end);
        line.sort_by(|a, b| center_x(a).total_cmp(&center_x(b)));
        if line.windows(2).any(|pair| {
            let pitch = center_x(pair[1]) - center_x(pair[0]);
            (0.45..=1.16).contains(&(pitch / pair[0].font_size.max(pair[1].font_size)))
        }) {
            return true;
        }
        remaining = rest;
    }
    false
}

/// 上下の文字が概ね一字分ずつ進む、同じサイズ帯の列かを判定する。
fn vertical_neighbors(above: &ParsedTextElement, below: &ParsedTextElement) -> bool {
    let em = above.font_size.max(below.font_size);
    above.font_size.min(below.font_size) >= em * 0.8
        && (0.65..=1.45).contains(&((center_y(above) - center_y(below)) / em))
}

/// ページ端の一行を既存の水平組版と同じ処理で復元する。
fn margin_line(
    page: &ParsedPage,
    mut texts: Vec<&ParsedTextElement>,
    fonts: &[ParsedEmbeddedFont],
    space_family: &str,
    header: bool,
) -> Option<Option<RepeatedPageChromeLine>> {
    let Some(first) = texts.first() else {
        return Some(None);
    };
    let line_y = native_baseline::line_y(first);
    if texts
        .iter()
        .any(|text| (native_baseline::line_y(text) - line_y).abs() > TEXT_ROW_Y_TOLERANCE_PT)
        || !texts.iter().any(|text| {
            text.text.chars().count() > 1 && text.bounds.x1 - text.bounds.x0 >= text.font_size
        })
    {
        return None;
    }
    texts.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
    let segment = TextRowSegment {
        texts,
        split_from_row: false,
    };
    let mut line = structured_text_line_from_segment(&segment, &[], page.width)?;
    mark_embedded_fonts_in_line(&mut line, fonts, space_family);
    let edge = if header {
        page.height - line.top_y
    } else {
        line.top_y - structured_line_max_font_size(&line)
    };
    Some(Some(RepeatedPageChromeLine {
        edge_distance_twips: twips(edge),
        right_indent_twips: twips(page.width - line.right_x),
        page_width_twips: parsed_page_size_twips(page).map(|size| size.0),
        line,
    }))
}

/// 同じ出力書式の連続文字をひとつのrunにまとめる。
fn same_style(a: &ParsedTextElement, b: &ParsedTextElement) -> bool {
    a.font_name == b.font_name
        && pdf_font_size_to_half_points(a.font_size) == pdf_font_size_to_half_points(b.font_size)
        && a.font_weight == b.font_weight
        && a.fill_stroke_width == b.fill_stroke_width
        && a.fill_color == b.fill_color
        && a.underline == b.underline
}

/// 外接矩形の横中心座標。
fn center_x(text: &ParsedTextElement) -> f32 {
    (text.bounds.x0 + text.bounds.x1) / 2.
}

/// 外接矩形の縦中心座標。
fn center_y(text: &ParsedTextElement) -> f32 {
    (text.bounds.y0 + text.bounds.y1) / 2.
}

/// 原本の長さを非負のWord単位へ変換する。
fn twips(value: f32) -> i32 {
    pdf_points_to_indent_twips(value.max(0.)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    /// 縦の列の 1 字（12pt、回転なしのページ座標）。
    fn glyph(ch: &str, y0: f32, underline: Option<TextUnderline>) -> ParsedTextElement {
        ParsedTextElement {
            underline,
            horizontal_scale: None,
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0: 100.,
                y0,
                x1: 112.,
                y1: y0 + 12.,
            },
            font_size: 12.,
            font_name: None,
            fill_color: None,
            text: ch.into(),
        }
    }

    /// 一字ずつ描いた縦書きの列で字に添えた傍線は、その字の run の下線として線の本数のまま出る。
    #[test]
    fn side_lines_on_single_glyph_columns_reach_the_runs() {
        let page = ParsedPage {
            page_number: 0,
            width: 300.,
            height: 400.,
            rotation: 0,
        };
        let texts = [
            glyph("こ", 300., None),
            glyph("ん", 286., None),
            glyph("に", 272., Some(TextUnderline::Double)),
            glyph("ち", 258., Some(TextUnderline::Double)),
            glyph("は", 244., None),
        ];
        let refs = texts.iter().collect::<Vec<_>>();
        let page = Page::detect(&page, &refs, &[], "Hiragino Mincho ProN").unwrap();
        let docx = page.add_paragraphs(Docx::new(), &[], None);
        let xml = String::from_utf8(docx.document.build()).unwrap();
        let runs = xml
            .split("<w:r>")
            .skip(1)
            .map(|run| {
                let text = run
                    .split("<w:t")
                    .nth(1)
                    .and_then(|rest| rest.split_once('>'))
                    .and_then(|(_, rest)| rest.split("</w:t>").next())
                    .unwrap_or_default()
                    .to_string();
                (text, run.contains("<w:u w:val=\"double\""))
            })
            .collect::<Vec<_>>();
        assert_eq!(
            runs,
            vec![
                ("こん".to_string(), false),
                ("にち".to_string(), true),
                ("は".to_string(), false),
            ]
        );
    }
}
