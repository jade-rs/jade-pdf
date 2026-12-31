//! 罫線用フォントの点付きの二重線の字（MFHSLine の U+E0A8）を並べて引いた、段の境の罫線を描く。
//!
//! 官報の 1 ページ目は、目次の段と本文の段の境に、細い二重線の上下の外側へ半円の点を互い違いに添えた
//! 飾りの罫線を引く（官報 0076）。罫線は字で組んであり、罫線用フォントの字は本文から除くので、
//! 線も点も残らなかった。ページの縁の罫線（[`crate::page_frame_rules`]）と同じく用紙に固定して描く。
//!
//! 「本号で公布された法令のあらまし」などの囲み（官報 0219・0650）は、同じ二重線を縦の辺の字・角の字と
//! 組み合わせた枠なので、四つの辺をそれぞれ 1 本の罫線として描く。

use crate::{
    ParsedBounds, ParsedDocument, ParsedTextElement, normalized_bounds,
    parsed_page_display_size_points,
};
use jade_pdf2docx_parser::{SourceChartCommand, SourceChartPath, SourceChartStroke};
use std::collections::BTreeMap;

/// 罫線用フォントの名前。私用領域の字の意味はフォントごとに違う。
const RULE_FONT: &str = "MFHSLine";
/// 点付きの二重線の字。
const DOTTED_DOUBLE: char = '\u{E0A8}';
/// 横組みの枠の字の範囲（角・横の辺）と、縦組みの枠の字の範囲（角・縦の辺）。
const FRAME_CHARS: [std::ops::RangeInclusive<char>; 2] =
    ['\u{E0A4}'..='\u{E0A9}', '\u{F5AC0}'..='\u{F5AC7}'];
/// 枠とみなす、縦横の長さの下限（字の大きさ比）。
const MIN_FRAME_EM: f32 = 3.0;
/// 枠の辺が字で埋まっているとみなす、字の占める長さの下限（辺の長さとの比）。
const MIN_SIDE_COVER: f32 = 0.9;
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
    /// 枠の縦の辺か。
    vertical: bool,
    /// 縦長のページの枠の上の辺か（段の区切りになる）。
    top: bool,
}

/// 縦長のページの幅の大半を横切る点付きの二重線と、点付きの二重線の枠を選ぶ。罫線用の字を本文から
/// 除く前に呼ぶ。
pub(crate) fn find(parsed: &ParsedDocument) -> DottedRules {
    let mut found = DottedRules::new();
    for page in &parsed.pages {
        let (width, height) = parsed_page_display_size_points(page);
        let landscape = width > height;
        let rules = parsed
            .text_elements
            .iter()
            .filter(|text| {
                !landscape
                    && text.page == page.page_number
                    && is_rule_font(text)
                    && !text.text.trim().is_empty()
                    && text.text.trim().chars().all(|ch| ch == DOTTED_DOUBLE)
                    && text.font_size > 0.0
            })
            .map(|text| DottedRule {
                bounds: normalized_bounds(text.bounds),
                em: text.font_size,
                vertical: false,
                top: false,
            })
            .filter(|rule| rule.bounds.x1 - rule.bounds.x0 >= MIN_SPAN_RATIO * width)
            .chain(frame_sides(parsed, page.page_number, landscape))
            .collect::<Vec<_>>();
        if !rules.is_empty() {
            found.insert(page.page_number, rules);
        }
    }
    found
}

/// 罫線用フォントで組んだ文字片か。
pub(crate) fn is_rule_font(text: &ParsedTextElement) -> bool {
    text.font_name
        .as_deref()
        .is_some_and(|font| font.contains(RULE_FONT))
}

