//! 罫線用フォントの波線の字（MFHSLine の U+F5A9B）を並べた網掛けを描く。
//!
//! 「本号で公布された法令のあらまし」の見出し（官報 0029・0650 など）は、字の並ぶ向きの波線を
//! 3pt おきに並べ、見出しの字の所だけを空けた網掛けの上に組む。波線の字は本文から除くので、
//! 網掛けが残らなかった。ページの縁の罫線（[`crate::page_frame_rules`]）と同じく用紙に固定して描く。

use crate::dotted_double_rules::is_rule_font;
use crate::{ParsedBounds, ParsedDocument, normalized_bounds, parsed_page_display_size_points};
use jade_pdf2docx_parser::{SourceChartCommand, SourceChartPath, SourceChartStroke};
use std::collections::BTreeMap;

/// 波線の字。1 字に波が [`WAVES_PER_EM`] 個ある。
const WAVE: char = '\u{F5A9B}';
/// 1 字の波の数。
const WAVES_PER_EM: f32 = 2.0;
/// 字の枠の左（回したページでは下）の辺から波の中心までの距離（字の大きさ比）。
const CENTER_EM: f32 = 0.853;
/// 波の振幅（中心から山まで、字の大きさ比）。
const AMPLITUDE_EM: f32 = 0.0845;
/// 波線の太さ（字の大きさ比）。
const WIDTH_EM: f32 = 0.11;
/// 正弦波の半周期を三次曲線で近似する、制御点の距離と半周期の比。
const SINE: f32 = 0.3642;

/// ページごとの波線の網掛け。1 ページの波線を 1 つの図形の輪郭にまとめる。
pub(crate) type WavyHatching = BTreeMap<usize, SourceChartPath>;

