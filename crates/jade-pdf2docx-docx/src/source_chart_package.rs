//! 原本のグラフや本文罫線を、編集可能なDrawingMLの用紙固定描画に変換する。
use super::{
    ConvertError, ParsedBounds, ParsedDocument, SourceCharacterSpacing, StructuredTextLine,
    StructuredTextPage, pdf_points_to_emu, structured_line_max_font_size,
};
use docx_rs::Paragraph;
use jade_pdf2docx_parser::{SourceChartCommand, SourceChartPath, SourceChartStroke};
use quick_xml::{Reader, Writer, events::Event};
use std::{collections::BTreeMap, fmt::Write};

const GROUP_NAMESPACE: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";
const DRAWING_NAMESPACE: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PREFIX: &[u8] = b"_JadePdfChart_";

/// グラフのDrawingML IDの予約範囲。通常画像にはこの値未満を使う。
pub(super) const CHART_DRAWING_ID_START: u32 = 1_000_000_000;

/// 原本ページごとに、図形を挿入するbookmarkと完成XMLを束ねる。
pub(super) type Drawings = BTreeMap<usize, String>;

/// 原本のpointを有限なDrawingML長さに丸める。
fn emu(points: f32) -> Option<i32> {
    let value = f64::from(points) * 12_700.;
    if !value.is_finite() || value < f64::from(i32::MIN) || value > f64::from(i32::MAX) {
        return None;
    }
    pdf_points_to_emu(points)
}

/// 既定のbody paragraphを維持するため、公開されない型付きanchorを付ける。
pub(super) fn mark(paragraph: Paragraph, page: usize) -> Paragraph {
    let id = 100_000 + page;
    paragraph
        .add_bookmark_start(id, format!("_JadePdfChart_{page}"))
        .add_bookmark_end(id)
}

/// 用紙に収まるsource drawingを同じページと塗り順に束ねる。
pub(super) fn plan(
    parsed: &ParsedDocument,
    spacing: &SourceCharacterSpacing,
    pages: &[StructuredTextPage],
    allow_body_rules: bool,
    mut page_has_layout: impl FnMut(usize) -> bool,
) -> Drawings {
    let mut result = Drawings::new();
    let mut prior_paths = 0;
    for paths in spacing
        .chart_vectors()
        .chunk_by(|left, right| left.page == right.page)
    {
        let number = paths[0].page;
        if page_has_layout(number)
            && pages
                .binary_search_by_key(&number, |page| page.page)
                .is_ok_and(|index| !pages[index].lines.is_empty())
            && let Some(page) = parsed
                .pages
                .iter()
                .find(|p| p.page_number == number && p.rotation == 0)
            && let Some(drawing) = group(
                paths.iter(),
                page.height,
                number,
                prior_paths,
                "PDF chart graphics",
                "PDF chart path",
            )
        {
            result.insert(number, drawing);
        }
        prior_paths += paths.len();
    }
    if allow_body_rules
        && parsed.page_count == 1
        && let [page] = pages
        && page_has_layout(page.page)
        && let Some(drawing) = body_drawing(parsed, spacing, page)
    {
        result.entry(page.page).or_default().push_str(&drawing);
    }
    result
}

/// 単一ページの本文について、行間にある独立した実線を元の位置へ置く。
fn body_drawing(
    parsed: &ParsedDocument,
    spacing: &SourceCharacterSpacing,
    page: &StructuredTextPage,
) -> Option<String> {
    if spacing.body_rules().is_empty() {
        return None;
    }
    let source = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page.page && source.rotation == 0)?;
    let rules: Vec<_> = spacing
        .body_rules()
        .iter()
        .filter(|rule| rule.page == page.page && separates_body_lines(rule, &page.lines))
        .collect();
    group(
        rules.iter().copied(),
        source.height,
        parsed.page_count + page.page,
        spacing.chart_vectors().len(),
        "PDF body rules",
        "PDF body rule",
    )
}

/// 同じ横位置にある前後の本文が線を挟み、線と文字に重なりがないことを確認する。
fn separates_body_lines(rule: &SourceChartPath, lines: &[StructuredTextLine]) -> bool {
    let b = rule.bounds;
    let Some(stroke) = rule.stroke else {
        return false;
    };
    let pad = stroke.width / 2. + 1.;
    // 同じ行から分けた左右の段落は、個別の上端が数ptずれることがある。
    let overlapping = lines
        .iter()
        .filter(|line| b.x0 < line.right_x && line.left_x < b.x1);
    let Some(above) = overlapping
        .clone()
        .filter(|line| line.top_y > b.y0)
        .min_by(|a, b| a.top_y.total_cmp(&b.top_y))
    else {
        return false;
    };
    let Some(below) = overlapping
        .filter(|line| line.top_y <= b.y0)
        .max_by(|a, b| a.top_y.total_cmp(&b.top_y))
    else {
        return false;
    };
    let above_em = structured_line_max_font_size(above);
    let below_em = structured_line_max_font_size(below);
    let upper_gap = above.top_y - above_em - b.y0;
    let lower_gap = b.y0 - below.top_y;
    (pad..=2. * above_em).contains(&upper_gap) && (pad..=2. * below_em).contains(&lower_gap)
}