/// ページ `page` の枠の字で囲んだ一つの枠の、四つの辺。辺の途切れた枠と、枠の字の無いページは空。
fn frame_sides(parsed: &ParsedDocument, page: usize, landscape: bool) -> Vec<DottedRule> {
    let glyphs = parsed
        .text_elements
        .iter()
        .filter(|text| {
            let glyphs = text.text.trim();
            text.page == page
                && is_rule_font(text)
                && text.font_size > 0.0
                && !glyphs.is_empty()
                && glyphs
                    .chars()
                    .all(|ch| FRAME_CHARS.iter().any(|range| range.contains(&ch)))
        })
        .collect::<Vec<_>>();
    let Some(em) = glyphs.first().map(|text| text.font_size) else {
        return Vec::new();
    };
    let boxes = glyphs
        .iter()
        .map(|text| normalized_bounds(text.bounds))
        .collect::<Vec<_>>();
    let least = |edge: fn(&ParsedBounds) -> f32| boxes.iter().map(edge).fold(f32::MAX, f32::min);
    let most = |edge: fn(&ParsedBounds) -> f32| boxes.iter().map(edge).fold(f32::MIN, f32::max);
    // 辺の中央。字の枠は点の無い側の空きを除いてあるので、縦長のページの右の辺は左端から、
    // 横に回したページの右の辺（官報 0029）は右端から半字で求める。
    let half = 0.5 * em;
    let right = if landscape {
        most(|b| b.x1) - half
    } else {
        most(|b| b.x0) + half
    };
    let left = least(|b| b.x0) + half;
    let (bottom, top) = (least(|b| b.y0) + half, most(|b| b.y1) - half);
    if right - left < MIN_FRAME_EM * em || top - bottom < MIN_FRAME_EM * em {
        return Vec::new();
    }
    let side = |vertical: bool, at: f32, is_top: bool| {
        let (from, to) = if vertical {
            (bottom, top)
        } else {
            (left, right)
        };
        let covered = boxes
            .iter()
            .filter(|b| {
                let (low, high) = if vertical { (b.x0, b.x1) } else { (b.y0, b.y1) };
                low <= at && at <= high
            })
            .map(|b| {
                let (low, high) = if vertical { (b.y0, b.y1) } else { (b.x0, b.x1) };
                (high.min(to) - low.max(from)).max(0.0)
            })
            .sum::<f32>();
        // 点の半径は字の大きさの 0.17 倍（8pt の字で、線から外へ 1.4pt）。
        let reach = (LINE_OFFSET_EM + 0.17) * em;
        (covered >= MIN_SIDE_COVER * (to - from)).then_some(DottedRule {
            bounds: if vertical {
                ParsedBounds {
                    x0: at - reach,
                    x1: at + reach,
                    y0: from,
                    y1: to,
                }
            } else {
                ParsedBounds {
                    x0: from,
                    x1: to,
                    y0: at - reach,
                    y1: at + reach,
                }
            },
            em,
            vertical,
            top: is_top,
        })
    };
    [
        side(true, left, false),
        side(true, right, false),
        side(false, bottom, false),
        side(false, top, !landscape),
    ]
    .into_iter()
    .collect::<Option<Vec<_>>>()
    .unwrap_or_default()
}

impl DottedRule {
    /// 縦長のページの枠の上の辺の範囲。ほかの罫線は `None`。
    pub(crate) fn frame_top(&self) -> Option<ParsedBounds> {
        self.top.then_some(self.bounds)
    }

    /// 二重線と点の図形。
    pub(crate) fn paths(&self, page: usize) -> [SourceChartPath; 2] {
        if !self.vertical {
            return self.horizontal_paths(page);
        }
        // 縦の辺は、縦横を入れ替えた横の罫線を描いてから戻す。
        let swap = |b: ParsedBounds| ParsedBounds {
            x0: b.y0,
            x1: b.y1,
            y0: b.x0,
            y1: b.x1,
        };
        let across = Self {
            bounds: swap(self.bounds),
            ..*self
        };
        across.horizontal_paths(page).map(|mut path| {
            path.bounds = swap(path.bounds);
            for command in &mut path.commands {
                match command {
                    SourceChartCommand::Move(point) | SourceChartCommand::Line(point) => {
                        point.reverse();
                    }
                    SourceChartCommand::Cubic(points) => {
                        points.iter_mut().for_each(|point| point.reverse());
                    }
                    SourceChartCommand::Close => {}
                }
            }
            path
        })
    }

