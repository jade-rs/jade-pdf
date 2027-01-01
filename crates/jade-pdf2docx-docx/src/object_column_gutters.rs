//! 表や画像を段の中に置いた段組みの、罫線の無い段間を見つける。
//!
//! 実段組は、段の中の表や画像の前後を分けられないページでは使えない。段間を縦の区切りとして渡し、
//! 罫線で区切るページと同じく段ごとに組む。
use crate::{
    ParsedBounds, ParsedDocument, PositionedTable, normalized_bounds, overlays,
    parsed_page_display_size_points,
};

/// 段の行頭がそろっているとみなす横の差（pt）。
const START_TOLERANCE_PT: f32 = 3.0;
/// 段間とみなす空白の幅の下限（pt）。
const MIN_WIDTH_PT: f32 = 8.0;
/// 段間の両側に要る、文章の行の数。
const MIN_ROWS: usize = 6;
/// 文章の行とみなす、字の大きさに対する行の長さの下限。
const MIN_PROSE_EMS: f32 = 10.0;
/// 段間とみなす高さの、本文の高さに対する下限。
const MIN_SPAN_RATIO: f32 = 0.12;

/// 同じ高さで続く字をまとめた、行の一部分。
struct Segment {
    /// 行の範囲。
    bounds: ParsedBounds,
    /// 字の大きさ。
    size: f32,
}

impl Segment {
    /// 文章の行とみなせる長さか。
    fn is_prose(&self) -> bool {
        self.bounds.x1 - self.bounds.x0 >= MIN_PROSE_EMS * self.size
    }
}

/// ページの段間（横の中央の縦線）を左から順に返す。段の中に表も画像も無いページでは空。
pub(super) fn gutters(
    parsed: &ParsedDocument,
    page: usize,
    tables: &[PositionedTable],
) -> Vec<ParsedBounds> {
    let Some(source) = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page && source.rotation.rem_euclid(360) == 0)
    else {
        return Vec::new();
    };
    let (width, _) = parsed_page_display_size_points(source);
    let tables = tables
        .iter()
        .filter(|table| table.page == page)
        .map(|table| normalized_bounds(table.bounds));
    let images: Vec<_> = parsed
        .image_elements
        .iter()
        .filter(|image| image.page == page && !overlays::is_overlay(image))
        .map(|image| (normalized_bounds(image.bounds), image.floating))
        .collect();
    let in_column = |object: ParsedBounds| object.x1 - object.x0 < 0.6 * width;
    // 段に収まる表や画像が無ければ、実段組か従来の並べ方で組める。浮かせた画像と本文に重なる画像は、
    // 本文を押しのけないので、段の中身に数えない。
    if !tables.clone().any(in_column)
        && !images.iter().any(|&(image, floating)| {
            in_column(image) && !floating && !holds_text(parsed, page, image)
        })
    {
        return Vec::new();
    }
    let objects: Vec<_> = tables
        .chain(images.iter().map(|(image, _)| *image))
        .collect();
    let segments = segments(parsed, page, &objects);
    let Some((bottom, top)) = extent(&segments, &objects) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for start in column_starts(&segments) {
        for range in clear_ranges(&segments, &objects, start, (bottom, top)) {
            if range.1 - range.0 >= MIN_SPAN_RATIO * (top - bottom) {
                result.extend(gutter(&segments, start, range));
            }
        }
    }
    result
}

/// 範囲の中に、中心のある字があるか。
fn holds_text(parsed: &ParsedDocument, page: usize, area: ParsedBounds) -> bool {
    parsed.text_elements.iter().any(|text| {
        let bounds = normalized_bounds(text.bounds);
        text.page == page
            && (area.x0..=area.x1).contains(&f32::midpoint(bounds.x0, bounds.x1))
            && (area.y0..=area.y1).contains(&f32::midpoint(bounds.y0, bounds.y1))
    })
}

