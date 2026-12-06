//! 縦書き公告と横書き表が同じ罫線内にあるページを、原本の座標に復元する。
use super::*;
use crate::{
    image_anchor, is_page_sized_image, page_end, split_text_at_vertical_rules, vertical_labels,
    vertical_notice_cells,
};

/// すべての罫線枠を組めたページだけ、本文を原本位置の図形に置き換える。
pub(super) fn extract(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    notices: &[(ParsedBounds, Vec<usize>)],
    drawings: &mut source_chart_package::Drawings,
) -> bool {
    if notices.len() < 3 || drawings.contains_key(&page) {
        return false;
    }
    let Some(source_page) = source.pages.iter().find(|p| p.page_number == page) else {
        return false;
    };
    if source_page.rotation != 0
        || source
            .quality
            .issues
            .contains(&jade_pdf2docx_parser::QualityIssue::PageResizedForWord { page })
        || !source
            .image_elements
            .iter()
            .any(|image| image.page == page && is_page_sized_image(source, image))
    {
        return false;
    }
    if source
        .image_elements
        .iter()
        .any(|image| image.page == page && !image_anchor::verified_page_frame(image, source_page))
    {
        return false;
    }
    let size = (source_page.width, source_page.height);
    let Some((frames, xml)) = compose(source, spacing, page, size, notices) else {
        return false;
    };
    for frame in frames {
        remove_region(source, page, frame);
    }
    // 背景と枠内の画像は、本文の余白と独立した原本位置に置く。
    for image in source
        .image_elements
        .iter_mut()
        .filter(|image| image.page == page)
    {
        image.floating = true;
    }
    drawings.insert(page, xml);
    true
}

/// 一つの原本枠に収まる横書き表と縦書き公告。
struct Panel<'a> {
    /// 元の囲みの範囲。
    frame: ParsedBounds,
    /// 横書きの表と見出しを割り当てた範囲。
    slots: Vec<ParsedBounds>,
    /// 縦書き公告の範囲と、その文字片。
    notice: Option<&'a (ParsedBounds, Vec<usize>)>,
}

/// 原本の枠にすべての表と本文を一意に割り当てる。
fn plan<'a>(
    source: &ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    page_width: f32,
    notices: &'a [(ParsedBounds, Vec<usize>)],
) -> Option<Vec<Panel<'a>>> {
    let all = vertical_blocks::closed_boxes(source, page);
    let frames = all
        .iter()
        .copied()
        .filter(|a| {
            !all.iter()
                .any(|b| b != a && contains(*b, *a, -EDGE_TOLERANCE))
        })
        .collect::<Vec<_>>();
    let top = frames.iter().map(|frame| frame.y1).reduce(f32::max)?;
    if frames.len() < 6
        || frames
            .iter()
            .enumerate()
            .any(|(i, a)| frames[..i].iter().any(|b| overlaps(*a, *b)))
        || !notices
            .iter()
            .all(|(b, _)| frames.iter().any(|f| contains(*f, *b, 0.)))
        || source.text_elements.iter().any(|t| {
            let b = normalized_bounds(t.bounds);
            t.page == page
                && !t.text.trim().is_empty()
                && b.y0 < top
                && !frames.iter().any(|f| owns(*f, b))
        })
    {
        return None;
    }
    let source_tables =
        infer_positioned_tables_for_source_pages(source, Some(spacing), |p| p == page);
    if source_tables.len() < 4
        || frames.len() + source_tables.len() + notices.len() > 64
        || source_tables
            .iter()
            .any(|t| !frames.iter().any(|f| contains(*f, t.bounds, 0.)))
    {
        return None;
    }
    let mut raster_rail = false;
    let mut panels = Vec::with_capacity(frames.len());
    for &frame in &frames {
        let mut tables = source_tables
            .iter()
            .map(|table| table.bounds)
            .filter(|&bounds| contains(frame, bounds, 0.))
            .collect::<Vec<_>>();
        tables.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        let mut panel_notices = notices.iter().filter(|(b, _)| contains(frame, *b, 0.));
        let notice = panel_notices.next();
        if panel_notices.next().is_some() {
            return None;
        }
        let right = notice.map_or(frame.x1, |(bounds, _)| bounds.x0 - 2.);
        let slots = horizontal_slots(frame, right, &tables)?;
        if tables.is_empty() {
            // 左端の枠が背景画像の中にある構成。文字があるときは通常の組版に任せる。
            if raster_rail || notice.is_some() || frame.x1 > page_width * 0.24 {
                return None;
            }
            raster_rail = true;
        }
        if source.text_elements.iter().enumerate().any(|(i, text)| {
            let bounds = normalized_bounds(text.bounds);
            if text.page != page || text.text.trim().is_empty() || !owns(frame, bounds) {
                return false;
            }
            let owners = slots.iter().filter(|slot| owns(**slot, bounds)).count()
                + usize::from(notice.is_some_and(|(_, indices)| indices.contains(&i)));
            owners != 1
        }) {
            return None;
        }
        panels.push(Panel {
            frame,
            slots,
            notice,
        });
    }
    raster_rail.then_some(panels)
}

