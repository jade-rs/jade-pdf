//! 罫線用フォント（MFHSLine）の字で引いた下線・傍線を、添えた字の下線にする。
//!
//! 官報の改正の告示は、改正した字に下線（横組み）・傍線（縦組みの列の右）を引く。線は罫線用
//! フォントの字（U+E005 一重の下線、U+E02D 二重の下線、U+F5A23 縦の傍線など）を並べて描かれ、
//! 字の矩形は 4〜8pt の厚さがあるので罫線にはならない。字の形ごとに矩形の中の線の位置を
//! 表に持ち（原本を 1200dpi で描いて測った値）、線の側にある字をその線の範囲で分けて
//! `underline` を付ける。線は罫線・表の枠にしない（graphics に入れない）。

use super::*;

/// 線の字の形。
struct GlyphShape {
    /// 字（Pdfium の符号位置）。
    code: char,
    /// 8pt の字の矩形の、線に直交する向きの厚さ（pt）。同じ字でもフォントで矩形が違う。
    box_thickness: f32,
    /// 8pt の字の矩形の低い側の端（横の線は下端、縦の線は左端）から各線の中心までの距離（pt）。
    strokes: &'static [f32],
    /// 線を引いた字の族。字の側を決める。
    family: Family,
}

/// 線の字の族。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    /// 下線の字（U+E0xx）。字は線の上（縦に並べた、横倒しの横組みでは右）にある。
    Underline,
    /// 傍線の字（U+F5Axx）。字は線の左（横倒しのページで横に並べると下）にある。
    SideLine,
}

/// 測った線の字の形。
const SHAPES: &[GlyphShape] = &[
    GlyphShape {
        code: '\u{E005}',
        box_thickness: 7.0,
        strokes: &[4.0],
        family: Family::Underline,
    },
    GlyphShape {
        code: '\u{E005}',
        box_thickness: 8.0,
        strokes: &[3.04],
        family: Family::Underline,
    },
    GlyphShape {
        code: '\u{E02D}',
        box_thickness: 7.0,
        strokes: &[3.55, 4.51],
        family: Family::Underline,
    },
    GlyphShape {
        code: '\u{E02D}',
        box_thickness: 8.0,
        strokes: &[2.53, 3.49],
        family: Family::Underline,
    },
    GlyphShape {
        code: '\u{E02F}',
        box_thickness: 8.0,
        strokes: &[3.46, 4.48],
        family: Family::Underline,
    },
    GlyphShape {
        code: '\u{E007}',
        box_thickness: 8.0,
        strokes: &[3.98],
        family: Family::Underline,
    },
    GlyphShape {
        code: '\u{F5A23}',
        box_thickness: 4.24,
        strokes: &[4.0],
        family: Family::SideLine,
    },
    GlyphShape {
        code: '\u{F5A4B}',
        box_thickness: 4.72,
        strokes: &[3.5, 4.52],
        family: Family::SideLine,
    },
    GlyphShape {
        code: '\u{F5A21}',
        box_thickness: 3.36,
        strokes: &[3.04],
        family: Family::SideLine,
    },
];

/// 矩形の厚さを同じ形とみなす差（pt、8pt の字で）。
const THICKNESS_TOLERANCE_PT: f32 = 0.2;
/// 線から字の矩形の端までの最大の距離（字の大きさ比）。官報は 0.6〜3.5pt。
const MAX_GAP_EM: f32 = 0.5;
/// 線が字の矩形に入り込んでよい量（字の大きさ比）。
const MAX_OVERLAP_EM: f32 = 0.2;
/// 同じ行の字とみなす、最も近い字との行の中心の差（字の大きさ比）。
const SAME_ROW_EM: f32 = 0.3;
/// 線の字の並びを 1 本につなぐ、線の位置の差（pt）。
const JOIN_OFFSET_PT: f32 = 0.3;
/// 線の字の並びを 1 本につなぐ、途切れの長さ（pt）。
const JOIN_GAP_PT: f32 = 1.0;
/// 字の送りで位置を推定する、文字片の長さの送りの和に対する最小の比。
const NOMINAL_FIT_RATIO: f32 = 0.8;
/// 線の始まりを閉じの約物（「、」）からとみなす、約物の送りの頭からの最大の位置（送りの比）。
/// 約物の字の形は送りの前半にあり、線がその後から始まれば約物は線の外（官報 0291）。
const CLOSING_HEAD_RATIO: f32 = 0.25;
/// ルビとみなす、本文の字の大きさに対する字の大きさの最大の比（ルビは本文の半分）。
const RUBY_SIZE_RATIO: f32 = 0.6;
/// 1 字の矩形を正方形とみなす縦横の差（pt）。
const SQUARE_PT: f32 = 0.5;