    /// 横の二重線と点の図形。
    fn horizontal_paths(&self, page: usize) -> [SourceChartPath; 2] {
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

    /// 官報 0219・0650 の形。角・横の辺・縦の辺の字で囲んだ枠は四つの辺を描き、一つの辺が途切れた
    /// 並びは枠にしない。
    #[test]
    fn a_frame_of_dotted_glyphs_is_drawn_on_its_four_sides() {
        use crate::vertical_pages::tests::{document, text};
        let mut glyphs = Vec::new();
        for index in 0..10 {
            let x = 46.0 + 8.0 * index as f32;
            for y in [53.0, 213.0] {
                glyphs.push(text("\u{E0A8}", x, y, x + 8.0, y + 8.0));
            }
        }
        for (x, end) in [(46.0, 52.4), (118.0, 124.1)] {
            glyphs.push(text(&"\u{F5AC7}".repeat(21), x, 53.0, end, 221.0));
        }
        let mut parsed = document(glyphs);
        (parsed.pages[0].width, parsed.pages[0].height) = (595.0, 842.0);
        for glyph in &mut parsed.text_elements {
            glyph.font_size = 8.0;
            glyph.font_name = Some("Symbols".into());
        }
        // 記号フォントの同じ字の枠は、罫線の枠ではない。
        assert!(find(&parsed).is_empty());
        for glyph in &mut parsed.text_elements {
            glyph.font_name = Some("MFHSLine-W3".into());
        }
        let sides = &find(&parsed)[&0];
        assert_eq!(sides.iter().filter(|side| side.vertical).count(), 2);
        assert_eq!(sides.len(), 4);
        let top = sides.iter().find_map(DottedRule::frame_top).unwrap();
        assert!((f32::midpoint(top.y0, top.y1) - 217.0).abs() < 0.01);
        let left = &sides[0];
        let [lines, _] = left.paths(0);
        assert!((f32::midpoint(lines.bounds.x0, lines.bounds.x1) - 50.0).abs() < 0.01);
        assert_eq!((lines.bounds.y0, lines.bounds.y1), (57.0, 217.0));
        assert!(
            matches!(lines.commands[0], SourceChartCommand::Move([x, 57.0]) if (x - 50.9).abs() < 0.01)
        );
        parsed.text_elements.pop();
        assert!(find(&parsed).is_empty());
    }

    /// 官報 0029 の形。横に回したページの枠も四つの辺を描く。右の辺の字の枠は左の空きの分だけ狭い。
    #[test]
    fn a_frame_on_a_landscape_page_is_drawn() {
        use crate::vertical_pages::tests::{document, text};
        let mut glyphs = Vec::new();
        for index in 0..20 {
            let y = 46.0 + 8.0 * index as f32;
            glyphs.push(text("\u{E0A8}", 54.0, y, 61.0, y + 8.0));
            glyphs.push(text("\u{E0A9}", 390.1, y, 397.0, y + 8.0));
        }
        for (y, end) in [(46.0, 54.0), (198.0, 206.0)] {
            glyphs.push(text(&"\u{F5AC6}".repeat(42), 60.8, y, 390.0, end));
        }
        let mut parsed = document(glyphs);
        (parsed.pages[0].width, parsed.pages[0].height) = (842.0, 595.0);
        for glyph in &mut parsed.text_elements {
            glyph.font_size = 8.0;
            glyph.font_name = Some("MFHSLine-W3".into());
        }
        let sides = &find(&parsed)[&0];
        let middles: Vec<f32> = sides
            .iter()
            .map(|side| {
                let b = side.bounds;
                if side.vertical {
                    f32::midpoint(b.x0, b.x1)
                } else {
                    f32::midpoint(b.y0, b.y1)
                }
            })
            .collect();
        for (middle, expected) in middles.iter().zip([58.0, 393.0, 50.0, 202.0]) {
            assert!((middle - expected).abs() < 0.01, "{middles:?}");
        }
        assert_eq!(middles.len(), 4);
        // 横に回したページの枠の上の辺は、段の区切りではない。
        assert!(sides.iter().all(|side| side.frame_top().is_none()));
    }
}