/// すべての範囲が重ならないと確認できたら、原本の位置に内容を作る。
fn compose(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    size: (f32, f32),
    notices: &[(ParsedBounds, Vec<usize>)],
) -> Option<(Vec<ParsedBounds>, String)> {
    let panels = plan(source, spacing, page, size.0, notices)?;
    let mut frames = Vec::with_capacity(panels.len());
    let mut xml = String::new();
    let mut id =
        (FIRST_DRAWING_ID + 10_000_000).checked_add(u32::try_from(page).ok()?.checked_mul(64)?)?;
    id.checked_add(64)?;
    for Panel {
        frame,
        slots,
        notice,
    } in panels
    {
        if let Some((bounds, members)) = notice {
            xml.push_str(&vertical_drawing(
                source, spacing, page, size.1, *bounds, members, id,
            )?);
            id += 1;
        }
        for bounds in slots {
            xml.push_str(&horizontal_drawing(
                source, spacing, page, size, bounds, id,
            )?);
            id += 1;
        }
        xml.push_str(&outline(source, page, size.1, frame, id)?);
        id += 1;
        frames.push(frame);
    }
    Some((frames, xml))
}

/// 同じ枠にある表を、隣の表までの中央で区切る。
fn horizontal_slots(
    frame: ParsedBounds,
    right: f32,
    tables: &[ParsedBounds],
) -> Option<Vec<ParsedBounds>> {
    let mut left = frame.x0;
    let mut slots = Vec::new();
    for (index, table) in tables.iter().enumerate() {
        let end = tables
            .get(index + 1)
            .map_or(right, |next| f32::midpoint(table.x1, next.x0));
        let bounds = ParsedBounds {
            x0: left,
            x1: end,
            ..frame
        };
        if !contains(bounds, *table, 0.) {
            return None;
        }
        slots.push(bounds);
        left = end;
    }
    Some(slots)
}

/// 横書きの範囲をふだんの表推定と同じ手順で組む。
fn horizontal_drawing(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    size: (f32, f32),
    bounds: ParsedBounds,
    id: u32,
) -> Option<String> {
    let mut region = region(source, page, size, bounds);
    std::mem::swap(&mut source.embedded_fonts, &mut region.embedded_fonts);
    vertical_blocks::transpose(&mut region);
    split_text_at_vertical_rules(&mut region, spacing);
    vertical_labels::merge(&mut region);
    let tables = infer_positioned_tables_for_source_pages(&region, Some(spacing), |_| true);
    let xml = if tables.len() == 1 && contains(bounds, tables[0].bounds, 0.) {
        drawing(
            &mut region,
            spacing,
            &tables,
            bounds,
            size,
            id,
            (None, true),
        )
    } else {
        None
    };
    std::mem::swap(&mut source.embedded_fonts, &mut region.embedded_fonts);
    xml
}

/// 縦書きセルを原本の上端と右端に置く。
fn vertical_drawing(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    page_height: f32,
    bounds: ParsedBounds,
    members: &[usize],
    id: u32,
) -> Option<String> {
    let table = vertical_notice_cells::notice_table(source, spacing, page, bounds, members)?;
    let mut content = table.vertical_notice.as_deref()?.build();
    content.extend(page_end::empty_page(None).build());
    let size = [
        pdf_points_to_emu(bounds.x1 - bounds.x0 + 2.)?,
        pdf_points_to_emu(table.row_heights_twips[0] / 20. + 2.)?,
    ];
    let offset = [
        pdf_points_to_emu(bounds.x0)?,
        pdf_points_to_emu(page_height - bounds.y1)?,
    ];
    let geometry = geometry(bounds, page_height, 0., size[0], size[1], None)?;
    Some(anchored_box(
        id,
        offset,
        size,
        [0; 3],
        &geometry,
        std::str::from_utf8(&content).ok()?,
    ))
}