/// 字の並びから得た線の 1 本（表示座標）。
#[derive(Debug, Clone, PartialEq)]
struct GlyphLine {
    /// ページ番号。
    page: usize,
    /// 線が横なら true、縦なら false。
    horizontal: bool,
    /// 字に最も近い線の中心の、線に直交する座標（横の線は y、縦の線は x）。
    at: f32,
    /// 線に沿った範囲（横の線は x、縦の線は y）。
    span: (f32, f32),
    /// 字のある向き（線に直交する座標が増える向きなら 1、減る向きなら -1）。
    toward: f32,
    /// 線の本数。
    underline: TextUnderline,
    /// 字の大きさ（pt）。
    font_size: f32,
    /// 線を描いた字の文字片の位置。
    sources: Vec<usize>,
}

/// 字で引いた下線・傍線を、添えた字の `underline` にし、線の字を本文から除く。
///
/// 隣に字の無い線の字（区切りの点線・枠など）は残し、これまでどおり後の処理に任せる。
pub(super) fn attach(parsed: &mut ParsedDocument, spacing: &SourceCharacterSpacing) {
    attach_with(parsed, &|text| draws_of(spacing, text));
}

/// 描画ごとの最初の字の位置と、表示座標の横の範囲。
type Draws = Vec<(usize, (f32, f32))>;

/// 原本の描画の始まりの記録から、文字片の描画ごとの範囲を得る。
///
/// 描画の矩形が無ければ、描画の範囲は次の描画の始まり（最後は文字片の右端）まで。
fn draws_of(spacing: &SourceCharacterSpacing, text: &ParsedTextElement) -> Option<Draws> {
    let starts = spacing.draw_starts(text)?;
    let boxes = spacing.draw_boxes(text);
    let end = normalized_bounds(text.bounds).x1;
    starts
        .iter()
        .enumerate()
        .map(|(index, &(from, x))| {
            let range = match boxes.and_then(|boxes| boxes.get(index)) {
                Some(&bounds) => {
                    let bounds = normalized_bounds(bounds);
                    (bounds.x0, bounds.x1)
                }
                None => (x, starts.get(index + 1).map_or(end, |next| next.1)),
            };
            Some((usize::try_from(from).ok()?, range))
        })
        .collect()
}

/// [`attach`] の本体。`draws` は文字片の描画ごとの範囲（分からなければ None）。
fn attach_with(parsed: &mut ParsedDocument, draws: &dyn Fn(&ParsedTextElement) -> Option<Draws>) {
    let lines = joined(
        parsed
            .text_elements
            .iter()
            .enumerate()
            .flat_map(|(index, text)| glyph_lines(index, text))
            .collect(),
    );
    if lines.is_empty() {
        return;
    }
    let mut consumed = BTreeSet::new();
    let mut marks = Vec::<(usize, (f32, f32), bool, TextUnderline)>::new();
    for line in &lines {
        // 1 字の向きの候補のうち、先に字に添えた方だけを使う。
        if line.sources.iter().any(|source| consumed.contains(source)) {
            continue;
        }
        let decorated = decorated_texts(parsed, line);
        if decorated.is_empty() {
            continue;
        }
        consumed.extend(line.sources.iter().copied());
        marks.extend(
            decorated
                .into_iter()
                .map(|index| (index, line.span, line.horizontal, line.underline)),
        );
    }
    if consumed.is_empty() {
        return;
    }
    let mut by_text = BTreeMap::<usize, Vec<((f32, f32), bool, TextUnderline)>>::new();
    for (index, span, horizontal, underline) in marks {
        by_text
            .entry(index)
            .or_default()
            .push((span, horizontal, underline));
    }
    let texts = std::mem::take(&mut parsed.text_elements);
    for (index, text) in texts.into_iter().enumerate() {
        if consumed.contains(&index) {
            continue;
        }
        match by_text.get(&index) {
            Some(spans) => {
                let draws = draws(&text);
                let ranges = draws
                    .iter()
                    .flatten()
                    .map(|&(at, (x0, x1))| (at as u32, (x0, Some(x1))))
                    .collect::<Vec<_>>();
                let mut pieces = underlined_pieces(text, spans, draws);
                // 線の手前で分けた文字片の右端は、線の始まりではなく最後の字の終わり（官報 1065）。
                if pieces.len() > 1 {
                    for piece in &mut pieces {
                        super::inner_wide_gaps::measure_piece(piece, &ranges);
                    }
                }
                parsed.text_elements.extend(pieces);
            }
            None => parsed.text_elements.push(text),
        }
    }
}

