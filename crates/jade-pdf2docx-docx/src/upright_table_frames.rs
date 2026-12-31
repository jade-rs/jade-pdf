//! 縦書きページ内の横書きの囲みを、本文にアンカーした編集可能な表へ復元する。

use super::{
    Docx, Paragraph, ParsedBounds, ParsedDocument, ParsedGraphicElement, ParsedPage,
    PositionedTable, RepeatedPageChrome, SourceCharacterSpacing, StructuredPageSectionRefs,
    add_structured_page_blocks, infer_positioned_tables_for_source_pages, normalized_bounds,
    pdf_points_to_emu, source_chart_package, source_image_rows, structured_page_layout,
    table_rule_topology, text_lines_with_source_layout, vertical_blocks,
};
use docx_rs::{BuildXML, DocumentChild, LineSpacing, LineSpacingType};
use std::collections::{BTreeMap, BTreeSet};

#[path = "mixed_notice_panel_drawings.rs"]
mod mixed_notice_panels;

/// 接点の罫線の丸め誤差を吸収する幅（pt）。
const EDGE_TOLERANCE: f32 = 1.0;
/// 原本グラフと重複しない、横書き枠用のDrawingML IDの始点。
pub(super) const FIRST_DRAWING_ID: u32 = 1_100_000_000;

/// 回転前の座標で表と見出しを組み、復元できた囲みだけを縦書き本文から取り除く。
pub(super) fn extract(
    source: &mut ParsedDocument,
    pages: &[(usize, (f32, f32))],
    spacing: &SourceCharacterSpacing,
    mixed: &BTreeSet<usize>,
) -> source_chart_package::Drawings {
    let candidates = pages
        .iter()
        // 用紙の縮小処理はテキストボックスの余白とアンカー位置を縮めない。
        .filter(|(page, _)| {
            !source
                .quality
                .issues
                .contains(&jade_pdf2docx_parser::QualityIssue::PageResizedForWord { page: *page })
        })
        .filter_map(|&(page, size)| {
            let boxes = vertical_blocks::upright_boxes(source, page);
            (!boxes.is_empty()).then_some((page, (size, boxes)))
        })
        .collect::<BTreeMap<_, _>>();
    let mut drawings = source_chart_package::Drawings::new();
    if candidates.is_empty() {
        return drawings;
    }
    // 囲みの表の細いセルに縦に組んだ見出し（官報 0012 の「負債及び純資産の部」）は、表を推定する
    // 前に 1 つの文字片にまとめる。1 字ずつのままだと、同じ高さの字が別々の表の行に分かれる。
    for (&page, (_, boxes)) in &candidates {
        for &bounds in boxes {
            super::vertical_labels::merge_within(source, page, bounds);
        }
    }
    // 切り出す前にページ全体の罫線と本文を使って表を確定する。囲みを小さな別ページとして
    // 表推定へ掛けると、見出しや署名が表の外側の行に取り込まれることがある。
    let source_tables = infer_positioned_tables_for_source_pages(source, Some(spacing), |page| {
        candidates.contains_key(&page)
    });
    let mut id = FIRST_DRAWING_ID;
    for (page, (page_size, boxes)) in candidates {
        let require_all = mixed.contains(&page);
        let mut pending = Vec::new();
        for &bounds in &boxes {
            if boxes
                .iter()
                .any(|&other| other != bounds && overlaps(other, bounds))
                || source.image_elements.iter().any(|image| {
                    image.page == page
                        && overlaps(bounds, normalized_bounds(image.bounds))
                        && !super::is_page_sized_image(source, image)
                })
            {
                continue;
            }
            let mut tables = source_tables
                .iter()
                .filter(|table| {
                    table.page == page && contains(bounds, table.bounds, EDGE_TOLERANCE)
                })
                .cloned()
                .collect::<Vec<_>>();
            if tables.is_empty()
                || source_tables.iter().any(|table| {
                    table.page == page
                        && overlaps(bounds, table.bounds)
                        && !contains(bounds, table.bounds, EDGE_TOLERANCE)
                })
            {
                continue;
            }
            let mut region = region(source, page, page_size, bounds);
            // 枠の中の横書き行も、本文と同じ埋め込みフォントを使用する。
            std::mem::swap(&mut source.embedded_fonts, &mut region.embedded_fonts);
            if require_all {
                // 横書きページと同様に、表の縦書きの見出しも格子に載せる前に組み直す。
                vertical_blocks::transpose(&mut region);
                super::ruby::attach(&mut region);
                super::split_text_at_vertical_rules(&mut region, spacing);
                super::vertical_labels::merge(&mut region);
                let normalized =
                    infer_positioned_tables_for_source_pages(&region, Some(spacing), |_| true);
                if !normalized.is_empty()
                    && normalized
                        .iter()
                        .all(|t| contains(bounds, t.bounds, EDGE_TOLERANCE))
                {
                    tables = normalized;
                }
            }
            if tables
                .iter()
                .any(|table| !contains(bounds, table.bounds, -EDGE_TOLERANCE))
                && let Some(inner_tables) = enclosed_tables(&mut region, spacing, bounds)
            {
                tables = inner_tables;
            }
            let border = frame_border(&region, &tables, bounds).map(|stroke| FrameBorder {
                stroke,
                ring: mixed_notice_panels::inner_ring(source, page, bounds),
            });
            let xml = drawing(
                &mut region,
                spacing,
                &tables,
                bounds,
                page_size,
                id,
                (border, require_all),
            );
            std::mem::swap(&mut source.embedded_fonts, &mut region.embedded_fonts);
            if let Some(xml) = xml {
                id += 1;
                if require_all {
                    pending.push((bounds, xml));
                } else {
                    drawings.entry(page).or_default().push_str(&xml);
                    remove_region(source, page, bounds);
                }
            }
        }
        if require_all && pending.len() == boxes.len() {
            for (bounds, xml) in pending {
                drawings.entry(page).or_default().push_str(&xml);
                remove_region(source, page, bounds);
            }
        }
    }
    drawings
}

