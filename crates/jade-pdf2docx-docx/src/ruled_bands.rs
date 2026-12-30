//! 縦の辺の無い罫線の帯（見出しの帯・表の行）を見つけ、段落の上下の罫線として写す。
//!
//! 字の下線は字の下に 1 本だけ引く。見出しの帯（官報 0181 の「官庁報告」）や縦の罫線を
//! 引かない表の行（官報 0075 の正誤表の「正　誤」）は、同じ幅の 2 本の線で 1 行の字を上下から
//! 挟む。下の線は帯の辺で、字の下線ではない。分数の中の分数は上下の線の幅が違う
//! （外の分数の線と内の分数の線）ので帯にしない。左右の辺のある 1 行の囲みは `joined_rules` が
//! 囲んだ語の下線として残す（官報 1179）ので、ここでも帯にしない。
//!
//! 帯は字を収めた段落の上下の罫線（`w:pBdr` の top・bottom）で写す。罫線は行の外へ段落を
//! 広げるので、広げた分を段落の前の空きと次の段落の前の空きから引き、字の位置を保つ。
//! 帯の両端の斜線の飾り（官報 0181 の「官庁報告」の左右）は写さない。
use super::*;
use docx_rs::{
    BorderType, ParagraphBorder, ParagraphBorderPosition, ParagraphBorders, SpecialIndentType,
};

/// 帯の上下の線の端がそろうとみなす距離（pt）。
const EDGE_ALIGN_PT: f32 = 1.5;

/// 下線の両端を、その線の上の行の両端とそろうとみなす距離（字の大きさに対する比）。
const LINE_END_SLACK_EM: f32 = 0.5;

/// 線の上の行を線から探す距離（字の大きさに対する比）。線は字の下端の少し上に重なることもある。
const UNDER_OVERLAP_EM: f32 = 0.35;

/// 帯の上の線を字の上端から探す距離（字の大きさに対する比）。見出しの帯は 0.2 倍、正誤表の行は 0.6 倍ほど。
const ABOVE_REACH_EM: f32 = 0.7;

/// 帯の下の線を字の下端から探す距離（字の大きさに対する比）。下線と同じ範囲。
const BELOW_REACH_EM: f32 = 0.45;

/// 帯の高さの下限（字の大きさに対する比）。これより近い線は二重の線の 2 本目。
const MIN_BAND_HEIGHT_EM: f32 = 1.0;

/// 帯の高さの上限（字の大きさに対する比）。正誤表の「正　誤」の行は 2.4 倍ほど（官報 0434）。
const MAX_BAND_HEIGHT_EM: f32 = 3.0;

/// 帯の長さの高さに対する比の下限。帯は 1 行の字を収める細長い形（官報 0434 の「正　誤」の帯は 9 倍）。
const MIN_BAND_ASPECT: f32 = 4.0;

/// 二重の線の 2 本目を 1 本目の外側に探す距離（pt）。見出しの帯は 2.2pt 離れる（官報 0181）。
const DOUBLE_GAP_PT: f32 = 3.5;

/// 罫線と行の間の空き（pt、`w:space` は pt の整数）。原本の帯は字の em 枠から 1pt 離して内側の線を引く。
const BORDER_SPACE_PT: usize = 1;

/// 字を上下から挟む帯。座標は原本の表示座標（pt、y は上向き）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Band {
    /// 帯の左端。
    pub(super) x0: f32,
    /// 帯の右端。
    pub(super) x1: f32,
    /// 上の辺。
    pub(super) top: Edge,
    /// 下の辺。
    pub(super) bottom: Edge,
}

/// 帯の 1 辺の線の組み。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Edge {
    /// 平行な 2 本の線で引いた辺か。
    pub(super) double: bool,
    /// 線の太さ（pt）。二重の線では 2 本の中心の間の半分（Word の二重線の 1 本の太さ）。
    pub(super) width: f32,
}

impl Edge {
    /// `w:sz`（1/8 pt）。Word の範囲 2〜96 に収める。
    fn size_eighths(self) -> usize {
        ((self.width * 8.0).round() as usize).clamp(2, 96)
    }

    /// 段落の罫線の種類。二重の線は左右対称の `double` で写す（太さの違う 2 本の組みは、
    /// 上下どちらが外側かの解釈が描画側で分かれうるので使わない）。
    fn border_type(self) -> BorderType {
        if self.double {
            BorderType::Double
        } else {
            BorderType::Single
        }
    }

    /// 罫線が行の外へ段落を広げる長さ（twips）。二重の線は線・隙間・線の 3 本分の太さを取る。
    pub(super) fn extent_twips(self) -> u32 {
        let lines = if self.double { 3 } else { 1 };
        let eighths = self.size_eighths() * lines;
        u32::try_from(eighths * 20 / 8 + BORDER_SPACE_PT * 20).unwrap_or(0)
    }

