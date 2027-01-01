//! 本文の行に重ねて描かれた透かしを、本文の流れから外して原本の位置の背面に置く。
//!
//! 透かしを本文の行として組むと、重なった行が押し下げられ、ページ数まで増える。
//! 斜めに書かれた文字も、行に組むと向きを失うため、同じ図形で原本の傾きのまま置く。
use crate::landscape_head_boxes::{HEAD_ID_START, paragraph_outside_tables};
use crate::page_frame_rule_package::{SectionSpan, page_sections, sections};
use crate::{
    ConvertError, ParsedBounds, ParsedDocument, ParsedImageElement, ParsedTextElement,
    SourceCharacterSpacing, apply_pdf_font_name_to_run, normalized_bounds,
    parsed_page_display_size_points, pdf_points_to_emu, text_run,
};
use docx_rs::{BuildXML, Docx, PageSize, Paragraph, Section};
use std::collections::{BTreeMap, BTreeSet};

/// 透かしの図形のDrawingML IDの始まり。横長ページの柱の範囲と重ならない値。
pub(crate) const OVERLAY_ID_START: u32 = HEAD_ID_START + 100_000_000;
/// 透かしとみなす字の、本文の字に対する大きさの下限。
const MIN_SIZE_RATIO: f32 = 1.8;
/// 1ページで調べる大きな字の数の上限。これより多いページの字は装飾ではなく本文とみなす。
const MAX_LARGE_ELEMENTS: usize = 200;
/// 縦横の行とは別に置く文字列の、最も近い軸からの傾きの下限（度）。
const MIN_SLANT_DEG: f32 = 3.0;
/// 1ページで図形にする斜めの文字列の数の上限。
const MAX_SLANTED: usize = 12;
/// 本文の背面に置く画像の印。実際の回転角には現れない値を使う。
const OVERLAY_ROTATION: u16 = 360;

/// 本文から外した一つの透かしの文字列。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OverlayText {
    /// 0始まりのページ番号。
    pub(crate) page: usize,
    /// 用紙の左上から文字列の中心までの距離（pt）。
    center: (f32, f32),
    /// 文字列の長さ（pt）。
    length: f32,
    /// 時計回りの傾き（度）。
    angle: f32,
    /// 字の大きさ（pt）。
    size: f32,
    /// 字の色。
    color: Option<String>,
    /// PDFのフォント名と、その埋め込みフォントをDOCXで使えるか。
    font: Option<(String, bool)>,
    /// 読む順の文字列。
    text: String,
}

/// 透かしの文字列を本文から取り出し、透かしの画像には本文の背面へ置く印を付ける。
pub(crate) fn take(
    parsed: &mut ParsedDocument,
    source: &SourceCharacterSpacing,
) -> Vec<OverlayText> {
    let mut pages: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, element) in parsed.text_elements.iter().enumerate() {
        if element.font_size.is_finite() && !element.text.trim().is_empty() {
            pages.entry(element.page).or_default().push(index);
        }
    }
    let mut overlays = Vec::new();
    let mut removed = BTreeSet::new();
    for page in parsed.pages.iter().filter(|page| page.rotation == 0) {
        let Some(indices) = pages.get(&page.page_number) else {
            continue;
        };
        let texts = &parsed.text_elements;
        let Some(body) = body_size(texts, indices) else {
            continue;
        };
        for group in groups(texts, indices, body * MIN_SIZE_RATIO) {
            if let Some(overlay) = overlay(texts, indices, &group, page.height) {
                overlays.push(overlay);
                removed.extend(group);
            }
        }
        let slanted: Vec<_> = indices
            .iter()
            .filter(|index| !removed.contains(*index))
            .filter_map(|&index| Some((index, slanted(&texts[index], source, page.height)?)))
            .collect();
        // 斜めの文字ばかりのページは、傾いて読み取られた本文なので行として残す。
        if slanted.len() <= MAX_SLANTED {
            for (index, overlay) in slanted {
                overlays.push(overlay);
                removed.insert(index);
            }
        }
        for image in parsed
            .image_elements
            .iter_mut()
            .filter(|image| image.page == page.page_number && image.rotation_degrees == 0)
        {
            let lines = indices
                .iter()
                .filter(|index| !removed.contains(*index))
                .map(|&index| normalized_bounds(texts[index].bounds));
            let bounds = normalized_bounds(image.bounds);
            if covers_body(bounds, lines.clone(), body) || beside_heading(bounds, lines, body) {
                image.floating = true;
                image.first_page_paint = true;
                image.rotation_degrees = OVERLAY_ROTATION;
            }
        }
    }
    for (name, embedded) in overlays
        .iter_mut()
        .filter_map(|overlay| overlay.font.as_mut())
    {
        *embedded = parsed
            .embedded_fonts
            .iter()
            .any(|font| font.font_name == *name);
    }
    let mut index = 0;
    parsed.text_elements.retain(|_| {
        index += 1;
        !removed.contains(&(index - 1))
    });
    overlays
}