/// 線の字だけの文字片を線にする。
///
/// 1 字の正方形の矩形（U+E007 など）は向きが分からないので、横と縦の両方の候補を返す。
fn glyph_lines(index: usize, text: &ParsedTextElement) -> Vec<GlyphLine> {
    if !text
        .font_name
        .as_deref()
        .is_some_and(|font| font.contains("Line"))
    {
        return Vec::new();
    }
    let mut chars = text.text.chars().filter(|ch| !ch.is_whitespace());
    let Some(code) = chars.next() else {
        return Vec::new();
    };
    let single = chars.clone().next().is_none();
    if chars.any(|ch| ch != code) {
        return Vec::new();
    }
    let bounds = normalized_bounds(text.bounds);
    let (width, height) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
    let size = text.font_size.max(1.0);
    let scale = size / 8.0;
    let shape_for = |thickness: f32| {
        SHAPES.iter().find(|shape| {
            shape.code == code
                && (thickness - shape.box_thickness * scale).abs() <= THICKNESS_TOLERANCE_PT * scale
        })
    };
    // 字を並べた向きは長い辺の向き。1 字の正方形の矩形は両方の向きを候補にする（横が先）。
    let orientations: &[bool] = if single && (width - height).abs() < SQUARE_PT {
        &[true, false]
    } else if width > height {
        &[true]
    } else {
        &[false]
    };
    orientations
        .iter()
        .filter_map(|&horizontal| {
            let shape = shape_for(if horizontal { height } else { width })?;
            // 下線の字は線の座標の増える側（横の線の上・縦の線の右）、傍線の字は減る側に字がある。
            let toward = match shape.family {
                Family::Underline => 1.0,
                Family::SideLine => -1.0,
            };
            let low = if horizontal { bounds.y0 } else { bounds.x0 };
            let strokes = shape.strokes.iter().map(|offset| low + offset * scale);
            let at = if toward > 0.0 {
                strokes.fold(f32::NEG_INFINITY, f32::max)
            } else {
                strokes.fold(f32::INFINITY, f32::min)
            };
            Some(GlyphLine {
                page: text.page,
                horizontal,
                at,
                span: if horizontal {
                    (bounds.x0, bounds.x1)
                } else {
                    (bounds.y0, bounds.y1)
                },
                toward,
                underline: if shape.strokes.len() > 1 {
                    TextUnderline::Double
                } else {
                    TextUnderline::Single
                },
                font_size: size,
                sources: vec![index],
            })
        })
        .collect()
}

/// 同じ位置で続く（重なる）線の字の並びを 1 本にする。
fn joined(mut lines: Vec<GlyphLine>) -> Vec<GlyphLine> {
    // 横の線を先に並べる（1 字の正方形の候補は横を先に字に添える）。
    lines.sort_by(|a, b| {
        (a.page, !a.horizontal, a.underline)
            .cmp(&(b.page, !b.horizontal, b.underline))
            .then(a.at.total_cmp(&b.at))
            .then(a.span.0.total_cmp(&b.span.0))
    });
    let mut out: Vec<GlyphLine> = Vec::new();
    for line in lines {
        if let Some(last) = out.iter_mut().rev().find(|last| {
            last.page == line.page
                && last.horizontal == line.horizontal
                && last.underline == line.underline
                && last.toward == line.toward
                && (last.at - line.at).abs() <= JOIN_OFFSET_PT
                && line.span.0 <= last.span.1 + JOIN_GAP_PT
                && line.span.1 >= last.span.0 - JOIN_GAP_PT
        }) {
            last.span = (last.span.0.min(line.span.0), last.span.1.max(line.span.1));
            last.sources.extend(line.sources);
            continue;
        }
        out.push(line);
    }
    out
}