/// 重なり順を保持し、一つの用紙anchorに図形を束ねる。
fn group<'a>(
    paths: impl Iterator<Item = &'a SourceChartPath> + Clone,
    height: f32,
    page_id: usize,
    start: usize,
    group_name: &str,
    shape_name: &str,
) -> Option<String> {
    let mut members = paths.clone();
    let mut bounds = members.next()?.bounds;
    for path in members {
        bounds.x0 = bounds.x0.min(path.bounds.x0);
        bounds.y0 = bounds.y0.min(path.bounds.y0);
        bounds.x1 = bounds.x1.max(path.bounds.x1);
        bounds.y1 = bounds.y1.max(path.bounds.y1);
    }
    let x = emu(bounds.x0)?;
    let y = emu(height - bounds.y1)?;
    let w = emu(bounds.x1 - bounds.x0)?.max(1);
    let h = emu(bounds.y1 - bounds.y0)?.max(1);
    if x < 0 || y < 0 {
        return None;
    }
    // 通常画像と内側図形のIDから範囲を分ける。
    let id = CHART_DRAWING_ID_START.checked_add(u32::try_from(page_id).ok()?)?;
    let mut xml = String::with_capacity(850 + 700 * paths.size_hint().0);
    write!(xml, concat!(
        "<w:r><mc:AlternateContent><mc:Choice Requires=\"wpg\"><w:drawing>",
        "<wp:anchor distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" relativeHeight=\"0\" behindDoc=\"1\" locked=\"0\" layoutInCell=\"0\" allowOverlap=\"1\">",
        "<wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"page\"><wp:posOffset>{x}</wp:posOffset></wp:positionH>",
        "<wp:positionV relativeFrom=\"page\"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent cx=\"{w}\" cy=\"{h}\"/>",
        "<wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:wrapNone/><wp:docPr id=\"{id}\" name=\"{group_name}\"/><wp:cNvGraphicFramePr/>",
        "<a:graphic xmlns:a=\"{drawing}\"><a:graphicData uri=\"{group}\"><wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr>",
        "<a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{w}\" cy=\"{h}\"/></a:xfrm>",
        "</wpg:grpSpPr>"
    ), x=x,y=y,w=w,h=h,id=id,group_name=group_name,drawing=DRAWING_NAMESPACE,group=GROUP_NAMESPACE).ok()?;
    for (index, path) in paths.enumerate() {
        shape(
            &mut xml,
            path,
            bounds,
            start.checked_add(index)?,
            shape_name,
        )?;
    }
    xml.push_str("</wpg:wgp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback/></mc:AlternateContent></w:r>");
    Some(xml)
}

/// グループ内の各軌跡に、個別編集できる形と識別子を付ける。
fn shape(
    xml: &mut String,
    path: &SourceChartPath,
    group: ParsedBounds,
    index: usize,
    shape_name: &str,
) -> Option<()> {
    let b = path.bounds;
    let x = emu(b.x0 - group.x0)?;
    let y = emu(group.y1 - b.y1)?;
    let w = emu(b.x1 - b.x0)?.max(1);
    let h = emu(b.y1 - b.y0)?.max(1);
    let id = 2_000_000_000_u32.checked_add(u32::try_from(index).ok()?)?;
    let fill = if path.fill.is_some() { "norm" } else { "none" };
    let stroke = u8::from(path.stroke.is_some());
    write!(xml, concat!(
        "<wps:wsp><wps:cNvPr id=\"{id}\" name=\"{shape_name} {index}\"/><wps:cNvSpPr/><wps:spPr>",
        "<a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm>",
        "<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/>",
        "<a:pathLst><a:path w=\"{w}\" h=\"{h}\" fill=\"{fill}\" stroke=\"{stroke}\">"
    ),id=id,shape_name=shape_name,index=index,x=x,y=y,w=w,h=h,fill=fill,stroke=stroke).ok()?;
    for command in &path.commands {
        match command {
            SourceChartCommand::Move(p) => {
                xml.push_str("<a:moveTo>");
                point(xml, *p, b.x0, b.y1)?;
                xml.push_str("</a:moveTo>");
            }
            SourceChartCommand::Line(p) => {
                xml.push_str("<a:lnTo>");
                point(xml, *p, b.x0, b.y1)?;
                xml.push_str("</a:lnTo>");
            }
            SourceChartCommand::Cubic(points) => {
                xml.push_str("<a:cubicBezTo>");
                for p in points {
                    point(xml, *p, b.x0, b.y1)?;
                }
                xml.push_str("</a:cubicBezTo>");
            }
            SourceChartCommand::Close => xml.push_str("<a:close/>"),
        }
    }
    xml.push_str("</a:path></a:pathLst></a:custGeom>");
    solid(xml, path.fill)?;
    line(xml, path.stroke)?;
    xml.push_str("</wps:spPr><wps:bodyPr/></wps:wsp>");
    Some(())
}

