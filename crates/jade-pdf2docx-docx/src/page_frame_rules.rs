//! 原本のページの縁に引いた罫線（柱の下・欄外の上の罫線）と、横長のページの段の境の罫線を、
//! DOCX の用紙に固定した線として出す。
//!
//! 官報の縦長のページは柱の下（上から 57pt）と欄外の上（793pt）に全幅の横の罫線を引き、横に
//! 倒した横長のページは同じ罫線を左右の縦の線として引き、さらに段の境に縦の罫線を引く。どれも
//! 本文の流れ（段組み・表・枠）の外にあるので、これまで DOCX に残らなかった。

use crate::dotted_double_rules::{DottedRule, DottedRules};
use crate::hatched_bands::{HatchedBand, HatchedBands};
use crate::open_frame_rules::{self, OpenFrameRules};
use crate::source_chart_package::{self, Drawings};
use crate::stretched_braces::{Brace, Braces};
use crate::wavy_hatching::WavyHatching;
use crate::{
    ParsedDocument, ParsedGraphicElement, ParsedPage, normalized_bounds,
    parsed_page_display_size_points,
};
use jade_pdf2docx_parser::{SourceChartCommand, SourceChartPath, SourceChartStroke};

/// ページの縁・段の境の罫線とみなす長さの下限（罫線に沿ったページの寸法との比）。
const MIN_SPAN_RATIO: f32 = 0.8;
/// 縦書きのページの段の境の罫線とみなす長さの下限（pt。見出しの帯をよけて途中から始まる線も含む）。
const MIN_TIER_RULE_PT: f32 = 90.0;
/// 2 つの段を 1 段として組むページで、段の中にあっても段の境とみなす罫線の長さの下限（pt）。
const MIN_FULL_TIER_RULE_PT: f32 = 300.0;
/// 段の境の罫線が、前後の段の字の範囲に入ってよい距離（pt）。段の終わりの字の枠と、枠の外に下げた
/// 句読点は、罫線を 3.5pt まで越える（官報 0012・0062）。
const TIER_SLACK_PT: f32 = 4.0;
/// 縦長のページで、柱・欄外の罫線とみなす上下の帯の幅（ページの高さとの比）。
const EDGE_BAND_RATIO: f32 = 0.1;
/// 罫線とみなす太さの上限（pt）。
const MAX_THICKNESS_PT: f32 = 1.5;
/// 同じ直線上の切れ端とみなす位置の差（pt）。
const SAME_LINE_PT: f32 = 0.5;
/// 同じ罫線の切れ端としてつなぐ隙間の上限（pt）。
const JOIN_GAP_PT: f32 = 1.0;
/// 罫線の端に直交する線が接しているとみなす距離（pt）。接していれば表や枠の辺である。
const END_CONTACT_PT: f32 = 1.5;
/// ページの縁の罫線・段の境の罫線と、ページの縁との間の下限（pt）。
const EDGE_CLEARANCE_PT: f32 = 1.0;
/// 表が罫線を持つとみなす、罫線と表の範囲の重なりの下限（罫線に沿った表の寸法との比）。
const TABLE_OVERLAP_RATIO: f32 = 0.5;
/// ページの罫線の図形の DrawingML ID の始まり（グラフ・本文罫線・横組みの表の枠・
/// 図入りの様式の範囲と重ならない値）。
const PAGE_ID_START: usize = 140_000_000;
/// 罫線の図形の重なり順（字の背面に置くページの背景の画像より前）。190_518 は梱包のときに
/// 図を探す印（`image_anchor`・header の背景）に使われているので避ける。
const ABOVE_BACKGROUND: u32 = 190_600;
const _: () = assert!(ABOVE_BACKGROUND > crate::vertical_pages::FLOATING_PICTURE_MARK);
/// ページの罫線の個々の線の DrawingML ID の始まり。
const SHAPE_ID_START: usize = 100_000_000;

/// 見出しの帯の図形の DrawingML ID の始まり（ページの罫線の範囲と重ならない値）。
const TITLE_ID_START: usize = PAGE_ID_START + 10_000_000;
/// 見出しの帯の個々の線の DrawingML ID の始まり。
const TITLE_SHAPE_ID_START: usize = SHAPE_ID_START + 10_000_000;

/// 見出しの段落に付ける描画。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TitleDrawing {
    /// 原本のページ番号。
    pub(crate) page: usize,
    /// 見出しの字（空白を除く）。
    pub(crate) title: String,
    /// 見出しの字の大きさ（pt）。
    pub(crate) size: f32,
    /// 見出しの字の左上から帯の左上まで（右と下が正、pt）。
    pub(crate) offset: [f32; 2],
    /// 帯を用紙の原本の位置に描く run の XML。
    pub(crate) xml: String,
}

/// 軸に沿った 1 本の罫線（表示の座標、pt、y は上向き）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AxisRule {
    /// 線に直交する軸の位置（横の線なら y、縦の線なら x）。
    pub(crate) at: f32,
    /// 線に沿った軸の始まり。
    pub(crate) from: f32,
    /// 線に沿った軸の終わり。
    pub(crate) to: f32,
    /// 線の太さ（pt）。
    pub(crate) width: f32,
    /// 縦長のページで、上下の帯の外にある（段の境の）罫線か。
    inner: bool,
    /// `inner` の罫線が十分に長く、原本のどの字も横切らないか（字の段の境を求められなくても、段の境に
    /// 引いた線とみなせる）。
    clear: bool,
}

impl AxisRule {
    /// 線に沿って `from` から `to` までに限った罫線。
    pub(crate) fn between(self, from: f32, to: f32) -> Self {
        Self { from, to, ..self }
    }

