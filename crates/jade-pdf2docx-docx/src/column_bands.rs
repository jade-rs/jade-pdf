//! ページを縦に区切る長い罫線（段の区切り線）で、本文の段を分ける。
//!
//! 官報のように段を縦罫線で区切るページでは、同じ高さの左右の行を交互に読むと
//! 本文が混ざる。区切り線より左の段を先に、右の段を後に読む。

use super::*;

/// 段の区切りとみなす縦罫線の、ページの高さに対する最小の長さ。これより短い区切り（下に段を
/// またぐ囲みがあるページなど。官報 0341・0477）は、[`partial_band_rules`] の一部の高さの
/// 区切りとして扱う。
const MIN_RULE_HEIGHT_RATIO: f32 = 0.7;
/// ページの左右端からこの割合の内側にある罫線だけを区切りとみなす（用紙の端の線を除く）。
/// 外枠の外に縦書きの見出しを置くページでは、外枠も見出しと本文の区切りになる。
const EDGE_MARGIN_RATIO: f32 = 0.05;
/// 近い区切り線（二重線・三重線）をまとめる距離（pt）。
const RULE_CLUSTER_PT: f32 = 25.0;
/// 区切りの両側に必要な文字片の数。
const MIN_TEXTS_PER_SIDE: usize = 5;
/// ページ全体を覆う画像に本文を描いたページで、区切りの両側に必要な文字片の数（段の本文は画像で、
/// 字は段の見出しだけのことがある。官報 0817）。
const MIN_TEXTS_PER_SIDE_OVER_IMAGE: usize = 1;

/// 段の区切りになる縦罫線と、罫線の無い段組みの長い段間。
fn edge_rules(
    parsed: &ParsedDocument,
    page: usize,
    tables: &[PositionedTable],
) -> Vec<ParsedBounds> {
    let rules = ruled_edges(parsed, page, tables);
    if !rules.is_empty() {
        return rules;
    }
    let height = page_height(parsed, page).unwrap_or(f32::INFINITY);
    object_column_gutters::gutters(parsed, page, tables)
        .into_iter()
        .filter(|gutter| gutter.y1 - gutter.y0 >= MIN_RULE_HEIGHT_RATIO * height)
        .collect()
}

/// 罫線で区切らないページの、表や画像を置いた段の段間。
pub(super) fn unruled_gutters(
    parsed: &ParsedDocument,
    page: usize,
    tables: &[PositionedTable],
) -> Vec<ParsedBounds> {
    if ruled_edges(parsed, page, tables).is_empty() {
        object_column_gutters::gutters(parsed, page, tables)
    } else {
        Vec::new()
    }
}

/// 段の区切りになる縦罫線（枠の間の溝を含む）。表の中の罫線は区切りにしない。
fn ruled_edges(
    parsed: &ParsedDocument,
    page: usize,
    tables: &[PositionedTable],
) -> Vec<ParsedBounds> {
    let Some(parsed_page) = parsed
        .pages
        .iter()
        .find(|candidate| candidate.page_number == page)
    else {
        return Vec::new();
    };
    let (width, height) = parsed_page_display_size_points(parsed_page);
    joined_segments(
        parsed
            .graphics
            .iter()
            .filter(|graphic| graphic.page == page)
            .map(|graphic| normalized_bounds(graphic.bounds))
            .filter(is_vertical_line)
            .collect(),
    )
    .into_iter()
    .chain(frame_gutters(parsed, page, height))
    .filter(|bounds| bounds.y1 - bounds.y0 >= MIN_RULE_HEIGHT_RATIO * height)
    .filter(|bounds| {
        bounds.x0 > EDGE_MARGIN_RATIO * width && bounds.x0 < (1.0 - EDGE_MARGIN_RATIO) * width
    })
    .filter(|bounds| {
        // 縦書きの公告のセルの表（罫線の無い範囲）の脇の区切りの破線は、段の区切りにする。
        !tables.iter().any(|table| {
            let area = normalized_bounds(table.bounds);
            table.page == page
                && table.vertical_notice.is_none()
                && bounds.x0 > area.x0 - 2.0
                && bounds.x0 < area.x1 + 2.0
                && bounds.y0 < area.y1
                && bounds.y1 > area.y0
        })
    })
    .collect()
}

/// 同じ x で上下に続けて引いた縦罫線の切れ端（官報の新旧対照表の区切りは、行の範囲ごとに
/// 何本かに分けて引かれる）を 1 本にする。
fn joined_segments(mut segments: Vec<ParsedBounds>) -> Vec<ParsedBounds> {
    segments.sort_by(|a, b| a.x0.total_cmp(&b.x0).then(a.y0.total_cmp(&b.y0)));
    let mut joined = Vec::new();
    let mut remaining = segments.as_mut_slice();
    while let Some(first) = remaining.first() {
        let limit = first.x0 + SEGMENT_SAME_X_PT;
        let end = remaining.partition_point(|segment| segment.x0 <= limit);
        let (column, rest) = remaining.split_at_mut(end);
        // x が少しずれた切れ端も、上下の順に見て隙間を判定する。
        column.sort_by(|a, b| a.y0.total_cmp(&b.y0));
        let mut current: Option<ParsedBounds> = None;
        for &segment in column.iter() {
            match current.as_mut() {
                Some(last) if segment.y0 <= last.y1 + SEGMENT_GAP_PT => {
                    last.y1 = last.y1.max(segment.y1);
                    if segment.x0 < last.x0 {
                        last.x0 = segment.x0;
                        last.x1 = segment.x1;
                    }
                }
                _ => joined.extend(current.replace(segment)),
            }
        }
        joined.extend(current);
        remaining = rest;
    }
    joined
}

/// 同じ縦罫線の切れ端とみなす横の差と、切れ目の長さ（pt）。
const SEGMENT_SAME_X_PT: f32 = 0.5;
const SEGMENT_GAP_PT: f32 = 2.0;

/// 段の区切りの縦罫線が通る高さの範囲（その外の行（柱など）は段で分けない）。
pub(super) fn band_edge_extent(
    parsed: &ParsedDocument,
    page: usize,
    tables: &[PositionedTable],
) -> Option<(f32, f32)> {
    edge_extent(&edge_rules(parsed, page, tables))
}

