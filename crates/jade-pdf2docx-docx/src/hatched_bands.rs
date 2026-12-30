//! 網掛けの見出しの帯（「目　次」「法規的告示」「官庁報告」など）を見つけて、罫線の一覧から外す。
//!
//! 官報の見出しは、字の列を両側の二重の線（外の太線と内の細線）で挟み、字の無い所を同じ向きの
//! 短い細線を 2pt おきに並べて埋める。帯は表でも枠でもなく、短い線は表の推定や行の組み立てを
//! 乱す（字の間の網掛けは、見出しの字間を空白で埋める処理を止める）。ここで帯の線をまとめて取り
//! 出し、ページの縁の罫線（[`crate::page_frame_rules`]）と同じく、用紙に固定した図形で描く。
//! 図形は線の太さごとに 1 つで、1 つの図形の輪郭に帯の線をすべて入れる。

use crate::page_frame_rules::{AxisRule, lines};
use crate::{
    ParsedBounds, ParsedDocument, ParsedGraphicElement, ParsedPage, PositionedTable,
    normalized_bounds, vertical_pages,
};
use std::collections::BTreeMap;

/// 帯の辺の長さの下限（pt）。
const MIN_LENGTH_PT: f32 = 60.0;
/// 帯の両辺（外の線どうし）の間隔の範囲（pt）。
const SPAN_PT: std::ops::RangeInclusive<f32> = 8.0..=40.0;
/// 帯の辺と網掛けの線の、端がそろうとみなす距離（pt）。
const EDGE_ALIGN_PT: f32 = 1.0;
/// 両辺の線の太さが同じとみなす差（pt）。
const SAME_WIDTH_PT: f32 = 0.1;
/// 並んだ網掛けの線の間隔の上限（pt）。官報の網掛けは 2pt。
const MAX_PITCH_PT: f32 = 3.2;
/// 表の範囲が整数の座標へ丸められて帯からずれる距離の上限（pt）。
const SNAPPED_PT: f32 = 1.5;
/// 一塊の網掛けの線の数の下限。
const MIN_STROKES: usize = 4;

/// 帯の見出しの字。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BandTitle {
    /// 左からの並びの字（空白を除く）。
    pub(crate) text: String,
    /// 字の大きさ（pt）。
    pub(crate) size: f32,
    /// 字の左端（表示の座標、pt）。
    pub(crate) left: f32,
    /// 字の上端（表示の座標、pt）。
    pub(crate) top: f32,
}

/// 1 つの網掛けの帯（表示の座標、pt）。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HatchedBand {
    /// 帯の外の線で囲んだ範囲。
    pub(crate) bounds: ParsedBounds,
    /// 帯の線（両辺の線と網掛け）。横長のページでは横の線、縦長のページでは縦の線。
    pub(crate) strokes: Vec<AxisRule>,
    /// 縦書きのページの、字の間に網掛けの無い見出しを枠の表で組むか。
    framed: bool,
    /// 横長のページの帯の見出し。帯はこの字の段落に付けて描く。
    pub(crate) title: Option<BandTitle>,
}

impl HatchedBand {
    /// 帯の線を太さごとに分ける（太さの違う線は別の図形になる）。
    pub(crate) fn strokes_by_width(&self) -> Vec<Vec<AxisRule>> {
        let mut groups: Vec<Vec<AxisRule>> = Vec::new();
        for stroke in &self.strokes {
            match groups
                .iter_mut()
                .find(|group| (group[0].width - stroke.width).abs() <= SAME_WIDTH_PT)
            {
                Some(group) => group.push(*stroke),
                None => groups.push(vec![*stroke]),
            }
        }
        groups
    }
}

/// ページ番号ごとの網掛けの帯。
pub(crate) type HatchedBands = BTreeMap<usize, Vec<HatchedBand>>;