/// 内側の矩形の四辺が外側の矩形に収まるかを返す。
fn contains(outer: ParsedBounds, inner: ParsedBounds, tolerance: f32) -> bool {
    inner.x0 >= outer.x0 - tolerance
        && inner.x1 <= outer.x1 + tolerance
        && inner.y0 >= outer.y0 - tolerance
        && inner.y1 <= outer.y1 + tolerance
}

/// 二つの矩形が面積を持って重なるかを返す。
fn overlaps(a: ParsedBounds, b: ParsedBounds) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// テキストまたは罫線の中心が原本の囲みに属するかを返す。
fn owns(outer: ParsedBounds, inner: ParsedBounds) -> bool {
    let x = (inner.x0 + inner.x1) / 2.;
    let y = (inner.y0 + inner.y1) / 2.;
    x >= outer.x0 - EDGE_TOLERANCE
        && x <= outer.x1 + EDGE_TOLERANCE
        && y >= outer.y0 - EDGE_TOLERANCE
        && y <= outer.y1 + EDGE_TOLERANCE
}

/// 対角線を囲みの内外で判定するための矩形を作る。
fn diagonal_bounds(line: &jade_pdf2docx_parser::ParsedSourceDiagonal) -> ParsedBounds {
    ParsedBounds {
        x0: line.start[0],
        x1: line.end[0],
        y0: line.start[1],
        y1: line.end[1],
    }
}

