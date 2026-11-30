//! 原本のグラフを、編集可能なDrawingMLの用紙固定描画に変換する。
use super::{
    ConvertError, ParsedBounds, ParsedDocument, SourceCharacterSpacing, pdf_points_to_emu,
};
use docx_rs::Paragraph;
use jade_pdf2docx_parser::{SourceChartCommand, SourceChartPath, SourceChartStroke};
use quick_xml::{Reader, Writer, events::Event};
use std::{collections::BTreeMap, fmt::Write};

const GROUP_NAMESPACE: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";
const DRAWING_NAMESPACE: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PREFIX: &[u8] = b"_JadePdfChart_";
/// 現行serializerが用紙固定段落の書式に付ける空の文字書式。
const EMPTY_RUN_PROPERTIES: &[u8] = b"<w:rPr />";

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
            && let Some(page) = parsed
                .pages
                .iter()
                .find(|p| p.page_number == number && p.rotation == 0)
            && let Some(drawing) = group(paths, page.height, prior_paths)
        {
            result.insert(number, drawing);
        }
        prior_paths += paths.len();
    }
    result
}

/// 重なり順を保持し、他の本文と重ならない一つの用紙anchorに全グラフ図形を束ねる。
fn group(paths: &[SourceChartPath], height: f32, start: usize) -> Option<String> {
    let mut bounds = paths.first()?.bounds;
    for path in &paths[1..] {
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
    // docx-rsの既存画像ID 1と、内側図形のIDとを別範囲にする。
    let id = 1_000_000_000_u32.checked_add(u32::try_from(paths[0].page).ok()?)?;
    let mut xml = String::with_capacity(850 + 700 * paths.len());
    write!(xml, concat!(
        "<w:r><mc:AlternateContent><mc:Choice Requires=\"wpg\"><w:drawing>",
        "<wp:anchor distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" relativeHeight=\"0\" behindDoc=\"1\" locked=\"0\" layoutInCell=\"0\" allowOverlap=\"1\">",
        "<wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"page\"><wp:posOffset>{x}</wp:posOffset></wp:positionH>",
        "<wp:positionV relativeFrom=\"page\"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent cx=\"{w}\" cy=\"{h}\"/>",
        "<wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:wrapNone/><wp:docPr id=\"{id}\" name=\"PDF chart graphics\"/><wp:cNvGraphicFramePr/>",
        "<a:graphic xmlns:a=\"{drawing}\"><a:graphicData uri=\"{group}\"><wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr>",
        "<a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{w}\" cy=\"{h}\"/></a:xfrm>",
        "</wpg:grpSpPr>"
    ), x=x,y=y,w=w,h=h,id=id,drawing=DRAWING_NAMESPACE,group=GROUP_NAMESPACE).ok()?;
    for (index, path) in paths.iter().enumerate() {
        shape(&mut xml, path, bounds, start.checked_add(index)?)?;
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
        "<wps:wsp><wps:cNvPr id=\"{id}\" name=\"PDF chart path {index}\"/><wps:cNvSpPr/><wps:spPr>",
        "<a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm>",
        "<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/>",
        "<a:pathLst><a:path w=\"{w}\" h=\"{h}\" fill=\"{fill}\" stroke=\"{stroke}\">"
    ),id=id,index=index,x=x,y=y,w=w,h=h,fill=fill,stroke=stroke).ok()?;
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
fn line(xml: &mut String, line: Option<SourceChartStroke>) -> Option<()> {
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

/// 予約したbookmarkを図形へ置換し、用紙固定段落の書式をWordの要素順へ揃える。
pub(super) fn apply(document: &mut Vec<u8>, mut drawings: Drawings) -> Result<(), ConvertError> {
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
            Event::Start(tag)
                if tag.name().as_ref() == b"w:pPr"
                    && reader
                        .get_ref()
                        .strip_prefix(EMPTY_RUN_PROPERTIES)
                        .is_some_and(|rest| rest.starts_with(b"<w:framePr ")) =>
            {
                let properties = reader.read_to_end(tag.name()).map_err(error)?;
                let body = &document[properties.start as usize..properties.end as usize];
                writer.write_event(event).map_err(error)?;
                let output = writer.get_mut();
                if !write_ordered_frame_properties(body, output)? {
                    output.extend_from_slice(body);
                }
                output.extend_from_slice(b"</w:pPr>");
                continue;
            }
            Event::Empty(tag) if tag.name().as_ref() == b"w:bookmarkStart" => {
                if let Some(name) = tag.try_get_attribute(b"w:name").map_err(error)?
                    && let Some(index) = name.value.strip_prefix(PREFIX)
                {
                    let index: usize = std::str::from_utf8(index)
                        .map_err(error)?
                        .parse()
                        .map_err(error)?;
                    let xml = drawings
                        .remove(&index)
                        .ok_or_else(|| error("unexpected generated anchor"))?;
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

/// 位置指定ラベルで生成する段落書式だけを、frame・tabs・spacing・文字書式の順にする。
fn write_ordered_frame_properties(body: &[u8], output: &mut Vec<u8>) -> Result<bool, ConvertError> {
    let children = &body[EMPTY_RUN_PROPERTIES.len()..];
    let mut reader = Reader::from_reader(children);
    let mut ordered = [None, None, None, None, None];
    loop {
        let start = reader.buffer_position() as usize;
        let event = reader.read_event().map_err(error)?;
        let (name, empty) = match &event {
            Event::Eof => break,
            Event::Empty(tag) => (tag.name().into_inner(), true),
            Event::Start(tag) => (tag.name().into_inner(), false),
            _ => return Ok(false),
        };
        let index = match name {
            b"w:framePr" => 0,
            b"w:tabs" => 1,
            b"w:spacing" => 2,
            b"w:ind" => 3,
            b"w:jc" => 4,
            _ => return Ok(false),
        };
        if !empty {
            reader
                .read_to_end(quick_xml::name::QName(name))
                .map_err(error)?;
        }
        let end = reader.buffer_position() as usize;
        if ordered[index].replace(&children[start..end]).is_some() {
            return Ok(false);
        }
    }
    for child in ordered.into_iter().flatten() {
        output.extend_from_slice(child);
    }
    output.extend_from_slice(EMPTY_RUN_PROPERTIES);
    Ok(true)
}
