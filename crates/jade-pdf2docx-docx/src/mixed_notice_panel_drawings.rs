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

/// ページ `page` の囲み `frame` の、二重罫の内線の範囲と線幅（pt）。
pub(super) fn inner_ring(
    source: &ParsedDocument,
    page: usize,
    frame: ParsedBounds,
) -> Option<(ParsedBounds, f32)> {
    frame_rings::inner_ring(&source.graphics, page, frame)
}

/// 縦書き公告の範囲と文字片。有効な候補をそのまま使い、署名を加える場合に複製する。
type Notice<'a> = Cow<'a, (ParsedBounds, Vec<usize>)>;

/// 囲みの一区画に収まる横書き表と縦書き公告。
struct Panel<'a> {
    /// 横書きの表と見出し、または表の無い横書きの公告を割り当てた範囲。
    slots: Vec<Slot>,
    /// 横座標の左から右へ並ぶ縦書き公告。
    notices: Vec<Notice<'a>>,
}

/// 横書きの字を組む範囲。
#[derive(Debug, Clone, Copy, PartialEq)]
struct Slot {
    /// 範囲。
    bounds: ParsedBounds,
    /// 表を一つ持つか（持たないのは文章だけの囲み）。
    has_table: bool,
}

/// ページの組版に使う枠と区画。
struct PanelPlan<'a> {
    /// 原本の外枠。
    frames: Vec<ParsedBounds>,
    /// 外枠を切り分けた区画ごとの、表と縦書きの割当。
    panels: Vec<Panel<'a>>,
    /// 囲みの中の仕切り線。
    separators: Vec<ParsedGraphicElement>,
    /// 左右の端に背景画像だけを含む囲みがあるか。
    raster_rail: bool,
}

/// 原本の枠にすべての表と本文を一意に割り当てる。
fn plan<'a>(
    source: &ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    (page_width, _): (f32, f32),
    notices: &'a [(ParsedBounds, Vec<usize>)],
) -> Option<PanelPlan<'a>> {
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
    let texts = source
        .text_elements
        .iter()
        .enumerate()
        .filter(|(_, text)| text.page == page && !text.text.trim().is_empty())
        .map(|(index, text)| (index, normalized_bounds(text.bounds)))
        .collect::<Vec<_>>();
    // 囲みがすべて公告の二重罫のページでは、囲みの外の本文は流れに残し、囲みだけを図形にする。
    let double_ruled = frames
        .iter()
        .all(|&frame| inner_ring(source, page, frame).is_some());
    let framed = |bounds: ParsedBounds| frames.iter().any(|&f| contains(f, bounds, 0.));
    let outside = |bounds: ParsedBounds| !frames.iter().any(|&f| overlaps(f, bounds));
    if frames
        .iter()
        .enumerate()
        .any(|(i, a)| frames[..i].iter().any(|b| overlaps(*a, *b)))
        || !notices
            .iter()
            .all(|(b, _)| framed(*b) || (double_ruled && outside(*b)))
        || texts.iter().any(|(_, b)| {
            b.y0 < top
                && match frames.iter().filter(|f| owns(**f, *b)).take(2).count() {
                    0 => !double_ruled,
                    count => count != 1,
                }
        })
    {
        return None;
    }
    let source_tables =
        infer_positioned_tables_for_source_pages(source, Some(spacing), |p| p == page);
    if source_tables.len() < if double_ruled { 1 } else { 4 }
        || frames.len() + source_tables.len() + notices.len() > 64
        || source_tables
            .iter()
            .any(|t| !(framed(t.bounds) || double_ruled && outside(t.bounds)))
    {
        return None;
    }
    let tables = source_tables
        .iter()
        .map(|table| table.bounds)
        .collect::<Vec<_>>();
    let mut raster_rail = false;
    let mut separators = Vec::new();
    let mut panels = Vec::with_capacity(frames.len());
    for &frame in &frames {
        let empty = !tables
            .iter()
            .chain(notices.iter().map(|(bounds, _)| bounds))
            .any(|&bounds| contains(frame, bounds, 0.));
        if empty && texts.iter().any(|(_, b)| owns(frame, *b)) {
            // 表も縦書きの公告も無い、横書きの文章だけの囲み（官報 0191・0367）。
            if !double_ruled {
                return None;
            }
            panels.push(Panel {
                slots: vec![Slot {
                    bounds: frame,
                    has_table: false,
                }],
                notices: Vec::new(),
            });
            continue;
        }
        if empty {
            // 左端か右端の枠が背景画像の中にある構成。
            if raster_rail || !at_page_side(frame, page_width) {
                return None;
            }
            raster_rail = true;
            panels.push(Panel {
                slots: Vec::new(),
                notices: Vec::new(),
            });
            continue;
        }
        let blocks = tables
            .iter()
            .copied()
            .chain(notices.iter().map(|(bounds, _)| *bounds))
            .collect::<Vec<_>>();
        let bounds = texts.iter().map(|(_, bounds)| *bounds).collect::<Vec<_>>();
        let inner_rules = frame_separators(source, page, frame, &tables);
        let rules = inner_rules
            .iter()
            .map(|rule| rule.bounds)
            .filter(|rule| rule.y0 == rule.y1)
            .collect::<Vec<_>>();
        separators.extend(inner_rules);
        panels.extend(cells::split(
            frame,
            &cells::Contents {
                blocks: &blocks,
                texts: &bounds,
                rules: &rules,
            },
            &mut |cell| panel(source, page, cell, &tables, notices, &texts),
        )?);
    }
    if raster_rail {
        if panels.len() < 6 || (panels.len() == frames.len() && notices.len() < 3) {
            return None;
        }
    // 背景と囲みの中の画像は原本の位置に置く。囲みの外の画像は本文の流れに属する。
    } else if source.image_elements.iter().any(|image| {
        image.page == page
            && !is_page_sized_image(source, image)
            && !frames
                .iter()
                .any(|frame| contains(*frame, normalized_bounds(image.bounds), 0.))
    }) {
        return None;
    }
    // 区画・公告・外枠と内側の細い枠・仕切り線の図形が、1 ページ分の ID に収まるか。
    let drawings = panels
        .iter()
        .map(|panel| panel.slots.len() + panel.notices.len())
        .sum::<usize>()
        + 2 * frames.len()
        + separators.len();
    if drawings > DRAWINGS_PER_PAGE as usize {
        return None;
    }
    Some(PanelPlan {
        frames,
        panels,
        separators,
        raster_rail,
    })
}