/// 区切りの候補が覆う原本の高さの範囲。
fn edge_extent(rules: &[ParsedBounds]) -> Option<(f32, f32)> {
    rules
        .iter()
        .map(|bounds| (bounds.y0, bounds.y1))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// ページの段の区切りの x 座標（左から順）を返す。表の中の罫線は区切りにしない。
pub(super) fn column_band_edges(
    parsed: &ParsedDocument,
    page: usize,
    tables: &[PositionedTable],
) -> Vec<f32> {
    band_edges(parsed, page, &edge_rules(parsed, page, tables))
}

/// 区切り線を一度検出して、段の境界と区切りが覆う高さの範囲を求める。
pub(super) fn column_band_edges_and_extent(
    parsed: &ParsedDocument,
    page: usize,
    tables: &[PositionedTable],
) -> (Vec<f32>, Option<(f32, f32)>) {
    let rules = edge_rules(parsed, page, tables);
    (band_edges(parsed, page, &rules), edge_extent(&rules))
}

/// 検出した区切り線をまとめ、文字が両側にある段の境界を求める。
///
/// 両側の文字片は、区切りの縦罫線の通る高さに中心のある文字片だけを数える。その外の行
/// （横長のページの柱を組み直した、ページの上端の上の行など）は区切りの左右の段の中身ではなく、
/// その字片の数（柱を語ごとに分けるかどうか）で段の組み方が変わってはならない（官報 0914）。
fn band_edges(parsed: &ParsedDocument, page: usize, rules: &[ParsedBounds]) -> Vec<f32> {
    let landscape_height = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page)
        .filter(|source| matches!(source.rotation.rem_euclid(360), 90 | 270))
        .map(|source| parsed_page_display_size_points(source).1);
    // 本文を画像で描いたページ（見出しだけが字）は、区切りの脇の字が少なくても段の区切り。
    let raster_body = std::cell::OnceCell::new();
    let mut sorted = rules.to_vec();
    sorted.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    sorted
        .chunk_by(|a, b| b.x0 - a.x0 <= RULE_CLUSTER_PT)
        .filter_map(|group| {
            let edge = group_edge(group, landscape_height);
            let (low, high) = edge_extent(group)?;
            let (mut left, mut right) = (0usize, 0usize);
            for text in parsed.text_elements.iter().filter(|text| text.page == page) {
                let bounds = normalized_bounds(text.bounds);
                if !(low..=high).contains(&((bounds.y0 + bounds.y1) / 2.0)) {
                    continue;
                }
                if bounds.x1 <= edge {
                    left += 1;
                } else if bounds.x0 >= edge {
                    right += 1;
                }
            }
            let least = left.min(right);
            (least >= MIN_TEXTS_PER_SIDE
                || least >= MIN_TEXTS_PER_SIDE_OVER_IMAGE
                    && *raster_body.get_or_init(|| inked_background(parsed, page)))
            .then_some(edge)
        })
        .collect()
}

/// ページ全体を覆う、白だけではない画像（本文を画像で描いたページ）があるか。白いだけの画像を
/// 敷いたページ（官報 0326・1218 の財務表）は、字で組んだページと同じに扱う。DOCX へ移して
/// バイト列が空になった画像は、描いた画像（白いだけの画像は移す前に見分けて残す）。
pub(super) fn inked_background(parsed: &ParsedDocument, page: usize) -> bool {
    parsed.image_elements.iter().any(|image| {
        image.page == page
            && !overlays::is_overlay(image)
            && is_page_sized_image(parsed, image)
            && !jade_pdf2docx_parser::png_is_blank_white(&image.png_bytes)
    })
}

/// 近い区切り線（二重線など）をまとめた区切りの x 座標。横長のページで 1 本だけ際立って長い線が
/// あればその線、それ以外は平均。
fn group_edge(group: &[ParsedBounds], landscape_height: Option<f32>) -> f32 {
    if let Some(height) = landscape_height
        && let Some(long) = group.iter().find(|candidate| {
            let span = candidate.y1 - candidate.y0;
            span >= height * 0.75
                && group.iter().all(|other| {
                    std::ptr::eq(*candidate, other) || span - (other.y1 - other.y0) >= height * 0.15
                })
        })
    {
        return long.x0;
    }
    group.iter().map(|bounds| bounds.x0).sum::<f32>() / group.len() as f32
}

/// ページの一部の高さだけを縦に区切る罫線（上半分だけ 2 段組のページなど）の最小の長さ
/// （ページの高さに対する割合）。横長のページの上の数行だけを分ける罫線（官報 1242）も含む。
const MIN_PARTIAL_RULE_HEIGHT_RATIO: f32 = 0.15;

/// 横長に回したページで、全幅の表の上の本文が罫線の無い溝で左右に分かれるとき（官報 1168 の
/// 表の上の二つの計算書）、その溝を表の上の本文の高さの区切りとして返す。
fn gutter_above_table(
    parsed: &ParsedDocument,
    page: &ParsedPage,
    tables: &[PositionedTable],
    width: f32,
) -> Option<ParsedBounds> {
    if !matches!(page.rotation.rem_euclid(360), 90 | 270) {
        return None;
    }
    let height = parsed_page_display_size_points(page).1;
    let top = tables
        .iter()
        .filter(|table| table.page == page.page_number)
        .map(|table| normalized_bounds(table.bounds))
        .filter(|table| table.x1 - table.x0 >= GUTTER_TABLE_WIDTH_RATIO * width)
        .map(|table| table.y1)
        .reduce(f32::max)?;
    // 表の上の本文には、ほかの表が無いこと（対照表の左右の欄などは段の帯で組まない）。
    if tables.iter().any(|table| {
        table.page == page.page_number && normalized_bounds(table.bounds).y0 >= top - 1.0
    }) {
        return None;
    }
    // 柱（ページの上端の行）は除く。
    let above_texts = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page.page_number && !text.text.trim().is_empty())
        .filter(|text| {
            let b = normalized_bounds(text.bounds);
            b.y0 >= top && b.y1 <= RUNNING_HEAD_RATIO * height
        })
        .collect::<Vec<_>>();
    let above = above_texts
        .iter()
        .map(|text| normalized_bounds(text.bounds))
        .collect::<Vec<_>>();
    let y1 = above.iter().map(|b| b.y1).reduce(f32::max)?;
    // 溝の両側に、和文の本文（科目名など）があること。金額だけの列の手前の空きは段間ではない。
    let wording = |x: f32, left: bool| {
        above_texts
            .iter()
            .filter(|text| {
                let b = normalized_bounds(text.bounds);
                // 右の段は、溝のすぐ右から始まる行（右の計算書の科目名）であること。
                (if left {
                    b.x1 <= x
                } else {
                    b.x0 >= x && b.x0 <= x + GUTTER_RIGHT_START_PT
                }) && text.text.chars().any(|ch| u32::from(ch) >= 0x3040)
            })
            .count()
            >= GUTTER_MIN_WORDING
    };
    // 溝をまたぐ字片（表の題名など）が最も少ない横位置の続く範囲の中央を溝とする。
    let crossing = |x: f32| above.iter().filter(move |b| b.x0 < x && b.x1 > x);
    let mut best: Option<(usize, f32, f32)> = None;
    let mut x = GUTTER_CENTER_RANGE.0 * width;
    while x < GUTTER_CENTER_RANGE.1 * width {
        let count = crossing(x).count();
        if wording(x, true) && wording(x, false) {
            match best {
                Some((least, start, end)) if count == least && x - end <= 1.5 => {
                    best = Some((least, start, x));
                }
                Some((least, ..)) if count >= least => {}
                _ => best = Some((count, x, x)),
            }
        }
        x += 1.0;
    }
    let (_, start, end) = best?;
    let x = (start + end) / 2.0;
    // またぐ字片は溝の下端より下にあること。溝は本文の高さの大半にわたること。
    let y0 = crossing(x).map(|b| b.y1).fold(top, f32::max);
    if y1 - y0 < GUTTER_MIN_SPAN_RATIO * (y1 - top) || end - start + 1.0 < GUTTER_MIN_WIDTH_PT {
        return None;
    }
    Some(ParsedBounds {
        x0: x,
        y0,
        x1: x,
        y1,
    })
}