/// 文字片の、線に沿った範囲と線に直交する範囲。
fn extents(text: &ParsedTextElement, line: &GlyphLine) -> ((f32, f32), (f32, f32)) {
    let bounds = normalized_bounds(text.bounds);
    if line.horizontal {
        ((bounds.x0, bounds.x1), (bounds.y0, bounds.y1))
    } else {
        ((bounds.y0, bounds.y1), (bounds.x0, bounds.x1))
    }
}

/// 線の字の側で、線に沿って重なる、最も近い行の字の文字片。
fn decorated_texts(parsed: &ParsedDocument, line: &GlyphLine) -> Vec<usize> {
    let size = line.font_size;
    // 線の側で線に沿って重なる字（線に入り込む量は MAX_OVERLAP_EM まで）と、線からの距離。
    let beside = parsed
        .text_elements
        .iter()
        .enumerate()
        .filter(|(_, text)| text.page == line.page && is_body_text(text))
        .filter_map(|(index, text)| {
            let (along, across) = extents(text, line);
            let overlap = along.1.min(line.span.1) - along.0.max(line.span.0);
            let gap = if line.toward > 0.0 {
                across.0 - line.at
            } else {
                line.at - across.1
            };
            (overlap >= (0.5 * size).min(along.1 - along.0) - 0.01 && gap >= -MAX_OVERLAP_EM * size)
                .then_some((index, gap, (across.0 + across.1) / 2.0))
        })
        .collect::<Vec<_>>();
    let beside = without_ruby(parsed, line, beside);
    let Some(&(_, _, row)) = beside
        .iter()
        .filter(|(_, gap, _)| *gap <= MAX_GAP_EM * size)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    else {
        return Vec::new();
    };
    // 最も近い字と同じ行（行の中心が近い）の字。線は行の中の幅の広い字（縦の行の横倒しの
    // 「MHz」・縦中横の番号）の外に引かれ、ほかの字からは離れることがある（官報 0831）。
    beside
        .into_iter()
        .filter(|(_, _, center)| (center - row).abs() <= SAME_ROW_EM * size)
        .map(|(index, ..)| index)
        .collect()
}

/// 線と本文の字の間のルビを候補から除き、ルビを振った本文の字にルビの線からの距離を移す。
///
/// 線はルビの外に引かれ、本文の字から離れる（官報 0058「按」の「あん」・1093「腔」の「くう」）。
/// ルビは、線の側で本文の字に接し（間は本文の字の大きさの半分まで）、線に沿って本文の字と重なる、
/// 本文の字の大きさの [`RUBY_SIZE_RATIO`] 以下の字。`beside` は（文字片の位置、線からの距離、
/// 行の中心）。
fn without_ruby(
    parsed: &ParsedDocument,
    line: &GlyphLine,
    beside: Vec<(usize, f32, f32)>,
) -> Vec<(usize, f32, f32)> {
    let base_of = |ruby: usize, ruby_gap: f32| {
        let ruby_text = &parsed.text_elements[ruby];
        let (ruby_along, ruby_across) = extents(ruby_text, line);
        beside.iter().position(|&(base, base_gap, _)| {
            let base_text = &parsed.text_elements[base];
            let (base_along, _) = extents(base_text, line);
            let size = base_text.font_size.max(1.0);
            ruby_text.font_size <= RUBY_SIZE_RATIO * size
                && base_gap > ruby_gap
                && base_gap - ruby_gap <= ruby_across.1 - ruby_across.0 + 0.5 * size
                && base_along.1.min(ruby_along.1) > base_along.0.max(ruby_along.0)
        })
    };
    let mut gaps = beside.iter().map(|&(_, gap, _)| gap).collect::<Vec<_>>();
    let mut ruby = vec![false; beside.len()];
    for (position, &(index, gap, _)) in beside.iter().enumerate() {
        if let Some(base) = base_of(index, gap) {
            ruby[position] = true;
            gaps[base] = gaps[base].min(gap);
        }
    }
    beside
        .into_iter()
        .zip(gaps)
        .zip(ruby)
        .filter(|(_, ruby)| !ruby)
        .map(|(((index, _, center), gap), _)| (index, gap, center))
        .collect()
}

