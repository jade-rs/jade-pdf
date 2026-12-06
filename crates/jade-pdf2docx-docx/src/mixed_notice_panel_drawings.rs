//! 縦書き公告と横書き表が同じ罫線内にあるページを、原本の座標に復元する。
use super::*;
use crate::{
    image_anchor, is_page_sized_image, page_end, split_text_at_vertical_rules, vertical_labels,
};
use std::borrow::Cow;

/// すべての罫線枠を組めたページだけ、本文を原本位置の図形に置き換える。
pub(super) fn extract(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    notices: &[(ParsedBounds, Vec<usize>)],
    drawings: &mut source_chart_package::Drawings,
) -> bool {
    if drawings.contains_key(&page) {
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

/// 縦書き公告の範囲と文字片。有効な候補をそのまま使い、署名を加える場合に複製する。
type Notice<'a> = Cow<'a, (ParsedBounds, Vec<usize>)>;

/// 一つの原本枠に収まる横書き表と縦書き公告。
struct Panel<'a> {
    /// 元の囲みの範囲。
    frame: ParsedBounds,
    /// 横書きの表と見出しを割り当てた範囲。
    slots: Vec<ParsedBounds>,
    /// 横座標の左から右へ並ぶ縦書き公告。
    notices: Vec<Notice<'a>>,
}

/// ページの組版に使う枠と、必要なら縦に分かれた囲みの情報。
struct PanelPlan<'a> {
    /// 左右の表と縦書きの割当。
    panels: Vec<Panel<'a>>,
    /// 左端に背景画像だけを含む囲みがあるか。
    raster_rail: bool,
    /// 短い仕切り線で区切られた大きな囲み。
    stacked: Option<StackedFrame>,
}

/// 同じ囲みの中の三段を分ける、原本に実在する二本の仕切り線。
struct StackedFrame {
    /// 仕切り線を含む外枠。
    outer: ParsedBounds,
    /// 仕切り線の範囲と線幅（pt）。
    separators: [(ParsedBounds, f32); 2],
}

/// 同じ左右端を持つ二枠のうち、短い横罫二本がほぼ等間隔に並ぶ大きな枠を確認する。
fn stacked_frame(
    graphics: &[ParsedGraphicElement],
    page: usize,
    frames: &[ParsedBounds],
) -> Option<StackedFrame> {
    let &[first, second] = frames else {
        return None;
    };
    let height = |frame: ParsedBounds| frame.y1 - frame.y0;
    let (outer, single) = if height(first) > height(second) {
        (first, second)
    } else {
        (second, first)
    };
    if (outer.x0 - single.x0).abs() > EDGE_TOLERANCE
        || (outer.x1 - single.x1).abs() > EDGE_TOLERANCE
        || overlaps(outer, single)
    {
        return None;
    }
    let single_height = height(single);
    let span = single_height * 0.80..=single_height * 1.20;
    let width = outer.x1 - outer.x0;
    let mut separators = graphics
        .iter()
        .filter_map(|graphic| {
            let rule = normalized_bounds(graphic.bounds);
            (graphic.page == page
                && !graphic.dashed
                && graphic.stroke_width > 0.
                && rule.y1 - rule.y0 < 0.01
                && rule.y0 > outer.y0 + *span.start()
                && rule.y0 < outer.y1 - *span.start()
                && rule.x0 > outer.x0 + EDGE_TOLERANCE
                && rule.x1 < outer.x1 - EDGE_TOLERANCE
                && rule.x1 - rule.x0 >= width * 0.95)
                .then_some((rule, graphic.stroke_width))
        })
        .collect::<Vec<_>>();
    separators.sort_by(|a, b| a.0.y0.total_cmp(&b.0.y0));
    let [lower, upper]: [(ParsedBounds, f32); 2] = separators.try_into().ok()?;
    if !span.contains(&(lower.0.y0 - outer.y0))
        || !span.contains(&(upper.0.y0 - lower.0.y0))
        || !span.contains(&(outer.y1 - upper.0.y0))
    {
        return None;
    }
    Some(StackedFrame {
        outer,
        separators: [lower, upper],
    })
}