/// 罫線の無い溝で分ける本文の下にある表の幅の下限（ページの幅に対する割合）。
const GUTTER_TABLE_WIDTH_RATIO: f32 = 0.8;
/// 罫線の無い溝の幅の下限（pt）。
const GUTTER_MIN_WIDTH_PT: f32 = 10.0;
/// 罫線の無い溝を段の区切りとみる横位置の範囲（ページの幅に対する割合）。左右の計算書はページの
/// 中央で分かれる。
const GUTTER_CENTER_RANGE: (f32, f32) = (0.45, 0.55);
/// 罫線の無い溝が、表の上の本文の高さに占める割合の下限。
const GUTTER_MIN_SPAN_RATIO: f32 = 0.6;
/// 罫線の無い溝の右の段の行が始まる位置の、溝からの距離の上限（pt）。
const GUTTER_RIGHT_START_PT: f32 = 40.0;
/// 罫線の無い溝の両側に要る、和文を含む字片の数。
const GUTTER_MIN_WORDING: usize = 5;
/// 柱を除く本文の上端（ページの高さに対する割合）。
const RUNNING_HEAD_RATIO: f32 = 0.93;

/// ページの一部の高さだけで段を区切る縦罫線（x と、区切る y の範囲）を返す。
///
/// [`column_band_edges`] はページのほぼ全高にわたる区切りだけを扱う。下半分に全幅の表を置き、
/// 上半分だけを縦罫線で 2 段に分けるページでは、上半分の左右の段の行や表を混ぜないよう、
/// 罫線の y の範囲の中だけで段を分ける。表の中の罫線や、両側に本文の無い罫線（枠の辺）は除く。
pub(super) fn partial_band_rules(
    parsed: &ParsedDocument,
    page: usize,
    tables: &[PositionedTable],
) -> Vec<ParsedBounds> {
    let Some(parsed_page) = parsed
        .pages
        .iter()
        .find(|candidate| candidate.page_number == page)
    else {
        return Vec::new();
    };
    let (width, height) = parsed_page_display_size_points(parsed_page);
    // 罫線の無い溝で分けた表の上の本文では、溝のほかの区切り（本文の中の点線など）を使わない。
    if let Some(gutter) = gutter_above_table(parsed, parsed_page, tables, width) {
        return vec![gutter];
    }
    parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(is_vertical_line)
        .filter(|bounds| bounds.y1 - bounds.y0 >= MIN_PARTIAL_RULE_HEIGHT_RATIO * height)
        // 枠の間の溝と区切りの点線は、枠一つ分の高さでも区切り。
        .chain(frame_gutters(parsed, page, height))
        .filter(|bounds| {
            bounds.x0 > EDGE_MARGIN_RATIO * width && bounds.x0 < (1.0 - EDGE_MARGIN_RATIO) * width
        })
        .filter(|bounds| {
            !tables.iter().any(|table| {
                let area = normalized_bounds(table.bounds);
                table.page == page
                    && bounds.x0 > area.x0 - 2.0
                    && bounds.x0 < area.x1 + 2.0
                    && bounds.y0 < area.y1
                    && bounds.y1 > area.y0
            })
        })
        .filter(|rule| {
            let (mut left, mut right) = (0usize, 0usize);
            for text in parsed.text_elements.iter().filter(|text| text.page == page) {
                let bounds = normalized_bounds(text.bounds);
                let y = (bounds.y0 + bounds.y1) / 2.0;
                if y < rule.y0 || y > rule.y1 {
                    continue;
                }
                if bounds.x1 <= rule.x0 {
                    left += 1;
                } else if bounds.x0 >= rule.x0 {
                    right += 1;
                }
            }
            left >= MIN_TEXTS_PER_SIDE && right >= MIN_TEXTS_PER_SIDE
        })
        .chain(unruled_gutters(parsed, page, tables))
        .collect()
}

/// 横の範囲 `x0`〜`x1` の段の、一部の高さの縦罫線 `rule` の左右に、段の行 `lines` が分かれて並ぶか。罫線の高さの中で
/// 罫線をまたぐ行がなく、どちらの側にも [`MIN_TEXTS_PER_SIDE`] 行以上あること。
pub(super) fn separates_lines(
    rule: &ParsedBounds,
    lines: &[StructuredTextLine],
    x0: f32,
    x1: f32,
) -> bool {
    let (mut left, mut right) = (0, 0);
    for line in lines {
        let y = line.top_y - structured_line_max_font_size(line) / 2.0;
        let center = (line.left_x + line.right_x) / 2.0;
        if y < rule.y0 || y > rule.y1 || center < x0 || center > x1 {
            continue;
        }
        if line.right_x <= rule.x0 + 2.0 {
            left += 1;
        } else if line.left_x >= rule.x0 - 2.0 {
            right += 1;
        } else {
            return false;
        }
    }
    left >= MIN_TEXTS_PER_SIDE && right >= MIN_TEXTS_PER_SIDE
}

