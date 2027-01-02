//! 表でも囲みでもない、塗りつぶしや枠線の矩形を、本文の背面の図形として原本の位置に置く。
//!
//! 白抜きの文字は、下の矩形が無いと白い紙の上で読めなくなる。塗りつぶして隠した文字は解析のときに
//! 除かれるので、隠した矩形も背面に置き、その上に描かれた文字を読めるようにする。
use crate::overlays::{anchored_shape, place};
use crate::{
    ConvertError, ParsedBounds, ParsedDocument, PositionedTable, SourceCharacterSpacing,
    normalized_bounds, overlays::OVERLAY_ID_START, parsed_page_display_size_points,
    pdf_points_to_emu,
};
use jade_pdf2docx_parser::{ParsedFillElement, SourceBoxDash};

/// 矩形の図形のDrawingML IDの始まり。透かしより小さくし、透かしの背面に重ねる。
const BOX_ID_START: u32 = OVERLAY_ID_START - 50_000_000;
/// 図形にする矩形の辺の長さの下限（pt）。これより細い塗りは罫線や下線とみなす。
const MIN_SIDE_PT: f32 = 8.0;
/// 文字を隠す塗りの辺の長さの下限（pt）。これより細い塗りは、文字の上に引いた取消線とみなす。
const MIN_COVER_PT: f32 = 3.0;
/// 用紙の地色とみなす、用紙の辺に対する長さの割合。
const PAGE_RATIO: f32 = 0.95;
/// 1ページで図形にする矩形の数の上限。これより多いページの塗りは絵や地図の一部とみなす。
const MAX_BOXES: usize = 60;

/// 本文の背面に置く矩形。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FilledBox {
    /// 0始まりのページ番号。
    pub(crate) page: usize,
    /// 用紙の左上からの距離（pt）。
    origin: (f32, f32),
    /// 幅と高さ（pt）。
    size: (f32, f32),
    /// 塗り色（RGB hex）。枠線だけの矩形では`None`。
    color: Option<String>,
    /// 枠線の色（RGB hex）、幅（pt）、破線の種類。
    outline: Option<(String, f32, Option<SourceBoxDash>)>,
}

/// 文字を隠す暗い塗りを、ページを回す前の座標から全て選ぶ。
///
/// 文字を消した場所が分かるように、表や罫線に触れるものも、数の多いページも除かない。
pub(crate) fn covering(parsed: &ParsedDocument) -> Vec<FilledBox> {
    let mut boxes = Vec::new();
    for fill in parsed.fills.iter().filter(|fill| is_covering(fill)) {
        let Some(page) = parsed
            .pages
            .iter()
            .find(|page| page.page_number == fill.page)
        else {
            continue;
        };
        let (width, height) = parsed_page_display_size_points(page);
        let bounds = normalized_bounds(fill.bounds);
        let (x0, x1) = (bounds.x0.max(0.0), bounds.x1.min(width));
        let (y0, y1) = (bounds.y0.max(0.0), bounds.y1.min(height));
        if !(x1 - x0 >= MIN_COVER_PT && y1 - y0 >= MIN_COVER_PT) {
            continue;
        }
        boxes.push(FilledBox {
            page: fill.page,
            origin: (x0, height - y1),
            size: (x1 - x0, y1 - y0),
            color: Some(fill.color.clone()),
            outline: None,
        });
    }
    boxes
}

/// 文字を隠す塗りか。明るい色は、文字が透ける蛍光ペンの塗りかもしれないので選ばない。
fn is_covering(fill: &ParsedFillElement) -> bool {
    fill.over_text && is_dark(&fill.color)
}

/// 罫線にも表にも触れない、塗りつぶしや枠線の矩形を選ぶ。文字を隠す塗りは[`covering`]が選ぶ。
pub(crate) fn plan(
    parsed: &ParsedDocument,
    tables: &[PositionedTable],
    source: &SourceCharacterSpacing,
) -> Vec<FilledBox> {
    let mut boxes = Vec::new();
    for page in parsed.pages.iter().filter(|page| page.rotation == 0) {
        let number = page.page_number;
        // グラフのページの塗りは、確認済みの図形として別に描く。
        if source
            .chart_vectors()
            .iter()
            .any(|path| path.page == number)
        {
            continue;
        }
        // 罫線や表に触れる塗りは、セルや囲みの網かけとして別に扱う。
        let ruled: Vec<_> = tables
            .iter()
            .filter(|table| table.page == number)
            .map(|table| normalized_bounds(table.bounds))
            .chain(
                parsed
                    .graphics
                    .iter()
                    .filter(|graphic| graphic.page == number)
                    .map(|graphic| normalized_bounds(graphic.bounds)),
            )
            .collect();
        let found: Vec<_> = parsed
            .fills
            .iter()
            .filter(|fill| {
                fill.page == number && !is_nearly_white(&fill.color) && !is_covering(fill)
            })
            .map(|fill| (normalized_bounds(fill.bounds), fill))
            .filter(|(bounds, _)| {
                is_box(*bounds, page.width, page.height)
                    && !ruled.iter().any(|ruled| touches(*bounds, *ruled))
            })
            .collect();
        if found.len() > MAX_BOXES {
            continue;
        }
        let mut outlines: Vec<_> = source
            .box_outlines()
            .iter()
            .filter(|found| {
                found.page == number
                    && is_box(found.bounds, page.width, page.height)
                    && !ruled.iter().any(|ruled| touches(found.bounds, *ruled))
            })
            .collect();
        if found.len() + outlines.len() > MAX_BOXES {
            outlines.clear();
        }
        let filled = |bounds: ParsedBounds, color: Option<String>, outline| FilledBox {
            page: number,
            origin: (bounds.x0, page.height - bounds.y1),
            size: (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0),
            color,
            outline,
        };
        for (bounds, fill) in found {
            let outline = outlines
                .iter()
                .position(|outline| {
                    outline.bounds == bounds && outline.fill.map(hex).as_ref() == Some(&fill.color)
                })
                .map(|index| outlines.remove(index))
                .map(|outline| (hex(outline.color), outline.width, outline.dash));
            boxes.push(filled(bounds, Some(fill.color.clone()), outline));
        }
        // 塗らない矩形と白い矩形は塗りの一覧に無く、枠線だけが見える。色の付いた矩形の上にあるときは、重なりの順が
        // 分からないので置かない。
        for outline in outlines {
            let color = outline.fill.map(hex);
            if color.as_deref().is_none_or(is_nearly_white)
                && !parsed.fills.iter().any(|fill| {
                    fill.page == number
                        && !is_nearly_white(&fill.color)
                        && touches(outline.bounds, normalized_bounds(fill.bounds))
                })
            {
                let line = (hex(outline.color), outline.width, outline.dash);
                boxes.push(filled(outline.bounds, color, Some(line)));
            }
        }
    }
    boxes
}