/// 本文の字の文字片か（罫線用フォントの字・字に戻せない私用領域の字だけの文字片を除く）。
///
/// 線を引く時点では私用領域の字はまだ戻していないので、DynaFont の私用領域の字（丸数字の
/// 「①」など）は字に戻せるかで本文の字とみる。
fn is_body_text(text: &ParsedTextElement) -> bool {
    let body = text.text.trim();
    !body.is_empty()
        && !text
            .font_name
            .as_deref()
            .is_some_and(|font| font.contains("Line"))
        && body.chars().any(|ch| {
            !('\u{E000}'..='\u{F8FF}').contains(&ch) || dynafont_private_use_glyph(ch).is_some()
        })
}

/// 文字片を線の範囲の端で分け、線の範囲の中の片に `underline` を付ける。
fn underlined_pieces(
    text: ParsedTextElement,
    spans: &[((f32, f32), bool, TextUnderline)],
    draws: Option<Draws>,
) -> Vec<ParsedTextElement> {
    let Some(&(_, horizontal, _)) = spans.first() else {
        return vec![text];
    };
    let bounds = normalized_bounds(text.bounds);
    // 縦の線に添う字は、上から下へ読む向きを x にした座標で分ける（回した縦書きの行と同じ）。
    let to_flow = |b: ParsedBounds| {
        if horizontal {
            b
        } else {
            ParsedBounds {
                x0: -b.y1,
                y0: b.x0,
                x1: -b.y0,
                y1: b.x1,
            }
        }
    };
    let from_flow = |b: ParsedBounds| {
        if horizontal {
            b
        } else {
            ParsedBounds {
                x0: b.y0,
                y0: -b.x1,
                x1: b.y1,
                y1: -b.x0,
            }
        }
    };
    let flow_span = |(start, end): (f32, f32)| {
        if horizontal {
            (start, end)
        } else {
            (-end, -start)
        }
    };
    let spans = spans
        .iter()
        .filter(|(_, line_horizontal, _)| *line_horizontal == horizontal)
        .map(|(span, _, underline)| (flow_span(*span), *underline))
        .collect::<Vec<_>>();
    let flow = to_flow(bounds);
    let chars = text.text.chars().collect::<Vec<_>>();
    // 描画ごとの範囲は横書きの文字片の表示座標なので、横の線に添う字だけに使う。
    let drawn = draws
        .filter(|_| horizontal)
        .and_then(|draws| drawn_cells(&chars, (flow.x0, flow.x1), &draws));
    // 片を置く位置は、描画の範囲が分かれば字の位置、ほかは文字片の長さを字の幅の比で分けた位置
    // （字の送りは字の大きさと座標の縮尺がずれる文字片があり、行の始まりを動かす。官報 0057）。
    let placed = drawn
        .clone()
        .unwrap_or_else(|| spread(&chars, (flow.x0, flow.x1)));
    let cells =
        drawn.unwrap_or_else(|| char_cells(&chars, (flow.x0, flow.x1), text.font_size.max(1.0)));
    // 文字片の中にある線の範囲の端で、その端に最も近い字の境で分ける。文字片の端に最も近い
    // 端（文字片を覆う線）では分けない。
    let mut cuts = spans
        .iter()
        .flat_map(|((start, end), _)| [(*start, true), (*end, false)])
        .map(|(boundary, opens)| (nearest_boundary(&cells, boundary), boundary, opens))
        .filter(|(cut, ..)| (1..chars.len()).contains(cut))
        // 数字・欧字の語（「0.15」）の中では分けず、近い方の語の端で分ける。
        .map(|(cut, boundary, opens)| {
            let in_word = |at: usize| {
                at > 0 && at < chars.len() && is_word(chars[at - 1]) && is_word(chars[at])
            };
            if !in_word(cut) {
                return (cut, boundary, opens);
            }
            let start = (0..cut).rev().find(|&at| !in_word(at)).unwrap_or(0);
            let end = (cut..=chars.len())
                .find(|&at| !in_word(at))
                .unwrap_or(chars.len());
            (
                if cut - start <= end - cut { start } else { end },
                boundary,
                opens,
            )
        })
        // 閉じの約物（、。」）など）・空白は前の字に付ける。ただし線の始まりが閉じの約物の送りの
        // 頭（字の形のある前半の、さらに前半）にあれば、線はその約物から引かれている（次の行へ
        // 続く線の始まりの「、」。官報 0144）。
        .map(|(mut cut, boundary, opens)| {
            let at_head =
                |&(start, end): &(f32, f32)| boundary <= start + CLOSING_HEAD_RATIO * (end - start);
            if opens && chars.get(cut).is_some_and(|&ch| is_closing(ch)) && at_head(&cells[cut]) {
                return cut;
            }
            while cut < chars.len() && (is_closing(chars[cut]) || chars[cut].is_whitespace()) {
                cut += 1;
            }
            cut
        })
        .collect::<Vec<_>>();
    cuts.extend([0, chars.len()]);
    cuts.sort_unstable();
    cuts.dedup();
    // 縦組みでは約物・空白だけの片を行の途中に作らない（詰めた「」、」の位置は字数から推定
    // できず、約物だけの片が行の後ろへ回る）。その境では分けず、前の片に付ける。ただし文字片の
    // 頭の開きの括弧だけの片（傍線の始まる前の「（」）は、次の片の前に置かれるので残す（頭の
    // 「、」だけの片は行の後ろへ回る。官報 0497）。文字片の最後の片はもともと行の後ろにある
    // （行の最後の「、」だけの傍線。官報 1199）。横組みの約物だけの片は動かない（官報 0121）。
    let refused = |from: usize, to: usize| {
        !horizontal
            && to < chars.len()
            && chars[from..to].iter().all(|&ch| is_mark(ch))
            && !(from == 0 && chars[..to].iter().all(|&ch| is_opening(ch)))
    };
    while let Some(position) = (1..cuts.len().saturating_sub(1)).find(|&position| {
        refused(cuts[position - 1], cuts[position]) || refused(cuts[position], cuts[position + 1])
    }) {
        cuts.remove(position);
    }
    // 片の字の半分以上を同じ本数の線（どの線でもよい）が覆う、本数の多い方。線ごとに数えると、
    // 語ごとの線の下の片をまとめた片はどの線も半分に届かず、まとめた語の下線が消える。
    let underline_of = |from: usize, to: usize| {
        [TextUnderline::Double, TextUnderline::Single]
            .into_iter()
            .find(|&kind| {
                let covered = cells[from..to]
                    .iter()
                    .filter(|(a, b)| {
                        spans.iter().any(|((start, end), underline)| {
                            *underline == kind && b.min(*end) - a.max(*start) >= 0.5 * (b - a)
                        })
                    })
                    .count();
                2 * covered >= to - from
            })
    };
    // 下線の同じ片の境では分けない（文字片を覆う線の中で別の線の端が括弧の後に来る官報 0350
    // 「（ラッフ」。分けた括弧だけの片は前に空きが補われる）。
    while let Some(position) = (1..cuts.len().saturating_sub(1)).find(|&position| {
        underline_of(cuts[position - 1], cuts[position])
            == underline_of(cuts[position], cuts[position + 1])
    }) {
        cuts.remove(position);
    }
    let last = cuts.len().saturating_sub(2);
    cuts.windows(2)
        .enumerate()
        .map(|(piece, pair)| {
            let (from, to) = (pair[0], pair[1]);
            // 片は分けた字の始まりで接して並べ、元の文字片の範囲を隙間なく分ける（片の間を
            // 空けると、横組みの行の組み立てが離れた片を別の行にする。官報 1218）。
            let boundary = |at: usize| placed[at].0.clamp(flow.x0, flow.x1);
            let x0 = if piece == 0 { flow.x0 } else { boundary(from) };
            let x1 = if piece == last {
                flow.x1
            } else {
                boundary(to).max(x0)
            };
            ParsedTextElement {
                bounds: from_flow(ParsedBounds { x0, x1, ..flow }),
                text: chars[from..to].iter().collect(),
                underline: underline_of(from, to).max(text.underline),
                ..text.clone()
            }
        })
        .collect()
}