/// 原本の枠にすべての表と本文を一意に割り当てる。
fn plan<'a>(
    source: &ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    page_width: f32,
    notices: &'a [(ParsedBounds, Vec<usize>)],
) -> Option<PanelPlan<'a>> {
    let all = vertical_blocks::closed_boxes(source, page);
    let mut frames = all
        .iter()
        .copied()
        .filter(|a| {
            !all.iter()
                .any(|b| b != a && contains(*b, *a, -EDGE_TOLERANCE))
        })
        .collect::<Vec<_>>();
    let stacked = (notices.len() == 2)
        .then(|| stacked_frame(&source.graphics, page, &frames))
        .flatten();
    if let Some(StackedFrame {
        outer,
        separators: [(lower, _), (upper, _)],
    }) = &stacked
    {
        frames.retain(|frame| frame != outer);
        frames.extend([
            ParsedBounds {
                y1: lower.y0,
                ..*outer
            },
            ParsedBounds {
                y0: lower.y0,
                y1: upper.y0,
                ..*outer
            },
            ParsedBounds {
                y0: upper.y0,
                ..*outer
            },
        ]);
    }
    let top = frames.iter().map(|frame| frame.y1).reduce(f32::max)?;
    let four_bands = four_aligned_bands(&frames) && notices.len() > frames.len();
    if stacked.is_none()
        && !four_bands
        && (frames.len() < 5
            || (notices.len() < 3
                && !frames
                    .iter()
                    .any(|&a| frames.iter().any(|&b| aligned_neighbors(a, b)))))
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
                && frames.iter().filter(|f| owns(**f, b)).take(2).count() != 1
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
        let mut frame_notices = notices_in_frame(notices, frame, four_bands)?;
        if let Some(mut left_edge) = tables.iter().map(|table| table.x1).reduce(f32::max) {
            for notice in &mut frame_notices {
                include_vertical_signatures(source, page, notice, left_edge);
                left_edge = notice.0.x1;
            }
        }
        let right = frame_notices
            .first()
            .map_or(frame.x1, |notice| notice.0.x0 - 2.);
        let slots = horizontal_slots(frame, right, &tables)?;
        if tables.is_empty() {
            // 左端の枠が背景画像の中にある構成。文字があるときは通常の組版に任せる。
            if raster_rail || !frame_notices.is_empty() || frame.x1 > page_width * 0.24 {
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
                + frame_notices
                    .iter()
                    .filter(|notice| notice.1.contains(&i))
                    .count();
            owners != 1
        }) {
            return None;
        }
        panels.push(Panel {
            frame,
            slots,
            notices: frame_notices,
        });
    }
    if raster_rail {
        if frames.len() < 6 || (stacked.is_none() && notices.len() < 3) {
            return None;
        }
    } else {
        // 横書き表が並ぶ囲み、または別々の囲みが同じ高さで並ぶ行の繰り返しを確認する。
        let repeated_mixed_frames = panels
            .iter()
            .filter(|panel| !panel.notices.is_empty() && panel.slots.len() > 1)
            .take(2)
            .count()
            == 2;
        let qualified_notices =
            notices.len() >= 3 && (repeated_mixed_frames || repeated_neighbor_frames(&panels));
        if four_bands
            && (!repeated_mixed_frames
                || panels.iter().any(|panel| panel.notices.is_empty())
                || !panels.iter().any(|panel| panel.notices.len() == 2))
        {
            return None;
        }
        if stacked.is_none() && !qualified_notices && !repeated_horizontal_pairs(&panels)
            || source
                .image_elements
                .iter()
                .any(|image| image.page == page && !is_page_sized_image(source, image))
        {
            return None;
        }
    }
    Some(PanelPlan {
        panels,
        raster_rail,
        stacked,
    })
}