/// 囲みの中の要素だけを元の座標のまま水平の表推定へ渡す。
fn region(
    source: &ParsedDocument,
    page: usize,
    (_, height): (f32, f32),
    bounds: ParsedBounds,
) -> ParsedDocument {
    ParsedDocument {
        quality: Default::default(),
        path: source.path.clone(),
        byte_len: source.byte_len,
        header: source.header.clone(),
        version: source.version.clone(),
        page_count: source.page_count,
        pages: vec![ParsedPage {
            page_number: page,
            width: bounds.x1,
            height,
            rotation: 0,
        }],
        text_elements: source
            .text_elements
            .iter()
            .filter(|item| item.page == page && owns(bounds, item.bounds))
            .cloned()
            .collect(),
        graphics: source
            .graphics
            .iter()
            .filter(|item| item.page == page && owns(bounds, item.bounds))
            .cloned()
            .collect(),
        fills: source
            .fills
            .iter()
            .filter(|item| item.page == page && owns(bounds, item.bounds))
            .cloned()
            .collect(),
        source_diagonals: source
            .source_diagonals
            .iter()
            .filter(|item| item.page == page && owns(bounds, diagonal_bounds(item)))
            .copied()
            .collect(),
        image_elements: Vec::new(),
        embedded_fonts: Vec::new(),
        text_preview: String::new(),
    }
}

/// 描画の中へ移した要素を元の本文から外し、同じ文字や罫線が二重にならないようにする。
fn remove_region(source: &mut ParsedDocument, page: usize, bounds: ParsedBounds) {
    source
        .text_elements
        .retain(|item| item.page != page || !owns(bounds, item.bounds));
    source
        .graphics
        .retain(|item| item.page != page || !owns(bounds, item.bounds));
    source
        .fills
        .retain(|item| item.page != page || !owns(bounds, item.bounds));
    source
        .source_diagonals
        .retain(|item| item.page != page || !owns(bounds, diagonal_bounds(item)));
}

/// 罫線が飾り枠の四辺に重なるかを確認する。
fn on_frame_edge(item: &ParsedGraphicElement, frame: ParsedBounds) -> bool {
    let rule = normalized_bounds(item.bounds);
    let near = |x: f32, y: f32| (x - y).abs() <= EDGE_TOLERANCE;
    (near(rule.x0, rule.x1) && (near(rule.x0, frame.x0) || near(rule.x0, frame.x1)))
        || (near(rule.y0, rule.y1) && (near(rule.y0, frame.y0) || near(rule.y0, frame.y1)))
}

/// 飾り枠まで表に含めた場合、枠と離れた四辺を持つ内側の格子を優先する。
fn enclosed_tables(
    region: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    frame: ParsedBounds,
) -> Option<Vec<PositionedTable>> {
    use super::table_grid::{Rule, is_ruled};
    let original = std::mem::take(&mut region.graphics);
    let mut horizontal = Vec::new();
    let mut vertical = Vec::new();
    for item in original.iter().filter(|item| !on_frame_edge(item, frame)) {
        region.graphics.push(item.clone());
        let b = normalized_bounds(item.bounds);
        if b.y0 == b.y1 {
            horizontal.push(Rule {
                at: b.y0,
                start: b.x0,
                end: b.x1,
            });
        } else if b.x0 == b.x1 {
            vertical.push(Rule {
                at: b.x0,
                start: b.y0,
                end: b.y1,
            });
        }
    }
    let tables = infer_positioned_tables_for_source_pages(region, Some(spacing), |_| true);
    region.graphics = original;
    (!tables.is_empty()
        && tables.iter().all(|table| {
            let b = table.bounds;
            contains(frame, b, -EDGE_TOLERANCE)
                && [b.y0, b.y1]
                    .into_iter()
                    .all(|y| is_ruled(&horizontal, y, b.x0, b.x1))
                && [b.x0, b.x1]
                    .into_iter()
                    .all(|x| is_ruled(&vertical, x, b.y0, b.y1))
        }))
    .then_some(tables)
}

/// 内側の表と離れている飾り罫の線幅を返す。
fn frame_border(
    region: &ParsedDocument,
    tables: &[PositionedTable],
    frame: ParsedBounds,
) -> Option<f32> {
    if tables
        .iter()
        .any(|table| !contains(frame, table.bounds, -EDGE_TOLERANCE))
    {
        return None;
    }
    region
        .graphics
        .iter()
        .filter(|item| on_frame_edge(item, frame))
        .map(|item| item.stroke_width)
        .reduce(f32::max)
}