    /// `position` の段落罫線。
    fn border(self, position: ParagraphBorderPosition) -> ParagraphBorder {
        ParagraphBorder::new(position)
            .val(self.border_type())
            .size(self.size_eighths())
            .space(BORDER_SPACE_PT)
            .color("000000")
    }
}

/// 字の下の横の線 `rule` が、`text` を上下から挟む帯の下の辺か。
///
/// `rule` と同じ幅の線が字の上端のすぐ上にあれば帯とみなす。左右の端に 1 行の囲みの縦の辺が
/// あるときと、2 本とも行の下線のとき（[`underlines_both_lines`]）は帯にしない。`page_texts` は
/// `text` と同じ座標の、ページの文字片。
pub(super) fn is_band_bottom(
    rule: &ParsedBounds,
    text: &ParsedTextElement,
    graphics: &[ParsedGraphicElement],
    page_texts: &[&ParsedTextElement],
) -> bool {
    let text_bounds = normalized_bounds(text.bounds);
    let Some(top) = top_rule(rule, &text_bounds, text, graphics) else {
        return false;
    };
    !is_boxed(rule, &top, text.page, graphics)
        && !underlines_both_lines(&top, rule, text.page, page_texts)
}

/// 字の下の横の線 `rule` が、字と反対の側（下）にある帯の上の辺か。
///
/// 帯の辺に接して組んだ隣の行・列の字（官報 0434 の正誤表の「正　誤」の帯の隣の署名）の下に
/// 線が来る。`rule` と端のそろう線が帯の高さだけ下にあり、2 本が細長い帯を作って 1 行の字を挟み、
/// 両端に縦の辺が無ければ帯とみなす。挟む字の無い 2 本（書き込み欄の線）と、続く行の下線は帯に
/// しない。上下に積んだ分数の線（官報 0482 の ρair）は線の長さが間隔ほどで、帯にしない。
pub(super) fn is_band_top(
    rule: &ParsedBounds,
    text: &ParsedTextElement,
    graphics: &[ParsedGraphicElement],
    page_texts: &[&ParsedTextElement],
) -> bool {
    let em = text.font_size.max(1.0);
    page_lines(graphics, text.page).any(|other| {
        let height = rule.y0 - other.y0;
        is_horizontal_line(&other)
            && same_ends(&other, rule)
            && height >= em * MIN_BAND_HEIGHT_EM
            && height <= em * MAX_BAND_HEIGHT_EM
            && rule.x1 - rule.x0 >= height * MIN_BAND_ASPECT
            && !is_boxed(&other, rule, text.page, graphics)
            && page_texts
                .iter()
                .any(|inner| inner.page == text.page && lies_between(inner, rule, &other))
            && !underlines_both_lines(rule, &other, text.page, page_texts)
    })
}

/// 1 行の字 `text` が、上の線 `top` と下の線 `bottom` の間に組まれているか。
///
/// 上下の空きはどちらも字の大きさの [`ABOVE_REACH_EM`] 倍まで（官報 0349 の「改正後欄」の帯は 0.6 倍
/// ずつ）。広い空きの下で下の線にだけ載る字は、帯の字ではなく、次の書き込み欄に書いた字とみる。
fn lies_between(text: &ParsedTextElement, top: &ParsedBounds, bottom: &ParsedBounds) -> bool {
    let bounds = normalized_bounds(text.bounds);
    let gaps = -EDGE_ALIGN_PT..=text.font_size.max(1.0) * ABOVE_REACH_EM;
    !text.text.trim().is_empty()
        && bounds.x1 > bottom.x0
        && bounds.x0 < bottom.x1
        && gaps.contains(&(top.y0 - bounds.y1))
        && gaps.contains(&(bounds.y0 - bottom.y0))
}

/// 端のそろう上下の線が、どちらもすぐ上の行の下線か。
///
/// 段落の続く行に引いた下線は、行の幅がそろえば端のそろう 2 本の線になり、下の行を上下から
/// 挟む。帯の線は挟んだ字より長く、下線は上の行の字の両端で終わるので、2 本とも上の行の両端に
/// そろえば下線とみなす。
fn underlines_both_lines(
    top: &ParsedBounds,
    bottom: &ParsedBounds,
    page: usize,
    page_texts: &[&ParsedTextElement],
) -> bool {
    ends_with_line_above(top, page, page_texts) && ends_with_line_above(bottom, page, page_texts)
}