/// 波線の字だけの文字片を集めて描く。罫線用の字を本文から除く前に呼ぶ。
///
/// 縦長のページでは字が下へ、横に回したページでは右へ並ぶ。
pub(crate) fn find(parsed: &ParsedDocument) -> WavyHatching {
    let landscape = parsed
        .pages
        .iter()
        .map(|page| {
            let (width, height) = parsed_page_display_size_points(page);
            (page.page_number, width > height)
        })
        .collect::<BTreeMap<_, _>>();
    let mut found = WavyHatching::new();
    for text in &parsed.text_elements {
        let glyphs = text.text.trim();
        let Some(&landscape) = landscape.get(&text.page) else {
            continue;
        };
        if glyphs.is_empty()
            || !glyphs.chars().all(|ch| ch == WAVE)
            || !is_rule_font(text)
            || text.font_size <= 0.0
        {
            continue;
        }
        let em = text.font_size;
        let b = normalized_bounds(text.bounds);
        let (cross, start, length) = if landscape {
            (b.y0, b.x0, b.x1 - b.x0)
        } else {
            (b.x0, b.y1, b.y1 - b.y0)
        };
        let center = cross + CENTER_EM * em;
        // 字の並ぶ向きの距離 `along` と、中心からの振れ `swing` の点。
        let point = |along: f32, swing: f32| {
            if landscape {
                [start + along, center + swing]
            } else {
                [center + swing, start - along]
            }
        };
        let path = found.entry(text.page).or_insert_with(|| SourceChartPath {
            page: text.page,
            bounds: ParsedBounds {
                x0: f32::MAX,
                y0: f32::MAX,
                x1: f32::MIN,
                y1: f32::MIN,
            },
            commands: Vec::new(),
            fill: None,
            stroke: Some(SourceChartStroke {
                color: [0, 0, 0],
                width: WIDTH_EM * em,
                cap: 0,
                join: 0,
                miter: 10.0,
            }),
        });
        // 波は振れの小さい側の山から始まり、半周期ごとに反対の山へ移る。
        let half = 0.5 * em / WAVES_PER_EM;
        // 字の大きさがごく小さい PDF で曲線が際限なく増えないよう、字の数の分までにする。
        let most = 2.0 * WAVES_PER_EM * glyphs.chars().count() as f32;
        let count = (length / half).round().clamp(1.0, most) as usize;
        let mut swing = -AMPLITUDE_EM * em;
        path.commands
            .push(SourceChartCommand::Move(point(0.0, swing)));
        for index in 0..count {
            let from = index as f32 * half;
            path.commands.push(SourceChartCommand::Cubic([
                point(from + SINE * half, swing),
                point(from + (1.0 - SINE) * half, -swing),
                point(from + half, -swing),
            ]));
            swing = -swing;
        }
        for [x, y] in [
            point(0.0, -swing.abs()),
            point(count as f32 * half, swing.abs()),
        ] {
            path.bounds.x0 = path.bounds.x0.min(x);
            path.bounds.x1 = path.bounds.x1.max(x);
            path.bounds.y0 = path.bounds.y0.min(y);
            path.bounds.y1 = path.bounds.y1.max(y);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vertical_pages::tests::{document, text};

    /// 8pt の波線の字 `count` 個の文字片と、同じ字の記号フォントの文字片のあるページ。
    fn page(bounds: ParsedBounds, count: usize, width: f32, height: f32) -> ParsedDocument {
        let wave = WAVE.to_string().repeat(count);
        let ParsedBounds { x0, y0, x1, y1 } = bounds;
        let mut parsed = document(vec![
            text(&wave, x0, y0, x1, y1),
            text(&wave, 20.0, 20.0, 28.0, 36.0),
            text("字", 40.0, 40.0, 48.0, 48.0),
        ]);
        for (glyph, font) in
            parsed
                .text_elements
                .iter_mut()
                .zip(["MFHSLine-W3", "Symbols", "MFHSLine-W3"])
        {
            glyph.font_size = 8.0;
            glyph.font_name = Some(font.into());
        }
        (parsed.pages[0].width, parsed.pages[0].height) = (width, height);
        parsed
    }

    /// 図形の始点・終点と、曲線の数。
    fn ends(path: &SourceChartPath) -> ([f32; 2], [f32; 2], usize) {
        let SourceChartCommand::Move(first) = path.commands[0] else {
            panic!("始点が無い");
        };
        let Some(SourceChartCommand::Cubic([_, _, last])) = path.commands.last() else {
            panic!("曲線で終わらない");
        };
        (first, *last, path.commands.len() - 1)
    }

    /// 官報 0650 の実測。縦長のページの波線は x 535.65〜537.0 を振れ、周期 4pt で下へ続く。
    /// 記号フォントの同じ字は描かない。
    #[test]
    fn wave_glyphs_run_down_an_upright_page() {
        let cell = ParsedBounds {
            x0: 529.5,
            y0: 209.0,
            x1: 537.5,
            y1: 225.0,
        };
        let found = find(&page(cell, 2, 595.0, 842.0));
        let (first, last, curves) = ends(&found[&0]);
        assert_eq!(curves, 8);
        assert!((first[0] - 535.65).abs() < 0.05 && first[1] == 225.0);
        assert!((last[0] - 535.65).abs() < 0.05 && last[1] == 209.0);
        let b = found[&0].bounds;
        assert!((b.x0 - 535.65).abs() < 0.05 && (b.x1 - 537.0).abs() < 0.05);
        assert_eq!((b.y0, b.y1), (209.0, 225.0));
    }

    /// 官報 0029 の形。横に回したページの波線は右へ続く。
    #[test]
    fn wave_glyphs_run_right_on_a_landscape_page() {
        let cell = ParsedBounds {
            x0: 65.0,
            y0: 529.5,
            x1: 81.0,
            y1: 537.5,
        };
        let found = find(&page(cell, 2, 842.0, 595.0));
        let (first, last, curves) = ends(&found[&0]);
        assert_eq!(curves, 8);
        assert!(first[0] == 65.0 && (first[1] - 535.65).abs() < 0.05);
        assert!(last[0] == 81.0 && (last[1] - 535.65).abs() < 0.05);
    }

    /// 字の大きさが枠に比べてごく小さい壊れた PDF でも、曲線の数は字の数で決まる。
    #[test]
    fn a_tiny_font_size_does_not_multiply_the_curves() {
        let cell = ParsedBounds {
            x0: 529.5,
            y0: 209.0,
            x1: 537.5,
            y1: 225.0,
        };
        let mut parsed = page(cell, 2, 595.0, 842.0);
        parsed.text_elements[0].font_size = 0.01;
        assert_eq!(ends(&find(&parsed)[&0]).2, 8);
    }
}