/// 欧文の語（英字が 4 字以上続く）を含むか。
fn has_latin_word(text: &str) -> bool {
    text.split(|ch: char| !ch.is_ascii_alphabetic())
        .any(|word| word.len() >= 4)
}

/// 区画 `cell` に、左から横書きの表、その右に縦書きの公告が並ぶとき、すべての字を一意に割り当てる。
fn panel<'a>(
    source: &ParsedDocument,
    page: usize,
    cell: ParsedBounds,
    tables: &[ParsedBounds],
    notices: &'a [(ParsedBounds, Vec<usize>)],
    texts: &[(usize, ParsedBounds)],
) -> Option<Panel<'a>> {
    let mut tables = tables
        .iter()
        .copied()
        .filter(|&bounds| contains(cell, bounds, 0.))
        .collect::<Vec<_>>();
    tables.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    let mut notices = notices_in_frame(notices, cell)?;
    let table_edge = tables.iter().map(|table| table.x1).reduce(f32::max);
    if let Some(mut left_edge) = table_edge {
        for notice in &mut notices {
            include_vertical_signatures(source, page, notice, left_edge);
            left_edge = notice.0.x1;
        }
    }
    include_stray_columns(
        source,
        &mut notices,
        texts
            .iter()
            .copied()
            .filter(|(_, bounds)| owns(cell, *bounds) && table_edge.is_none_or(|x| bounds.x0 > x)),
    );
    if !apart(&notices) {
        return None;
    }
    let right = notices.first().map_or(cell.x1, |notice| notice.0.x0 - 2.);
    let slots = horizontal_slots(cell, right, &tables)?;
    let owned_once =
        texts
            .iter()
            .filter(|(_, bounds)| owns(cell, *bounds))
            .all(|(index, bounds)| {
                let owners = slots
                    .iter()
                    .filter(|slot| owns(slot.bounds, *bounds))
                    .count()
                    + notices
                        .iter()
                        .filter(|notice| notice.1.contains(index))
                        .count();
                owners == 1
            });
    owned_once.then_some(Panel { slots, notices })
}