/// 横に並んだ枠の間の溝とみなす、向かい合う枠の辺の間隔（pt）。二重線の枠の線の間（2pt
/// ほど）は含めない。
const GUTTER_GAP_PT: (f32, f32) = (3.0, 15.0);
/// 溝とみなす枠の辺の長さの下限（ページの高さに対する割合）。
const MIN_FRAME_EDGE_RATIO: f32 = 0.1;
/// 枠の辺の端と横罫線の端を同じ角とみなす差（pt）。
const CORNER_PT: f32 = 1.0;
/// 上下に続く溝を同じ位置とみなす横の差（pt）。
const GUTTER_SAME_X_PT: f32 = 2.0;
/// 上下に続く溝を一つにまとめる、溝の端の間の空きの上限（pt。枠の行の間の空き）。
const GUTTER_JOIN_PT: f32 = 30.0;

/// 横に並んだ枠（官報の決算公告などの囲み）の間の溝を、縦の区切り（溝の中央の縦線）として
/// 返す。
///
/// 枠を横に並べたページには段の区切り線が無く、同じ高さの左右の枠の行が 1 行に混ざる。向かい
/// 合う枠の辺（左の枠の右辺と右の枠の左辺。どちらも上下の横罫線と角を作る辺）の間に罫線も
/// 字も無ければ、その間を区切りとする。
/// 上下の枠の行で同じ位置に続く溝は一つにまとめる（ページの高さの大半にわたれば段の区切り）。
fn frame_gutters(parsed: &ParsedDocument, page: usize, height: f32) -> Vec<ParsedBounds> {
    joined_gutters(frame_gutter_segments(parsed, page, height))
}

/// 囲みの間の溝と区切りの、上下につなぐ前の一本ずつ。
fn frame_gutter_segments(parsed: &ParsedDocument, page: usize, height: f32) -> Vec<ParsedBounds> {
    let verticals = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(is_vertical_line)
        .filter(|bounds| bounds.y1 - bounds.y0 >= MIN_FRAME_EDGE_RATIO * height)
        .collect::<Vec<_>>();
    let horizontals = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(|bounds| (bounds.y0 - bounds.y1).abs() < f32::EPSILON && bounds.x1 > bounds.x0)
        .collect::<Vec<_>>();
    // 辺の上端と下端で横罫線が角を作るか（右辺なら横罫線がそこで終わり、左辺ならそこから始まる）。
    let corners = |edge: &ParsedBounds, right_side: bool| {
        [edge.y0, edge.y1].iter().all(|&y| {
            horizontals.iter().any(|h| {
                (h.y0 - y).abs() <= CORNER_PT
                    && if right_side {
                        (h.x1 - edge.x0).abs() <= CORNER_PT && h.x0 < edge.x0
                    } else {
                        (h.x0 - edge.x0).abs() <= CORNER_PT && h.x1 > edge.x0
                    }
            })
        })
    };
    let texts = parsed
        .text_elements
        .iter()
        .filter(|text| text.page == page && !text.text.trim().is_empty())
        .map(|text| normalized_bounds(text.bounds))
        .collect::<Vec<_>>();
    let mut gutters = Vec::new();
    for left in verticals.iter().filter(|edge| corners(edge, true)) {
        for right in verticals.iter().filter(|edge| corners(edge, false)) {
            let gap = right.x0 - left.x0;
            if gap < GUTTER_GAP_PT.0 || gap > GUTTER_GAP_PT.1 {
                continue;
            }
            let (y0, y1) = (left.y0.max(right.y0), left.y1.min(right.y1));
            let shorter = (left.y1 - left.y0).min(right.y1 - right.y0);
            if y1 - y0 < 0.8 * shorter {
                continue;
            }
            let between = |x0: f32, x1: f32, b0: f32, b1: f32| {
                x1 > left.x0 && x0 < right.x0 && b1 > y0 && b0 < y1
            };
            // 溝の中に罫線（枠の内側の線など）や字があれば、枠の間ではない。
            if verticals.iter().any(|other| {
                other.x0 > left.x0 + 0.5
                    && other.x0 < right.x0 - 0.5
                    && between(other.x0, other.x1, other.y0, other.y1)
            }) || texts
                .iter()
                .any(|text| between(text.x0, text.x1, text.y0, text.y1))
            {
                continue;
            }
            let in_rows = |text: &&ParsedBounds| {
                let y = (text.y0 + text.y1) / 2.0;
                y > y0 && y < y1
            };
            let left_side = texts
                .iter()
                .filter(in_rows)
                .filter(|text| text.x1 <= left.x0)
                .count();
            let right_side = texts
                .iter()
                .filter(in_rows)
                .filter(|text| text.x0 >= right.x0)
                .count();
            if left_side < MIN_TEXTS_PER_SIDE || right_side < MIN_TEXTS_PER_SIDE {
                continue;
            }
            let x = (left.x0 + right.x0) / 2.0;
            gutters.push(ParsedBounds {
                x0: x,
                x1: x,
                y0,
                y1,
            });
        }
    }
    // 枠の辺そのもの（左右の辺。隣に枠の無い縦書きの公告などとの境）と、公告の間の縦の点線も、
    // 両側に字があれば区切り。
    for edge in &verticals {
        let divider = parsed.graphics.iter().any(|graphic| {
            graphic.page == page && graphic.dashed && normalized_bounds(graphic.bounds) == *edge
        });
        if !(divider || corners(edge, true) || corners(edge, false)) {
            continue;
        }
        let in_rows = |text: &&ParsedBounds| {
            let y = (text.y0 + text.y1) / 2.0;
            y > edge.y0 && y < edge.y1
        };
        let left_side = texts
            .iter()
            .filter(in_rows)
            .filter(|text| text.x1 <= edge.x0)
            .count();
        let right_side = texts
            .iter()
            .filter(in_rows)
            .filter(|text| text.x0 >= edge.x0)
            .count();
        let crossed = texts.iter().any(|text| {
            text.x0 < edge.x0 && text.x1 > edge.x0 && text.y1 > edge.y0 && text.y0 < edge.y1
        });
        if left_side >= MIN_TEXTS_PER_SIDE && right_side >= MIN_TEXTS_PER_SIDE && !crossed {
            gutters.push(*edge);
        }
    }
    gutters
}

/// 同じ位置で上下に続く溝をまとめる。
fn joined_gutters(mut gutters: Vec<ParsedBounds>) -> Vec<ParsedBounds> {
    gutters.sort_by(|a, b| a.x0.total_cmp(&b.x0).then(a.y0.total_cmp(&b.y0)));
    let mut joined: Vec<ParsedBounds> = Vec::new();
    for gutter in gutters {
        match joined.iter_mut().find(|other| {
            (other.x0 - gutter.x0).abs() <= GUTTER_SAME_X_PT
                && gutter.y0 <= other.y1 + GUTTER_JOIN_PT
                && gutter.y1 >= other.y0 - GUTTER_JOIN_PT
        }) {
            Some(other) => {
                other.y0 = other.y0.min(gutter.y0);
                other.y1 = other.y1.max(gutter.y1);
            }
            None => joined.push(gutter),
        }
    }
    joined
}