/// 網掛けの帯を集め、その線を罫線の一覧から外す。
///
/// 縦書きのページで網掛けが両端だけにある見出し（「法規的告示」）は、帯の範囲を枠の罫線に
/// 置き換え、枠のある表として原本の字間で組む。枠の罫線は [`open_frames`] で外す。字の間にも
/// 網掛けのある見出し（「目　次」）は網掛けの線だけを外し、両辺の線は残す。
pub(crate) fn take(parsed: &mut ParsedDocument) -> HatchedBands {
    let bands: HatchedBands = parsed
        .pages
        .iter()
        .filter(|page| {
            let (width, height) = crate::parsed_page_display_size_points(page);
            width > height || vertical_pages::will_rotate(parsed, page)
        })
        .map(|page| (page.page_number, on_page(parsed, page)))
        .filter(|(_, bands)| !bands.is_empty())
        .collect();
    for (&page, bands) in &bands {
        for band in bands {
            let landscape = parsed
                .pages
                .iter()
                .find(|source| source.page_number == page)
                .map(crate::parsed_page_display_size_points)
                .is_some_and(|(width, height)| width > height);
            let b = band.bounds;
            let keeps_sides = !landscape && !band.framed;
            parsed.graphics.retain(|graphic| {
                let g = normalized_bounds(graphic.bounds);
                let inside = graphic.page == page
                    && g.x0 >= b.x0 - EDGE_ALIGN_PT
                    && g.x1 <= b.x1 + EDGE_ALIGN_PT
                    && g.y0 >= b.y0 - EDGE_ALIGN_PT
                    && g.y1 <= b.y1 + EDGE_ALIGN_PT;
                !inside || keeps_sides && g.y1 - g.y0 >= (b.y1 - b.y0) - 2.0 * EDGE_ALIGN_PT
            });
            if band.framed {
                let edge = |x0, y0, x1, y1| ParsedGraphicElement {
                    page,
                    bounds: ParsedBounds { x0, y0, x1, y1 },
                    stroke_width: band.strokes[0].width,
                    dashed: false,
                };
                parsed.graphics.extend([
                    edge(b.x0, b.y0, b.x0, b.y1),
                    edge(b.x1, b.y0, b.x1, b.y1),
                    edge(b.x0, b.y0, b.x1, b.y0),
                    edge(b.x0, b.y1, b.x1, b.y1),
                ]);
            }
        }
    }
    bands
}

/// 枠の表で組んだ見出し（[`take`]）の罫線を引かない。帯の線は用紙に固定した図形が描く。
///
/// `parsed` は縦書きのページを回した後の解析結果。
pub(crate) fn open_frames(
    bands: &HatchedBands,
    parsed: &ParsedDocument,
    tables: &mut [PositionedTable],
) {
    for table in tables {
        let Some(page) = parsed
            .pages
            .iter()
            .find(|page| page.page_number == table.page && vertical_pages::is_vertical(page))
        else {
            continue;
        };
        let bounds = normalized_bounds(table.bounds);
        // 段は回した座標の y だけをずらすので、x の範囲と高さで照合する。
        let near = |a: f32, b: f32| (a - b).abs() <= SNAPPED_PT;
        let framed = bands.get(&table.page).into_iter().flatten().any(|band| {
            let frame = vertical_pages::rotate_bounds(band.bounds, page.width);
            band.framed
                && near(bounds.x0, frame.x0)
                && near(bounds.x1, frame.x1)
                && near(bounds.y1 - bounds.y0, frame.y1 - frame.y0)
        });
        if !framed {
            continue;
        }
        // 罫線の幅は行の高さの外に足されるので、罫線を外す分だけ行を高くし、続く列の位置を保つ。
        if let Some(height) = table.row_heights_twips.first_mut() {
            *height += table.stroke_width * 20.0;
        }
        let model = table
            .docx_table
            .get_or_insert_with(|| crate::docx_table_model_from_ocr_table(&table.table));
        for borders in model
            .rows
            .iter_mut()
            .flatten()
            .filter_map(|cell| cell.borders.as_mut())
        {
            borders.top = false;
            borders.left = false;
            borders.bottom = false;
            borders.right = false;
        }
    }
}

/// [`open_frames`] で罫線を外した、見出しの枠の表（罫線の無い 1 つのセル）か。
pub(crate) fn is_heading_frame(table: &PositionedTable) -> bool {
    let Some([row]) = table.docx_table.as_ref().map(|model| model.rows.as_slice()) else {
        return false;
    };
    matches!(row.as_slice(), [cell] if cell.borders.as_ref().is_some_and(|borders| {
        !(borders.top || borders.left || borders.bottom || borders.right)
    }))
}

/// `page` の網掛けの帯。
fn on_page(parsed: &ParsedDocument, page: &ParsedPage) -> Vec<HatchedBand> {
    let (width, height) = crate::parsed_page_display_size_points(page);
    let vertical = height >= width;
    let strokes = lines(parsed, page, vertical);
    let mut bands: Vec<HatchedBand> = Vec::new();
    for first in &strokes {
        // 外の線から内へ向かって組むので、見つけた帯の中の線（内の細線）は辺にしない。
        if first.to - first.from < MIN_LENGTH_PT || bands.iter().any(|b| b.strokes.contains(first))
        {
            continue;
        }
        let band = strokes
            .iter()
            .filter(|second| {
                SPAN_PT.contains(&(second.at - first.at))
                    && same_ends(first, second)
                    && (second.width - first.width).abs() <= SAME_WIDTH_PT
            })
            .filter_map(|second| band_between(parsed, page, vertical, first, second, &strokes))
            .next();
        bands.extend(band);
    }
    bands
}