    /// 位置 `at` を `from` から `to` まで引いた、太さ `width` の罫線。
    #[cfg(test)]
    pub(crate) fn solid(at: f32, from: f32, to: f32, width: f32) -> Self {
        Self {
            at,
            from,
            to,
            width,
            inner: false,
            clear: false,
        }
    }
}

/// 原本のページの縁と段の境の罫線（ページ番号ごと）。
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PageFrameRules {
    /// ページ番号ごとの罫線。
    pages: std::collections::BTreeMap<usize, PageFrame>,
}

/// 1 ページの縁と段の境の罫線。
#[derive(Debug, Clone, PartialEq)]
struct PageFrame {
    /// 選んだときのページの回転（縦書きのページを回した後は表の座標が変わる）。
    rotation: i32,
    /// 表示のページの高さ（pt）。
    height: f32,
    /// 横長のページ（罫線は縦の線）か。
    landscape: bool,
    /// 字の前面に置くか（横書きのまま組む縦長のページ）。
    in_front: bool,
    /// 罫線。
    rules: Vec<AxisRule>,
    /// 縦長のページの、上下の帯の外にある横の罫線のうち、段の境に引けるもの。縦書きのページの
    /// 段の境は [`PageFrameRules::fit_to_page_layouts`] で選び、選ばない線は除く。
    tiers: Vec<AxisRule>,
    /// 縦長のページの見出しの帯の縦の罫線（[`crate::vertical_band_rules`]）。
    bands: Vec<AxisRule>,
    /// 網掛けの見出しの帯（[`crate::hatched_bands`]）。
    hatched: Vec<HatchedBand>,
    /// 縦書きのページの段の中の仕切りの縦の罫線（[`crate::column_divider_rules`]）。
    dividers: Vec<AxisRule>,
    /// 点付きの二重線（[`crate::dotted_double_rules`]）。
    dotted: Vec<DottedRule>,
    /// 波線の字の網掛け（[`crate::wavy_hatching`]）。
    wavy: Option<SourceChartPath>,
    /// 横長のページの、表にならなかった囲みと格子の罫線（[`crate::open_frame_rules`]）。
    open: OpenFrameRules,
    /// 横長のページの、部品の字で組んだ波括弧（[`crate::stretched_braces`]）。
    braces: Vec<Brace>,
}

/// 原本のページごとに、ページの縁と段の境の罫線を選ぶ。
///
/// `parsed` は縦書きのページを回す前の、表示の座標の解析結果。`hatched` は先に取り出した網掛けの帯、
/// `dotted`・`wavy`・`braces` は罫線用の字と部品の字を除く前に選んだ点付きの二重線・波線の網掛け・波括弧。
pub(crate) fn plan(
    parsed: &ParsedDocument,
    hatched: &HatchedBands,
    dotted: &DottedRules,
    wavy: &WavyHatching,
    braces: &Braces,
) -> PageFrameRules {
    let pages = parsed
        .pages
        .iter()
        .filter_map(|page| {
            let (width, height) = parsed_page_display_size_points(page);
            let landscape = width > height;
            let rules = frame_rules(parsed, page, landscape);
            let bands = if landscape {
                Vec::new()
            } else {
                crate::vertical_band_rules::bands(parsed, page)
            };
            let tiers = if landscape {
                Vec::new()
            } else {
                inner_rules(parsed, page)
            };
            let hatched = hatched.get(&page.page_number).cloned().unwrap_or_default();
            let bands: Vec<AxisRule> = bands
                .into_iter()
                .filter(|rule| !hatched.iter().any(|band| band.strokes.contains(rule)))
                .collect();
            let dividers = if landscape {
                Vec::new()
            } else {
                crate::column_divider_rules::dividers(parsed, page)
                    .into_iter()
                    .filter(|rule| {
                        !bands.contains(rule)
                            && !hatched.iter().any(|band| band.strokes.contains(rule))
                    })
                    .collect()
            };
            let open = open_frame_rules::select(parsed, page, |rule| {
                rules.contains(rule) || hatched.iter().any(|band| band.strokes.contains(rule))
            });
            let frame = PageFrame {
                rotation: page.rotation,
                height,
                landscape,
                in_front: false,
                rules,
                tiers,
                bands,
                hatched,
                dividers,
                dotted: dotted.get(&page.page_number).cloned().unwrap_or_default(),
                wavy: wavy.get(&page.page_number).cloned(),
                open,
                braces: braces.get(&page.page_number).cloned().unwrap_or_default(),
            };
            (!frame.is_empty()).then_some((page.page_number, frame))
        })
        .collect();
    PageFrameRules { pages }
}

impl PageFrame {
    /// 描く線が無いか。
    fn is_empty(&self) -> bool {
        self.rules.is_empty()
            && self.tiers.is_empty()
            && self.bands.is_empty()
            && self.hatched.is_empty()
            && self.dividers.is_empty()
            && self.dotted.is_empty()
            && self.wavy.is_none()
            && self.open.is_empty()
            && self.braces.is_empty()
    }
}

