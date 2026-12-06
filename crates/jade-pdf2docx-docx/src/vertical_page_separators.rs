//! 組み直した縦書きページに、表や本文から独立した横罫を戻す。

use super::{ParsedBounds, ParsedPage, pdf_points_to_emu, source_chart_package, vertical_pages};
use jade_pdf2docx_parser::{SourceChartPath, SourceChartStroke};
use std::{fmt::Write, ops::RangeFrom};

/// 先に確認した表や本文の枠と重ならない、用紙に固定した段の区切りを出力する。
pub(super) fn draw(
    page: &ParsedPage,
    rules: &[SourceChartPath],
    occupied: &[ParsedBounds],
    ids: &mut RangeFrom<u32>,
    xml: &mut String,
) {
    let count = vertical_pages::tier_count(page);
    let width = page.height / count as f32;
    let occupied: Vec<_> = occupied
        .iter()
        .map(|bounds| {
            let tier = vertical_pages::tier_of(page, bounds.y1);
            let shift = width * (count - 1 - tier) as f32;
            ParsedBounds {
                x0: bounds.y0 - shift,
                x1: bounds.y1 - shift,
                y0: page.width - bounds.x1,
                y1: page.width - bounds.x0,
            }
        })
        .collect();
    let mut candidates: Vec<_> = rules
        .iter()
        .filter(|rule| {
            let b = rule.bounds;
            rule.page == page.page_number
                && b.y0 == b.y1
                && 0. <= b.x0
                && b.x0 < b.x1
                && b.x1 <= width
                && 0. <= b.y0
                && b.y0 <= page.width
                && rule
                    .stroke
                    .is_some_and(|stroke| stroke.width <= vertical_pages::MAX_SEPARATOR_THICKNESS)
        })
        .collect();
    candidates.sort_by(|a, b| {
        a.bounds
            .y0
            .total_cmp(&b.bounds.y0)
            .then(a.bounds.x0.total_cmp(&b.bounds.x0))
    });
    for row in candidates.chunk_by(|a, b| a.bounds.y0 == b.bounds.y0) {
        let mut start = 0;
        while let Some(first) = row.get(start) {
            let mut right = first.bounds.x1;
            let mut end = start + 1;
            while let Some(piece) = row.get(end).filter(|piece| {
                piece.stroke == first.stroke
                    && piece.bounds.x0 <= right + vertical_pages::RULE_JOIN_TOLERANCE
            }) {
                right = right.max(piece.bounds.x1);
                end += 1;
            }
            if right - first.bounds.x0 >= vertical_pages::SEPARATOR_SPAN * width
                && let Some(stroke) = first.stroke
                && avoids_content(
                    first.bounds.x0,
                    right,
                    first.bounds.y0,
                    stroke.width,
                    &occupied,
                )
                && let Some(id) = ids.next()
                && let Some(drawing) =
                    drawing(&row[start..end], width, page.width, right, stroke, id)
            {
                xml.push_str(&drawing);
            }
            start = end;
        }
    }
}

/// 用紙上で表の罫線や本文とインクが重なる線を省く。
fn avoids_content(left: f32, right: f32, y: f32, width: f32, occupied: &[ParsedBounds]) -> bool {
    let pad = width / 2.;
    !occupied.iter().any(|block| {
        left - pad < block.x1 && block.x0 < right + pad && y - pad < block.y1 && block.y0 < y + pad
    })
}