/// 囲みの間の溝と区切りの点線（表の中の罫線は除く）。行をこの高さの中で分けるのに使う。
pub(super) fn gutter_rules(
    parsed: &ParsedDocument,
    page: usize,
    tables: &[PositionedTable],
) -> Vec<ParsedBounds> {
    let Some(parsed_page) = parsed
        .pages
        .iter()
        .find(|candidate| candidate.page_number == page)
    else {
        return Vec::new();
    };
    let height = parsed_page_display_size_points(parsed_page).1;
    // 表の中の区切りは、上下につなぐ前の一本ずつで除く（つないだ後では、表の横の囲みの辺まで
    // 表の高さに重なって除かれ、囲みの行が隣の公告の行とつながる）。
    let areas = tables
        .iter()
        .filter(|table| table.page == page)
        .map(|table| normalized_bounds(table.bounds))
        .collect::<Vec<_>>();
    let mut rules = joined_gutters(outside_tables(
        frame_gutter_segments(parsed, page, height),
        &areas,
    ));
    rules.extend(unruled_gutters(parsed, page, tables));
    rules
}

/// 表の範囲（左右 2pt の余裕を含む）にかからない区切り。
fn outside_tables(segments: Vec<ParsedBounds>, areas: &[ParsedBounds]) -> Vec<ParsedBounds> {
    segments
        .into_iter()
        .filter(|bounds| {
            !areas.iter().any(|area| {
                bounds.x0 > area.x0 - 2.0
                    && bounds.x0 < area.x1 + 2.0
                    && bounds.y0 < area.y1
                    && bounds.y1 > area.y0
            })
        })
        .collect()
}

/// 溝の高さの範囲で重なる溝のまとまり（高さの範囲と、溝の x の並び）。
fn gutter_groups(gutters: &[ParsedBounds]) -> Vec<(f32, f32, Vec<f32>)> {
    let mut sorted = gutters.to_vec();
    sorted.sort_by(|a, b| b.y1.total_cmp(&a.y1));
    let mut groups: Vec<(f32, f32, Vec<f32>)> = Vec::new();
    for gutter in sorted {
        match groups
            .iter_mut()
            .find(|group| gutter.y1 > group.0 && gutter.y0 < group.1)
        {
            Some(group) => {
                group.0 = group.0.min(gutter.y0);
                group.1 = group.1.max(gutter.y1);
                group.2.push(gutter.x0);
            }
            None => groups.push((gutter.y0, gutter.y1, vec![gutter.x0])),
        }
    }
    for group in &mut groups {
        group.2.sort_by(f32::total_cmp);
    }
    groups
}

/// 囲みの間の溝・区切りの点線のまとまりの高さの中の行を、溝で分けた列ごとに（左の列から、
/// 列の中は上から）並べる。まとまりの行は、その最初の行の位置にまとめて置く。溝をまたぐ行と
/// まとまりの外の行の順は変えない。
pub(super) fn order_lines_by_gutters(
    lines: Vec<StructuredTextLine>,
    gutters: &[ParsedBounds],
    band_edges: &[f32],
) -> Vec<StructuredTextLine> {
    let center = |line: &StructuredTextLine| line.top_y - structured_line_max_font_size(line) / 2.0;
    let crosses = |line: &StructuredTextLine, xs: &[f32]| {
        xs.iter()
            .any(|x| line.left_x < *x - 1.0 && line.right_x > *x + 1.0)
    };
    // 溝をまたぐ行が高さの中にあるまとまりは、列に分かれた区間ではない。
    let groups = gutter_groups(gutters)
        .into_iter()
        .filter(|(y0, y1, xs)| {
            !lines.iter().any(|line| {
                let y = center(line);
                y > *y0 && y < *y1 && crosses(line, xs)
            })
        })
        .collect::<Vec<_>>();
    if groups.is_empty() {
        return lines;
    }
    let group_of = |line: &StructuredTextLine| {
        let y = center(line);
        let band = band_of((line.left_x + line.right_x) / 2.0, band_edges);
        groups
            .iter()
            .position(|(y0, y1, _)| y > *y0 && y < *y1)
            .map(|group| (group, band))
    };
    let keys = lines.iter().map(group_of).collect::<Vec<_>>();
    let mut emitted = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(lines.len());
    let mut lines = lines.into_iter().map(Some).collect::<Vec<_>>();
    for index in 0..lines.len() {
        match keys[index] {
            None => out.extend(lines[index].take()),
            Some(key) if emitted.insert(key) => {
                let xs = &groups[key.0].2;
                let mut members = (index..lines.len())
                    .filter(|&other| keys[other] == Some(key))
                    .filter_map(|other| lines[other].take())
                    .collect::<Vec<_>>();
                members.sort_by(|a, b| {
                    let column = |line: &StructuredTextLine| {
                        xs.iter().filter(|x| line.left_x + 1.0 > **x).count()
                    };
                    column(a)
                        .cmp(&column(b))
                        .then(b.top_y.total_cmp(&a.top_y))
                        .then(a.left_x.total_cmp(&b.left_x))
                });
                out.extend(members);
            }
            Some(_) => {}
        }
    }
    out
}

/// x 座標が属する段の番号を返す。
pub(super) fn band_of(x: f32, edges: &[f32]) -> usize {
    edges.iter().filter(|edge| x > **edge).count()
}

/// 行の中心が属する段の番号を返す。
pub(super) fn line_band(line: &StructuredTextLine, edges: &[f32]) -> usize {
    band_of((line.left_x + line.right_x) / 2.0, edges)
}

/// 行を段の順（同じ段では上から下）に並べ替える。区切りがなければそのまま返す。
///
/// ページ端の幅の狭い段（余白に置いた縦書きの見出しなど）は本文の後へ回す。区切りの縦罫線が
/// 通る高さ `extent` より上の行（柱など）は最初に、下の行は最後に置く。
pub(super) fn order_lines_by_band(
    mut lines: Vec<StructuredTextLine>,
    edges: &[f32],
    page_width: f32,
    extent: Option<(f32, f32)>,
) -> Vec<StructuredTextLine> {
    if edges.is_empty() {
        return lines;
    }
    lines.sort_by(|a, b| {
        line_rank(a, edges, page_width, extent)
            .cmp(&line_rank(b, edges, page_width, extent))
            .then(b.top_y.total_cmp(&a.top_y))
            .then(a.left_x.total_cmp(&b.left_x))
    });
    lines
}