/// 字の境のうち、線の端に最も近いもの（0 は最初の字の前、字数は最後の字の後）。字の間が空いて
/// いれば、その空きの中の線の端はその境に最も近い。
fn nearest_boundary(cells: &[(f32, f32)], at: f32) -> usize {
    let distance = |index: usize| {
        let low = if index == 0 {
            cells[0].0
        } else {
            cells[index - 1].1
        };
        let high = cells.get(index).map_or(low, |cell| cell.0);
        let (low, high) = (low.min(high), low.max(high));
        (low - at).max(at - high).max(0.0)
    };
    (0..=cells.len())
        .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
        .unwrap_or(0)
}

/// 描画ごとの範囲（表の行の見出しと金額の間の空き）を描画の字で分けた、字ごとの範囲。
/// 描画の字の位置が文字片の字と合わなければ None。
fn drawn_cells(
    chars: &[char],
    (start, end): (f32, f32),
    draws: &[(usize, (f32, f32))],
) -> Option<Vec<(f32, f32)>> {
    let valid = draws.first().is_some_and(|draw| draw.0 == 0)
        && draws.windows(2).all(|pair| pair[0].0 < pair[1].0)
        && draws.last().is_some_and(|draw| draw.0 < chars.len());
    valid.then(|| {
        draws
            .iter()
            .enumerate()
            .flat_map(|(index, &(from, (x0, x1)))| {
                let to = draws.get(index + 1).map_or(chars.len(), |next| next.0);
                spread(&chars[from..to], (x0.max(start), x1.min(end)))
            })
            .collect()
    })
}