/// 外枠の横と縦の原点を揃え、縦書きでも水平線の描画軸を維持する。
fn drawing(
    pieces: &[&SourceChartPath],
    sheet_width: f32,
    sheet_height: f32,
    right: f32,
    stroke: SourceChartStroke,
    id: u32,
) -> Option<String> {
    let first = pieces.first()?;
    let top = sheet_height - first.bounds.y0;
    let anchor = first.bounds.x0.min(sheet_width - right).min(top);
    let offset = pdf_points_to_emu(anchor)?;
    let width = pdf_points_to_emu(sheet_width - 2. * anchor)?.max(1);
    let y = pdf_points_to_emu(top - anchor)?;
    let height = y.checked_add(12_700)?;
    let mut xml = format!(
        concat!(
            "<w:r><w:drawing><wp:anchor distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" relativeHeight=\"{id}\" behindDoc=\"1\" locked=\"0\" layoutInCell=\"0\" allowOverlap=\"1\">",
            "<wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"page\"><wp:posOffset>{offset}</wp:posOffset></wp:positionH>",
            "<wp:positionV relativeFrom=\"page\"><wp:posOffset>{offset}</wp:posOffset></wp:positionV>",
            "<wp:extent cx=\"{width}\" cy=\"{height}\"/><wp:wrapNone/><wp:docPr id=\"{id}\" name=\"PDF page separator\"/>",
            "<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\">",
            "<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{width}\" cy=\"{height}\"/></a:xfrm>",
            "<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/>",
            "<a:pathLst><a:path w=\"{width}\" h=\"{height}\" fill=\"none\" stroke=\"1\">"
        ),
        id = id,
        offset = offset,
        width = width,
        height = height
    );
    for piece in pieces {
        let left = pdf_points_to_emu(piece.bounds.x0 - anchor)?;
        let right = pdf_points_to_emu(piece.bounds.x1 - anchor)?;
        write!(
            xml,
            "<a:moveTo><a:pt x=\"{left}\" y=\"{y}\"/></a:moveTo><a:lnTo><a:pt x=\"{right}\" y=\"{y}\"/></a:lnTo>"
        )
        .ok()?;
    }
    xml.push_str("</a:path></a:pathLst></a:custGeom><a:noFill/>");
    source_chart_package::line(&mut xml, Some(stroke))?;
    xml.push_str("</wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r>");
    Some(xml)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jade_pdf2docx_parser::SourceChartCommand;

    /// 原本の単色の線分を作る。
    fn rule(x0: f32, x1: f32, y: f32) -> SourceChartPath {
        SourceChartPath {
            page: 0,
            bounds: ParsedBounds {
                x0,
                x1,
                y0: y,
                y1: y,
            },
            commands: vec![
                SourceChartCommand::Move([x0, y]),
                SourceChartCommand::Line([x1, y]),
            ],
            fill: None,
            stroke: Some(SourceChartStroke {
                color: [51, 102, 153],
                width: 0.6,
                cap: 0,
                join: 0,
                miter: 10.,
            }),
        }
    }

    /// 接する区切り線は同じ図形にし、表の辺や短い線、間隔のある線を追加しない。
    #[test]
    fn joins_source_separator_without_copying_table_edges() {
        let page = ParsedPage {
            page_number: 0,
            width: 800.,
            height: 1200.,
            rotation: vertical_pages::MARK + 2 * 360,
        };
        let mut xml = String::new();
        draw(
            &page,
            &[
                rule(300., 550., 600.),
                rule(50., 300., 600.),
                rule(50., 550., 700.),
                rule(50., 320., 400.),
                rule(330., 550., 400.),
                rule(70., 250., 200.),
            ],
            &[ParsedBounds {
                x0: 100.,
                y0: 650.,
                x1: 110.,
                y1: 1150.,
            }],
            &mut (1000..),
            &mut xml,
        );
        assert_eq!(xml.matches("<wp:anchor ").count(), 1);
        assert_eq!(xml.matches("<a:moveTo>").count(), 2);
        assert_eq!(
            xml.matches("<wp:posOffset>635000</wp:posOffset>").count(),
            2
        );
        assert!(xml.contains("<a:pt x=\"6350000\" y=\"1905000\"/>"));
        assert!(xml.contains("<a:ln w=\"7620\" cap=\"flat\">"));
        assert!(xml.contains("<a:srgbClr val=\"336699\"/>"));
    }
}