/// 囲みの罫線を、横書き文字の余白と同じ用紙上の位置に描く。
fn geometry(
    bounds: ParsedBounds,
    page_height: f32,
    anchor: f32,
    width: i32,
    height: i32,
    border: Option<f32>,
) -> Option<String> {
    let Some(stroke) = border else {
        return Some(
            "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln>"
                .into(),
        );
    };
    let x0 = pdf_points_to_emu(bounds.x0 - anchor)?;
    let x1 = pdf_points_to_emu(bounds.x1 - anchor)?;
    let y0 = pdf_points_to_emu(page_height - bounds.y1 - anchor)?;
    let y1 = pdf_points_to_emu(page_height - bounds.y0 - anchor)?;
    let stroke = pdf_points_to_emu(stroke)?.max(1);
    Some(format!(
        concat!(
            r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="l" t="t" r="r" b="b"/><a:pathLst><a:path w="{width}" h="{height}" fill="none">"#,
            r#"<a:moveTo><a:pt x="{x0}" y="{y0}"/></a:moveTo><a:lnTo><a:pt x="{x1}" y="{y0}"/></a:lnTo>"#,
            r#"<a:lnTo><a:pt x="{x1}" y="{y1}"/></a:lnTo><a:lnTo><a:pt x="{x0}" y="{y1}"/></a:lnTo><a:close/>"#,
            r#"</a:path></a:pathLst></a:custGeom><a:noFill/><a:ln w="{stroke}"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln>"#,
        ),
        width = width,
        height = height,
        x0 = x0,
        y0 = y0,
        x1 = x1,
        y1 = y1,
        stroke = stroke,
    ))
}

/// 囲みの飾り罫。
#[derive(Debug, Clone, Copy)]
struct FrameBorder {
    /// 外罫の線幅（pt）。
    stroke: f32,
    /// 二重罫の内線の範囲と線幅（pt）。
    ring: Option<(ParsedBounds, f32)>,
}

/// 内線の図形に使う DrawingML ID の、外罫の図形からの差。
const RING_ID_OFFSET: u32 = 5_000_000;

/// 通常の横書き推定で組んだ本文要素をテキストボックスに入れる。
fn drawing(
    region: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    tables: &[PositionedTable],
    bounds: ParsedBounds,
    (page_width, page_height): (f32, f32),
    id: u32,
    (border, fit_headings): (Option<FrameBorder>, bool),
) -> Option<String> {
    super::ruby::attach(region);
    if tables.iter().any(|table| table.table.validate().is_err()) {
        return None;
    }
    let mut pages = text_lines_with_source_layout(region, tables, true, None, spacing, |_| true);
    let [page] = pages.as_mut_slice() else {
        return None;
    };
    if fit_headings {
        super::shared_left_edges::left_align(&mut page.lines);
    }
    let page = &*page;
    let rules = table_rule_topology::PageRules::new(region);
    let (_, margin) =
        structured_page_layout(region, tables, page, &RepeatedPageChrome::default(), &rules)?;
    let mut body = add_structured_page_blocks(
        Docx::new(),
        region,
        page,
        tables,
        None,
        StructuredPageSectionRefs::default(),
        None,
        &mut None,
        false,
        &source_image_rows::Source::new(region),
        &rules,
    )
    .ok()?;
    if fit_headings {
        mixed_notice_panels::fit_headings(&mut body, page, bounds.x1);
    }
    let mut content = String::new();
    for child in body.document.children {
        let xml = match child {
            DocumentChild::Paragraph(paragraph) => paragraph.build(),
            DocumentChild::Table(table) => table.build(),
            _ => return None,
        };
        content.push_str(std::str::from_utf8(&xml).ok()?);
    }
    let end = Paragraph::new().line_spacing(
        LineSpacing::new()
            .before(0)
            .after(0)
            .line(1)
            .line_rule(LineSpacingType::Exact),
    );
    content.push_str(std::str::from_utf8(&end.build()).ok()?);

    let left = margin.left as f32 / 20.;
    let top = margin.top as f32 / 20.;
    let anchor = left
        .min(top)
        .min(bounds.x0)
        .min(page_height - bounds.y1)
        .min(page_width - bounds.x1)
        .max(0.);
    let offset = pdf_points_to_emu(anchor)?;
    let width = pdf_points_to_emu(page_width - 2. * anchor)?;
    let height = pdf_points_to_emu((page_height - bounds.y0 + 8.).min(page_height) - anchor)?;
    let inset_left = pdf_points_to_emu(left - anchor)?;
    let inset_top = pdf_points_to_emu(top - anchor)?;
    let inset_right = pdf_points_to_emu(page_width - anchor - bounds.x1)?;
    if width <= 0 || height <= 0 || inset_left < 0 || inset_top < 0 || inset_right < 0 {
        return None;
    }
    let stroke = border.map(|border| border.stroke);
    let outline = geometry(bounds, page_height, anchor, width, height, stroke)?;
    let mut xml = anchored_box(
        id,
        [offset; 2],
        [width, height],
        [inset_left, inset_top, inset_right],
        &outline,
        &content,
    );
    // 内線は外罫と線幅が違うので、同じ位置・同じ大きさの字の無い図形に分ける。
    if let Some((ring, stroke)) = border.and_then(|border| border.ring) {
        let ring = geometry(ring, page_height, anchor, width, height, Some(stroke))?;
        xml.push_str(&anchored_box(
            id + RING_ID_OFFSET,
            [offset; 2],
            [width, height],
            [0; 3],
            &ring,
            std::str::from_utf8(&super::page_end::empty_page(None).build()).ok()?,
        ));
    }
    Some(xml)
}

