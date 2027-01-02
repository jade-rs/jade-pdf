//! 字の部品（端・腹・線）をつないで引き伸ばした波括弧を、用紙の原本の位置に線で描く。
//!
//! 官報の横長の表は、月の見出しの下（官報 0809）と、一つの項目に続く行の左（1123）に、行や列を束ねる
//! 波括弧を DynaFont の部品の字で組む。部品は字ではないので本文から除いており、括弧が残らなかった。

use crate::raw_cid_glyphs::raw_cid;
use crate::{
    ParsedBounds, ParsedDocument, ParsedTextElement, normalized_bounds,
    parsed_page_display_size_points,
};
use jade_pdf2docx_parser::{SourceChartCommand, SourceChartPath, SourceChartStroke};
use std::collections::BTreeMap;

/// 部品の字の意味を確かめたフォント（名前の一部）。私用領域の字の意味はフォントごとに違う。
const FONT: &str = "DFHS";
/// 括弧の線の太さ（pt）。
const LINE_WIDTH_PT: f32 = 0.4;
/// 部品が同じ括弧の線の上にあるとみなす、線に直交する位置の差（pt）。
const SAME_LINE_PT: f32 = 1.0;
/// 部品が続いているとみなす隙間の上限（字の大きさ比）。
const MAX_GAP_EM: f32 = 0.5;
/// 曲がりの部分の長さ（字の大きさ比）。
const BEND_EM: f32 = 0.3;

/// 波括弧の部品。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// 左か上の端。
    Start,
    /// 線だけの部分。
    Stem,
    /// 腹の突き出た部分。
    Tip,
    /// 右か下の端。
    End,
}

/// 波括弧の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// 列の見出しの下で横に伸び、腹が上へ出る括弧。
    Over,
    /// 行の左で縦に伸び、腹が左へ出る括弧。
    Left,
}

/// 線に沿って並ぶ部品の範囲（下向き・右向きが正）。
#[derive(Clone, Copy, Debug)]
struct Piece {
    /// 部品。
    part: Part,
    /// 向き。
    kind: Kind,
    /// 文字片の範囲。
    bounds: ParsedBounds,
    /// 線に沿った始まりと終わり。
    span: (f32, f32),
    /// 字の大きさ。
    em: f32,
}

/// 1 つの波括弧（表示の座標、pt、y は上向き）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Brace {
    /// 向き。
    kind: Kind,
    /// 線に沿った始まり・腹・終わり（`Left` では y を下向きに負で持つ）。
    along: [f32; 3],
    /// 線に直交する、端・線・腹の位置。
    across: [f32; 3],
    /// 曲がりの部分の長さ。
    bend: f32,
}

/// ページごとの波括弧。
pub(crate) type Braces = BTreeMap<usize, Vec<Brace>>;

/// 横長のページの波括弧を探す。部品の字を本文から除く前に呼ぶ。
///
/// 縦長のページは本文を段に流して組むので、用紙に固定した括弧が行からずれる。
pub(crate) fn find(parsed: &ParsedDocument) -> Braces {
    let mut found = Braces::new();
    for page in &parsed.pages {
        let (width, height) = parsed_page_display_size_points(page);
        if width <= height {
            continue;
        }
        let mut pieces = parsed
            .text_elements
            .iter()
            .filter(|text| text.page == page.page_number)
            .flat_map(pieces)
            .collect::<Vec<_>>();
        let braces = join(&mut pieces);
        if !braces.is_empty() {
            found.insert(page.page_number, braces);
        }
    }
    found
}

/// 字 `ch` が表す部品。
fn part(ch: char) -> Option<(Kind, Part)> {
    Some(match (ch, raw_cid(ch)) {
        ('\u{E7A0}', _) => (Kind::Over, Part::Start),
        ('\u{EB27}' | '\u{EA55}', _) => (Kind::Over, Part::Stem),
        ('\u{EB24}', _) => (Kind::Over, Part::Tip),
        ('\u{E7A1}', _) => (Kind::Over, Part::End),
        (_, Some(0x6300)) => (Kind::Left, Part::Start),
        (_, Some(0x668D | 0x65B3)) => (Kind::Left, Part::Stem),
        (_, Some(0x668A)) => (Kind::Left, Part::Tip),
        (_, Some(0x6301)) => (Kind::Left, Part::End),
        _ => return None,
    })
}