impl PageFrameRules {
    /// 縦長のページの罫線を、ページの組み方に合わせる。
    ///
    /// 縦書きに回したページは、段と段の間にある罫線（字の少ない段を隣の段と合わせて組むページでは、
    /// 段の中の、字を横切らない長い罫線も）を原本の長さのまま段の境の罫線にする。段組みの
    /// 境界線（`w:cols w:sep`）は、すべての境に罫線のあるページにしか引けず、段の一部だけの罫線も
    /// 表せない。境界線の引かれるページで一つでも境の罫線を選べないときは、境界線に任せる。横書きのまま組むページは字の前面に置く。LibreOffice は回していないページの
    /// 背景の画像（不透明）を、`relativeHeight` によらず字の背面の図形より後に描くので、背面の
    /// 罫線は隠れる。`parsed` は縦書きのページを回した後の解析結果。
    pub(crate) fn fit_to_page_layouts(mut self, parsed: &ParsedDocument) -> Self {
        for (&number, frame) in &mut self.pages {
            if frame.landscape {
                continue;
            }
            let vertical = parsed.pages.iter().find(|page| {
                page.page_number == number && crate::vertical_pages::is_vertical(page)
            });
            if let Some(page) = vertical {
                frame.rules.retain(|rule| !rule.inner);
                let section = crate::vertical_pages::section_tiers(parsed, page);
                // 回した座標の x は原本の上端からの距離。
                let gaps = tier_gaps(&crate::vertical_pages::text_tiers(parsed, page));
                let top = frame.height;
                let inside =
                    |rule: &AxisRule, gap: &(f32, f32)| (gap.0..=gap.1).contains(&(top - rule.at));
                frame
                    .tiers
                    .retain(|rule| rule.clear || gaps.iter().any(|gap| inside(rule, gap)));
                let covered = gaps
                    .iter()
                    .all(|gap| frame.tiers.iter().any(|rule| inside(rule, gap)));
                if !section.rules.is_empty() && !covered {
                    frame.tiers.clear();
                }
            } else {
                frame.tiers.clear();
                frame.dividers.clear();
                frame.dotted.clear();
                frame.wavy = None;
                frame.in_front = true;
            }
        }
        self.drop_empty_pages();
        self
    }

    /// 描く線の残っていないページを除く。
    fn drop_empty_pages(&mut self) {
        self.pages.retain(|_, frame| !frame.is_empty());
    }

    /// 段の境の罫線を用紙に固定した線で描く、縦書きのページ。
    pub(crate) fn tier_pages(&self) -> std::collections::BTreeSet<usize> {
        self.pages
            .iter()
            .filter(|(_, frame)| !frame.tiers.is_empty())
            .map(|(&number, _)| number)
            .collect()
    }

    /// 表 `tables` が辺や中の線として描く罫線を除く。
    ///
    /// `parsed` は表を推定したときの解析結果。ページの回転が選んだときと違う（縦書きのページを
    /// 回した）ページは表の座標が違うので、そのまま残す。
    pub(crate) fn without_table_rules(
        mut self,
        parsed: &ParsedDocument,
        tables: &[crate::PositionedTable],
    ) -> Self {
        for (&number, frame) in &mut self.pages {
            if !parsed
                .pages
                .iter()
                .any(|page| page.page_number == number && page.rotation == frame.rotation)
            {
                continue;
            }
            let landscape = frame.landscape;
            frame
                .open
                .subtract_tables(tables.iter().filter(|table| table.page == number));
            frame.rules.retain(|rule| {
                !tables
                    .iter()
                    .filter(|table| table.page == number)
                    .any(|table| owns(&normalized_bounds(table.bounds), rule, landscape))
            });
        }
        self.drop_empty_pages();
        self
    }

    /// ページごとの、用紙に固定した描画。
    pub(crate) fn drawings(&self) -> Drawings {
        let mut drawings = Drawings::new();
        let mut shape_start = SHAPE_ID_START;
        for (&number, frame) in &self.pages {
            let paths: Vec<SourceChartPath> = frame
                .rules
                .iter()
                .chain(&frame.tiers)
                .filter_map(|rule| path(number, &[*rule], frame.landscape))
                .chain(
                    frame
                        .bands
                        .iter()
                        .chain(&frame.dividers)
                        .filter_map(|rule| path(number, &[*rule], true)),
                )
                .chain(frame.dotted.iter().flat_map(|rule| rule.paths(number)))
                .chain(frame.wavy.clone())
                .chain(
                    frame
                        .hatched
                        .iter()
                        .filter(|band| band.title.is_none())
                        .flat_map(|band| band_paths(number, band, frame.landscape)),
                )
                .chain(same_width_paths(number, &frame.open.upright, true))
                .chain(same_width_paths(number, &frame.open.level, false))
                .chain(frame.braces.iter().map(|brace| brace.path(number)))
                .collect();
            if let Some(xml) = source_chart_package::group(
                paths.iter(),
                frame.height,
                PAGE_ID_START + number,
                shape_start,
                "PDF page frame rules",
                "PDF page frame rule",
            ) {
                // 字の背面に置くときは、同じ背面のページの背景の画像より前に描く。
                drawings.insert(number, above_background(&xml, 0, frame.in_front));
            }
            shape_start += paths.len();
        }
        drawings
    }

    /// 横長のページの網掛けの見出しの帯の、見出しの段落に付ける描画。
    ///
    /// 本文は原本の位置から少しずれて組まれることがあるので、帯は用紙でなく見出しの段落からの
    /// 高さで置く（用紙に固定すると、ずれた見出しや本文に帯の線がかかる）。
    pub(crate) fn title_drawings(&self) -> Vec<TitleDrawing> {
        let mut drawings = Vec::new();
        let mut shape_start = TITLE_SHAPE_ID_START;
        for (&number, frame) in &self.pages {
            for band in &frame.hatched {
                let Some(title) = &band.title else {
                    continue;
                };
                let paths = band_paths(number, band, frame.landscape);
                let Some(xml) = source_chart_package::group(
                    paths.iter(),
                    frame.height,
                    TITLE_ID_START + drawings.len(),
                    shape_start,
                    "PDF heading band",
                    "PDF heading band rule",
                ) else {
                    continue;
                };
                shape_start += paths.len();
                drawings.push(TitleDrawing {
                    page: number,
                    title: title.text.clone(),
                    size: title.size,
                    offset: [band.bounds.x0 - title.left, title.top - band.bounds.y1],
                    // 同じ重なり順の図形が 2 つあると、LibreOffice は片方を背景の画像の下に描く。
                    xml: above_background(&xml, drawings.len() + 1, false),
                });
            }
        }
        drawings
    }
}