/// 表の外の字を、同じ高さで一字分より近いものどうしつなぐ。
fn segments(parsed: &ParsedDocument, page: usize, objects: &[ParsedBounds]) -> Vec<Segment> {
    let mut texts: Vec<_> = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page && !text.text.trim().is_empty() && text.font_size > 0.0)
        .map(|text| Segment {
            bounds: normalized_bounds(text.bounds),
            size: text.font_size,
        })
        .filter(|text| {
            let x = f32::midpoint(text.bounds.x0, text.bounds.x1);
            let y = f32::midpoint(text.bounds.y0, text.bounds.y1);
            !objects.iter().any(|object| {
                (object.x0..=object.x1).contains(&x) && (object.y0..=object.y1).contains(&y)
            })
        })
        .collect();
    texts.sort_by(|a, b| {
        b.bounds
            .y0
            .total_cmp(&a.bounds.y0)
            .then(a.bounds.x0.total_cmp(&b.bounds.x0))
    });
    let mut segments: Vec<Segment> = Vec::new();
    for text in texts {
        let joined = segments
            .iter_mut()
            .rev()
            .take_while(|segment| segment.bounds.y0 - text.bounds.y0 <= 0.5 * text.size)
            .find(|segment| {
                let gap =
                    (text.bounds.x0 - segment.bounds.x1).max(segment.bounds.x0 - text.bounds.x1);
                gap < 0.8 * text.size
            });
        match joined {
            Some(segment) => {
                segment.bounds.x0 = segment.bounds.x0.min(text.bounds.x0);
                segment.bounds.x1 = segment.bounds.x1.max(text.bounds.x1);
                segment.bounds.y1 = segment.bounds.y1.max(text.bounds.y1);
            }
            None => segments.push(text),
        }
    }
    segments
}

/// 本文と図表の下端と上端を返す。
fn extent(segments: &[Segment], objects: &[ParsedBounds]) -> Option<(f32, f32)> {
    segments
        .iter()
        .map(|segment| segment.bounds)
        .chain(objects.iter().copied())
        .map(|bounds| (bounds.y0, bounds.y1))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// 文章の行の行頭がそろう横位置を、左から順に返す。
fn column_starts(segments: &[Segment]) -> Vec<f32> {
    let mut starts: Vec<_> = segments
        .iter()
        .filter(|segment| segment.is_prose())
        .map(|segment| segment.bounds.x0)
        .collect();
    starts.sort_by(f32::total_cmp);
    starts
        .chunk_by(|a, b| b - a <= START_TOLERANCE_PT)
        .filter(|group| group.len() >= MIN_ROWS)
        .map(|group| group[0])
        .collect()
}

/// `start`から始まる段の左の空白のうち、字も図表もまたがない高さの範囲を下から順に返す。
fn clear_ranges(
    segments: &[Segment],
    objects: &[ParsedBounds],
    start: f32,
    (bottom, top): (f32, f32),
) -> Vec<(f32, f32)> {
    let mut blocks: Vec<_> = segments
        .iter()
        .map(|segment| segment.bounds)
        .chain(objects.iter().copied())
        .filter(|bounds| bounds.x0 < start - 1.0 && bounds.x1 > start - MIN_WIDTH_PT)
        .map(|bounds| (bounds.y0, bounds.y1))
        .collect();
    blocks.push((top, top));
    blocks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut low = bottom;
    let mut ranges = Vec::new();
    for (y0, y1) in blocks {
        if y0 > low {
            ranges.push((low, y0));
        }
        low = low.max(y1);
    }
    ranges
}

/// `start`の左の空白の両側に文章の行が並ぶとき、その中央を段間として返す。
fn gutter(segments: &[Segment], start: f32, range: (f32, f32)) -> Option<ParsedBounds> {
    let inside = |segment: &&Segment| {
        let y = f32::midpoint(segment.bounds.y0, segment.bounds.y1);
        segment.is_prose() && range.0 <= y && y <= range.1
    };
    let left: Vec<_> = segments
        .iter()
        .filter(inside)
        .filter(|segment| segment.bounds.x1 <= start - MIN_WIDTH_PT)
        .collect();
    let right = segments
        .iter()
        .filter(inside)
        .filter(|segment| (segment.bounds.x0 - start).abs() <= START_TOLERANCE_PT)
        .count();
    if left.len() < MIN_ROWS || right < MIN_ROWS {
        return None;
    }
    let end = left
        .iter()
        .map(|segment| segment.bounds.x1)
        .fold(f32::NEG_INFINITY, f32::max);
    let x = f32::midpoint(end, start);
    Some(ParsedBounds {
        x0: x,
        y0: range.0,
        x1: x,
        y1: range.1,
    })
}