/// 端のそろう辺 `first`・`second` の間が、字に重ならない網掛けを持つ見出しなら、その帯。
fn band_between(
    parsed: &ParsedDocument,
    page: &ParsedPage,
    vertical: bool,
    first: &AxisRule,
    second: &AxisRule,
    strokes: &[AxisRule],
) -> Option<HatchedBand> {
    let inside: Vec<AxisRule> = strokes
        .iter()
        .filter(|rule| {
            rule.at >= first.at
                && rule.at <= second.at
                && rule.from >= first.from - EDGE_ALIGN_PT
                && rule.to <= first.to + EDGE_ALIGN_PT
        })
        .copied()
        .collect();
    let (sides, hatches): (Vec<AxisRule>, Vec<AxisRule>) =
        inside.iter().partition(|rule| same_ends(rule, first));
    let blocks = blocks(&hatches);
    // 帯のどちらかの端に着く網掛けか。
    let ends_at = |block: &[AxisRule]| {
        (block[0].from - first.from).abs() <= EDGE_ALIGN_PT
            || (block[0].to - first.to).abs() <= EDGE_ALIGN_PT
    };
    // 両端の網掛けがあり、帯の線はどれも辺か網掛けに入る（表の罫線などが混ざらない）。
    let reaches = |end: f32, edge: fn(&AxisRule) -> f32| {
        blocks
            .iter()
            .any(|block| (edge(&block[0]) - end).abs() <= EDGE_ALIGN_PT)
    };
    if blocks.iter().any(|block| block.len() < MIN_STROKES)
        || !reaches(first.from, |rule| rule.from)
        || !reaches(first.to, |rule| rule.to)
        || sides.is_empty()
    {
        return None;
    }
    let bounds = if vertical {
        ParsedBounds {
            x0: first.at,
            y0: first.from,
            x1: second.at,
            y1: first.to,
        }
    } else {
        ParsedBounds {
            x0: first.from,
            y0: first.at,
            x1: first.to,
            y1: second.at,
        }
    };
    let mut title: Vec<(f32, f32, &str, f32)> = Vec::new();
    for text in parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page.page_number && !text.text.trim().is_empty())
    {
        let b = normalized_bounds(text.bounds);
        let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
        if x <= bounds.x0 || x >= bounds.x1 || y <= bounds.y0 || y >= bounds.y1 {
            continue;
        }
        title.push((b.x0, b.y1, text.text.as_str(), text.font_size));
        let along = if vertical { y } else { x };
        if text.text.trim().chars().count() == 1
            && blocks
                .iter()
                .any(|block| block[0].from < along && along < block[0].to)
        {
            return None;
        }
    }
    title.sort_by(|a, b| a.0.total_cmp(&b.0));
    (!title.is_empty()).then(|| HatchedBand {
        bounds,
        strokes: inside,
        framed: vertical && blocks.iter().all(|block| ends_at(block)),
        title: (!vertical).then(|| BandTitle {
            text: title
                .iter()
                .flat_map(|(_, _, text, _)| text.chars())
                .filter(|ch| !ch.is_whitespace())
                .collect(),
            size: title[0].3,
            left: title[0].0,
            top: title.iter().map(|text| text.1).fold(f32::MIN, f32::max),
        }),
    })
}

/// 2 本の線の両端がそろうか。
fn same_ends(a: &AxisRule, b: &AxisRule) -> bool {
    (a.from - b.from).abs() <= EDGE_ALIGN_PT && (a.to - b.to).abs() <= EDGE_ALIGN_PT
}