/// 四つの囲みが同じ左右端と高さを持つ、縦四段の原本か確認する。
fn four_aligned_bands(frames: &[ParsedBounds]) -> bool {
    let [first, rest @ ..] = frames else {
        return false;
    };
    frames.len() == 4
        && rest.iter().all(|frame| {
            (frame.x0 - first.x0).abs() <= EDGE_TOLERANCE
                && (frame.x1 - first.x1).abs() <= EDGE_TOLERANCE
                && ((frame.y1 - frame.y0) - (first.y1 - first.y0)).abs() <= EDGE_TOLERANCE
        })
}

/// 同じ上下端の別枠に単独の表と横並びの二表が置かれる行を確認する。
fn repeated_horizontal_pairs(panels: &[Panel<'_>]) -> bool {
    let mut pairs = panels.iter().filter(|panel| {
        panel.notices.is_empty()
            && panel.slots.len() == 2
            && panels.iter().any(|neighbor| {
                neighbor.notices.is_empty()
                    && neighbor.slots.len() == 1
                    && aligned_neighbors(panel.frame, neighbor.frame)
            })
    });
    let Some(first) = pairs.next() else {
        return false;
    };
    pairs.any(|panel| (panel.frame.y1 - first.frame.y1).abs() > EDGE_TOLERANCE)
}

/// 互いに離れた二枠の上端と下端が原本の同じ行にそろっているか確認する。
fn aligned_neighbors(a: ParsedBounds, b: ParsedBounds) -> bool {
    (a.x1 < b.x0 || b.x1 < a.x0)
        && (a.y0 - b.y0).abs() <= EDGE_TOLERANCE
        && (a.y1 - b.y1).abs() <= EDGE_TOLERANCE
}

/// 文字片を共有する候補をまとめ、四段組では同じ高さで離れた公告を独立して保持する。
fn notices_in_frame(
    notices: &[(ParsedBounds, Vec<usize>)],
    frame: ParsedBounds,
    allow_separate: bool,
) -> Option<Vec<Notice<'_>>> {
    let mut candidates = notices
        .iter()
        .filter(|(bounds, _)| contains(frame, *bounds, 0.));
    let Some(first) = candidates.next() else {
        return Some(Vec::new());
    };
    let Some(second) = candidates.next() else {
        return Some(vec![Cow::Borrowed(first)]);
    };
    let ((a, one), (b, two)) = (first, second);
    if candidates.next().is_some() {
        return None;
    }
    if !one.iter().any(|member| two.contains(member)) {
        let (left, right) = if a.x0 < b.x0 {
            (first, second)
        } else {
            (second, first)
        };
        return (allow_separate
            && right.0.x0 - left.0.x1 > EDGE_TOLERANCE
            && (a.y0 - b.y0).abs() <= EDGE_TOLERANCE
            && (a.y1 - b.y1).abs() <= EDGE_TOLERANCE)
            .then(|| vec![Cow::Borrowed(left), Cow::Borrowed(right)]);
    }
    let bounds = ParsedBounds {
        x0: a.x0.min(b.x0),
        y0: a.y0.min(b.y0),
        x1: a.x1.max(b.x1),
        y1: a.y1.max(b.y1),
    };
    let mut members = one.clone();
    members.extend(two);
    members.sort_unstable();
    members.dedup();
    Some(vec![Cow::Owned((bounds, members))])
}