/// 行を読む順の順位。区切りをまたぎ、区切りの縦罫線の高さより上にある行は最初、下の行は最後。
fn line_rank(
    line: &StructuredTextLine,
    edges: &[f32],
    page_width: f32,
    extent: Option<(f32, f32)>,
) -> (u8, (bool, usize)) {
    let band = band_rank(line_band(line, edges), edges, page_width);
    // 区切りをまたぐ行（ページの幅の柱など）だけを段の外とする。
    let spans = edges
        .iter()
        .any(|edge| line.left_x < *edge && line.right_x > *edge);
    match extent.filter(|_| spans) {
        Some((_, top)) if line.top_y - structured_line_max_font_size(line) > top => (0, (false, 0)),
        Some((bottom, _)) if line.top_y < bottom => (2, band),
        _ => (1, band),
    }
}

/// 段を読む順の順位（ページ端の幅の狭い段は最後）を返す。
fn band_rank(band: usize, edges: &[f32], page_width: f32) -> (bool, usize) {
    let margin = 0.1 * page_width;
    let last = edges.len();
    let is_margin = last > 0
        && ((band == 0 && edges[0] < margin)
            || (band == last && edges[last - 1] > page_width - margin));
    (is_margin, band)
}

/// x 座標の段を読む順の順位（区切りがなければ同じ順位）を返す。
pub(super) fn reading_rank(center_x: f32, edges: &[f32], page_width: f32) -> (bool, usize) {
    band_rank(band_of(center_x, edges), edges, page_width)
}

/// 表や画像を、同じ段の行の流れの中で上端の位置に差し込む順序番号を返す。
pub(super) fn insertion_index_in_band(
    lines: &[StructuredTextLine],
    top_y: f32,
    center_x: f32,
    edges: &[f32],
    page_width: f32,
    extent: Option<(f32, f32)>,
) -> usize {
    if edges.is_empty() {
        return block_insertion_order_index(lines, top_y);
    }
    let rank = (1, band_rank(band_of(center_x, edges), edges, page_width));
    let Some(index) = lines.iter().position(|line| {
        let line_rank = line_rank(line, edges, page_width, extent);
        line_rank > rank || (line_rank == rank && line.top_y < top_y)
    }) else {
        return lines.len().saturating_mul(2);
    };
    let next_band = line_rank(&lines[index], edges, page_width, extent) > rank;
    if next_band && index > 0 {
        // 段の最後の表は、その段の最後の行の直後に置く（次の段の先頭に置く表より前）。
        index * 2 - 1
    } else {
        index.saturating_mul(2)
    }
}

/// ページ端の幅の狭い段（余白の縦書きの見出し）の行を、読む順に 1 行へまとめる。
///
/// 縦書きの見出しは 1 文字から数文字ずつの行に分かれて抽出されるため、別々の段落にすると
/// 読めない。回転したページの見出しは下から上、それ以外は上から下へ読む。
pub(super) fn merge_margin_band_lines(
    lines: Vec<StructuredTextLine>,
    edges: &[f32],
    page_width: f32,
    bottom_to_top: bool,
) -> Vec<StructuredTextLine> {
    if edges.is_empty() {
        return lines;
    }
    let (mut body, margin): (Vec<_>, Vec<_>) = lines
        .into_iter()
        .partition(|line| !band_rank(line_band(line, edges), edges, page_width).0);
    if margin.len() < 2 {
        body.extend(margin);
        return body;
    }
    // 同じ文字を含む長い行に重なる短い行は、同じ字を二重に拾ったものとして除く。
    let duplicates = margin
        .iter()
        .enumerate()
        .filter(|(index, line)| {
            let text = line.text.trim();
            // 数字だけの行（日付の数など）は短くて他の行にも現れやすいので残す。
            !text.is_empty()
                && !text
                    .chars()
                    .all(|ch| ch.is_ascii_digit() || ('０'..='９').contains(&ch))
                && margin.iter().enumerate().any(|(other_index, other)| {
                    // 縦書きの見出しの行は字数×字の大きさの長さを持つとみなし、その範囲に重なる
                    // 短い行だけを二重に拾ったものとする（離れた位置の同じ字は別の字）。
                    let size = other
                        .runs
                        .iter()
                        .map(|run| run.style.font_size)
                        .fold(1.0f32, f32::max);
                    let extent = size * other.text.trim().chars().count() as f32;
                    other_index != *index
                        && other.text.trim().chars().count() > text.chars().count()
                        && other.text.contains(text)
                        && line_band(other, edges) == line_band(line, edges)
                        && line.top_y <= other.top_y + 2.0
                        && line.top_y >= other.top_y - extent - 2.0
                })
        })
        .map(|(index, _)| index)
        .collect::<BTreeSet<_>>();
    let margin = margin
        .into_iter()
        .enumerate()
        .filter(|(index, _)| !duplicates.contains(index))
        .map(|(_, line)| line)
        .collect::<Vec<_>>();
    let mut margin = margin;
    margin.sort_by(|a, b| {
        line_band(a, edges)
            .cmp(&line_band(b, edges))
            .then(if bottom_to_top {
                a.top_y.total_cmp(&b.top_y)
            } else {
                b.top_y.total_cmp(&a.top_y)
            })
    });
    let mut merged: Vec<StructuredTextLine> = Vec::new();
    for line in margin {
        match merged.last_mut() {
            Some(last) if line_band(last, edges) == line_band(&line, edges) => {
                last.text.push_str(&line.text);
                last.runs.extend(line.runs);
                last.left_x = last.left_x.min(line.left_x);
                last.right_x = last.right_x.max(line.right_x);
                last.top_y = last.top_y.max(line.top_y);
            }
            _ => merged.push(line),
        }
    }
    body.extend(merged);
    body
}