/// 横の線 `rule` の両端が、すぐ上に載る 1 行の字の両端とそろうか。
fn ends_with_line_above(
    rule: &ParsedBounds,
    page: usize,
    page_texts: &[&ParsedTextElement],
) -> bool {
    let line = page_texts
        .iter()
        .filter(|text| text.page == page && !text.text.trim().is_empty())
        .map(|text| (normalized_bounds(text.bounds), text.font_size.max(1.0)))
        .filter(|(bounds, em)| {
            bounds.x1 > rule.x0
                && bounds.x0 < rule.x1
                && rule.y0 >= bounds.y0 - em * BELOW_REACH_EM
                && rule.y0 <= bounds.y0 + em * UNDER_OVERLAP_EM
        })
        .map(|(bounds, em)| (bounds.x0, bounds.x1, em))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1), a.2.max(b.2)));
    line.is_some_and(|(x0, x1, em)| {
        let slack = em * LINE_END_SLACK_EM;
        (x0 - rule.x0).abs() <= slack && (x1 - rule.x1).abs() <= slack
    })
}

/// `rule` と端のそろう、字の上端のすぐ上の横の線。
fn top_rule(
    rule: &ParsedBounds,
    text_bounds: &ParsedBounds,
    text: &ParsedTextElement,
    graphics: &[ParsedGraphicElement],
) -> Option<ParsedBounds> {
    let reach = text.font_size.max(1.0) * ABOVE_REACH_EM;
    page_lines(graphics, text.page).find(|other| {
        is_horizontal_line(other)
            && other.y0 >= text_bounds.y1 - EDGE_ALIGN_PT
            && other.y0 <= text_bounds.y1 + reach
            && same_ends(other, rule)
    })
}

/// 帯の両端に上下の線をつなぐ縦の辺があるか（1 行の囲み）。
fn is_boxed(
    bottom: &ParsedBounds,
    top: &ParsedBounds,
    page: usize,
    graphics: &[ParsedGraphicElement],
) -> bool {
    let side_at = |x: f32| {
        page_lines(graphics, page).any(|side| {
            is_vertical_line(&side)
                && (side.x0 - x).abs() <= EDGE_ALIGN_PT
                && side.y0 <= bottom.y0 + EDGE_ALIGN_PT
                && side.y1 >= top.y0 - EDGE_ALIGN_PT
        })
    };
    side_at(bottom.x0) && side_at(bottom.x1)
}

/// `page` の線の正規化した外接矩形。
fn page_lines(
    graphics: &[ParsedGraphicElement],
    page: usize,
) -> impl Iterator<Item = ParsedBounds> + '_ {
    graphics
        .iter()
        .filter(move |graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
}

/// 2 本の横の線の左右の端がそろうか。
fn same_ends(a: &ParsedBounds, b: &ParsedBounds) -> bool {
    (a.x0 - b.x0).abs() <= EDGE_ALIGN_PT && (a.x1 - b.x1).abs() <= EDGE_ALIGN_PT
}

/// 1 行の字 `text` を上下から挟む帯。字の下の線のうち最も字に近い線を下の辺、それと端のそろう
/// 字の上の線のうち最も字に近い線を上の辺とし、それぞれの外側に端のそろう線があれば二重の線とする。
/// 字の両端まで届かない線、破線、両端に縦の辺のある囲み、続く行の下線は帯にしない。
pub(super) fn band_around(
    text: &ParsedTextElement,
    graphics: &[ParsedGraphicElement],
    page_texts: &[&ParsedTextElement],
) -> Option<Band> {
    let text_bounds = normalized_bounds(text.bounds);
    let em = text.font_size.max(1.0);
    if text.text.trim().is_empty() || text_bounds.y1 - text_bounds.y0 > em * 1.5 {
        return None;
    }
    let solid = || {
        graphics
            .iter()
            .filter(|graphic| graphic.page == text.page && !graphic.dashed)
            .map(|graphic| (normalized_bounds(graphic.bounds), graphic.stroke_width))
            .filter(|(bounds, _)| is_horizontal_line(bounds))
    };
    let (bottom, bottom_width) = solid()
        .filter(|(rule, _)| {
            rule.y0 <= text_bounds.y0 + EDGE_ALIGN_PT
                && rule.y0 >= text_bounds.y0 - em * BELOW_REACH_EM
                && rule.x0 <= text_bounds.x0 + EDGE_ALIGN_PT
                && rule.x1 >= text_bounds.x1 - EDGE_ALIGN_PT
        })
        .max_by(|a, b| a.0.y0.total_cmp(&b.0.y0))?;
    let reach = em * ABOVE_REACH_EM;
    let (top, top_width) = solid()
        .filter(|(rule, _)| {
            rule.y0 >= text_bounds.y1 - EDGE_ALIGN_PT
                && rule.y0 <= text_bounds.y1 + reach
                && same_ends(rule, &bottom)
        })
        .min_by(|a, b| a.0.y0.total_cmp(&b.0.y0))?;
    if is_boxed(&bottom, &top, text.page, graphics)
        || underlines_both_lines(&top, &bottom, text.page, page_texts)
    {
        return None;
    }
    let edge = |inner: &ParsedBounds, width: f32, outward: f32| {
        let outer = solid().find(|(other, _)| {
            same_ends(other, inner)
                && (other.y0 - inner.y0) * outward > 0.1
                && (other.y0 - inner.y0).abs() <= DOUBLE_GAP_PT
        });
        match outer {
            // Word の二重線は線・隙間・線が同じ太さなので、2 本の中心の間の半分を線の太さにする。
            Some((outer, _)) => Edge {
                double: true,
                width: (outer.y0 - inner.y0).abs() / 2.0,
            },
            None => Edge {
                double: false,
                width,
            },
        }
    };
    Some(Band {
        x0: bottom.x0.min(top.x0),
        x1: bottom.x1.max(top.x1),
        top: edge(&top, top_width, 1.0),
        bottom: edge(&bottom, bottom_width, -1.0),
    })
}

