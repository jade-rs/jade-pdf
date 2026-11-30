//! 同じ自然行寸法を持つ確認済み本文だけ、原本baselineから段落上端を求める。
use super::*;
use docx_rs::{DocumentChild, LineSpacingType, RunChild, RunProperty};
#[path = "source_body_font_metrics.rs"]
mod font;

/// 全文書の検証後に変更する段落と、既存の書式を保った自然行高。
struct ParagraphPlan {
    /// 検証した文書直下の段落位置。
    index: usize,
    /// 実際の本文runから複製する段落記号の書式。
    mark: RunProperty,
    /// 原本の段落前後余白を残した最小行高。
    spacing: LineSpacing,
}

/// 原本・全font・Word段落を先に照合し、一つでも不明なら文書全体を変更しない。
pub(super) fn apply(
    docx: &mut Docx,
    parsed: &ParsedDocument,
    pages: &[StructuredTextPage],
    tables: &[PositionedTable],
    chrome: &page_chrome::Plan,
    columns: &[Option<DetectedTextColumnLayout>],
) -> Option<()> {
    if pages.is_empty()
        || pages.len() > 32
        || pages.len() != parsed.page_count
        || parsed.pages.len() != pages.len()
        || parsed.embedded_fonts.is_empty()
        || parsed.embedded_fonts.len() > 32
        || !tables.is_empty()
        || !parsed.graphics.is_empty()
        || !parsed.source_diagonals.is_empty()
        || !parsed.source_table_header_rows.is_empty()
        || !parsed.image_elements.is_empty()
        || parsed
            .text_elements
            .iter()
            .any(|text| text.source_background.is_some())
        || !parsed.quality.issues.is_empty()
        || columns.len() != pages.len()
        || columns.iter().any(Option::is_some)
        || docx.document.section_property.columns != 1
        || docx.document.section_property.doc_grid.is_some()
    {
        return None;
    }
    let mut fonts = BTreeMap::new();
    for original in &parsed.embedded_fonts {
        if fonts
            .insert(original.font_name.as_str(), original)
            .is_some()
        {
            return None;
        }
    }
    let first = pages.first()?.lines.first()?;
    let size = structured_line_max_font_size(first);
    let half = pdf_font_size_to_half_points(size)?;
    if size != half as f32 / 2. || !(1. ..=128.).contains(&size) {
        return None;
    }
    let baseline = first.runs.first()?.style.source_bounds?.y0;
    let first_page = parsed.pages.first()?;
    let dimensions = parsed_page_size_twips(first_page)?;
    let left = pages
        .first()?
        .lines
        .iter()
        .map(|l| l.left_x)
        .reduce(f32::min)?;
    let mut faces = BTreeMap::new();
    let mut checked_glyphs = BTreeSet::new();
    let mut ratio: Option<(i16, u16)> = None;
    let mut lines = Vec::new();
    let mut scalars = 0usize;
    for (page_number, page) in pages.iter().enumerate() {
        let source = parsed.pages.get(page_number)?;
        let chrome = chrome.page(page.page);
        if page.page != page_number
            || source.page_number != page_number
            || source.rotation != 0
            || parsed_page_size_twips(source)? != dimensions
            || source.width != first_page.width
            || source.height != first_page.height
            || chrome.header.is_some()
            || chrome.footer.is_some()
            || chrome.clear_header
            || chrome.clear_footer
            || page.lines.is_empty()
            || page.lines.first()?.runs.first()?.style.source_bounds?.y0 != baseline
            || page.lines.iter().map(|l| l.left_x).reduce(f32::min)? != left
        {
            return None;
        }
        let mut previous = None;
        for line in &page.lines {
            if lines.len() >= 2048
                || line.alignment != ParagraphAlignment::Left
                || line.split_from_row
                || line.runs.is_empty()
                || !line.top_y.is_finite()
                || !line.left_x.is_finite()
                || !line.right_x.is_finite()
                || line.left_x < 0.
                || line.right_x <= line.left_x
                || line.right_x > source.width
            {
                return None;
            }
            let y = line.runs.first()?.style.source_bounds?.y0;
            if !y.is_finite()
                || y < 0.
                || line.top_y > source.height
                || (line.top_y - y - size).abs() > 0.001
            {
                return None;
            }
            let mut advance = 0.;
            let mut previous_end = line.left_x;
            for run in &line.runs {
                let style = &run.style;
                let bounds = style.source_bounds?;
                let name = style.font_name.as_deref()?;
                if style.font_size != size
                    || !style.font_embedded
                    || style.baseline_offset.is_some()
                    || style.ruby.is_some()
                    || style.placement.is_some()
                    || style.source_stretch.is_some()
                    || style.fill_stroke_width.is_some()
                    || [bounds.x0, bounds.x1, bounds.y0, bounds.y1]
                        .iter()
                        .any(|v| !v.is_finite())
                    || bounds.x0 + 0.001 < previous_end
                    || bounds.x1 <= bounds.x0
                    || bounds.x1 > source.width
                    || bounds.y0 != y
                    || (bounds.y1 - y - size).abs() > 0.001
                {
                    return None;
                }
                if !faces.contains_key(name) {
                    let face = font::read(&fonts.get(name)?.bytes)?;
                    let current = (face.ascender(), face.units_per_em());
                    if ratio.is_some_and(|(ascent, units)| {
                        i64::from(ascent) * i64::from(current.1)
                            != i64::from(current.0) * i64::from(units)
                    }) {
                        return None;
                    }
                    ratio = Some(current);
                    faces.insert(name, face);
                }
                let face = faces.get(name)?;
                let mut run_advance = 0.;
                for scalar in run.text.chars() {
                    scalars = scalars.checked_add(1)?;
                    if scalars > 65_536 {
                        return None;
                    }
                    let glyph = face.glyph_index(scalar)?;
                    if glyph.0 == 0 {
                        return None;
                    }
                    run_advance += f64::from(size) * f64::from(face.glyph_hor_advance(glyph)?)
                        / f64::from(face.units_per_em());
                    if !scalar.is_whitespace() && checked_glyphs.insert((name, glyph.0)) {
                        if checked_glyphs.len() > 512 {
                            return None;
                        }
                        let bbox = face.glyph_bounding_box(glyph)?;
                        if bbox.y_max > face.ascender() || bbox.y_min < face.descender() {
                            return None;
                        }
                    }
                }
                let count = run.text.chars().count();
                if count == 0 {
                    return None;
                }
                let spacing = f64::from(style.source_spacing.unwrap_or(0)) / 20.;
                advance += f64::from((bounds.x0 - previous_end).max(0.))
                    + (run_advance + spacing * (count - 1) as f64 + spacing.max(0.)).max(0.);
                previous_end = bounds.x1;
            }
            // 元の断片間の隙間と末尾の正の字間も含め、右端に余裕を持つ一行だけを使う。
            if f64::from(line.left_x) + advance > f64::from(source.width) - 0.5 {
                return None;
            }
            let before = if let Some(previous) = previous {
                pdf_vertical_blank_gap_twips(Some(previous), line)?
            } else {
                0
            };
            lines.push((page_number, line, before));
            previous = Some(line);
        }
    }
    let (ascent, units) = ratio?;
    let natural_top = f64::from(first_page.height)
        - f64::from(baseline)
        - f64::from(size) * f64::from(ascent) / f64::from(units);
    let top = (natural_top * 20.).round();
    let old_top = pdf_points_to_floor_twips(first_page.height - first.top_y)?;
    if !top.is_finite()
        || !(0. ..=f64::from(i32::MAX)).contains(&top)
        || docx.document.section_property.page_margin.top != old_top
        || lines.len().checked_add(pages.len() - 1)? != docx.document.children.len()
    {
        return None;
    }
    let page_break = page_end::empty_page(None).add_run(Run::new().add_break(BreakType::Page));
    let mut cursor = 0;
    let mut previous_page = 0;
    let mut plans = Vec::new();
    for (page, line, before) in lines {
        if page != previous_page {
            let DocumentChild::Paragraph(p) = docx.document.children.get(cursor)? else {
                return None;
            };
            if p.children != page_break.children || p.property != page_break.property {
                return None;
            }
            cursor += 1;
            previous_page = page;
        }
        let DocumentChild::Paragraph(p) = docx.document.children.get(cursor)? else {
            return None;
        };
        let expected = native_line_pitch::spacing(size, before, 0)?;
        if p.property.line_spacing.as_ref() != Some(&expected) || p.has_numbering {
            return None;
        }
        plans.push(ParagraphPlan {
            index: cursor,
            mark: paragraph_mark(p, line, half)?,
            spacing: expected.line_rule(LineSpacingType::AtLeast),
        });
        cursor += 1;
    }
    // ここまで同じowned treeを検証済み。以降は失敗や原本programの変更を伴わない。
    docx.document.section_property.page_margin.top = top as i32;
    for plan in plans {
        let DocumentChild::Paragraph(p) = &mut docx.document.children[plan.index] else {
            unreachable!()
        };
        p.property.run_property = plan.mark;
        p.property.line_spacing = Some(plan.spacing);
    }
    Some(())
}

/// 出力済みの字列・font・sizeを照合し、最初の実文字runの書式を段落記号へ使う。
fn paragraph_mark(p: &Paragraph, line: &StructuredTextLine, half: usize) -> Option<RunProperty> {
    let mut text = String::new();
    let mut mark = None;
    for child in &p.children {
        let ParagraphChild::Run(run) = child else {
            return None;
        };
        for child in &run.children {
            match child {
                RunChild::Text(t) => {
                    let value = quick_xml::escape::unescape(&t.text).ok()?;
                    if !value.trim().is_empty() {
                        if run.run_property.sz.as_ref() != Some(&docx_rs::Sz::new(half))
                            || !line.runs.iter().any(|original| {
                                original.style.font_name.as_ref().is_some_and(|name| {
                                    run.run_property.fonts.as_ref() == Some(&run_fonts(name))
                                })
                            })
                        {
                            return None;
                        }
                        mark.get_or_insert_with(|| run.run_property.clone());
                    }
                    text.push_str(&value);
                }
                RunChild::Tab(_) => text.push('\t'),
                _ => return None,
            }
        }
    }
    let visible = |text: &str| {
        text.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
    };
    (visible(&text) == visible(&line.text)).then_some(mark?)
}