#[cfg(test)]
mod frame_gutter_tests {
    use super::*;

    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    fn rectangle(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<ParsedGraphicElement> {
        vec![
            rule(x0, y0, x0, y1),
            rule(x1, y0, x1, y1),
            rule(x0, y0, x1, y0),
            rule(x0, y1, x1, y1),
        ]
    }

    fn text(body: &str, x0: f32, y0: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0,
                x1: x0 + 8.0 * body.chars().count() as f32,
                y1: y0 + 8.0,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 横に並んだ二重線の囲みの間の溝を、ページの段の区切りにする（同じ高さの左右の囲みの
    /// 行を 1 行に混ぜない）。
    #[test]
    fn gutter_between_side_by_side_frames_is_a_column_edge() {
        let mut graphics = Vec::new();
        for (x0, x1) in [(47.0, 209.0), (216.6, 378.6)] {
            for (y0, y1) in [
                (54.0, 228.0),
                (238.0, 412.0),
                (422.0, 596.0),
                (606.0, 780.0),
            ] {
                graphics.extend(rectangle(x0, y0, x1, y1));
                graphics.extend(rectangle(x0 + 2.0, y0 + 2.0, x1 - 2.0, y1 - 2.0));
            }
        }
        let mut texts = Vec::new();
        for top in [760.0, 576.0, 392.0, 208.0] {
            for line in 0..5 {
                let y = top - 12.0 * line as f32;
                texts.push(text("左の公告の行", 60.0, y));
                texts.push(text("右の公告の行", 230.0, y));
            }
        }
        let parsed = ParsedDocument {
            quality: Default::default(),
            path: "frames.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![jade_pdf2docx_parser::ParsedPage {
                page_number: 0,
                width: 595.0,
                height: 842.0,
                rotation: 0,
            }],
            graphics,
            fills: Vec::new(),
            text_elements: texts,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        };
        let edges = column_band_edges(&parsed, 0, &[]);
        assert_eq!(edges.len(), 1, "{edges:?}");
        assert!(edges[0] > 209.0 && edges[0] < 216.6, "{edges:?}");
    }

    /// 横長のページの上の数行だけを左右に分ける短い縦罫線（官報 1242 の座標。用紙の高さ
    /// 595pt の 16%）も、両側に本文があれば一部の高さの段の区切りにする。分けないと右の段の
    /// 表が左の段の行の間に入り、ページが長くなる。
    #[test]
    fn a_short_rule_between_top_columns_splits_them() {
        let mut texts = Vec::new();
        for line in 0..6 {
            let y = 540.0 - 14.0 * line as f32;
            texts.push(text("国からの出資金等", 60.0, y));
            texts.push(text("役員の任期", 460.0, y));
        }
        texts.push(text("全幅の表題", 300.0, 300.0));
        let parsed = ParsedDocument {
            quality: Default::default(),
            path: "landscape.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![jade_pdf2docx_parser::ParsedPage {
                page_number: 0,
                width: 842.0,
                height: 595.0,
                rotation: 0,
            }],
            graphics: vec![rule(425.0, 453.0, 425.0, 549.0)],
            fills: Vec::new(),
            text_elements: texts,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        };
        let rules = partial_band_rules(&parsed, 0, &[]);
        assert_eq!(rules.len(), 1, "{rules:?}");
        assert_eq!(rules[0].x0, 425.0);
    }
}

#[cfg(test)]
mod split_rule_tests {
    use super::*;

    /// 横位置の微差で上側の切れ端が後に並んでも、全体の高さと隙間を保つ。
    #[test]
    fn shifted_segments_are_joined_by_vertical_extent() {
        let segment = |x, y0, y1| ParsedBounds {
            x0: x,
            y0,
            x1: x,
            y1,
        };
        assert_eq!(
            joined_segments(vec![
                segment(425.0, 147.0, 486.0),
                segment(425.2, 46.0, 147.0),
                segment(425.1, 10.0, 20.0),
            ]),
            [segment(425.1, 10.0, 20.0), segment(425.0, 46.0, 486.0),]
        );
    }

    /// 行の範囲ごとに分けて引いた新旧対照表の区切りの縦罫線は、1 本の区切りとして数える
    /// （官報 0016 の座標。1 本ずつではページの高さの 6 割に届かない）。
    #[test]
    fn abutting_segments_of_one_rule_are_joined() {
        let segment = |x: f32, y0: f32, y1: f32| ParsedBounds {
            x0: x,
            y0,
            x1: x,
            y1,
        };
        let joined = joined_segments(vec![
            segment(425.0, 147.0, 486.0),
            segment(425.0, 46.0, 147.0),
            segment(425.0, 486.0, 549.0),
            segment(70.0, 46.0, 147.0),
            segment(70.0, 160.0, 300.0),
        ]);
        assert_eq!(
            joined,
            [
                segment(70.0, 46.0, 147.0),
                segment(70.0, 160.0, 300.0),
                segment(425.0, 46.0, 549.0)
            ]
        );
    }
}

#[cfg(test)]
mod gutter_rule_tests {
    use super::*;

    /// 上下に並んだ囲みの辺の区切りは、表になった上の囲みの高さの分だけ除き、下の囲みの辺は
    /// 残す（つないでから除くと、下の囲みの行が隣の公告の行とつながる）。
    #[test]
    fn a_table_removes_only_the_gutter_segments_beside_it() {
        let segment = |y0: f32, y1: f32| ParsedBounds {
            x0: 614.0,
            y0,
            x1: 614.0,
            y1,
        };
        let table = ParsedBounds {
            x0: 614.0,
            y0: 47.0,
            x1: 788.0,
            y1: 293.0,
        };
        let kept = joined_gutters(outside_tables(
            vec![segment(47.0, 293.0), segment(302.0, 548.0)],
            &[table],
        ));
        assert_eq!(kept, [segment(302.0, 548.0)]);
    }
}

#[cfg(test)]
mod gutter_order_tests {
    use super::*;

    fn line(text: &str, left_x: f32, top_y: f32) -> StructuredTextLine {
        StructuredTextLine {
            top_y,
            left_x,
            right_x: left_x + 80.0,
            alignment: ParagraphAlignment::Left,
            runs: vec![StructuredTextRun {
                text: text.to_string(),
                style: Default::default(),
            }],
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
            text: text.to_string(),
        }
    }

    fn texts(lines: &[StructuredTextLine]) -> Vec<&str> {
        lines.iter().map(|line| line.text.as_str()).collect()
    }

    fn gutter(x: f32, y0: f32, y1: f32) -> ParsedBounds {
        ParsedBounds {
            x0: x,
            y0,
            x1: x,
            y1,
        }
    }

    /// 段の下半分だけを分ける縦罫線（官報 1102）は、左右に行が分かれて並ぶときだけ段の区切りにする。
    /// 罫線をまたぐ行があるときと、片側の行が少ないとき（表の列の区切りなど）は使わない。
    #[test]
    fn a_partial_rule_separates_lines_on_both_sides() {
        let rows = |right: usize| {
            (0..6)
                .map(|k| line("left", 60.0, 690.0 - 12.0 * k as f32))
                .chain((0..right).map(|k| line("right", 155.0, 690.0 - 12.0 * k as f32)))
                .collect::<Vec<_>>()
        };
        let rule = gutter(150.0, 600.0, 700.0);
        assert!(separates_lines(&rule, &rows(6), 0.0, 400.0));
        assert!(!separates_lines(&rule, &rows(2), 0.0, 400.0));
        let mut crossing = rows(6);
        crossing.push(line("across", 100.0, 620.0));
        assert!(!separates_lines(&rule, &crossing, 0.0, 400.0));
        // 罫線の高さの外にある行は、またいでいてもよい。
        crossing.last_mut().unwrap().top_y = 800.0;
        assert!(separates_lines(&rule, &crossing, 0.0, 400.0));
    }