/// 図形のほかに中身の無い文書のために、原本と同じ大きさの空のページを並べる。
pub(crate) fn blank_pages(parsed: &ParsedDocument) -> Docx {
    let mut docx = Docx::new();
    for (index, page) in parsed.pages.iter().enumerate() {
        let (width, height) = parsed_page_display_size_points(page);
        let size = |points: f32| (points * 20.0).round() as u32;
        let (width, height) = (size(width), size(height));
        docx = if index + 1 < parsed.pages.len() {
            docx.add_section(
                Section::new()
                    .page_size(PageSize::new().size(width, height))
                    .add_paragraph(Paragraph::new()),
            )
        } else {
            docx.page_size(width, height)
        };
    }
    docx.add_paragraph(Paragraph::new())
}

/// [`take`]が本文の背面に置く印を付けた画像か。
pub(super) fn is_overlay(image: &ParsedImageElement) -> bool {
    image.rotation_degrees == OVERLAY_ROTATION
}

/// 図として書き出す前に、背面に置く印を外す。
pub(super) fn unmark(image: &mut ParsedImageElement) {
    if is_overlay(image) {
        image.rotation_degrees = 0;
    }
}

/// 字数で重み付けした字の大きさの中央値を返す。
fn body_size(texts: &[ParsedTextElement], indices: &[usize]) -> Option<f32> {
    let mut sizes: Vec<_> = indices
        .iter()
        .map(|&index| (texts[index].font_size, texts[index].text.chars().count()))
        .collect();
    sizes.sort_by(|left, right| left.0.total_cmp(&right.0));
    let half = sizes.iter().map(|(_, count)| count).sum::<usize>() / 2;
    let mut seen = 0;
    sizes
        .into_iter()
        .find(|(_, count)| {
            seen += count;
            seen > half
        })
        .map(|(size, _)| size)
        .filter(|size| *size > 0.0)
}

/// `minimum`以上の大きさの字を、同じ書式で隣り合うものごとにまとめる。
fn groups(texts: &[ParsedTextElement], indices: &[usize], minimum: f32) -> Vec<Vec<usize>> {
    let mut large: Vec<_> = indices
        .iter()
        .copied()
        .filter(|&index| texts[index].font_size >= minimum)
        .collect();
    if large.len() > MAX_LARGE_ELEMENTS {
        return Vec::new();
    }
    let adjacent = |left: usize, right: usize| {
        let (left, right) = (&texts[left], &texts[right]);
        let (a, b) = (
            normalized_bounds(left.bounds),
            normalized_bounds(right.bounds),
        );
        let gap = (a.x0.max(b.x0) - a.x1.min(b.x1)).max(a.y0.max(b.y0) - a.y1.min(b.y1));
        (left.font_size - right.font_size).abs() <= 0.02 * left.font_size
            && left.fill_color == right.fill_color
            && gap <= 0.6 * left.font_size
    };
    let mut result = Vec::new();
    while let Some(first) = large.pop() {
        let mut group = vec![first];
        let mut checked = 0;
        while checked < group.len() {
            let current = group[checked];
            large.retain(|&other| {
                let joins = adjacent(current, other);
                if joins {
                    group.push(other);
                }
                !joins
            });
            checked += 1;
        }
        result.push(group);
    }
    result.reverse();
    result
}