/// テキストと罫線を原本の座標に置く、ページにアンカーしたテキストボックス。
pub(super) fn anchored_box(
    id: u32,
    [offset_x, offset_y]: [i32; 2],
    [width, height]: [i32; 2],
    [left, top, right]: [i32; 3],
    geometry: &str,
    content: &str,
) -> String {
    // 水平・垂直のanchorを同じ距離にし、横幅を左右対称にする。縦書き本文に置く図形の
    // 基準軸が変わる環境でも、テキストボックスの余白で同じ用紙上の位置を指定できる。
    const WPS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
    format!(
        concat!(
            r#"<w:r><w:drawing xmlns:wps="{wps}"><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{id}" behindDoc="0" locked="0" layoutInCell="0" allowOverlap="1">"#,
            r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>{offset_x}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>{offset_y}</wp:posOffset></wp:positionV>"#,
            r#"<wp:extent cx="{width}" cy="{height}"/><wp:wrapNone/><wp:docPr id="{id}" name="Horizontal table {id}"/>"#,
            r#"<a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="{wps}"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/></a:xfrm>"#,
            r#"{geometry}</wps:spPr><wps:txbx><w:txbxContent>{content}</w:txbxContent></wps:txbx>"#,
            r#"<wps:bodyPr rot="0" vert="horz" wrap="square" lIns="{left}" tIns="{top}" rIns="{right}" bIns="0" anchor="t" upright="1"/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>"#,
        ),
        wps = WPS,
        id = id,
        offset_x = offset_x,
        offset_y = offset_y,
        width = width,
        height = height,
        content = content,
        geometry = geometry,
        left = left,
        top = top,
        right = right,
    )
}

/// 正立ページの集合公告を、編集可能な原本位置の図形として確保する。
pub(super) fn extract_mixed_notice_panels(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    notices: &[(ParsedBounds, Vec<usize>)],
    drawings: &mut source_chart_package::Drawings,
) -> bool {
    mixed_notice_panels::extract(source, spacing, page, notices, drawings)
}

/// 縦書きセルを原本の上端と右端に置く。
pub(super) fn vertical_drawing(
    source: &mut ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: usize,
    page_height: f32,
    bounds: ParsedBounds,
    members: &[usize],
    id: u32,
) -> Option<String> {
    let table = super::vertical_notice_cells::notice_table(source, spacing, page, bounds, members)?;
    let mut content = table.vertical_notice.as_deref()?.build();
    content.extend(super::page_end::empty_page(None).build());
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