/// 描画 `xml` を、ページの背景の画像より前の `order` 番目に置く。`in_front` なら字の前面にも置く。
fn above_background(xml: &str, order: usize, in_front: bool) -> String {
    xml.replacen(
        r#"relativeHeight="0" behindDoc="1""#,
        &format!(
            r#"relativeHeight="{}" behindDoc="{}""#,
            ABOVE_BACKGROUND as usize + order,
            u8::from(!in_front)
        ),
        1,
    )
}

/// 罫線 `rules`（`vertical` なら縦の線）の図形（太さごとに 1 つ）。
fn same_width_paths(page: usize, rules: &[AxisRule], vertical: bool) -> Vec<SourceChartPath> {
    let mut rules = rules.to_vec();
    rules.sort_by(|a, b| a.width.total_cmp(&b.width));
    rules
        .chunk_by(|a, b| a.width == b.width)
        .filter_map(|rules| path(page, rules, vertical))
        .collect()
}

/// 帯の線の図形（太さごとに 1 つ）。
fn band_paths(page: usize, band: &HatchedBand, landscape: bool) -> Vec<SourceChartPath> {
    band.strokes_by_width()
        .iter()
        .filter_map(|strokes| path(page, strokes, !landscape))
        .collect()
}

/// 表の範囲 `table` が罫線 `rule`（`vertical` なら縦の線）を辺か中の線として持つか。
fn owns(table: &crate::ParsedBounds, rule: &AxisRule, vertical: bool) -> bool {
    let (from, to, at_from, at_to) = if vertical {
        (table.y0, table.y1, table.x0, table.x1)
    } else {
        (table.x0, table.x1, table.y0, table.y1)
    };
    let overlap = rule.to.min(to) - rule.from.max(from);
    at_from - END_CONTACT_PT <= rule.at
        && rule.at <= at_to + END_CONTACT_PT
        && overlap >= TABLE_OVERLAP_RATIO * (to - from)
}

/// 縦長のページ `page` の、上下の帯の外にある横の罫線。両端のどちらかに直交する線が接する線
/// （表や枠の辺）は除く。
fn inner_rules(parsed: &ParsedDocument, page: &ParsedPage) -> Vec<AxisRule> {
    let (_, height) = parsed_page_display_size_points(page);
    let across = lines(parsed, page, true);
    lines(parsed, page, false)
        .into_iter()
        .filter(|rule| rule.to - rule.from >= MIN_TIER_RULE_PT)
        .filter(|rule| {
            (EDGE_BAND_RATIO * height..=(1.0 - EDGE_BAND_RATIO) * height).contains(&rule.at)
        })
        .filter(|rule| !touches_end(rule, &across))
        .map(|rule| AxisRule {
            inner: true,
            clear: rule.to - rule.from >= MIN_FULL_TIER_RULE_PT
                && !crosses_text(parsed, page, &rule),
            ..rule
        })
        .collect()
}

/// 横の罫線 `rule` が、ページ `page` の字の枠を端から [`TIER_SLACK_PT`] より深く横切るか。
fn crosses_text(parsed: &ParsedDocument, page: &ParsedPage, rule: &AxisRule) -> bool {
    parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page.page_number && !text.text.trim().is_empty())
        .map(|text| normalized_bounds(text.bounds))
        .any(|b| {
            b.x1 > rule.from
                && b.x0 < rule.to
                && b.y0 + TIER_SLACK_PT < rule.at
                && rule.at < b.y1 - TIER_SLACK_PT
        })
}

/// 段の字の範囲 `text_tiers`（回した座標の x）の境ごとの、前の段の字の終わりから次の段の字の
/// 始まりまで。字の無い段は飛ばす（後ろの段に字が無ければページの終わりまで、前の段に字が無ければ
/// 境を選ばない）。
fn tier_gaps(text_tiers: &[(f32, f32)]) -> Vec<(f32, f32)> {
    (1..text_tiers.len())
        .filter_map(|index| {
            let (before, after) = text_tiers.split_at(index);
            let end = before
                .iter()
                .map(|tier| tier.1)
                .fold(f32::NEG_INFINITY, f32::max);
            let start = after.iter().map(|tier| tier.0).fold(f32::MAX, f32::min);
            end.is_finite()
                .then_some((end - TIER_SLACK_PT, start + TIER_SLACK_PT))
        })
        .collect()
}

/// 罫線 `rule` の両端のどちらかに、直交する線 `across` が接するか。
fn touches_end(rule: &AxisRule, across: &[AxisRule]) -> bool {
    across.iter().any(|other| {
        [rule.from, rule.to]
            .iter()
            .any(|end| (other.at - end).abs() <= END_CONTACT_PT)
            && other.from - END_CONTACT_PT <= rule.at
            && rule.at <= other.to + END_CONTACT_PT
    })
}