/// 二つ以上の小さな字の要素に重なる大きな字の並びを、一つの透かしにする。
fn overlay(
    texts: &[ParsedTextElement],
    indices: &[usize],
    group: &[usize],
    page_height: f32,
) -> Option<OverlayText> {
    let mut members: Vec<_> = group.iter().map(|&index| &texts[index]).collect();
    members.sort_by(|left, right| center(left).0.total_cmp(&center(right).0));
    let (first, last) = (*members.first()?, *members.last()?);
    let size = first.font_size;
    let text: String = members.iter().map(|member| member.text.trim()).collect();
    if text
        .chars()
        .filter(|character| character.is_alphanumeric())
        .count()
        < 2
    {
        return None;
    }
    let covered = indices
        .iter()
        .filter(|&&index| texts[index].font_size * MIN_SIZE_RATIO <= size)
        .filter(|&&index| {
            let body = normalized_bounds(texts[index].bounds);
            members.iter().any(|member| covers_line(member, body))
        })
        .take(2)
        .count();
    if covered < 2 {
        return None;
    }
    let bounds = normalized_bounds(first.bounds);
    let (width, height) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
    let (start, end) = (center(first), center(last));
    let (length, angle) = if members.len() > 1 {
        let (x, y) = (end.0 - start.0, end.1 - start.1);
        (x.hypot(y) + size * 1.2, -y.atan2(x).to_degrees())
    } else if height > 2.2 * size && text.chars().count() > 2 {
        // 斜めの文字列が一つの外接矩形で得られたときは、右上がりとみなす。
        let (x, y) = ((width - size).max(0.0), height - size);
        (x.hypot(y) + size, -y.atan2(x).to_degrees())
    } else {
        (width, 0.0)
    };
    let middle = (
        f32::midpoint(start.0, end.0),
        page_height - f32::midpoint(start.1, end.1),
    );
    [middle.0, middle.1, length, angle]
        .iter()
        .all(|value| value.is_finite())
        .then(|| OverlayText {
            page: first.page,
            center: middle,
            length,
            angle,
            size,
            color: first.fill_color.clone(),
            font: first.font_name.clone().map(|name| (name, false)),
            text,
        })
}

/// 外接矩形の中心を返す。
fn center(element: &ParsedTextElement) -> (f32, f32) {
    let bounds = normalized_bounds(element.bounds);
    (
        f32::midpoint(bounds.x0, bounds.x1),
        f32::midpoint(bounds.y0, bounds.y1),
    )
}

/// 二つの範囲の、横と縦の重なりの長さを返す。
fn overlap(left: ParsedBounds, right: ParsedBounds) -> (f32, f32) {
    (
        left.x1.min(right.x1) - left.x0.max(right.x0),
        left.y1.min(right.y1) - left.y0.max(right.y0),
    )
}

/// 行の送りの余白を除いた大きな字の範囲に、小さな字の行が入り込むか。
fn covers_line(large: &ParsedTextElement, body: ParsedBounds) -> bool {
    let mut ink = normalized_bounds(large.bounds);
    let margin = ((ink.y1 - ink.y0 - 0.8 * large.font_size) / 2.0).max(0.0);
    ink.y0 += margin;
    ink.y1 -= margin;
    let (width, height) = overlap(ink, body);
    width >= (0.3 * large.font_size).min(0.5 * (body.x1 - body.x0))
        && height >= 0.5 * (body.y1 - body.y0)
}