/// 横書き表との間にある、同じ公告の縦書き署名を左隣の列から順に回収する。
fn include_vertical_signatures(
    source: &ParsedDocument,
    page: usize,
    notice: &mut Notice<'_>,
    table_edge: f32,
) {
    loop {
        let bounds = notice.0;
        let fragments = source
            .text_elements
            .iter()
            .enumerate()
            .filter_map(|(index, text)| {
                let b = normalized_bounds(text.bounds);
                (text.page == page
                    && text.baseline_y.is_none()
                    && text.text.trim().chars().count() >= 2
                    && b.x0 > table_edge + EDGE_TOLERANCE
                    && b.x0 < bounds.x0
                    && b.x1 <= bounds.x0 + EDGE_TOLERANCE
                    && b.x1 >= bounds.x0 - text.font_size * 0.65
                    && b.y0 >= bounds.y0
                    && b.y1 <= bounds.y1
                    && b.y1 - b.y0 >= 1.35 * (b.x1 - b.x0))
                    .then_some((b.x0, index))
            })
            .collect::<Vec<_>>();
        let Some(left) = fragments.iter().map(|(left, _)| *left).reduce(f32::min) else {
            break;
        };
        let (bounds, members) = notice.to_mut();
        bounds.x0 = left;
        members.extend(fragments.into_iter().map(|(_, index)| index));
    }
    if let Cow::Owned((_, members)) = notice {
        members.sort_unstable();
        members.dedup();
    }
}