/// ページ `page` の縁と段の境の罫線。
///
/// 罫線に沿ったページの寸法の大半を通り、ページの縁から離れ、両端に直交する線が接していない
/// （表や枠の辺ではない）線。縦長のページは横の線で、上下の帯にある線（柱の下・欄外の上の罫線と、
/// 段の枠の上下の辺）と、上下の帯の線があるページの段の境の線（`inner`）。横長のページは縦の線
/// （左右の柱・欄外の罫線と段の境の罫線）。
fn frame_rules(parsed: &ParsedDocument, page: &ParsedPage, landscape: bool) -> Vec<AxisRule> {
    let (width, height) = parsed_page_display_size_points(page);
    // 罫線に沿った寸法と、罫線に直交する寸法。
    let (span, extent) = if landscape {
        (height, width)
    } else {
        (width, height)
    };
    let across = lines(parsed, page, !landscape);
    let mut rules = lines(parsed, page, landscape)
        .into_iter()
        .filter(|rule| rule.to - rule.from >= MIN_SPAN_RATIO * span)
        // ページの縁まで届く線は、ページの外まで引いて切れた表の線。
        .filter(|rule| rule.from >= EDGE_CLEARANCE_PT && rule.to <= span - EDGE_CLEARANCE_PT)
        .filter(|rule| !touches_end(rule, &across))
        .map(|rule| AxisRule {
            inner: !landscape
                && rule.at > EDGE_BAND_RATIO * extent
                && rule.at < (1.0 - EDGE_BAND_RATIO) * extent,
            ..rule
        })
        .collect::<Vec<_>>();
    // 段の境の罫線は、柱の下・欄外の罫線で囲んだページにだけある（無ければグラフの枠などの線）。
    if !rules.iter().any(|rule| !rule.inner) {
        rules.clear();
    }
    rules
}

/// ページ `page` の細い実線のうち、`vertical` なら縦の線、そうでなければ横の線を、同じ直線上の
/// 切れ端をつないで返す。
pub(crate) fn lines(parsed: &ParsedDocument, page: &ParsedPage, vertical: bool) -> Vec<AxisRule> {
    lines_of(
        parsed
            .graphics
            .iter()
            .filter(|graphic| graphic.page == page.page_number && !graphic.dashed),
        vertical,
    )
}

/// 1 ページの実線 `graphics` のうち、細い縦（`vertical`）か横の線を、同じ直線上の切れ端をつないで
/// 位置の順に返す。
pub(crate) fn lines_of<'a>(
    graphics: impl Iterator<Item = &'a ParsedGraphicElement>,
    vertical: bool,
) -> Vec<AxisRule> {
    let mut pieces: Vec<AxisRule> = graphics
        .filter_map(|graphic| {
            let b = normalized_bounds(graphic.bounds);
            let (across, at, from, to) = if vertical {
                (b.x1 - b.x0, (b.x0 + b.x1) / 2.0, b.y0, b.y1)
            } else {
                (b.y1 - b.y0, (b.y0 + b.y1) / 2.0, b.x0, b.x1)
            };
            (across <= MAX_THICKNESS_PT && to - from > across && at.is_finite()).then_some(
                AxisRule {
                    at,
                    from,
                    to,
                    width: graphic.stroke_width.max(across),
                    inner: false,
                    clear: false,
                },
            )
        })
        .collect();
    pieces.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut joined: Vec<AxisRule> = Vec::new();
    // 位置のほぼ同じ切れ端の組ごとに、線に沿った順につなぐ（切れ端の位置は少しずつずれるので、
    // 位置の順では沿った順にならない）。
    let mut rest = pieces.as_mut_slice();
    while let Some(first) = rest.first().copied() {
        let count = rest.partition_point(|piece| piece.at - first.at <= SAME_LINE_PT);
        let (line, next) = rest.split_at_mut(count);
        line.sort_by(|a, b| a.from.total_cmp(&b.from));
        let start = joined.len();
        for &piece in line.iter() {
            match joined[start..].last_mut() {
                Some(rule) if piece.from <= rule.to + JOIN_GAP_PT => {
                    rule.to = rule.to.max(piece.to);
                    rule.width = rule.width.max(piece.width);
                }
                _ => joined.push(piece),
            }
        }
        rest = next;
    }
    joined
}