/// 背景のある枠にも、横書きと縦書きを囲む元の外罫を描く。
fn outline(
    source: &ParsedDocument,
    page: usize,
    page_height: f32,
    frame: ParsedBounds,
    id: u32,
) -> Option<String> {
    let width = pdf_points_to_emu(frame.x1 - frame.x0)?;
    let height = pdf_points_to_emu(frame.y1 - frame.y0)?;
    let offset = [
        pdf_points_to_emu(frame.x0)?,
        pdf_points_to_emu(page_height - frame.y1)?,
    ];
    let stroke = source
        .graphics
        .iter()
        .filter(|g| g.page == page && owns(frame, g.bounds) && on_frame_edge(g, frame))
        .map(|g| g.stroke_width)
        .reduce(f32::max)?;
    let stroke = pdf_points_to_emu(stroke)?.max(1);
    let shape = format!(
        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln w="{stroke}"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln>"#
    );
    let end = page_end::empty_page(None).build();
    Some(anchored_box(
        id,
        offset,
        [width, height],
        [0; 3],
        &shape,
        std::str::from_utf8(&end).ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 同じ囲みの二つの表は間で分け、隣の表に食い込む場合は従来の組版に任せる。
    #[test]
    fn horizontal_slots_divide_separate_tables_and_reject_crossings() {
        let frame = ParsedBounds {
            x0: 40.,
            y0: 100.,
            x1: 500.,
            y1: 280.,
        };
        let left = ParsedBounds {
            x0: 50.,
            y0: 105.,
            x1: 280.,
            y1: 200.,
        };
        let right = ParsedBounds {
            x0: 300.,
            y0: 105.,
            x1: 425.,
            y1: 208.,
        };
        let slots = horizontal_slots(frame, 440., &[left, right]).unwrap();
        assert_eq!((slots[0].x0, slots[0].x1), (40., 290.));
        assert_eq!((slots[1].x0, slots[1].x1), (290., 440.));
        let crossing = ParsedBounds { x0: 275., ..right };
        assert!(horizontal_slots(frame, 440., &[left, crossing]).is_none());
        assert!(horizontal_slots(frame, 400., &[left, right]).is_none());
    }
}

/// 枠の端まで届く日付の和欧混植を詰め、代替フォントで表の見出しが折り返すのを防ぐ。
pub(super) fn fit_headings(body: &mut Docx, page: &crate::StructuredTextPage, right: f32) {
    use docx_rs::{ParagraphChild, RunChild};
    for line in &page.lines {
        let clearance = right - line.right_x;
        if !(0.0..=2.0 * crate::structured_line_max_font_size(line)).contains(&clearance) {
            continue;
        }
        for child in &mut body.document.children {
            let DocumentChild::Paragraph(paragraph) = child else {
                continue;
            };
            if paragraph.children.len() != line.runs.len() {
                continue;
            }
            let matched = paragraph
                .children
                .iter_mut()
                .zip(&line.runs)
                .map(|(child, source)| {
                    let ParagraphChild::Run(run) = child else {
                        return None;
                    };
                    let [RunChild::Text(text)] = run.children.as_slice() else {
                        return None;
                    };
                    (text.text == source.text).then_some((run, source))
                })
                .collect::<Option<Vec<_>>>();
            for (run, source) in matched.into_iter().flatten() {
                let text = source.text.trim();
                if !source.style.font_embedded
                    && source.style.placement.is_none()
                    && (text.starts_with('(') || text.starts_with('（'))
                    && text.contains('年')
                    && text.contains('月')
                    && text.contains('日')
                    && text.bytes().any(|byte| byte.is_ascii_digit())
                {
                    run.run_property = run.run_property.clone().stretch(90);
                }
            }
        }
    }
}