/// 複数の行の横に並び、下に全幅の行が続く画像か。
///
/// 書類の右上のロゴなど。行の間に組むと、横の行が画像の下まで押し下げられる。画像の上に字があるか、
/// 下の行が画像の左端をまたがない段組みの画像は、段の中に組めるので選ばない。
fn beside_heading(
    image: ParsedBounds,
    lines: impl Iterator<Item = ParsedBounds>,
    body: f32,
) -> bool {
    let mut words: Vec<_> = lines.collect();
    words.sort_by(|a, b| b.y0.total_cmp(&a.y0).then(a.x0.total_cmp(&b.x0)));
    let mut rows: Vec<ParsedBounds> = Vec::new();
    for word in words {
        match rows.last_mut() {
            Some(row)
                if (row.y0 - word.y0).abs() <= 0.3 * body && word.x0 - row.x1 <= 1.5 * body =>
            {
                row.x1 = row.x1.max(word.x1);
                row.y1 = row.y1.max(word.y1);
            }
            _ => rows.push(word),
        }
    }
    let within = |row: &&ParsedBounds| {
        let middle = f32::midpoint(row.y0, row.y1);
        image.y0 < middle && middle < image.y1
    };
    let beside: Vec<_> = rows.iter().filter(within).collect();
    let above = rows
        .iter()
        .any(|row| row.y0 >= image.y1 - 0.5 * body && row.x1 > image.x0 && row.x0 < image.x1);
    let crossing = rows
        .iter()
        .filter(|row| {
            row.y1 <= image.y0 + 0.5 * body && row.x0 < image.x0 - body && row.x1 > image.x0 + body
        })
        .count();
    beside.len() >= 3 && beside.iter().all(|row| row.x1 < image.x0) && !above && crossing >= 2
}

/// 字の原点が斜めの一直線に並ぶ文字列を、原本の傾きで置く図形にする。
fn slanted(
    element: &ParsedTextElement,
    source: &SourceCharacterSpacing,
    page_height: f32,
) -> Option<OverlayText> {
    let size = element.font_size;
    let bounds = normalized_bounds(element.bounds);
    // 斜めの文字列の外接矩形は、横書きの行より高く、縦書きの行より広い。
    if bounds.y1 - bounds.y0 < 1.1 * size || bounds.x1 - bounds.x0 < 1.1 * size {
        return None;
    }
    let origins = source
        .glyph_origins(element)
        .or_else(|| source.glyph_origins_within(element))?;
    let ((_, first), (_, last)) = (origins.first()?, origins.last()?);
    let (x, y) = (last.x0 - first.x0, last.y0 - first.y0);
    let distance = x.hypot(y);
    if origins.len() < 3 || !distance.is_finite() || distance < size {
        return None;
    }
    // 縦横に沿った文字列は、横書き・縦書きの行として別に組む。
    let from_axis = y.atan2(x).to_degrees().rem_euclid(90.0);
    if from_axis.min(90.0 - from_axis) < MIN_SLANT_DEG {
        return None;
    }
    let (along, across) = ((x / distance, y / distance), (-y / distance, x / distance));
    let straight = origins.iter().all(|(_, origin)| {
        let (x, y) = (origin.x0 - first.x0, origin.y0 - first.y0);
        (x * across.0 + y * across.1).abs() <= 0.1 * size
    });
    if !straight {
        return None;
    }
    let length = distance + distance / (origins.len() - 1) as f32;
    // 原点は字の左下のbaseline上にあるので、文字列の長さと字の高さの半分だけ中心へ進める。
    let (advance, rise) = (length / 2.0, 0.38 * size);
    Some(OverlayText {
        page: element.page,
        center: (
            first.x0 + along.0 * advance + across.0 * rise,
            page_height - (first.y0 + along.1 * advance + across.1 * rise),
        ),
        length,
        angle: -y.atan2(x).to_degrees(),
        size,
        color: element.fill_color.clone(),
        font: element.font_name.clone().map(|name| (name, false)),
        text: element.text.trim().to_string(),
    })
}