    /// 溝の高さの中は左の囲みを読み終えてから右の囲みを読み、外の行の順は変えない。
    #[test]
    fn lines_beside_a_gutter_are_read_box_by_box() {
        let lines = vec![
            line("head", 50.0, 800.0),
            line("left 1", 50.0, 700.0),
            line("right 1", 200.0, 700.0),
            line("left 2", 50.0, 680.0),
            line("right 2", 200.0, 680.0),
            line("tail", 50.0, 500.0),
        ];
        let ordered = order_lines_by_gutters(lines, &[gutter(150.0, 600.0, 750.0)], &[]);
        assert_eq!(
            texts(&ordered),
            ["head", "left 1", "left 2", "right 1", "right 2", "tail"]
        );
    }

    /// 溝をまたぐ行がその高さにあるときは、列に分かれた区間とみなさない。
    #[test]
    fn a_line_across_the_gutter_keeps_the_order() {
        let mut across = line("across", 50.0, 690.0);
        across.right_x = 300.0;
        let lines = vec![
            line("left 1", 50.0, 700.0),
            line("right 1", 200.0, 700.0),
            across,
            line("left 2", 50.0, 680.0),
            line("right 2", 200.0, 680.0),
        ];
        let ordered = order_lines_by_gutters(lines, &[gutter(150.0, 600.0, 750.0)], &[]);
        assert_eq!(
            texts(&ordered),
            ["left 1", "right 1", "across", "left 2", "right 2"]
        );
    }
}

#[cfg(test)]
mod gutter_above_table_tests {
    use super::*;

    fn text(body: &str, x0: f32, y0: f32, x1: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            page: 0,
            text: body.into(),
            font_name: None,
            font_size: 8.,
            font_weight: None,
            fill_color: None,
            baseline_y: None,
            bounds: ParsedBounds {
                x0,
                y0,
                x1,
                y1: y0 + 8.,
            },
        }
    }

    /// 官報 1168：横長に回したページで、全幅の表の上の二つの計算書は罫線の無い溝で左右に分かれる。
    /// 溝をまたぐ表の題名より上を、溝の位置で区切る。表の上にほかの表があれば区切らない。
    #[test]
    fn statements_above_a_full_width_table_split_at_their_gutter() {
        let mut parsed = source_grid_selection_tests::source();
        parsed.pages[0].width = 595.;
        parsed.pages[0].height = 842.;
        parsed.pages[0].rotation = 270;
        let mut texts = Vec::new();
        for row in 0..8 {
            let y = 400. + 18. * row as f32;
            texts.push(text("業務費用", 70., y, 300.));
            texts.push(text("4,285,990,668", 350., y, 413.));
            texts.push(text("運営費交付金収益", 437., y, 560.));
            texts.push(text("2,337,831,494", 700., y, 780.));
        }
        texts.push(text("純資産変動計算書", 341., 355., 509.));
        parsed.text_elements = texts;
        let mut table =
            infer_positioned_tables_from_pdf_graphics(&source_grid_selection_tests::source())
                .remove(0);
        table.page = 0;
        table.bounds = ParsedBounds {
            x0: 70.,
            y0: 46.,
            x1: 781.,
            y1: 330.,
        };
        let page = parsed.pages[0].clone();
        let rule = gutter_above_table(&parsed, &page, std::slice::from_ref(&table), 842.).unwrap();
        assert!((rule.x0 - 425.).abs() < 2., "{rule:?}");
        assert!((rule.y0 - 363.).abs() < 0.01, "{rule:?}");

        let mut upper = table.clone();
        upper.bounds = ParsedBounds {
            x0: 437.,
            y0: 400.,
            x1: 560.,
            y1: 500.,
        };
        assert!(gutter_above_table(&parsed, &page, &[table, upper], 842.).is_none());
    }
}

#[cfg(test)]
mod landscape_head_tests {
    use super::*;

    /// テスト用の 8pt の文字片（字の幅は 8pt、`x0`・`y0` から本文の字数分）。
    fn text(body: &str, x0: f32, y0: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0,
                x1: x0 + 8.0 * body.chars().count() as f32,
                y1: y0 + 8.0,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 横長のページ（官報 0914 の座標）。区切りの縦罫線（x 241）の左に `left` 行、右に `right` 行の
    /// 本文と、ページの上端の上に組み直した柱の 4 片（「21」「令和8年8月19日水曜日」が左、
    /// 「官報」「第1771号」が右）。
    fn page(left: usize, right: usize) -> ParsedDocument {
        let mut texts = (0..left)
            .map(|line| text("左の段の行", 60.0, 500.0 - 12.0 * line as f32))
            .chain((0..right).map(|line| text("右の段の行", 300.0, 500.0 - 12.0 * line as f32)))
            .collect::<Vec<_>>();
        for (body, x0) in [
            ("21", 47.5),
            ("令和8年8月19日水曜日", 87.5),
            ("官報", 267.5),
            ("第1771号", 392.5),
        ] {
            texts.push(text(body, x0, 589.0));
        }
        ParsedDocument {
            quality: Default::default(),
            path: "landscape.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![jade_pdf2docx_parser::ParsedPage {
                page_number: 0,
                width: 595.0,
                height: 842.0,
                rotation: 270,
            }],
            graphics: vec![ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: 241.0,
                    y0: 46.0,
                    x1: 241.0,
                    y1: 549.0,
                },
                stroke_width: 0.36,
                dashed: false,
            }],
            fills: Vec::new(),
            text_elements: texts,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        }
    }

    /// 区切りの縦罫線の高さの外にある柱の字片は、区切りの左右の本文に数えない。右の段の本文が
    /// 3 行だけのページ（右の段は画像）は、柱を語ごとに分けても段に分けない。
    #[test]
    fn running_head_outside_the_rule_does_not_count_as_column_text() {
        assert_eq!(column_band_edges(&page(38, 3), 0, &[]), Vec::<f32>::new());
        assert_eq!(column_band_edges(&page(38, 6), 0, &[]), vec![241.0]);
    }
}