/// 囲み `frame` の中の、表にも二重罫の内線にも属さない横の実線と、罫線用の字で引いた縦の区切り線
/// （[`crate::vertical_pages::keep_divider_glyphs`] が破線にしたもの）。
fn frame_separators(
    source: &ParsedDocument,
    page: usize,
    frame: ParsedBounds,
    tables: &[ParsedBounds],
) -> Vec<ParsedGraphicElement> {
    let ring = inner_ring(source, page, frame).map(|(ring, _)| ring);
    source
        .graphics
        .iter()
        .filter(|graphic| {
            graphic.page == page
                && graphic.stroke_width > 0.
                && !on_frame_edge(graphic, frame)
                && ring.is_none_or(|ring| !on_frame_edge(graphic, ring))
        })
        .map(|graphic| ParsedGraphicElement {
            bounds: normalized_bounds(graphic.bounds),
            ..graphic.clone()
        })
        .filter(|graphic| {
            let rule = graphic.bounds;
            let (across, along) = if graphic.dashed {
                (rule.x1 - rule.x0, rule.y1 - rule.y0)
            } else {
                (rule.y1 - rule.y0, rule.x1 - rule.x0)
            };
            across < 0.01
                && along >= MIN_SEPARATOR_PT
                && contains(frame, rule, 0.)
                && !tables
                    .iter()
                    .any(|table| contains(*table, rule, EDGE_TOLERANCE))
        })
        .collect()
}

/// 囲みの中の仕切り線とみなす長さの下限（pt）。
const MIN_SEPARATOR_PT: f32 = 90.;

/// 囲みがページの左右どちらかの端の帯（幅の 24% 以内）に収まるか。
fn at_page_side(frame: ParsedBounds, page_width: f32) -> bool {
    const SIDE_RATIO: f32 = 0.24;
    frame.x1 <= page_width * SIDE_RATIO || frame.x0 >= page_width * (1. - SIDE_RATIO)
}

/// 文字片を共有する候補を一つにまとめ、左から右へ離れて並ぶ公告を順に返す。
fn notices_in_frame(
    notices: &[(ParsedBounds, Vec<usize>)],
    frame: ParsedBounds,
) -> Option<Vec<Notice<'_>>> {
    let mut found: Vec<Notice<'_>> = Vec::new();
    for notice in notices
        .iter()
        .filter(|(bounds, _)| contains(frame, *bounds, 0.))
    {
        let mut notice = Cow::Borrowed(notice);
        while let Some(shared) = found
            .iter()
            .position(|other| other.1.iter().any(|member| notice.1.contains(member)))
        {
            let other = found.remove(shared);
            let (bounds, members) = notice.to_mut();
            *bounds = ParsedBounds {
                x0: bounds.x0.min(other.0.x0),
                y0: bounds.y0.min(other.0.y0),
                x1: bounds.x1.max(other.0.x1),
                y1: bounds.y1.max(other.0.y1),
            };
            members.extend(&other.1);
            members.sort_unstable();
            members.dedup();
        }
        found.push(notice);
    }
    found.sort_by(|a, b| a.0.x0.total_cmp(&b.0.x0));
    apart(&found).then_some(found)
}