/// 描画の分からない文字片の、字ごとの流れの向きの範囲の推定。
///
/// - 片方の端の字が約物なら、もう片方の端から字の送り（[`advances_em`]）で並べる。約物の字の
///   矩形は字の形だけで送りより短く、詰めて組んだ約物（「、「」）は 1 em に満たない。
/// - 見出しと金額を離して描いた文字片（送りの和より長く、数字の語で終わるもの）は、見出しを
///   左の端から、金額を右の端から字の送りで並べる（間は描かれていない空き）。
/// - ほかは文字片の長さを字の幅の比で分ける。
fn char_cells(chars: &[char], (start, end): (f32, f32), size: f32) -> Vec<(f32, f32)> {
    if chars.is_empty() {
        return Vec::new();
    }
    if let Some(cells) = label_and_amount_cells(chars, (start, end), size) {
        return cells;
    }
    // 空白は送りに数えず、端の字の判定にも使わない（抽出が字の重なりに補った空白）。
    let loose = |ch: Option<&char>| ch.is_some_and(|&ch| is_mark(ch));
    let first = chars.iter().find(|ch| !ch.is_whitespace());
    let last = chars.iter().rev().find(|ch| !ch.is_whitespace());
    let advances = advances_em(chars)
        .into_iter()
        .map(|em| em * size)
        .collect::<Vec<_>>();
    let nominal = advances.iter().sum::<f32>();
    // 送りの和が文字片の長さと合わない文字片（縦中横の数字・字間を空けた字）は比で分ける。
    let fits = end - start >= NOMINAL_FIT_RATIO * nominal && end - start <= nominal + 0.5 * size;
    match (loose(first), loose(last)) {
        (false, true) if fits => {
            let mut x = start;
            advances
                .iter()
                .map(|advance| {
                    let cell = (x, x + advance);
                    x = cell.1;
                    cell
                })
                .collect()
        }
        (true, false) if fits => {
            let mut x = end;
            let mut cells = advances
                .iter()
                .rev()
                .map(|advance| {
                    let cell = (x - advance, x);
                    x = cell.0;
                    cell
                })
                .collect::<Vec<_>>();
            cells.reverse();
            cells
        }
        _ => spread(chars, (start, end)),
    }
}