/// 文字片 `text` の部品。部品でない字を含む文字片は空。
fn pieces(text: &ParsedTextElement) -> Vec<Piece> {
    let body = text.text.trim();
    let em = text.font_size;
    if body.is_empty()
        || !(em.is_finite() && em > 0.0)
        || !text
            .font_name
            .as_deref()
            .is_some_and(|font| font.contains(FONT))
    {
        return Vec::new();
    }
    let Some(parts) = body.chars().map(part).collect::<Option<Vec<_>>>() else {
        return Vec::new();
    };
    let bounds = normalized_bounds(text.bounds);
    // 縦の括弧の部品は一字ずつの文字片になる。
    if parts.iter().any(|&(kind, _)| kind == Kind::Left) && parts.len() > 1 {
        return Vec::new();
    }
    let step = (bounds.x1 - bounds.x0) / parts.len() as f32;
    parts
        .into_iter()
        .enumerate()
        .map(|(index, (kind, part))| Piece {
            part,
            kind,
            bounds,
            span: match kind {
                Kind::Over => {
                    let from = bounds.x0 + index as f32 * step;
                    (from, from + step)
                }
                Kind::Left => (-bounds.y1, -bounds.y0),
            },
            em,
        })
        .collect()
}

impl Piece {
    /// 線に直交する位置（`Left` では部品に共通の左端、`Over` では中央）。
    fn line(&self) -> f32 {
        match self.kind {
            Kind::Over => (self.bounds.y0 + self.bounds.y1) / 2.0,
            Kind::Left => self.bounds.x0,
        }
    }
}

/// 部品 `pieces` を、始まりの端から終わりの端まで線に沿ってつなぐ。腹の無い並びは丸括弧なので除く。
fn join(pieces: &mut [Piece]) -> Vec<Brace> {
    pieces.sort_by(|a, b| {
        (a.kind == Kind::Left)
            .cmp(&(b.kind == Kind::Left))
            .then(a.line().total_cmp(&b.line()))
    });
    let mut braces = Vec::new();
    for line in pieces.chunk_by_mut(|a, b| a.kind == b.kind && b.line() - a.line() <= SAME_LINE_PT)
    {
        line.sort_by(|a, b| a.span.0.total_cmp(&b.span.0));
        let mut open: Option<(Piece, Option<f32>)> = None;
        let mut reached = f32::NEG_INFINITY;
        for piece in line.iter() {
            if piece.span.0 - reached > MAX_GAP_EM * piece.em {
                open = None;
            }
            reached = piece.span.1;
            match piece.part {
                Part::Start => open = Some((*piece, None)),
                Part::Stem => {}
                Part::Tip => {
                    if let Some((_, tip)) = &mut open {
                        *tip = Some((piece.span.0 + piece.span.1) / 2.0);
                    }
                }
                Part::End => {
                    if let Some((start, Some(tip))) = open.take() {
                        braces.push(Brace::new(&start, tip, piece));
                    }
                }
            }
        }
    }
    braces
}

impl Brace {
    /// 始まりの部品 `start`、腹の位置 `tip`、終わりの部品 `end` の括弧。
    ///
    /// 字面は、横の括弧では枠の左右から 1/4em 内側に端があり、枠の中央から線が 0.1em 下、端が
    /// 0.27em 下（官報 0809）。縦の括弧では端の部品の右端に端が、線がその 0.22em 左にあり、腹は
    /// さらに 0.14em 左（官報 1123）。
    fn new(start: &Piece, tip: f32, end: &Piece) -> Self {
        let em = start.em;
        let (along, across) = match start.kind {
            Kind::Over => {
                let middle = start.line();
                (
                    [start.span.0 + 0.25 * em, tip, end.span.1 - 0.25 * em],
                    [middle - 0.27 * em, middle - 0.1 * em, middle + 0.04 * em],
                )
            }
            Kind::Left => {
                let edge = start.bounds.x1;
                (
                    [start.span.0, tip, end.span.1],
                    [edge, edge - 0.22 * em, edge - 0.36 * em],
                )
            }
        };
        Self {
            kind: start.kind,
            along,
            across,
            bend: BEND_EM * em,
        }
    }