/// 字のある run がすべて同じ帯に入る行の帯。
pub(super) fn line_band(line: &StructuredTextLine) -> Option<Band> {
    let mut bands = line
        .runs
        .iter()
        .filter(|run| !run.text.trim().is_empty())
        .map(|run| run.style.ruled_band);
    let first = bands.next()??;
    bands.all(|band| band == Some(first)).then_some(first)
}

/// 帯の字がすべて 1 つの行に入るか。帯の字が別々の段落に分かれると（官報 1176 の「公」「告」）、
/// 前の段落の下の罫線が後の段落を押し下げる。
pub(super) fn in_one_line(band: &Band, lines: &[StructuredTextLine]) -> bool {
    lines
        .iter()
        .filter(|line| {
            line.runs
                .iter()
                .any(|run| run.style.ruled_band.as_ref() == Some(band))
        })
        .count()
        == 1
}

/// 帯の行の段落の字下げ（twips）。罫線は帯の左右の端まで引き、字は元の寄せのまま原本の位置に保つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BandIndents {
    /// 段落の左の端から帯の左端まで。
    left: i32,
    /// 1 行目の字下げ（負はぶら下げ）。左寄せでは帯の左端から行頭まで、中央寄せでは行の中央を
    /// 元の位置に保つ量（帯の中央からのずれの 2 倍）。
    first_line: i32,
    /// 帯の右端から段落の右の端まで。
    right: i32,
    /// 中央寄せの行か。
    centered: bool,
}

/// 帯の行の段落の字下げ。`origin_x` は段落の左の端、`right_x` は右の端（原本の座標）。帯が
/// 段落の外へはみ出すときと、左寄せの行頭が帯の外にあるときは `None`。
pub(super) fn indents(
    band: &Band,
    line: &StructuredTextLine,
    origin_x: f32,
    right_x: f32,
) -> Option<BandIndents> {
    let centered = line.alignment == ParagraphAlignment::Center;
    let first_line = if centered {
        let offset = (line.left_x + line.right_x - band.x0 - band.x1) * 20.0;
        offset.is_finite().then(|| offset.round() as i32)?
    } else {
        pdf_points_to_indent_twips(line.left_x - band.x0)?
    };
    Some(BandIndents {
        left: pdf_points_to_indent_twips(band.x0 - origin_x)?,
        first_line,
        right: pdf_points_to_indent_twips(right_x - band.x1)?,
        centered,
    })
}

/// 帯の行の段落に上下の罫線を付け、帯の字下げを置く。
pub(super) fn bordered(paragraph: Paragraph, band: &Band, indents: BandIndents) -> Paragraph {
    let (alignment, special) = match (indents.centered, indents.first_line) {
        (true, first) if first < 0 => (AlignmentType::Center, SpecialIndentType::Hanging(-first)),
        (true, first) => (AlignmentType::Center, SpecialIndentType::FirstLine(first)),
        (false, first) => (AlignmentType::Left, SpecialIndentType::FirstLine(first)),
    };
    let mut paragraph = paragraph.align(alignment).indent(
        Some(indents.left),
        Some(special),
        Some(indents.right),
        None,
    );
    paragraph.property = paragraph.property.set_borders(
        ParagraphBorders::with_empty()
            .set(band.top.border(ParagraphBorderPosition::Top))
            .set(band.bottom.border(ParagraphBorderPosition::Bottom)),
    );
    paragraph
}

/// 帯の罫線が段落を広げる分を、段落の前の空き `before`（twips）から引く。前の段落の下の罫線と
/// この段落の上の罫線の分を引き、足りなければ 0 にする。
pub(super) fn space_before(before: u32, previous: Option<&Band>, current: Option<&Band>) -> u32 {
    let widened = previous.map_or(0, |band| band.bottom.extent_twips())
        + current.map_or(0, |band| band.top.extent_twips());
    before.saturating_sub(widened)
}