/// 同じ上下端の横書き専用枠と混在枠が複数行の中で横に並ぶか調べる。
fn repeated_neighbor_frames(panels: &[Panel<'_>]) -> bool {
    panels
        .iter()
        .filter(|panel| {
            !panel.notices.is_empty()
                && panel.slots.len() == 1
                && panels.iter().any(|neighbor| {
                    neighbor.notices.is_empty()
                        && neighbor.slots.len() == 1
                        && neighbor.frame.x1 < panel.frame.x0
                        && (neighbor.frame.y0 - panel.frame.y0).abs() <= EDGE_TOLERANCE
                        && (neighbor.frame.y1 - panel.frame.y1).abs() <= EDGE_TOLERANCE
                })
        })
        .take(2)
        .count()
        == 2
}

/// すべての範囲が重ならないと確認できたら、原本の位置に内容を作る。
fn compose(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    size: (f32, f32),
    notices: &[(ParsedBounds, Vec<usize>)],
) -> Option<(Vec<ParsedBounds>, String)> {
    let plan = plan(source, spacing, page, size.0, notices)?;
    let frames = plan.panels.iter().map(|panel| panel.frame).collect();
    if plan.raster_rail {
        // 枠だけで確定できる場合は既存の組版を使う。
        if let Some(xml) = compose_panels(source, spacing, page, size, &plan, None) {
            return Some((frames, xml));
        }
    }
    let tables = normalized_page_tables(source, spacing, page, size);
    if tables.len()
        != plan
            .panels
            .iter()
            .map(|panel| panel.slots.len())
            .sum::<usize>()
    {
        return None;
    }
    let xml = compose_panels(source, spacing, page, size, &plan, Some(&tables))?;
    Some((frames, xml))
}

/// 各枠を描き、一つでも表や公告を確定できなければページ全体を従来の組版に戻す。
fn compose_panels(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    size: (f32, f32),
    plan: &PanelPlan<'_>,
    page_tables: Option<&[PositionedTable]>,
) -> Option<String> {
    let mut xml = String::new();
    let mut id =
        (FIRST_DRAWING_ID + 10_000_000).checked_add(u32::try_from(page).ok()?.checked_mul(64)?)?;
    id.checked_add(64)?;
    for Panel {
        frame,
        slots,
        notices,
    } in &plan.panels
    {
        for notice in notices.iter().rev() {
            let (bounds, members) = notice.as_ref();
            xml.push_str(&vertical_drawing(
                source, spacing, page, size.1, *bounds, members, id,
            )?);
            id += 1;
        }
        for &bounds in slots {
            xml.push_str(&horizontal_drawing(
                source,
                spacing,
                page,
                size,
                bounds,
                id,
                page_tables,
            )?);
            id += 1;
        }
        if plan
            .stacked
            .as_ref()
            .is_none_or(|stacked| !contains(stacked.outer, *frame, 0.))
        {
            xml.push_str(&outline(source, page, size.1, *frame, id)?);
            id += 1;
        }
    }
    if let Some(stacked) = &plan.stacked {
        xml.push_str(&outline(source, page, size.1, stacked.outer, id)?);
        for (separator, stroke) in stacked.separators {
            id += 1;
            xml.push_str(&separator_drawing(size.1, separator, stroke, id)?);
        }
    }
    Some(xml)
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

/// 切り出す前に縦書きセルを整え、狭い囲みでもページ全体の罫線で表を確定する。
fn normalized_page_tables(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    size: (f32, f32),
) -> Vec<PositionedTable> {
    let bounds = ParsedBounds {
        x0: 0.,
        y0: 0.,
        x1: size.0,
        y1: size.1,
    };
    let mut full_page = region(source, page, size, bounds);
    std::mem::swap(&mut source.embedded_fonts, &mut full_page.embedded_fonts);
    vertical_blocks::transpose(&mut full_page);
    crate::ruby::attach(&mut full_page);
    split_text_at_vertical_rules(&mut full_page, spacing);
    vertical_labels::merge(&mut full_page);
    let tables = infer_positioned_tables_for_source_pages(&full_page, Some(spacing), |_| true);
    std::mem::swap(&mut source.embedded_fonts, &mut full_page.embedded_fonts);
    tables
}

/// 横書きの範囲に、元の文字と確認済みの表を配置する。
fn horizontal_drawing(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    size: (f32, f32),
    bounds: ParsedBounds,
    id: u32,
    page_tables: Option<&[PositionedTable]>,
) -> Option<String> {
    let mut region = region(source, page, size, bounds);
    std::mem::swap(&mut source.embedded_fonts, &mut region.embedded_fonts);
    vertical_blocks::transpose(&mut region);
    split_text_at_vertical_rules(&mut region, spacing);
    vertical_labels::merge(&mut region);
    let local_tables;
    let table = if let Some(tables) = page_tables {
        let mut within = tables
            .iter()
            .filter(|table| contains(bounds, table.bounds, 0.));
        within.next().filter(|_| within.next().is_none())
    } else {
        local_tables = infer_positioned_tables_for_source_pages(&region, Some(spacing), |_| true);
        match local_tables.as_slice() {
            [table] if contains(bounds, table.bounds, 0.) => Some(table),
            _ => None,
        }
    };
    let xml = table.and_then(|table| {
        drawing(
            &mut region,
            spacing,
            std::slice::from_ref(table),
            bounds,
            size,
            id,
            (None, true),
        )
    });
    std::mem::swap(&mut source.embedded_fonts, &mut region.embedded_fonts);
    xml
}

/// 縦に分かれた囲みの仕切り線を、元の長さと線幅で描く。
fn separator_drawing(page_height: f32, rule: ParsedBounds, stroke: f32, id: u32) -> Option<String> {
    let width = pdf_points_to_emu(rule.x1 - rule.x0)?;
    let stroke = pdf_points_to_emu(stroke)?.max(1);
    let middle = stroke / 2;
    let offset = [
        pdf_points_to_emu(rule.x0)?,
        pdf_points_to_emu(page_height - rule.y0)? - middle,
    ];
    let geometry = format!(
        concat!(
            r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="l" t="t" r="r" b="b"/><a:pathLst>"#,
            r#"<a:path w="{width}" h="{stroke}" fill="none"><a:moveTo><a:pt x="0" y="{middle}"/></a:moveTo>"#,
            r#"<a:lnTo><a:pt x="{width}" y="{middle}"/></a:lnTo></a:path></a:pathLst></a:custGeom>"#,
            r#"<a:noFill/><a:ln w="{stroke}"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln>"#,
        ),
        width = width,
        stroke = stroke,
        middle = middle
    );
    let end = page_end::empty_page(None).build();
    Some(anchored_box(
        id,
        offset,
        [width, stroke],
        [0; 3],
        &geometry,
        std::str::from_utf8(&end).ok()?,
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

    /// 同じ高さに三つの枠があっても、別の行で同じ表の配置が繰り返されるまで確定しない。
    #[test]
    fn horizontal_pairs_must_repeat_on_different_rows() {
        let panel = |x: f32, y: f32, grids| {
            let frame = ParsedBounds {
                x0: x,
                y0: y,
                x1: x + 100.,
                y1: y + 80.,
            };
            Panel {
                frame,
                slots: vec![frame; grids],
                notices: Vec::new(),
            }
        };
        let mut panels = vec![panel(0., 0., 2), panel(110., 0., 1), panel(220., 0., 2)];
        assert!(!repeated_horizontal_pairs(&panels));
        panels.extend([panel(0., 90., 1), panel(110., 90., 2)]);
        assert!(repeated_horizontal_pairs(&panels));
    }

    /// 同じ文字片を共有する候補だけを統合し、重複した文字番号を除く。
    #[test]
    fn overlapping_notice_candidates_keep_each_character_once() {
        let frame = ParsedBounds {
            x0: 50.,
            y0: 60.,
            x1: 470.,
            y1: 200.,
        };
        let main = ParsedBounds {
            x0: 320.,
            y0: 70.,
            x1: 460.,
            y1: 190.,
        };
        let signature = ParsedBounds {
            x0: 300.,
            y0: 70.,
            x1: 330.,
            y1: 120.,
        };
        let notices = [(main, vec![0, 1, 2]), (signature, vec![2, 3])];
        let merged = notices_in_frame(&notices, frame, false).unwrap();
        let [merged] = merged.as_slice() else {
            panic!("一つの公告に統合する")
        };
        assert_eq!(merged.0.x0, signature.x0);
        assert_eq!(merged.0.x1, main.x1);
        assert_eq!(merged.1, [0, 1, 2, 3]);
        let independent = [(main, vec![0, 1, 2]), (signature, vec![3, 4])];
        assert!(notices_in_frame(&independent, frame, false).is_none());
        assert!(notices_in_frame(&independent, frame, true).is_none());
    }

    /// 同じ高さの離れた公告だけを、左から右の順で独立して返す。
    #[test]
    fn separate_notices_require_a_horizontal_gap_and_matching_height() {
        let frame = ParsedBounds {
            x0: 50.,
            y0: 60.,
            x1: 470.,
            y1: 200.,
        };
        let right = ParsedBounds {
            x0: 380.,
            y0: 70.,
            x1: 460.,
            y1: 190.,
        };
        let left = ParsedBounds {
            x0: 200.,
            x1: 360.,
            ..right
        };
        let mut notices = [(right, vec![1, 2]), (left, vec![3, 4])];
        assert!(notices_in_frame(&notices, frame, false).is_none());
        let found = notices_in_frame(&notices, frame, true).unwrap();
        assert_eq!(
            found.iter().map(|notice| notice.0).collect::<Vec<_>>(),
            [left, right]
        );
        notices[1].0.y1 -= 10.;
        assert!(notices_in_frame(&notices, frame, true).is_none());
    }

    /// 原本の線の端と太さを保持し、短い線や破線だけでは枠を分けない。
    #[test]
    fn stacked_bands_require_two_long_inset_solid_rules() {
        let outer = ParsedBounds {
            x0: 20.,
            y0: 20.,
            x1: 420.,
            y1: 500.,
        };
        let single = ParsedBounds {
            y0: 510.,
            y1: 670.,
            ..outer
        };
        let rule = |y| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 25.,
                y0: y,
                x1: 415.,
                y1: y,
            },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut rules = [rule(340.), rule(180.)];
        let frames = [single, outer];
        let found = stacked_frame(&rules, 0, &frames).unwrap();
        assert_eq!(found.outer, outer);
        assert_eq!(
            found.separators,
            [(rules[1].bounds, 0.36), (rules[0].bounds, 0.36)]
        );
        rules[0].bounds.x1 = 395.;
        assert!(stacked_frame(&rules, 0, &frames).is_none());
        rules[0] = rule(340.);
        rules[1].dashed = true;
        assert!(stacked_frame(&rules, 0, &frames).is_none());
    }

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