/// 左上原点へ移し、正規化済みの実寸パス座標を書き出す。
fn point(xml: &mut String, p: [f32; 2], left: f32, top: f32) -> Option<()> {
    write!(
        xml,
        "<a:pt x=\"{}\" y=\"{}\"/>",
        emu(p[0] - left)?,
        emu(top - p[1])?
    )
    .ok()
}

/// PDFのdevice RGBをDrawingMLの単色に変換する。
fn solid(xml: &mut String, color: Option<[u8; 3]>) -> Option<()> {
    if let Some([r, g, b]) = color {
        write!(
            xml,
            "<a:solidFill><a:srgbClr val=\"{r:02X}{g:02X}{b:02X}\"/></a:solidFill>"
        )
        .ok()
    } else {
        xml.push_str("<a:noFill/>");
        Some(())
    }
}

/// 既知の線端・接合を持つ実線を組み、塗りだけのpathには既定線を付けない。
pub(super) fn line(xml: &mut String, line: Option<SourceChartStroke>) -> Option<()> {
    let Some(line) = line else {
        xml.push_str("<a:ln><a:noFill/></a:ln>");
        return Some(());
    };
    let cap = ["flat", "rnd", "sq"].get(usize::from(line.cap))?;
    write!(xml, "<a:ln w=\"{}\" cap=\"{}\">", emu(line.width)?, cap).ok()?;
    solid(xml, Some(line.color))?;
    xml.push_str("<a:prstDash val=\"solid\"/>");
    match line.join {
        0 => write!(
            xml,
            "<a:miter lim=\"{}\"/>",
            (line.miter * 100_000.).round() as i32
        )
        .ok()?,
        1 => xml.push_str("<a:round/>"),
        2 => xml.push_str("<a:bevel/>"),
        _ => return None,
    }
    xml.push_str("</a:ln>");
    Some(())
}

/// 部分的な図形を公開しないように梱包エラーへ揃える。
fn error(value: impl std::fmt::Display) -> ConvertError {
    ConvertError::Pack(format!("source chart drawings: {value}"))
}

/// 予約したbookmarkを図形へ置換する。
pub(super) fn apply(document: &mut Vec<u8>, drawings: Drawings) -> Result<(), ConvertError> {
    replace_bookmarks(document, drawings, false)
}

/// 用紙固定の表だけを先に取り込み、他の図形の bookmark は梱包の後段に残す。
pub(super) fn apply_framed_grids(
    document: &mut Vec<u8>,
    drawings: Drawings,
) -> Result<(), ConvertError> {
    replace_bookmarks(document, drawings, true)
}

/// 指定した原本図形の bookmark に絞り、対応が不完全ならエラーにする。
fn replace_bookmarks(
    document: &mut Vec<u8>,
    mut drawings: Drawings,
    preserve_other_bookmarks: bool,
) -> Result<(), ConvertError> {
    if drawings.is_empty() {
        return Ok(());
    }
    let mut reader = Reader::from_reader(document.as_slice());
    let mut writer = Writer::new(Vec::with_capacity(
        document.len() + drawings.values().map(String::len).sum::<usize>(),
    ));
    let mut expected_end: Option<Vec<u8>> = None;
    loop {
        let event = reader.read_event().map_err(error)?;
        if let Some(id) = expected_end.take() {
            if !matches!(&event, Event::Empty(tag) if tag.name().as_ref() == b"w:bookmarkEnd"
                && tag.try_get_attribute(b"w:id").map_err(error)?.is_some_and(|a| a.value.as_ref() == id.as_slice()))
            {
                return Err(error("missing generated anchor endpoint"));
            }
            continue;
        }
        match &event {
            Event::Eof => break,
            Event::Empty(tag) if tag.name().as_ref() == b"w:bookmarkStart" => {
                if let Some(name) = tag.try_get_attribute(b"w:name").map_err(error)?
                    && let Some(index) = name.value.strip_prefix(PREFIX)
                {
                    let index: usize = std::str::from_utf8(index)
                        .map_err(error)?
                        .parse()
                        .map_err(error)?;
                    let Some(xml) = drawings.remove(&index) else {
                        if !preserve_other_bookmarks {
                            return Err(error("unexpected generated anchor"));
                        }
                        writer.write_event(event).map_err(error)?;
                        continue;
                    };
                    expected_end = Some(
                        tag.try_get_attribute(b"w:id")
                            .map_err(error)?
                            .ok_or_else(|| error("generated anchor has no ID"))?
                            .value
                            .into_owned(),
                    );
                    writer.get_mut().extend_from_slice(xml.as_bytes());
                    continue;
                }
            }
            _ => {}
        }
        writer.write_event(event).map_err(error)?;
    }
    if !drawings.is_empty() {
        return Err(error("missing generated drawing anchor"));
    }
    *document = writer.into_inner();
    Ok(())
}
