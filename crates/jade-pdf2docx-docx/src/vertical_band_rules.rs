//! 縦書きのページの見出しの帯（目次の囲み・正誤表の「正　誤」の欄）の罫線を選ぶ。
//!
//! 縦書きのページの見出しは、字の列を左右から同じ長さの縦の罫線で挟んで帯にする（官報 0076 の
//! 「目　次」、0075 の正誤表の「正　　　誤」）。帯は外側に太い線を添えた二重の線を持つことがある。
//! 帯は表にも枠にもならず、縦組みの section の段落罫線は LibreOffice と Word で向きが違いうるので、
//! ページの縁の罫線（[`crate::page_frame_rules`]）と同じく用紙に固定した線で出す。
//!
//! 字の無い所を短い縦の線で埋めた網掛けは出さない。網掛けは原本の字の送りに合わせて切れ目を
//! 空けるが、出力の字は原本の字間を保たない（0964 の「目　次」は詰まって組まれる）ので、
//! 網掛けが字に重なる。

use crate::page_frame_rules::{AxisRule, lines};
use crate::{ParsedDocument, ParsedPage, ParsedTextElement, normalized_bounds};

/// 帯の辺の線を字の左右の端から探す距離（字の大きさとの比）。
const REACH_EM: f32 = 0.7;
/// 字の端と帯の辺が重なってよい距離（pt）。
const OVERLAP_PT: f32 = 1.5;
/// 帯の左右の辺の端がそろうとみなす距離（pt）。
const EDGE_ALIGN_PT: f32 = 1.5;
/// 二重の線の外の線を内の線の外側に探す距離（pt）。目次の囲みは 2.3pt 離れる（官報 0076）。
const DOUBLE_GAP_PT: f32 = 3.5;

/// 縦長のページ `page` の、縦の字の列を左右から挟む帯の縦の罫線（二重の外の線を含む）。
///
/// 字の左右の [`REACH_EM`] 以内で字の上下の範囲を覆う最も近い縦の線を組みにし、上下の端が
/// そろい、どちらの辺の端にも横の線が接せず（囲みや表の辺）、帯の中を横の線が横切らない
/// （表の列）ものを帯とする。
pub(crate) fn bands(parsed: &ParsedDocument, page: &ParsedPage) -> Vec<AxisRule> {
    let verticals = lines(parsed, page, true);
    let horizontals = lines(parsed, page, false);
    let mut rules: Vec<AxisRule> = Vec::new();
    for text in parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page.page_number && !text.text.trim().is_empty())
    {
        let Some((left, right)) = band_around(text, &verticals) else {
            continue;
        };
        if touched_by_horizontals(&left, &right, &horizontals) {
            continue;
        }
        let band = [left, right]
            .into_iter()
            .chain(outer(&left, -1.0, &verticals))
            .chain(outer(&right, 1.0, &verticals));
        for rule in band {
            if !rules.contains(&rule) {
                rules.push(rule);
            }
        }
    }
    rules.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.from.total_cmp(&b.from)));
    rules
}

/// 字 `text` を左右から挟む、上下の端のそろう最も近い縦の線の組み。
fn band_around(text: &ParsedTextElement, verticals: &[AxisRule]) -> Option<(AxisRule, AxisRule)> {
    let bounds = normalized_bounds(text.bounds);
    let reach = text.font_size.max(1.0) * REACH_EM;
    let covers =
        |rule: &&AxisRule| rule.from <= bounds.y0 + OVERLAP_PT && rule.to >= bounds.y1 - OVERLAP_PT;
    let left = verticals
        .iter()
        .filter(covers)
        .filter(|rule| rule.at <= bounds.x0 + OVERLAP_PT && rule.at >= bounds.x0 - reach)
        .max_by(|a, b| a.at.total_cmp(&b.at))?;
    let right = verticals
        .iter()
        .filter(covers)
        .filter(|rule| rule.at >= bounds.x1 - OVERLAP_PT && rule.at <= bounds.x1 + reach)
        .min_by(|a, b| a.at.total_cmp(&b.at))?;
    (right.at > left.at && same_ends(left, right)).then_some((*left, *right))
}

/// 2 本の線の両端がそろうか。
fn same_ends(a: &AxisRule, b: &AxisRule) -> bool {
    (a.from - b.from).abs() <= EDGE_ALIGN_PT && (a.to - b.to).abs() <= EDGE_ALIGN_PT
}

/// 帯の中を横の線が横切るか（表の列）、帯の辺の端に横の線が接するか（両端を閉じた囲みや、
/// 並んだ表の辺）。
fn touched_by_horizontals(left: &AxisRule, right: &AxisRule, horizontals: &[AxisRule]) -> bool {
    let crosses = |rule: &AxisRule| {
        rule.from <= left.at + EDGE_ALIGN_PT
            && rule.to >= right.at - EDGE_ALIGN_PT
            && rule.at >= left.from - EDGE_ALIGN_PT
            && rule.at <= left.to + EDGE_ALIGN_PT
    };
    let meets_end = |rule: &AxisRule, side: &AxisRule| {
        rule.from - EDGE_ALIGN_PT <= side.at
            && side.at <= rule.to + EDGE_ALIGN_PT
            && [side.from, side.to]
                .iter()
                .any(|end| (rule.at - end).abs() <= EDGE_ALIGN_PT)
    };
    horizontals
        .iter()
        .any(|rule| crosses(rule) || meets_end(rule, left) || meets_end(rule, right))
}