/// 白と見分けられる色で塗った、図形にできる大きさの矩形を、ページの描画順に返す。
pub(crate) fn areas(parsed: &ParsedDocument, page: usize) -> Vec<ParsedBounds> {
    let Some(size) = parsed.pages.iter().find(|found| found.page_number == page) else {
        return Vec::new();
    };
    parsed
        .fills
        .iter()
        .filter(|fill| fill.page == page && !is_nearly_white(&fill.color))
        .map(|fill| normalized_bounds(fill.bounds))
        .filter(|bounds| is_box(*bounds, size.width, size.height))
        .collect()
}

/// 二つの範囲が、1ptの余白を含めて重なるか。
fn touches(left: ParsedBounds, right: ParsedBounds) -> bool {
    left.x0 <= right.x1 + 1.0
        && right.x0 <= left.x1 + 1.0
        && left.y0 <= right.y1 + 1.0
        && right.y0 <= left.y1 + 1.0
}

/// 用紙に収まり、罫線でも地色でもない大きさの矩形か。
fn is_box(bounds: ParsedBounds, page_width: f32, page_height: f32) -> bool {
    let (width, height) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
    width >= MIN_SIDE_PT
        && height >= MIN_SIDE_PT
        && bounds.x0 >= -1.0
        && bounds.y0 >= -1.0
        && bounds.x1 <= page_width + 1.0
        && bounds.y1 <= page_height + 1.0
        && (width < PAGE_RATIO * page_width || height < PAGE_RATIO * page_height)
}

/// RGBを6桁のhexにする。
fn hex([r, g, b]: [u8; 3]) -> String {
    format!("{r:02X}{g:02X}{b:02X}")
}

/// 6桁のRGB hexを読む。保存したJSONの不正な色を、そのままDOCXへ書かない。
fn rgb(color: &str) -> Option<u32> {
    (color.len() == 6 && color.bytes().all(|digit| digit.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(color, 16).ok())
        .flatten()
}

/// 重ねた文字が読めなくなる暗い色か。
fn is_dark(color: &str) -> bool {
    rgb(color).is_some_and(|value| [16, 8, 0].iter().all(|shift| value >> shift & 0xff < 0x60))
}

/// 白い紙と見分けられない色か。読めない色も図形にしない。
fn is_nearly_white(color: &str) -> bool {
    rgb(color).is_none_or(|value| [16, 8, 0].iter().all(|shift| value >> shift & 0xff >= 0xf8))
}

/// 矩形を、属するページの最初の段落に固定した背面の図形として加える。
pub(crate) fn apply(document: &mut Vec<u8>, boxes: &[FilledBox]) -> Result<(), ConvertError> {
    let mut shapes = Vec::with_capacity(boxes.len());
    for (filled, id) in boxes.iter().zip(BOX_ID_START..) {
        let shape = shape(filled, id)
            .ok_or_else(|| ConvertError::Pack("filled box: invalid position".to_string()))?;
        shapes.push((filled.page, shape));
    }
    place(document, shapes)
}

/// 塗りつぶしや枠線の矩形のrunを作る。
fn shape(filled: &FilledBox, id: u32) -> Option<String> {
    let (width, height) = (
        pdf_points_to_emu(filled.size.0)?,
        pdf_points_to_emu(filled.size.1)?,
    );
    let fill = match &filled.color {
        Some(color) => format!(r#"<a:solidFill><a:srgbClr val="{color}"/></a:solidFill>"#),
        None => r"<a:noFill/>".to_string(),
    };
    let line = match &filled.outline {
        Some((color, width, dash)) => {
            let dash = match dash {
                None => "solid",
                Some(SourceBoxDash::Dot) => "sysDot",
                Some(SourceBoxDash::Short) => "sysDash",
                Some(SourceBoxDash::Medium) => "dash",
                Some(SourceBoxDash::Long) => "lgDash",
                Some(SourceBoxDash::Mixed) => "dashDot",
            };
            format!(
                r#"<a:ln w="{}"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:prstDash val="{dash}"/><a:miter lim="800000"/></a:ln>"#,
                pdf_points_to_emu(*width)?
            )
        }
        None => r"<a:ln><a:noFill/></a:ln>".to_string(),
    };
    let body = format!(
        concat!(
            r#"<wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{fill}{line}</wps:spPr><wps:bodyPr/>"#
        ),
        width = width,
        height = height,
        fill = fill,
        line = line,
    );
    Some(anchored_shape(
        id,
        "PDF filled box",
        (
            pdf_points_to_emu(filled.origin.0)?,
            pdf_points_to_emu(filled.origin.1)?,
        ),
        (width, height),
        &body,
    ))
}