/// 見出しと、離して右に描いた金額（「経常収益合計　　160,111,449,535」）の字ごとの範囲。
///
/// 文字片が見出しと数字の語（[`is_word`]、数字を含む）に分かれ、長さが送りの和より字の大きさの
/// 1 字分を超えて長いときだけ。見出しは左の端から、金額は右の端から字の送りで並べる。数字と
/// 桁区切りの送りは半角（0.5em）とする。
fn label_and_amount_cells(
    chars: &[char],
    (start, end): (f32, f32),
    size: f32,
) -> Option<Vec<(f32, f32)>> {
    let split = chars.iter().rposition(|&ch| !is_word(ch))? + 1;
    let (label, amount) = chars.split_at(split);
    if label.iter().all(|ch| ch.is_whitespace()) || !amount.iter().any(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let advances = advances_em(label)
        .into_iter()
        .chain(amount.iter().map(|_| 0.5))
        .map(|em| em * size)
        .collect::<Vec<_>>();
    if end - start <= advances.iter().sum::<f32>() + size {
        return None;
    }
    let mut x = start;
    let mut cells = advances[..split]
        .iter()
        .map(|advance| {
            let cell = (x, x + advance);
            x = cell.1;
            cell
        })
        .collect::<Vec<_>>();
    let mut x = end - advances[split..].iter().sum::<f32>();
    cells.extend(advances[split..].iter().map(|advance| {
        let cell = (x, x + advance);
        x = cell.1;
        cell
    }));
    Some(cells)
}

/// 字ごとの送り（em）。全角 1、半角 0.5、空白 0。続けて組んだ約物（「」、「」「）、（」）は
/// 詰めて組まれるので、空白を除いて 2 字以上続く約物はそれぞれ 0.5。
fn advances_em(chars: &[char]) -> Vec<f32> {
    let printed = chars
        .iter()
        .enumerate()
        .filter(|(_, ch)| !ch.is_whitespace())
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    let mut advances = chars
        .iter()
        .map(|&ch| {
            if ch.is_whitespace() {
                0.0
            } else if ch.is_ascii() || ('\u{FF61}'..='\u{FF9F}').contains(&ch) {
                0.5
            } else {
                1.0
            }
        })
        .collect::<Vec<f32>>();
    for pair in printed.windows(2) {
        if is_mark(chars[pair[0]]) && is_mark(chars[pair[1]]) {
            for &index in pair {
                advances[index] = advances[index].min(0.5);
            }
        }
    }
    advances
}

/// 範囲を字の幅の比で分けた、字ごとの範囲。字の位置は分からないので、全角を 1 em、半角の空白を
/// 0.3 em、ほかの半角の字を 0.55 em とする。
fn spread(chars: &[char], (start, end): (f32, f32)) -> Vec<(f32, f32)> {
    let widths = chars
        .iter()
        .map(|&ch| {
            if ch == ' ' {
                0.3
            } else if ch.is_ascii() || ('\u{FF61}'..='\u{FF9F}').contains(&ch) {
                0.55
            } else {
                1.0
            }
        })
        .collect::<Vec<f32>>();
    let total = widths.iter().sum::<f32>().max(f32::EPSILON);
    let scale = (end - start) / total;
    let mut x = start;
    widths
        .iter()
        .map(|width| {
            let cell = (x, x + width * scale);
            x = cell.1;
            cell
        })
        .collect()
}

/// 約物・空白の字か。CJK の記号の区画の字のうち、字として読む「〃」「々」「〆」「〇」「〻」は
/// 除く（官報 0781「〇・五九」、0556「〃」）。
fn is_mark(ch: char) -> bool {
    ch.is_whitespace()
        || ch.is_ascii_punctuation()
        || (('\u{3000}'..='\u{303F}').contains(&ch)
            && !matches!(ch, '〃' | '々' | '〆' | '〇' | '〻'))
        || matches!(
            ch,
            '（' | '）'
                | '，'
                | '．'
                | '：'
                | '；'
                | '！'
                | '？'
                | '［'
                | '］'
                | '｛'
                | '｝'
                | '・'
        )
}

/// 数字・欧字の語の字か（「1,120」「0.15」の桁区切り・小数点を含む）。
fn is_word(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(ch, '.' | ',')
        // 字に戻す前の DynaFont の小数点・桁区切り（U+EA74・U+EA75）。
        || dynafont_private_use_glyph(ch).is_some_and(|glyph| glyph == "." || glyph == ",")
}

/// 前の字に付く閉じの約物か。
fn is_closing(ch: char) -> bool {
    matches!(
        ch,
        '、' | '。'
            | '，'
            | '．'
            | '」'
            | '』'
            | '）'
            | '］'
            | '｝'
            | '〕'
            | '〉'
            | '》'
            | '】'
            | ')'
            | ']'
            | ','
            | '.'
    )
}

/// 後の字に付く開きの約物か。
fn is_opening(ch: char) -> bool {
    matches!(
        ch,
        '「' | '『' | '（' | '［' | '｛' | '〔' | '〈' | '《' | '【' | '(' | '['
    )
}

#[cfg(test)]
#[path = "glyph_underlines_tests.rs"]
mod tests;