/// 帯の辺 `inner` の外側（`outward` が負なら左）に添えた、端のそろう二重の外の線。
fn outer(inner: &AxisRule, outward: f32, verticals: &[AxisRule]) -> Option<AxisRule> {
    verticals
        .iter()
        .filter(|rule| {
            same_ends(rule, inner)
                && (rule.at - inner.at) * outward > 0.1
                && (rule.at - inner.at).abs() <= DOUBLE_GAP_PT
        })
        .min_by(|a, b| (a.at - inner.at).abs().total_cmp(&(b.at - inner.at).abs()))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ParsedBounds, ParsedGraphicElement};
    use jade_pdf2docx_parser::{PdfVersion, QualityReport};

    /// 縦の字と罫線だけの A4 縦 1 ページの解析結果。
    fn document(
        text_elements: Vec<ParsedTextElement>,
        graphics: Vec<ParsedGraphicElement>,
    ) -> ParsedDocument {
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

    /// 表示の座標の細い実線。
    fn line(x0: f32, y0: f32, x1: f32, y1: f32, stroke_width: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width,
            dashed: false,
        }
    }

    /// x0〜x1・y0〜y1 の 1 字。
    fn glyph(value: &str, x0: f32, x1: f32, y0: f32, y1: f32, font_size: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
            page: 0,
            text: value.into(),
            font_name: None,
            font_size,
            fill_color: None,
            baseline_y: None,
            bounds: ParsedBounds { x0, y0, x1, y1 },
        }
    }

    /// 帯の罫線の x。
    fn positions(parsed: &ParsedDocument) -> Vec<f32> {
        bands(parsed, &parsed.pages[0])
            .iter()
            .map(|rule| rule.at)
            .collect()
    }

    /// 正誤表の「正　誤」の欄は、左右の 2 本の縦の罫線を帯にする（官報 0075）。
    #[test]
    fn errata_header_column_is_a_band() {
        let parsed = document(
            vec![
                glyph("正", 136.0, 144.4, 193.8, 201.2, 9.0),
                glyph("誤", 136.0, 144.6, 157.5, 165.5, 9.0),
                // 帯の外の本文。
                glyph("訂", 116.0, 123.8, 134.4, 141.7, 8.0),
            ],
            vec![
                line(132.0, 53.0, 132.0, 229.0, 0.36),
                line(149.0, 53.0, 149.0, 229.0, 0.36),
            ],
        );
        assert_eq!(positions(&parsed), vec![132.0, 149.0]);
    }

    /// 目次の囲みは、二重の線の外の太線を帯に含め、字の無い所の網掛けの短い線は出さない
    /// （官報 0076）。
    #[test]
    fn table_of_contents_band_keeps_double_lines_without_hatching() {
        let mut graphics = vec![
            line(419.2, 631.0, 419.2, 751.0, 1.08),
            line(421.5, 631.0, 421.5, 751.0, 0.36),
            line(437.5, 631.0, 437.5, 751.0, 0.36),
            line(439.8, 631.0, 439.8, 751.0, 1.08),
        ];
        for x in [423.5, 435.5] {
            for (y0, y1) in [(631.0, 656.0), (670.0, 712.0), (726.0, 751.0)] {
                graphics.push(line(x, y0, x, y1, 0.36));
            }
        }
        let parsed = document(
            vec![
                glyph("目", 422.5, 433.5, 712.9, 724.6, 14.0),
                glyph("次", 422.5, 435.8, 656.7, 669.4, 14.0),
            ],
            graphics,
        );
        assert_eq!(positions(&parsed), vec![419.2, 421.5, 437.5, 439.8]);
    }

    /// 両端を横の線で閉じた囲み（表になる）と、横の線が横切る表の列は帯にしない。
    #[test]
    fn closed_boxes_and_table_columns_are_not_bands() {
        let text = || vec![glyph("正", 136.0, 144.4, 193.8, 201.2, 9.0)];
        let sides = || {
            vec![
                line(132.0, 53.0, 132.0, 229.0, 0.36),
                line(149.0, 53.0, 149.0, 229.0, 0.36),
            ]
        };
        let mut closed = sides();
        closed.push(line(132.0, 229.0, 149.0, 229.0, 0.36));
        assert!(positions(&document(text(), closed)).is_empty());
        let mut crossed = sides();
        crossed.push(line(100.0, 120.0, 200.0, 120.0, 0.36));
        assert!(positions(&document(text(), crossed)).is_empty());
    }

    /// 並んだ同じ高さの 2 つの表の間の字の列（官報 0170 の「二十七　春ブロッコリー」）は、左右の
    /// 表の辺に挟まれるが、辺の端に表の上下の辺が接するので帯にしない。
    #[test]
    fn column_between_two_tables_is_not_a_band() {
        let parsed = document(
            vec![glyph("春", 136.0, 144.4, 193.8, 201.2, 9.0)],
            vec![
                line(132.0, 53.0, 132.0, 229.0, 0.36),
                line(149.0, 53.0, 149.0, 229.0, 0.36),
                // 左の表の上下の辺。
                line(60.0, 229.0, 132.0, 229.0, 0.36),
                line(60.0, 53.0, 132.0, 53.0, 0.36),
                // 右の表の上の辺。
                line(149.0, 229.0, 220.0, 229.0, 0.36),
            ],
        );
        assert!(positions(&parsed).is_empty());
    }

    /// 長さの違う左右の線は帯にしない。
    #[test]
    fn sides_of_different_lengths_are_not_a_band() {
        let parsed = document(
            vec![glyph("正", 136.0, 144.4, 193.8, 201.2, 9.0)],
            vec![
                line(132.0, 53.0, 132.0, 229.0, 0.36),
                line(149.0, 120.0, 149.0, 229.0, 0.36),
            ],
        );
        assert!(positions(&parsed).is_empty());
    }
}