/// 端がそろい [`MAX_PITCH_PT`] 以内で隣り合う線の塊。`hatches` は位置の順。
fn blocks(hatches: &[AxisRule]) -> Vec<Vec<AxisRule>> {
    let mut blocks: Vec<Vec<AxisRule>> = Vec::new();
    for rule in hatches {
        match blocks.iter_mut().find(|block| {
            block
                .last()
                .is_some_and(|last| same_ends(last, rule) && rule.at - last.at <= MAX_PITCH_PT)
        }) {
            Some(block) => block.push(*rule),
            None => blocks.push(vec![*rule]),
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ParsedTextElement;
    use jade_pdf2docx_parser::{PdfVersion, QualityReport};

    /// 表示の座標の細い実線。
    fn line(x0: f32, y0: f32, x1: f32, y1: f32, stroke_width: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width,
            dashed: false,
        }
    }

    /// 縦の 1 字。
    fn glyph(value: &str, x0: f32, y0: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
            page: 0,
            text: value.into(),
            font_name: None,
            font_size: 12.0,
            fill_color: None,
            baseline_y: None,
            bounds: ParsedBounds {
                x0,
                y0,
                x1: x0 + 12.0,
                y1: y0 + 12.0 * value.chars().count() as f32,
            },
        }
    }

    /// 縦の行の並ぶ縦長の 1 ページに、網掛けの塊 `hatches` を持つ帯（x 524〜544、y 123〜363）を置く。
    fn vertical_page(hatches: &[(f32, f32)], title: Vec<ParsedTextElement>) -> ParsedDocument {
        let mut graphics = vec![
            line(524.0, 123.0, 524.0, 363.0, 1.08),
            line(526.0, 123.0, 526.0, 363.0, 0.36),
            line(542.0, 123.0, 542.0, 363.0, 0.36),
            line(544.0, 123.0, 544.0, 363.0, 1.08),
        ];
        for &(y0, y1) in hatches {
            graphics.extend((0..7).map(|step| {
                let x = 528.0 + 2.0 * step as f32;
                line(x, y0, x, y1, 0.36)
            }));
        }
        let mut text_elements: Vec<_> = (0..8)
            .map(|column| glyph("縦の行の本文", 100.0 + 12.0 * column as f32, 400.0))
            .collect();
        text_elements.extend(title);
        ParsedDocument {
            quality: QualityReport::default(),
            path: std::path::PathBuf::new(),
            byte_len: 0,
            header: "%PDF-1.4".into(),
            version: PdfVersion { major: 1, minor: 4 },
            page_count: 1,
            pages: vec![ParsedPage {
                page_number: 0,
                width: 595.0,
                height: 842.0,
                rotation: 0,
            }],
            graphics,
            fills: Vec::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            text_elements,
            source_diagonals: Vec::new(),
        }
    }

    /// 残った罫線の範囲（左・下・右・上）。
    fn remaining(parsed: &ParsedDocument) -> Vec<(f32, f32, f32, f32)> {
        let mut edges: Vec<_> = parsed
            .graphics
            .iter()
            .map(|graphic| {
                let b = graphic.bounds;
                (b.x0, b.y0, b.x1, b.y1)
            })
            .collect();
        edges.sort_by(|a, b| a.partial_cmp(b).unwrap());
        edges
    }

    /// 両端だけを網掛けした見出しは、帯の線をすべて取り出し、組むための枠に置き換える。
    #[test]
    fn heading_hatched_at_both_ends_becomes_a_frame() {
        let mut parsed = vertical_page(
            &[(123.0, 155.0), (331.0, 363.0)],
            vec![glyph("省", 528.0, 300.0), glyph("令", 528.0, 170.0)],
        );
        let bands = take(&mut parsed);
        // 辺の 4 本と、7 本ずつの網掛け 2 つ。
        assert_eq!(bands[&0][0].strokes.len(), 18);
        // 太さごとに 1 つの図形。
        assert_eq!(
            bands[&0][0]
                .strokes_by_width()
                .iter()
                .map(Vec::len)
                .collect::<Vec<_>>(),
            [2, 16]
        );
        assert_eq!(
            remaining(&parsed),
            [
                (524.0, 123.0, 524.0, 363.0),
                (524.0, 123.0, 544.0, 123.0),
                (524.0, 363.0, 544.0, 363.0),
                (544.0, 123.0, 544.0, 363.0),
            ]
        );
    }

    /// 字の間も網掛けした見出し（「目　次」）は、網掛けだけを外して両辺の線を残す（見出しの字間が
    /// 空白で埋まり、網掛けが字に重ならない）。
    #[test]
    fn heading_hatched_between_glyphs_keeps_its_sides() {
        let mut parsed = vertical_page(
            &[(123.0, 155.0), (220.0, 260.0), (331.0, 363.0)],
            vec![glyph("目", 528.0, 300.0), glyph("次", 528.0, 170.0)],
        );
        let bands = take(&mut parsed);
        assert_eq!(bands[&0][0].strokes.len(), 25);
        assert_eq!(
            remaining(&parsed)
                .iter()
                .map(|edge| edge.0)
                .collect::<Vec<_>>(),
            [524.0, 526.0, 542.0, 544.0]
        );
    }

    /// 字の上を通る線、見出しの無い網掛け、片方の端だけの短い線は帯にしない。
    #[test]
    fn other_parallel_lines_are_not_a_band() {
        let title = || vec![glyph("省", 528.0, 300.0), glyph("令", 528.0, 170.0)];
        for (hatches, title) in [
            (vec![(123.0, 200.0), (331.0, 363.0)], title()),
            (vec![(123.0, 155.0), (331.0, 363.0)], Vec::new()),
            (vec![(123.0, 155.0)], title()),
        ] {
            let mut parsed = vertical_page(&hatches, title);
            let before = remaining(&parsed);
            assert!(take(&mut parsed).is_empty());
            assert_eq!(remaining(&parsed), before);
        }
    }
}