/// 同じ太さの罫線 `rules` を、黒の実線の 1 つの描画にする。
fn path(page: usize, rules: &[AxisRule], vertical: bool) -> Option<SourceChartPath> {
    let point = |at: f32, along: f32| if vertical { [at, along] } else { [along, at] };
    let ends: Vec<[[f32; 2]; 2]> = rules
        .iter()
        .map(|rule| [point(rule.at, rule.from), point(rule.at, rule.to)])
        .collect();
    let [[x, y], _] = *ends.first()?;
    let bounds = ends.iter().flatten().fold(
        crate::ParsedBounds {
            x0: x,
            y0: y,
            x1: x,
            y1: y,
        },
        |bounds, &[x, y]| crate::ParsedBounds {
            x0: bounds.x0.min(x),
            y0: bounds.y0.min(y),
            x1: bounds.x1.max(x),
            y1: bounds.y1.max(y),
        },
    );
    Some(SourceChartPath {
        page,
        bounds,
        commands: ends
            .iter()
            .flat_map(|&[start, end]| {
                [
                    SourceChartCommand::Move(start),
                    SourceChartCommand::Line(end),
                ]
            })
            .collect(),
        fill: None,
        stroke: Some(SourceChartStroke {
            color: [0, 0, 0],
            width: rules[0].width,
            cap: 0,
            join: 0,
            miter: 10.0,
        }),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::vertical_pages::FLOATING_PICTURE_MARK;
    use crate::{
        OcrTable, ParagraphAlignment, ParsedBounds, ParsedGraphicElement, PositionedTable,
    };
    use jade_pdf2docx_parser::{PdfVersion, QualityReport};

    /// 罫線だけの A4 縦 1 ページの解析結果。
    fn document(graphics: Vec<ParsedGraphicElement>) -> ParsedDocument {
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
            text_elements: Vec::new(),
            source_diagonals: Vec::new(),
        }
    }

    /// テスト用の字。
    fn text(x0: f32, y0: f32, x1: f32, y1: f32) -> crate::ParsedTextElement {
        crate::ParsedTextElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            baseline_y: None,
            font_size: 8.0,
            horizontal_scale: None,
            underline: None,
            font_name: None,
            fill_color: None,
            text: "字の行".into(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 横に倒した（/Rotate 270）横長のページ。
    fn sideways(graphics: Vec<ParsedGraphicElement>) -> ParsedDocument {
        let mut parsed = document(graphics);
        parsed.pages[0].rotation = 270;
        parsed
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

    /// x0〜x1・y0〜y1 の 1 行 1 列の表。
    pub(crate) fn table(x0: f32, x1: f32, y0: f32, y1: f32) -> PositionedTable {
        PositionedTable {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            font_name: None,
            font_embedded: false,
            embedded_face: None,
            font_size: Some(8.),
            column_widths_twips: vec![(20. * (x1 - x0)) as usize],
            source_rule_grid: None,
            row_heights_twips: vec![20. * (y1 - y0)],
            legacy_source_grid_row_heights: None,
            source_row_heights_twips: None,
            table: OcrTable::new(vec![vec!["字".into()]]),
            cell_underlines: vec![vec![None]],
            cell_alignments: vec![vec![ParagraphAlignment::Left]],
            plain_source_grid: false,
            row_heights_are_minimums: false,
            docx_table: None,
            native_cells: vec![vec![None]],
            source_cell_runs: Vec::new(),
            nested_tables: Vec::new(),
            tier_cut_edges: [None; 2],
            vertical_notice: None,
        }
    }

    /// 描画の XML から、図形の用紙の位置（EMU）と線の数を読む。
    fn placement(xml: &str) -> (Vec<i64>, usize) {
        let offsets = xml
            .split("<wp:posOffset>")
            .skip(1)
            .map(|rest| rest[..rest.find('<').unwrap()].parse().unwrap())
            .collect();
        (offsets, xml.matches("<wps:wsp>").count())
    }

    /// 縦長の縦書きのページは、上下の帯にある全幅の罫線（柱の下・欄外の上と段の枠の上下の辺）を
    /// 出し、段の境の罫線（`w:cols w:sep` が受け持つ）や表の辺は出さない。
    #[test]
    fn portrait_page_draws_head_and_foot_rules() {
        let parsed = document(vec![
            line(37.5, 785.0, 557.5, 785.0, 0.6),
            // 切れ端に分けて描いた欄外の罫線はつなぐ。
            line(37.5, 49.0, 300.0, 49.0, 0.36),
            line(300.0, 49.0, 557.5, 49.0, 0.36),
            // 段の枠の上の辺。
            line(46.0, 772.5, 549.0, 772.5, 0.36),
            // 段の境の罫線。
            line(46.0, 601.0, 549.0, 601.0, 0.36),
            // 両端に縦の線が接する、上の帯の表の辺。
            line(40.0, 765.0, 550.0, 765.0, 0.5),
            line(40.0, 700.0, 40.0, 765.0, 0.5),
            line(550.0, 700.0, 550.0, 765.0, 0.5),
        ]);
        let mut rotated = parsed.clone();
        rotated.pages[0].rotation = crate::vertical_pages::MARK + 4 * 360;
        let drawings = plan(
            &parsed,
            &HatchedBands::new(),
            &DottedRules::new(),
            &WavyHatching::new(),
            &Braces::new(),
        )
        .fit_to_page_layouts(&rotated)
        .drawings();
        let (offsets, shapes) = placement(&drawings[&0]);
        // 段の境の罫線も含む。
        assert_eq!(shapes, 4);
        // 左は 37.5pt、上は柱の下の罫線（842 - 785 = 57pt）。
        assert_eq!(offsets, vec![476_250, 723_900]);
    }

    /// 横書きのまま組む縦長のページ（官報 1106 の決算公告）も縦書きのページも、
    /// 段の境の全幅の罫線を出す。
    #[test]
    fn horizontal_portrait_page_also_draws_tier_rules() {
        let parsed = document(vec![
            line(37.5, 785.0, 557.5, 785.0, 0.6),
            line(46.0, 601.0, 549.0, 601.0, 0.36),
            line(46.0, 417.0, 549.0, 417.0, 0.36),
        ]);
        let horizontal = plan(
            &parsed,
            &HatchedBands::new(),
            &DottedRules::new(),
            &WavyHatching::new(),
            &Braces::new(),
        )
        .fit_to_page_layouts(&parsed);
        let xml = &horizontal.drawings()[&0];
        assert_eq!(placement(xml).1, 3);
        // LibreOffice は回していない背景の画像を字の背面の図形より後に描くので、字の前面に置く。
        assert!(xml.contains(r#"behindDoc="0""#));
        let mut rotated = parsed.clone();
        rotated.pages[0].rotation = crate::vertical_pages::MARK + 4 * 360;
        let vertical = plan(
            &parsed,
            &HatchedBands::new(),
            &DottedRules::new(),
            &WavyHatching::new(),
            &Braces::new(),
        )
        .fit_to_page_layouts(&rotated);
        let xml = &vertical.drawings()[&0];
        assert_eq!(placement(xml).1, 3);
        assert!(xml.contains(r#"behindDoc="1""#));
    }

    /// 縦書きのページは、段と段の字の間にある罫線を、原本の長さのまま用紙に固定した線で出す。見出しの帯
    /// をよけて途中から始まる線（官報 0044）も含み、段の中の線と表の辺は含まない。
    #[test]
    fn vertical_page_draws_the_rules_between_its_tiers() {
        let mut parsed = document(vec![
            line(37.5, 785.0, 557.5, 785.0, 0.6),
            // 1 段目と 2 段目の間（上から 241pt。1 段目の字の枠は 244pt まで）。見出しの帯の横から始まる。
            line(222.0, 601.0, 549.0, 601.0, 0.36),
            // 2 段目の中の線。
            line(46.0, 500.0, 549.0, 500.0, 0.36),
            // 2 段目と 3 段目の間（425pt）の、縦の線が接する表の辺。
            line(46.0, 417.0, 300.0, 417.0, 0.36),
            line(46.0, 417.0, 46.0, 500.0, 0.36),
        ]);
        // 2 段目の中の線を横切る縦の行。
        parsed.text_elements.push(text(300.0, 440.0, 308.0, 590.0));
        let mut rotated = parsed.clone();
        rotated.text_elements = [(68.0, 1290.0), (245.0, 695.0), (429.0, 100.0)]
            .map(|(x0, y0)| text(x0, y0, x0 + 176.0, y0 + 10.0))
            .to_vec();
        rotated.pages[0].width = 842.0;
        rotated.pages[0].height = 3.0 * 595.0;
        rotated.pages[0].rotation = crate::vertical_pages::MARK + 3 * 360;
        let rules = plan(
            &parsed,
            &HatchedBands::new(),
            &DottedRules::new(),
            &WavyHatching::new(),
            &Braces::new(),
        )
        .fit_to_page_layouts(&rotated);
        assert_eq!(rules.tier_pages(), std::collections::BTreeSet::from([0]));
        assert_eq!(placement(&rules.drawings()[&0]).1, 2);
        assert_eq!(rules.pages[&0].tiers[0].from, 222.0);
    }

    /// ページの罫線の図形の ID は、横組みの表の枠の ID の範囲と重ならない（官報 0012 は 1 ページに
    /// 両方を持ち、重なると Word が ID の重複とみなす）。
    #[test]
    fn page_rule_ids_stay_clear_of_upright_table_ids() {
        let parsed = document(vec![line(37.5, 785.0, 557.5, 785.0, 0.6)]);
        let mut rotated = parsed.clone();
        rotated.pages[0].rotation = crate::vertical_pages::MARK + 360;
        let drawings = plan(
            &parsed,
            &HatchedBands::new(),
            &DottedRules::new(),
            &WavyHatching::new(),
            &Braces::new(),
        )
        .fit_to_page_layouts(&rotated)
        .drawings();
        let xml = &drawings[&0];
        let id: u32 = xml
            .split_once("<wp:docPr id=\"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .and_then(|(id, _)| id.parse().ok())
            .expect("docPr id");
        let tables = crate::upright_table_frames::FIRST_DRAWING_ID;
        assert!(!(tables..tables + 10_000_000).contains(&id), "{id}");
    }

    /// 下の段に字が少なく 2 つの段を 1 段として組むページ（官報 0012）でも、字を横切らない長い罫線を
    /// 段の境の罫線として出す。短い線と、字を横切る線は出さない。
    #[test]
    fn long_rules_clear_of_text_are_drawn_inside_a_merged_tier() {
        let mut parsed = document(vec![
            line(37.5, 785.0, 557.5, 785.0, 0.6),
            line(46.0, 601.0, 549.0, 601.0, 0.36),
            line(46.0, 500.0, 549.0, 500.0, 0.36),
            line(46.0, 233.0, 200.0, 233.0, 0.36),
        ]);
        parsed.text_elements.push(text(300.0, 440.0, 308.0, 590.0));
        let mut rotated = parsed.clone();
        rotated.pages[0].rotation = crate::vertical_pages::MARK + 360;
        let rules = plan(
            &parsed,
            &HatchedBands::new(),
            &DottedRules::new(),
            &WavyHatching::new(),
            &Braces::new(),
        )
        .fit_to_page_layouts(&rotated);
        let drawn: Vec<f32> = rules.pages[&0].tiers.iter().map(|rule| rule.at).collect();
        assert_eq!(drawn, [601.0]);
    }

    /// 横に倒した横長のページは、左右の柱・欄外の縦の罫線と段の境の縦の罫線を出す。
    #[test]
    fn sideways_page_draws_margin_and_column_rules() {
        let parsed = sideways(vec![
            line(57.0, 37.5, 57.0, 557.5, 0.6),
            line(793.0, 37.5, 793.0, 557.5, 0.36),
            line(241.0, 46.0, 241.0, 549.0, 0.36),
            line(425.0, 46.0, 425.0, 549.0, 0.36),
            // 段の中の短い表の縦の線。
            line(700.0, 46.0, 700.0, 132.7, 0.36),
            // ページの上の外まで引いて、ページの縁で切れた表の線（官報 0186）。
            line(500.0, 46.0, 500.0, 595.0, 0.36),
        ]);
        let drawings = plan(
            &parsed,
            &HatchedBands::new(),
            &DottedRules::new(),
            &WavyHatching::new(),
            &Braces::new(),
        )
        .drawings();
        let (offsets, shapes) = placement(&drawings[&0]);
        assert_eq!(shapes, 4);
        // 左は 57pt、上は 595 - 557.5 = 37.5pt。
        assert_eq!(offsets, vec![723_900, 476_250]);
    }

    /// 表が辺として描く縦の線（官報 0023 の、行の線が届かない左右の列の辺）は出さない。
    #[test]
    fn rules_drawn_by_a_table_are_left_to_the_table() {
        let parsed = sideways(vec![
            line(57.0, 37.5, 57.0, 557.5, 0.6),
            line(69.5, 46.0, 69.5, 549.0, 0.36),
            line(780.5, 46.0, 780.5, 549.0, 0.36),
            line(793.0, 37.5, 793.0, 557.5, 0.36),
        ]);
        let tables = [table(69.5, 780.5, 46.0, 549.0)];
        let drawings = plan(
            &parsed,
            &HatchedBands::new(),
            &DottedRules::new(),
            &WavyHatching::new(),
            &Braces::new(),
        )
        .without_table_rules(&parsed, &tables)
        .drawings();
        let (offsets, shapes) = placement(&drawings[&0]);
        assert_eq!(shapes, 2);
        assert_eq!(offsets, vec![723_900, 476_250]);
    }

    /// 罫線は字の背面、ページの背景の画像（[`FLOATING_PICTURE_MARK`]）より前面に描く。
    #[test]
    fn rules_sit_above_the_page_background() {
        let parsed = document(vec![line(37.5, 785.0, 557.5, 785.0, 0.6)]);
        let xml = &plan(
            &parsed,
            &HatchedBands::new(),
            &DottedRules::new(),
            &WavyHatching::new(),
            &Braces::new(),
        )
        .drawings()[&0];
        let height: u32 = xml
            .split(r#"relativeHeight=""#)
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .and_then(|value| value.parse().ok())
            .unwrap();
        assert!(height > FLOATING_PICTURE_MARK);
        assert!(xml.contains(&format!(r#"relativeHeight="{height}" behindDoc="1""#)));
    }

    /// 縦長のページの見出しの帯（正誤表の「正　誤」の欄）の縦の罫線も、用紙に固定した線で出す。
    #[test]
    fn portrait_page_draws_heading_band_rules() {
        let mut parsed = document(vec![
            line(132.0, 53.0, 132.0, 229.0, 0.36),
            line(149.0, 53.0, 149.0, 229.0, 0.36),
        ]);
        parsed.text_elements.push(crate::ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
            page: 0,
            text: "正".into(),
            font_name: None,
            font_size: 9.0,
            fill_color: None,
            baseline_y: None,
            bounds: ParsedBounds {
                x0: 136.0,
                y0: 193.8,
                x1: 144.4,
                y1: 201.2,
            },
        });
        // 柱の下・欄外の罫線の無いページでも、組み方に合わせた後に帯が残る。
        let mut rotated = parsed.clone();
        rotated.pages[0].rotation = crate::vertical_pages::MARK + 4 * 360;
        let drawings = plan(
            &parsed,
            &HatchedBands::new(),
            &DottedRules::new(),
            &WavyHatching::new(),
            &Braces::new(),
        )
        .fit_to_page_layouts(&rotated)
        .drawings();
        let (offsets, shapes) = placement(&drawings[&0]);
        assert_eq!(shapes, 2);
        // 左は 132pt、上は 842 - 229 = 613pt。
        assert_eq!(offsets, vec![1_676_400, 7_785_100]);
    }

    /// わずかにずれた切れ端は、描いた位置の順によらず両端までつなぎ、離れた切れ端はつながない。
    #[test]
    fn slightly_offset_pieces_join_in_either_order() {
        let joined = |pieces: &[(f32, f32, f32)]| {
            let parsed = document(
                pieces
                    .iter()
                    .map(|&(y, x0, x1)| line(x0, y, x1, y, 0.36))
                    .collect(),
            );
            let mut spans = lines(&parsed, &parsed.pages[0], false)
                .iter()
                .map(|rule| (rule.from, rule.to))
                .collect::<Vec<_>>();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            spans
        };
        assert_eq!(
            joined(&[(57.0, 300.0, 550.0), (57.2, 50.0, 300.0)]),
            vec![(50.0, 550.0)]
        );
        // 後の切れ端が前の二つの間を埋める。
        assert_eq!(
            joined(&[
                (57.0, 50.0, 150.0),
                (57.0, 400.0, 550.0),
                (57.2, 150.0, 400.0)
            ]),
            vec![(50.0, 550.0)]
        );
        assert_eq!(
            joined(&[(57.0, 300.0, 550.0), (57.2, 50.0, 200.0)]),
            vec![(50.0, 200.0), (300.0, 550.0)]
        );
    }

    /// 柱の下・欄外の罫線の無いページの全幅の線（グラフの枠など）は段の境とみなさない。
    #[test]
    fn page_without_edge_rules_has_no_tier_rules() {
        let parsed = document(vec![
            line(46.0, 207.0, 549.0, 207.0, 0.9),
            line(46.0, 693.0, 549.0, 693.0, 0.9),
        ]);
        assert!(
            plan(
                &parsed,
                &HatchedBands::new(),
                &DottedRules::new(),
                &WavyHatching::new(),
                &Braces::new()
            )
            .fit_to_page_layouts(&parsed)
            .drawings()
            .is_empty()
        );
    }

    /// 段の境と決められない短い罫線しかない縦書きのページには描画を作らない。
    #[test]
    fn vertical_page_with_only_a_short_inner_rule_has_no_drawing() {
        let parsed = document(vec![line(46.0, 601.0, 200.0, 601.0, 0.36)]);
        let mut rotated = parsed.clone();
        rotated.pages[0].rotation = crate::vertical_pages::MARK + 4 * 360;
        assert!(
            plan(
                &parsed,
                &HatchedBands::new(),
                &DottedRules::new(),
                &WavyHatching::new(),
                &Braces::new()
            )
            .fit_to_page_layouts(&rotated)
            .drawings()
            .is_empty()
        );
    }
}
