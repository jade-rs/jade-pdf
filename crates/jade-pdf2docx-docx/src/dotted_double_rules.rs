//! 罫線用フォントの点付きの二重線の字（MFHSLine の U+E0A8）を並べて引いた、段の境の罫線を描く。
//!
//! 官報の 1 ページ目は、目次の段と本文の段の境に、細い二重線の上下の外側へ半円の点を互い違いに添えた
//! 飾りの罫線を引く（官報 0076）。罫線は字で組んであり、罫線用フォントの字は本文から除くので、
//! 線も点も残らなかった。ページの縁の罫線（[`crate::page_frame_rules`]）と同じく用紙に固定して描く。

use crate::{ParsedBounds, ParsedDocument, normalized_bounds, parsed_page_display_size_points};
use jade_pdf2docx_parser::{SourceChartCommand, SourceChartPath, SourceChartStroke};
use std::collections::BTreeMap;

/// 罫線用フォントの名前。私用領域の字の意味はフォントごとに違う。
const RULE_FONT: &str = "MFHSLine";
/// 点付きの二重線の字。
const DOTTED_DOUBLE: char = '\u{E0A8}';
/// 段の境の罫線とみなす長さの下限（ページの幅との比）。
const MIN_SPAN_RATIO: f32 = 0.8;
/// 罫線の中央から二重線の片方までの距離（字の大きさ比。8pt の字で 0.9pt）。
const LINE_OFFSET_EM: f32 = 0.1125;
/// 二重線の太さ（pt）。
const LINE_WIDTH_PT: f32 = 0.25;
/// 円弧を三次曲線で近似する、制御点の距離と半径の比。
const ARC: f32 = 0.552_284_8;

/// ページごとの点付きの二重線。
pub(crate) type DottedRules = BTreeMap<usize, Vec<DottedRule>>;

/// 1 本の点付きの二重線（表示の座標、pt、y は上向き）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DottedRule {
    /// 字の並びの範囲。
    bounds: ParsedBounds,
    /// 字の大きさ。点は字の大きさごとに、上は字の中央、下は字の境に付く。
    em: f32,
}

/// 縦長のページの幅の大半を横切る点付きの二重線を選ぶ。罫線用の字を本文から除く前に呼ぶ。
pub(crate) fn find(parsed: &ParsedDocument) -> DottedRules {
    let mut found = DottedRules::new();
    for page in &parsed.pages {
        let (width, height) = parsed_page_display_size_points(page);
        if width > height {
            continue;
        }
        let rules = parsed
            .text_elements
            .iter()
            .filter(|text| {
                text.page == page.page_number
                    && text
                        .font_name
                        .as_deref()
                        .is_some_and(|font| font.contains(RULE_FONT))
                    && !text.text.trim().is_empty()
                    && text.text.trim().chars().all(|ch| ch == DOTTED_DOUBLE)
                    && text.font_size > 0.0
            })
            .map(|text| DottedRule {
                bounds: normalized_bounds(text.bounds),
                em: text.font_size,
            })
            .filter(|rule| rule.bounds.x1 - rule.bounds.x0 >= MIN_SPAN_RATIO * width)
            .collect::<Vec<_>>();
        if !rules.is_empty() {
            found.insert(page.page_number, rules);
        }
    }
    found
}

impl DottedRule {
    /// 二重線と点の図形。
    pub(crate) fn paths(&self, page: usize) -> [SourceChartPath; 2] {
        let ParsedBounds { x0, x1, y0, y1 } = self.bounds;
        let middle = f32::midpoint(y0, y1);
        let offset = LINE_OFFSET_EM * self.em;
        let lines = [middle + offset, middle - offset]
            .into_iter()
            .flat_map(|y| {
                [
                    SourceChartCommand::Move([x0, y]),
                    SourceChartCommand::Line([x1, y]),
                ]
            })
            .collect();
        let count = ((x1 - x0) / self.em).round().max(1.0) as usize;
        let mut dots = Vec::new();
        for index in 0..count {
            let start = x0 + index as f32 * self.em;
            let radius = (y1 - middle - offset).max(0.0);
            half_disc(&mut dots, start + 0.5 * self.em, middle + offset, radius);
            if index > 0 {
                half_disc(&mut dots, start, middle - offset, -radius);
            }
        }
        [
            SourceChartPath {
                page,
                bounds: ParsedBounds {
                    y0: middle - offset,
                    y1: middle + offset,
                    ..self.bounds
                },
                commands: lines,
                fill: None,
                stroke: Some(SourceChartStroke {
                    color: [0, 0, 0],
                    width: LINE_WIDTH_PT,
                    cap: 0,
                    join: 0,
                    miter: 10.0,
                }),
            },
            SourceChartPath {
                page,
                bounds: self.bounds,
                commands: dots,
                fill: Some([0, 0, 0]),
                stroke: None,
            },
        ]
    }
}

/// 中心 `(x, y)` を通る横の線の、`radius` が正なら上、負なら下の半円を加える。
fn half_disc(commands: &mut Vec<SourceChartCommand>, x: f32, y: f32, radius: f32) {
    let r = radius.abs();
    commands.extend([
        SourceChartCommand::Move([x - r, y]),
        SourceChartCommand::Cubic([
            [x - r, y + ARC * radius],
            [x - ARC * r, y + radius],
            [x, y + radius],
        ]),
        SourceChartCommand::Cubic([
            [x + ARC * r, y + radius],
            [x + r, y + ARC * radius],
            [x + r, y],
        ]),
        SourceChartCommand::Close,
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 点付きの二重線の字だけの、ページの幅を横切る並びを、二重線と互い違いの半円で描く。
    #[test]
    fn a_page_wide_run_of_dotted_double_glyphs_is_drawn() {
        let wide = "\u{E0A8}".repeat(63);
        let mut parsed = crate::vertical_pages::tests::document(vec![
            crate::vertical_pages::tests::text(&wide, 46.0, 414.6, 550.0, 419.2),
            crate::vertical_pages::tests::text("\u{E0A8}\u{E0A8}", 46.0, 100.0, 62.0, 104.6),
            crate::vertical_pages::tests::text(&"字".repeat(63), 46.0, 200.0, 550.0, 208.0),
            crate::vertical_pages::tests::text(&wide, 46.0, 300.0, 550.0, 308.0),
        ]);
        // 私用領域の字の意味はフォントごとに違うので、記号フォントの同じ字の並びは罫線ではない。
        for (index, text) in parsed.text_elements.iter_mut().enumerate() {
            let font = if index == 3 { "Symbols" } else { "MFHSLine-W3" };
            text.font_name = Some(font.into());
        }
        (parsed.pages[0].width, parsed.pages[0].height) = (595.0, 842.0);
        let found = find(&parsed);
        assert_eq!(found[&0].len(), 1);
        let [lines, dots] = found[&0][0].paths(0);
        assert_eq!(lines.commands.len(), 4);
        assert!((lines.bounds.y1 - lines.bounds.y0 - 1.8).abs() < 0.01);
        let discs = dots
            .commands
            .iter()
            .filter(|command| matches!(command, SourceChartCommand::Close))
            .count();
        assert_eq!(discs, 63 + 62);
        assert_eq!(dots.bounds, found[&0][0].bounds);
    }
}