/// 画像の縁をまたぐ行が2行以上あるか、画像の面積の3割以上を本文が占めるか。
fn covers_body(image: ParsedBounds, lines: impl Iterator<Item = ParsedBounds>, body: f32) -> bool {
    let (mut crossing, mut count, mut area) = (0, 0, 0.0);
    for line in lines {
        let (width, height) = overlap(image, line);
        if width < body || height < 0.5 * (line.y1 - line.y0) {
            continue;
        }
        count += 1;
        area += width * height;
        crossing += usize::from(line.x0 < image.x0 - body || line.x1 > image.x1 + body);
    }
    let size = (image.x1 - image.x0) * (image.y1 - image.y0);
    crossing >= 2 || count >= 3 && area >= 0.3 * size
}

/// 透かしの文字列を、属するページの最初の段落に固定した背面のテキストボックスとして加える。
pub(crate) fn apply(document: &mut Vec<u8>, overlays: &[OverlayText]) -> Result<(), ConvertError> {
    let mut runs = Vec::with_capacity(overlays.len());
    for (overlay, id) in overlays.iter().zip(OVERLAY_ID_START..) {
        let run = text_box(overlay, id)
            .ok_or_else(|| ConvertError::Pack("overlay text: invalid position".to_string()))?;
        runs.push((overlay.page, run));
    }
    place(document, runs)
}

/// ページ番号を添えたrunを、それぞれのページの最初の段落に加える。
pub(crate) fn place(
    document: &mut Vec<u8>,
    runs: Vec<(usize, String)>,
) -> Result<(), ConvertError> {
    if runs.is_empty() {
        return Ok(());
    }
    let xml = std::str::from_utf8(document)
        .map_err(|error| ConvertError::Pack(format!("overlay text: {error}")))?;
    let pages = page_spans(xml);
    let mut edits: BTreeMap<usize, String> = BTreeMap::new();
    let mut unplaced = String::new();
    for (page, run) in runs {
        // ページの数が合わない文書でも、文字は失わずに近いページへ置く。
        let anchor = pages
            .get(page)
            .or(pages.last())
            .and_then(|&page| paragraph_outside_tables(xml, page));
        match anchor {
            Some(anchor) => edits.entry(anchor).or_default().push_str(&run),
            None => unplaced.push_str(&run),
        }
    }
    if !unplaced.is_empty() {
        let end = xml
            .rfind("<w:sectPr")
            .or_else(|| xml.rfind("</w:body>"))
            .ok_or_else(|| ConvertError::Pack("overlay text: no body".to_string()))?;
        edits
            .entry(end)
            .or_default()
            .push_str(&format!("<w:p>{unplaced}</w:p>"));
    }
    let mut output =
        String::with_capacity(xml.len() + edits.values().map(String::len).sum::<usize>());
    let mut copied = 0;
    for (at, run) in edits {
        output.push_str(&xml[copied..at]);
        output.push_str(&run);
        copied = at;
    }
    output.push_str(&xml[copied..]);
    *document = output.into_bytes();
    Ok(())
}

/// 本文XMLを、改ページで始まるsectionと改ページの段落で、原本のページごとの範囲に分ける。
///
/// 大きさのそろった文書は、一つのsectionの中を改ページの段落で区切っている。
fn page_spans(xml: &str) -> Vec<SectionSpan<'_>> {
    let sections = sections(xml);
    let paragraph_end = |at: usize| {
        xml[at..]
            .find("</w:p>")
            .map_or(xml.len(), |offset| at + offset + "</w:p>".len())
    };
    let mut starts: Vec<_> = page_sections(&sections)
        .into_iter()
        .map(|index| match index {
            0 => sections[0].start,
            // 前のsectionを閉じる段落は、前のページに残す。
            _ => paragraph_end(sections[index].start),
        })
        .chain(
            xml.match_indices(r#"<w:br w:type="page""#)
                .map(|(at, _)| paragraph_end(at)),
        )
        .collect();
    starts.sort_unstable();
    let end = sections.last().map_or(xml.len(), |section| section.end);
    starts
        .iter()
        .enumerate()
        .map(|(index, &start)| SectionSpan {
            start,
            end: starts.get(index + 1).copied().unwrap_or(end),
            properties: "",
        })
        .collect()
}