/// 左から右へ並ぶ公告の間がすべて空いているか。
fn apart(notices: &[Notice<'_>]) -> bool {
    notices
        .windows(2)
        .all(|pair| pair[1].0.x0 - pair[0].0.x1 > EDGE_TOLERANCE)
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

/// どの公告にも入らなかった縦書きの字（行の少ない署名の列や、列の末尾の 1 字）を、横に最も近い公告へ
/// 含める。官報 0455・1271。
fn include_stray_columns(
    source: &ParsedDocument,
    notices: &mut [Notice<'_>],
    texts: impl Iterator<Item = (usize, ParsedBounds)>,
) {
    for (index, text) in texts {
        if notices.iter().any(|notice| notice.1.contains(&index))
            || !crate::vertical_notice_cells::vertical_fragment(&source.text_elements[index])
        {
            continue;
        }
        let distance = |notice: &Notice<'_>| (notice.0.x0 - text.x1).max(text.x0 - notice.0.x1);
        let Some(nearest) = notices
            .iter_mut()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        else {
            return;
        };
        let (bounds, members) = nearest.to_mut();
        *bounds = ParsedBounds {
            x0: bounds.x0.min(text.x0),
            y0: bounds.y0.min(text.y0),
            x1: bounds.x1.max(text.x1),
            y1: bounds.y1.max(text.y1),
        };
        members.push(index);
        members.sort_unstable();
    }
}

/// すべての範囲が重ならないと確認できたら、原本の位置に内容を作る。
fn compose(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    size: (f32, f32),
    notices: &[(ParsedBounds, Vec<usize>)],
) -> Option<(Vec<ParsedBounds>, String)> {
    let plan = plan(source, spacing, page, size, notices)?;
    let frames = plan.frames.clone();
    if plan.raster_rail {
        // 枠だけで確定できる場合は既存の組版を使う。
        if let Some(xml) = compose_panels(source, spacing, page, size, &plan, None) {
            return Some((frames, xml));
        }
    }
    let mut tables = normalized_page_tables(source, spacing, page, size);
    tables.retain(|table| {
        plan.frames
            .iter()
            .any(|&frame| overlaps(frame, table.bounds))
    });
    if tables.len()
        != plan
            .panels
            .iter()
            .flat_map(|panel| &panel.slots)
            .filter(|slot| slot.has_table)
            .count()
    {
        return None;
    }
    let xml = compose_panels(source, spacing, page, size, &plan, Some(&tables))?;
    Some((frames, xml))
}

/// 1 ページの図形に割り当てる DrawingML ID の数。
const DRAWINGS_PER_PAGE: u32 = 256;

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
    let mut id = (FIRST_DRAWING_ID + 10_000_000)
        .checked_add(u32::try_from(page).ok()?.checked_mul(DRAWINGS_PER_PAGE)?)?;
    id.checked_add(DRAWINGS_PER_PAGE)?;
    for Panel { slots, notices } in &plan.panels {
        for notice in notices.iter().rev() {
            let (bounds, members) = notice.as_ref();
            xml.push_str(&vertical_drawing(
                source, spacing, page, size.1, *bounds, members, id,
            )?);
            id += 1;
        }
        for &slot in slots {
            xml.push_str(&horizontal_drawing(
                source,
                spacing,
                page,
                size,
                slot,
                id,
                page_tables,
            )?);
            id += 1;
        }
    }
    for &frame in &plan.frames {
        xml.push_str(&outline(source, page, size.1, frame, &mut id)?);
    }
    for separator in &plan.separators {
        xml.push_str(&separator_drawing(size.1, separator, id)?);
        id += 1;
    }
    Some(xml)
}

/// 同じ枠にある表を、隣の表までの中央で区切る。
fn horizontal_slots(frame: ParsedBounds, right: f32, tables: &[ParsedBounds]) -> Option<Vec<Slot>> {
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
        slots.push(Slot {
            bounds,
            has_table: true,
        });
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
    Slot { bounds, has_table }: Slot,
    id: u32,
    page_tables: Option<&[PositionedTable]>,
) -> Option<String> {
    let mut region = region(source, page, size, bounds);
    std::mem::swap(&mut source.embedded_fonts, &mut region.embedded_fonts);
    vertical_blocks::transpose(&mut region);
    split_text_at_vertical_rules(&mut region, spacing);
    vertical_labels::merge(&mut region);
    let local_tables;
    let tables = if !has_table {
        Some(&[][..])
    } else if let Some(tables) = page_tables {
        let mut within = tables
            .iter()
            .filter(|table| contains(bounds, table.bounds, 0.));
        within
            .next()
            .filter(|_| within.next().is_none())
            .map(std::slice::from_ref)
    } else {
        local_tables = infer_positioned_tables_for_source_pages(&region, Some(spacing), |_| true);
        match local_tables.as_slice() {
            [table] if contains(bounds, table.bounds, 0.) => Some(local_tables.as_slice()),
            _ => None,
        }
    };
    let xml = tables
        .and_then(|tables| drawing(&mut region, spacing, tables, bounds, size, id, (None, true)));
    std::mem::swap(&mut source.embedded_fonts, &mut region.embedded_fonts);
    xml
}

/// 囲みの中の横か縦の仕切り線を、元の長さと線幅で描く。
fn separator_drawing(page_height: f32, rule: &ParsedGraphicElement, id: u32) -> Option<String> {
    let b = rule.bounds;
    let stroke = pdf_points_to_emu(rule.stroke_width)?.max(1);
    let middle = stroke / 2;
    let left = pdf_points_to_emu(b.x0)?;
    let top = pdf_points_to_emu(page_height - b.y1)?;
    let vertical = b.x0 == b.x1;
    let (offset, size, end) = if vertical {
        let length = pdf_points_to_emu(b.y1 - b.y0)?;
        ([left - middle, top], [stroke, length], [middle, length])
    } else {
        let length = pdf_points_to_emu(b.x1 - b.x0)?;
        ([left, top - middle], [length, stroke], [length, middle])
    };
    let start = if vertical { [middle, 0] } else { [0, middle] };
    let geometry = format!(
        concat!(
            r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="l" t="t" r="r" b="b"/><a:pathLst>"#,
            r#"<a:path w="{width}" h="{height}" fill="none"><a:moveTo><a:pt x="{x0}" y="{y0}"/></a:moveTo>"#,
            r#"<a:lnTo><a:pt x="{x1}" y="{y1}"/></a:lnTo></a:path></a:pathLst></a:custGeom>"#,
            r#"<a:noFill/><a:ln w="{stroke}"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln>"#,
        ),
        width = size[0],
        height = size[1],
        x0 = start[0],
        y0 = start[1],
        x1 = end[0],
        y1 = end[1],
        stroke = stroke,
    );
    let end = page_end::empty_page(None).build();
    Some(anchored_box(
        id,
        offset,
        size,
        [0; 3],
        &geometry,
        std::str::from_utf8(&end).ok()?,
    ))
}

/// 背景のある枠にも、横書きと縦書きを囲む元の外罫を描き、二重罫なら内線も描く。
/// `id` は描いた図形の数だけ進める。
fn outline(
    source: &ParsedDocument,
    page: usize,
    page_height: f32,
    frame: ParsedBounds,
    id: &mut u32,
) -> Option<String> {
    let stroke = source
        .graphics
        .iter()
        .filter(|g| g.page == page && owns(frame, g.bounds) && on_frame_edge(g, frame))
        .map(|g| g.stroke_width)
        .reduce(f32::max)?;
    let mut xml = rectangle(page_height, frame, stroke, *id)?;
    *id += 1;
    if let Some((ring, stroke)) = inner_ring(source, page, frame) {
        xml.push_str(&rectangle(page_height, ring, stroke, *id)?);
        *id += 1;
    }
    Some(xml)
}

/// 罫線の中心を通る長方形を、元の線幅で描く。
fn rectangle(page_height: f32, frame: ParsedBounds, stroke: f32, id: u32) -> Option<String> {
    let width = pdf_points_to_emu(frame.x1 - frame.x0)?;
    let height = pdf_points_to_emu(frame.y1 - frame.y0)?;
    let offset = [
        pdf_points_to_emu(frame.x0)?,
        pdf_points_to_emu(page_height - frame.y1)?,
    ];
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

#[path = "notice_panel_cells.rs"]
mod cells;
#[path = "notice_frame_rings.rs"]
mod frame_rings;

#[cfg(test)]
#[path = "mixed_notice_panel_plan_tests.rs"]
mod plan_tests;

#[cfg(test)]
mod tests {
    use super::*;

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
        let merged = notices_in_frame(&notices, frame).unwrap();
        let [merged] = merged.as_slice() else {
            panic!("一つの公告に統合する")
        };
        assert_eq!(merged.0.x0, signature.x0);
        assert_eq!(merged.0.x1, main.x1);
        assert_eq!(merged.1, [0, 1, 2, 3]);
        let independent = [(main, vec![0, 1, 2]), (signature, vec![3, 4])];
        assert!(notices_in_frame(&independent, frame).is_none());
    }

    /// 中央の見出しは、枠の端に届かない行も左右の字下げを同じだけ減らす（官報 0676 の「貸借対照表の
    /// 要旨」は、代替フォントの数字の分だけ折り返していた）。左寄せの行は動かさない。
    #[test]
    fn centred_headings_get_equal_slack_on_both_sides() {
        let heading = |centred: bool| {
            let paragraph = docx_rs::Paragraph::new().indent(Some(457), None, Some(483), None);
            if centred {
                paragraph.align(docx_rs::AlignmentType::Center)
            } else {
                paragraph
            }
        };
        let mut body = Docx::new()
            .add_paragraph(heading(true))
            .add_paragraph(heading(false));
        let page = crate::StructuredTextPage {
            page: 0,
            lines: Vec::new(),
            band_split_lines: None,
            landscape_prose: None,
            column_rule_x: None,
            has_charts: false,
            positioned_report: false,
        };
        fit_headings(&mut body, &page, 300.);
        let indents = body
            .document
            .children
            .iter()
            .filter_map(|child| match child {
                DocumentChild::Paragraph(paragraph) => {
                    paragraph.property.indent.as_ref().map(|i| (i.start, i.end))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(indents, [(Some(297), Some(323)), (Some(457), Some(483))]);
    }

    /// 枠の端まで届く欧文だけの行は、日付と同じく字の幅を詰めて折り返しを防ぐ（官報 1260 の住所）。
    /// 和文の混じる行はそのままにする。
    #[test]
    fn a_latin_line_reaching_the_frame_edge_is_narrowed() {
        let narrowed = |text: &str| {
            let line = crate::StructuredTextLine {
                top_y: 0.,
                left_x: 10.,
                right_x: 95.,
                alignment: crate::ParagraphAlignment::Left,
                runs: vec![crate::StructuredTextRun {
                    text: text.into(),
                    style: Default::default(),
                }],
                split_from_row: false,
                text: text.into(),
                tab_baseline: None,
                algorithm_marker_baseline: None,
            };
            let page = crate::StructuredTextPage {
                page: 0,
                lines: vec![line],
                band_split_lines: None,
                landscape_prose: None,
                column_rule_x: None,
                has_charts: false,
                positioned_report: false,
            };
            let mut body = Docx::new().add_paragraph(
                docx_rs::Paragraph::new().add_run(docx_rs::Run::new().add_text(text)),
            );
            fit_headings(&mut body, &page, 100.);
            let xml = String::from_utf8(docx_rs::BuildXML::build(&body.document)).unwrap();
            xml.contains(r#"<w:w w:val="90""#)
        };
        assert!(narrowed("13－23, Shibaura 4-Chome, Minato-ku,"));
        assert!(!narrowed("東京都港区 Shibaura ビル"));
    }

    /// 枠の端まで届く和欧混植の行は、数字と和文の間の空きの分の余裕を右に取り、折り返さない
    /// （官報 0216 の日付と住所の行）。枠の端から離れた行はそのままにする。
    #[test]
    fn a_mixed_line_reaching_the_frame_edge_gets_room_on_its_right() {
        let end_indent = |right_x: f32| {
            let text = "令和８年６月12日 東京都品川区39番20号";
            let runs = vec![crate::StructuredTextRun {
                text: text.into(),
                style: crate::StructuredTextStyle {
                    font_size: 8.,
                    ..Default::default()
                },
            }];
            let line = crate::StructuredTextLine {
                top_y: 0.,
                left_x: 10.,
                right_x,
                alignment: crate::ParagraphAlignment::Left,
                runs,
                split_from_row: false,
                text: text.into(),
                tab_baseline: None,
                algorithm_marker_baseline: None,
            };
            let page = crate::StructuredTextPage {
                page: 0,
                lines: vec![line],
                band_split_lines: None,
                landscape_prose: None,
                column_rule_x: None,
                has_charts: false,
                positioned_report: false,
            };
            let paragraph = docx_rs::Paragraph::new()
                .indent(Some(40), None, Some(0), None)
                .add_run(docx_rs::Run::new().add_text(text));
            let mut body = Docx::new().add_paragraph(paragraph);
            fit_headings(&mut body, &page, 200.);
            let [DocumentChild::Paragraph(paragraph)] = body.document.children.as_slice() else {
                unreachable!();
            };
            paragraph.property.indent.as_ref().unwrap().end
        };
        // 1 字と、境目 6 か所の四分アキ。
        assert_eq!(end_indent(195.), Some(-400));
        assert_eq!(end_indent(150.), Some(0));
    }

    /// 左右に離れた公告を、左から右の順で独立して返す。
    #[test]
    fn separate_notices_are_returned_from_left_to_right() {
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
            y1: 180.,
            ..right
        };
        let mut notices = [(right, vec![1, 2]), (left, vec![3, 4])];
        let found = notices_in_frame(&notices, frame).unwrap();
        assert_eq!(
            found.iter().map(|notice| notice.0).collect::<Vec<_>>(),
            [left, right]
        );
        notices[1].0.x1 = right.x0;
        assert!(notices_in_frame(&notices, frame).is_none());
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
        assert_eq!((slots[0].bounds.x0, slots[0].bounds.x1), (40., 290.));
        assert_eq!((slots[1].bounds.x0, slots[1].bounds.x1), (290., 440.));
        let crossing = ParsedBounds { x0: 275., ..right };
        assert!(horizontal_slots(frame, 440., &[left, crossing]).is_none());
        assert!(horizontal_slots(frame, 400., &[left, right]).is_none());
    }
}

/// 中央そろえの段落の左右の字下げを同じだけ減らし、字の中心を動かさずに行の幅に余裕を持たせる。
///
/// 字下げは原本の行の幅ちょうどに決まるので、代替フォントの送りが少しでも広いと最後の字が折り返し、
/// 下の表まで押し下げる（官報 0457 の「令和８年９月29日」）。
fn loosen_centred(property: &mut docx_rs::ParagraphProperty) {
    /// 行の片側に足す余裕（twips、8pt の字 1 字分）。
    const SLACK_TWIPS: i32 = 160;
    if property
        .alignment
        .as_ref()
        .is_none_or(|alignment| alignment.val != "center")
    {
        return;
    }
    if let Some(indent) = &mut property.indent
        && let (Some(start), Some(end)) = (indent.start, indent.end)
    {
        let slack = start.min(end).clamp(0, SLACK_TWIPS);
        indent.start = Some(start - slack);
        indent.end = Some(end - slack);
    }
}

/// 枠の端まで届く日付の和欧混植を詰め、代替フォントで表の見出しが折り返すのを防ぐ。
pub(super) fn fit_headings(body: &mut Docx, page: &crate::StructuredTextPage, right: f32) {
    use docx_rs::{ParagraphChild, RunChild};
    for child in &mut body.document.children {
        if let DocumentChild::Paragraph(paragraph) = child {
            loosen_centred(&mut paragraph.property);
        }
    }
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
            let latin_line = has_latin_word(&line.text)
                && !line
                    .text
                    .chars()
                    .any(|ch| matches!(ch, '\u{3041}'..='\u{9fff}'));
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
            let Some(matched) = matched else {
                continue;
            };
            for (run, source) in matched {
                let text = source.text.trim();
                let date = (text.starts_with('(') || text.starts_with('（'))
                    && text.contains('年')
                    && text.contains('月')
                    && text.contains('日')
                    && text.bytes().any(|byte| byte.is_ascii_digit());
                // 欧文だけの行（官報 1260 の住所）も、代替フォントが広く、折り返して表を押し下げる。
                // Times で原本の長さに組む行（官報 1159 の商号）は詰めない。
                let is_fitted = source
                    .style
                    .font_name
                    .as_deref()
                    .is_some_and(|name| crate::mf_roman::face_of(name).is_some());
                if !source.style.font_embedded
                    && !is_fitted
                    && source.style.placement.is_none()
                    && (date || latin_line)
                {
                    run.run_property = run.run_property.clone().stretch(90);
                }
            }
            // 和欧混植の行は、LibreOffice が数字と和文の間に空ける分だけ長くなり、折り返して下の表を
            // 枠の外へ押し出す（官報 0216 の日付と住所の行）。
            if !latin_line {
                **paragraph =
                    crate::native_table_text::with_line_end_slack((**paragraph).clone(), line);
            }
        }
    }
}