    /// 括弧の図形。
    pub(crate) fn path(&self, page: usize) -> SourceChartPath {
        let point = |along: f32, across: f32| match self.kind {
            Kind::Over => [along, across],
            Kind::Left => [across, -along],
        };
        let [from, tip, to] = self.along;
        let [end, stem, peak] = self.across;
        // 端と腹が近い小さな括弧では、曲がりを間に収める。
        let bend = self.bend.min((tip - from) / 2.0).min((to - tip) / 2.0);
        let corners = [
            point(from, end),
            point(from, peak),
            point(to, end),
            point(to, peak),
        ];
        let bound = |axis: usize, pick: fn(f32, f32) -> f32| {
            corners[1..]
                .iter()
                .fold(corners[0][axis], |value, corner| pick(value, corner[axis]))
        };
        SourceChartPath {
            page,
            bounds: ParsedBounds {
                x0: bound(0, f32::min),
                y0: bound(1, f32::min),
                x1: bound(0, f32::max),
                y1: bound(1, f32::max),
            },
            commands: vec![
                SourceChartCommand::Move(point(from, end)),
                SourceChartCommand::Cubic([
                    point(from + 0.3 * bend, stem),
                    point(from + 0.6 * bend, stem),
                    point(from + bend, stem),
                ]),
                SourceChartCommand::Line(point(tip - bend, stem)),
                SourceChartCommand::Cubic([
                    point(tip - 0.3 * bend, stem),
                    point(tip - 0.1 * bend, stem),
                    point(tip, peak),
                ]),
                SourceChartCommand::Cubic([
                    point(tip + 0.1 * bend, stem),
                    point(tip + 0.3 * bend, stem),
                    point(tip + bend, stem),
                ]),
                SourceChartCommand::Line(point(to - bend, stem)),
                SourceChartCommand::Cubic([
                    point(to - 0.6 * bend, stem),
                    point(to - 0.3 * bend, stem),
                    point(to, end),
                ]),
            ],
            fill: None,
            stroke: Some(SourceChartStroke {
                color: [0, 0, 0],
                width: LINE_WIDTH_PT,
                cap: 0,
                join: 0,
                miter: 10.0,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jade_pdf2docx_parser::RAW_CID_BASE;

    /// 横長の 1 ページに `texts`（字・x0・y0・x1・y1）を `font` で置いた解析結果の波括弧。
    fn braces(font: &str, texts: &[(&str, f32, f32, f32, f32)]) -> Vec<Brace> {
        let mut parsed = crate::vertical_pages::tests::document(
            texts
                .iter()
                .map(|&(text, x0, y0, x1, y1)| {
                    let mut text = crate::vertical_pages::tests::text(text, x0, y0, x1, y1);
                    text.font_size = 8.0;
                    text.font_name = Some(font.into());
                    text
                })
                .collect(),
        );
        let page = &mut parsed.pages[0];
        (page.width, page.height, page.rotation) = (595.0, 842.0, 270);
        find(&parsed).into_values().flatten().collect()
    }

    /// 官報 0809：「４月」の下の、端・線・腹をつないだ横の括弧を、端が下、腹が上の一つの線にする。
    /// 隣の「５月」の括弧の始まりは、終わりと同じ文字片に入る。
    #[test]
    fn a_brace_over_columns_is_one_line_with_its_tip_up() {
        let stem = "\u{EA55}\u{EB27}\u{EB27}\u{EB24}\u{EB27}\u{EB27}\u{EA55}";
        let texts = [
            ("\u{E7A0}", 207.0, 500.3, 215.0, 508.1),
            (stem, 211.0, 500.3, 311.0, 508.1),
            ("\u{E7A1}\u{E7A0}", 307.0, 500.3, 323.0, 508.1),
        ];
        let found = braces("DFHSMinchoRPro6N-W3", &texts);
        assert_eq!(found.len(), 1);
        let path = found[0].path(0);
        assert_eq!((path.bounds.x0, path.bounds.x1), (209.0, 313.0));
        assert_eq!(found[0].along[1], 261.0);
        let [end, line, tip] = found[0].across;
        assert!(end < line && line < tip, "{:?}", found[0]);
        // 部品の字の意味はフォントごとに違う。
        assert!(braces("MFRoman", &texts).is_empty());
    }

    /// 官報 1123：「10　種　地」の右の、二行を束ねる縦の括弧を、腹が左の線にする。腹の無い並びは
    /// 丸括弧なので描かない。
    #[test]
    fn a_brace_left_of_rows_has_its_tip_to_the_left() {
        let raw = |cid: u32| char::from_u32(RAW_CID_BASE + cid).unwrap().to_string();
        let (top, tip, bottom) = (raw(0x6300), raw(0x668A), raw(0x6301));
        let texts = [
            (top.as_str(), 272.4, 403.8, 280.9, 408.7),
            (tip.as_str(), 272.4, 396.7, 279.3, 404.8),
            (bottom.as_str(), 272.4, 391.8, 280.9, 396.7),
        ];
        let found = braces("DFHSMinchoRPro6N-W3", &texts);
        assert_eq!(found.len(), 1);
        let bounds = found[0].path(0).bounds;
        assert_eq!((bounds.y0, bounds.y1), (391.8, 408.7));
        assert_eq!(bounds.x1, 280.9);
        assert!((277.5..278.5).contains(&bounds.x0), "{bounds:?}");
        assert!(braces("DFHSMinchoRPro6N-W3", &[texts[0], texts[2]]).is_empty());
    }
}