/// 用紙に固定した、本文の背面のテキストボックスのrunを作る。
fn text_box(overlay: &OverlayText, id: u32) -> Option<String> {
    // 傾いたテキストボックスの字を回さないアプリでも傾くよう、傾いた文字列は図形に沿う文字にする。
    // 図形に沿う文字は枠いっぱいに伸びるので、枠を文字列の大きさに合わせる。
    let slanted = overlay.angle.abs() >= 1.0;
    let (width, height) = if slanted {
        (overlay.length, overlay.size)
    } else {
        // 代わりのフォントの字幅が広くても折り返さない余裕を、中心の位置を変えずに取る。
        (overlay.length * 1.3, overlay.size * 1.5)
    };
    let (properties, wrap, art, warp) = if slanted {
        (
            "<wps:cNvSpPr/>",
            "none",
            r#" fromWordArt="1""#,
            r#"<a:prstTxWarp prst="textPlain"><a:avLst/></a:prstTxWarp>"#,
        )
    } else {
        (r#"<wps:cNvSpPr txBox="1"/>"#, "square", "", "")
    };
    let x = pdf_points_to_emu(overlay.center.0 - width / 2.0)?;
    let y = pdf_points_to_emu(overlay.center.1 - height / 2.0)?;
    let rotation = (overlay.angle.rem_euclid(360.0) * 60_000.0).round() as i32;
    let mut run = text_run(&overlay.text)
        .size((overlay.size * 2.0).round() as usize)
        .color(overlay.color.as_deref().unwrap_or("000000"));
    if let Some((font, embedded)) = &overlay.font {
        // 太字・斜体は、本文と同じくフォント名から決める。
        run = apply_pdf_font_name_to_run(run, font, *embedded, None, None);
    }
    let run = String::from_utf8(run.build()).ok()?;
    let (width, height, line) = (
        pdf_points_to_emu(width)?,
        pdf_points_to_emu(height)?,
        (height * 20.0).round() as i32,
    );
    let body = format!(
        concat!(
            r#"{properties}<wps:spPr>"#,
            r#"<a:xfrm rot="{rotation}"><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln>"#,
            r#"</wps:spPr><wps:txbx><w:txbxContent><w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="{line}" w:lineRule="exact"/><w:jc w:val="center"/></w:pPr>"#,
            r#"{run}</w:p></w:txbxContent></wps:txbx>"#,
            r#"<wps:bodyPr rot="0" vert="horz" wrap="{wrap}" lIns="0" tIns="0" rIns="0" bIns="0" anchor="ctr"{art}>{warp}<a:noAutofit/></wps:bodyPr>"#,
        ),
        properties = properties,
        rotation = rotation,
        width = width,
        height = height,
        line = line,
        run = run,
        wrap = wrap,
        art = art,
        warp = warp,
    );
    Some(anchored_shape(
        id,
        "PDF overlay text",
        (x, y),
        (width, height),
        &body,
    ))
}

/// 用紙に固定した、本文の背面の図形のrunを作る。
pub(crate) fn anchored_shape(
    id: u32,
    name: &str,
    (x, y): (i32, i32),
    (width, height): (i32, i32),
    body: &str,
) -> String {
    format!(
        concat!(
            r#"<w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing>"#,
            r#"<wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{id}" behindDoc="1" locked="0" layoutInCell="0" allowOverlap="1">"#,
            r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>{x}</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="page"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent cx="{width}" cy="{height}"/>"#,
            r#"<wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{id}" name="{name}"/><wp:cNvGraphicFramePr/>"#,
            r#"<a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp>{body}"#,
            r#"</wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback/></mc:AlternateContent></w:r>"#,
        ),
        id = id,
        x = x,
        y = y,
        width = width,
        height = height,
        name = name,
        body = body,
    )
}
