//! 縦書きの段の一部の行だけを上下に分けた小段を、別々の本文として組む。
//!
//! 官報は段の一部の行を罫線で上下の小段に分け、別の公告を組む（官報 0152 の右下、0288）。小段の行を
//! 番号順に対にして 1 行につなぐと、上の小段の行が下の小段へ続き、行の数や送りの違う小段は
//! 重なる。上下の小段を罫線の無い一行の表の二つのセルに入れ、それぞれを上から下へ続けて組む。
//!
//! 座標は回した座標（[`vertical_pages`]）。区切りの罫線は縦の線、上の小段はその左、下の小段は右。
use super::*;

/// 小段の区切りの罫線とみなす長さの下限（pt）。
const MIN_SEPARATOR_PT: f32 = 60.0;
/// 小段の区切りの罫線とみなす太さの上限（pt）。
const MAX_THICKNESS_PT: f32 = 1.0;
/// 罫線の端・位置の許容（pt）。
const EDGE_PT: f32 = 2.0;
/// 区切りの罫線に接する直交の罫線とみなす長さの下限（pt）。
const MIN_JOINT_PT: f32 = 8.0;
/// 小段とみなす、上下それぞれの行の数の下限。
const MIN_ROWS: usize = 2;
/// 小段の行の終わりに残す余り（pt）。段の範囲は字の終わりまでで、次の段の字は区切りの罫線の
/// 4pt ほど先から始まる。余りが無いと、数字と和文の間の空きで長くなった行が折り返す（官報 0288）。
const LINE_END_ROOM_PT: f32 = 4.0;
/// 小段の行の終わりに開ける余裕（字の大きさ比）。[`vertical_line_room`] と同じ 1 字分。
const LINE_END_ROOM_EM: f32 = 1.0;
/// 小段の字を、行を組み立てる間だけ寄せておく距離（pt）。全高の範囲の寄せ先より先に置く。
const PARK_PT: f32 = 20_000.0;

/// 段 `tier`（左右の範囲）の一部の行を上下の小段に分ける罫線。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SubTier {
    /// 区切りの罫線。
    pub(super) rule: ParsedBounds,
    /// 罫線のある段の左右の範囲。
    pub(super) tier: (f32, f32),
}

impl SubTier {
    /// 高さ `y` が小段の行の範囲にあるか。
    fn holds(&self, y: f32) -> bool {
        y >= self.rule.y0 - EDGE_PT && y <= self.rule.y1 + EDGE_PT
    }

    /// 小段の行の範囲と段の範囲に重なるか。
    fn meets(&self, other: &ParsedBounds) -> bool {
        other.x1 > self.tier.0
            && other.x0 < self.tier.1
            && other.y1 > self.rule.y0 + EDGE_PT
            && other.y0 < self.rule.y1 - EDGE_PT
    }

    /// 上下の小段にまたがるか、小段の行の範囲の外へ出るか。段の全体を覆う背景は除く。
    fn crosses(&self, other: &ParsedBounds) -> bool {
        let background = other.x0 <= self.tier.0
            && other.x1 >= self.tier.1
            && other.y0 <= self.rule.y0
            && other.y1 >= self.rule.y1;
        !background
            && (other.x0 < self.x() - EDGE_PT && other.x1 > self.x() + EDGE_PT
                || other.y0 < self.rule.y0 - EDGE_PT
                || other.y1 > self.rule.y1 + EDGE_PT)
    }

    /// 区切りの罫線の位置。
    fn x(&self) -> f32 {
        f32::midpoint(self.rule.x0, self.rule.x1)
    }
}

/// 範囲の中心。
fn center(bounds: &ParsedBounds) -> (f32, f32) {
    (
        f32::midpoint(bounds.x0, bounds.x1),
        f32::midpoint(bounds.y0, bounds.y1),
    )
}

/// ページ `page` の、段 `tiers` の一部の行を上下の小段に分ける罫線。
///
/// 罫線の行の範囲で、上下どちらにも本文があり、罫線をまたぐ字・表・囲みの無いものだけ。
pub(super) fn find(parsed: &ParsedDocument, page: usize, tiers: &[(f32, f32)]) -> Vec<SubTier> {
    let rules = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .collect::<Vec<_>>();
    let drawn = rules
        .iter()
        .copied()
        .chain(
            parsed
                .fills
                .iter()
                .filter(|fill| fill.page == page)
                .map(|fill| normalized_bounds(fill.bounds)),
        )
        .chain(
            parsed
                .image_elements
                .iter()
                .filter(|image| image.page == page)
                .map(|image| normalized_bounds(image.bounds)),
        )
        .collect::<Vec<_>>();
    let mut found: Vec<SubTier> = Vec::new();
    for rule in &rules {
        if rule.x1 - rule.x0 > MAX_THICKNESS_PT || rule.y1 - rule.y0 < MIN_SEPARATOR_PT {
            continue;
        }
        let Some(&tier) = tiers
            .iter()
            .find(|(x0, x1)| rule.x0 > x0 + EDGE_PT && rule.x1 < x1 - EDGE_PT)
        else {
            continue;
        };
        let split = SubTier { rule: *rule, tier };
        let same = |other: &ParsedBounds| {
            (other.x0 - rule.x0).abs() <= MAX_THICKNESS_PT
                && other.x1 - other.x0 <= MAX_THICKNESS_PT
        };
        if found
            .iter()
            .any(|other| same(&other.rule) && split.meets(&other.rule))
            || drawn
                .iter()
                .any(|other| !same(other) && split.meets(other) && split.crosses(other))
        {
            continue;
        }
        if in_open_frame(rule, &rules) {
            continue;
        }
        // 表・囲みの辺は、両端で直交する罫線に接する。小段の区切りは、段をまたぐ枠に片端で接するだけ。
        let mut joints = rules
            .iter()
            .filter(|other| {
                other.y1 - other.y0 <= MAX_THICKNESS_PT
                    && other.x1 - other.x0 >= MIN_JOINT_PT
                    && other.x0 <= rule.x1 + 1.0
                    && other.x1 >= rule.x0 - 1.0
                    && other.y1 >= rule.y0 - 1.0
                    && other.y0 <= rule.y1 + 1.0
            })
            .map(|other| other.y0)
            .collect::<Vec<_>>();
        joints.sort_by(f32::total_cmp);
        joints.dedup_by(|a, b| (*a - *b).abs() <= EDGE_PT);
        if joints.len() > 1 {
            continue;
        }
        let mut rows = [Vec::new(), Vec::new()];
        let crossed = parsed
            .text_elements
            .iter()
            .filter(|text| text.page == page && !text.text.trim().is_empty())
            .any(|text| {
                let bounds = normalized_bounds(text.bounds);
                let (x, y) = center(&bounds);
                if !split.holds(y) || x < tier.0 || x > tier.1 {
                    return false;
                }
                let side = &mut rows[usize::from(x > split.x())];
                if !side
                    .iter()
                    .any(|row: &f32| (row - y).abs() <= 0.4 * text.font_size)
                {
                    side.push(y);
                }
                bounds.x0 < split.x() - EDGE_PT && bounds.x1 > split.x() + EDGE_PT
            });
        if !crossed && rows.iter().all(|side| side.len() >= MIN_ROWS) {
            found.push(split);
        }
    }
    // 同じ行の範囲を三つ以上に分ける段（官報 0437）は、二つのセルに組めない。
    let all = found.clone();
    found.retain(|split| {
        !all.iter()
            .any(|other| other != split && other.tier == split.tier && split.meets(&other.rule))
    });
    found
}

/// 罫線 `rule` が、一方の端の開いた表（段や面をまたいで続く改正前後の表。官報 0050）の列の境か。
///
/// 端に接する直交の罫線の両端から、`rule` と同じ行の範囲を覆う平行な罫線が出ていれば、表の外枠。
fn in_open_frame(rule: &ParsedBounds, rules: &[ParsedBounds]) -> bool {
    let side = |x: f32| {
        rules.iter().any(|other| {
            (other.x0 - x).abs() <= EDGE_PT
                && other.x1 - other.x0 <= MAX_THICKNESS_PT
                && other.y0 <= rule.y0 + EDGE_PT
                && other.y1 >= rule.y1 - EDGE_PT
        })
    };
    rules
        .iter()
        .filter(|joint| {
            joint.y1 - joint.y0 <= MAX_THICKNESS_PT
                && joint.x0 < rule.x0 - EDGE_PT
                && joint.x1 > rule.x1 + EDGE_PT
                && [rule.y0, rule.y1]
                    .iter()
                    .any(|end| (joint.y0 - end).abs() <= EDGE_PT)
        })
        .any(|joint| side(joint.x0) && side(joint.x1))
}

/// 小段の字を段の外へ寄せ、寄せた先の小段を段として `tiers` に足す。
///
/// 行の組み立ては段の中だけで文字片をつなぐので、上下の小段を別の段にすれば混ざらない。
pub(super) fn park(
    parsed: &mut ParsedDocument,
    page: usize,
    splits: &[SubTier],
    tiers: &mut Vec<(f32, f32)>,
) {
    for (index, split) in splits.iter().enumerate() {
        let shift = |bounds: &mut ParsedBounds| {
            let (x, y) = center(bounds);
            // 区切りの罫線と背景は動かさない。
            let parked = bounds.x0 >= PARK_PT / 2.0;
            let own = bounds.x0 < split.x() - EDGE_PT || bounds.x0 > split.x() + EDGE_PT;
            let background = bounds.x1 - bounds.x0 >= split.tier.1 - split.tier.0;
            if !parked
                && own
                && !background
                && split.holds(y)
                && (split.tier.0..=split.tier.1).contains(&x)
            {
                let shift = PARK_PT * (2 * index + 1 + usize::from(x > split.x())) as f32;
                bounds.x0 += shift;
                bounds.x1 += shift;
            }
        };
        let page_texts = parsed
            .text_elements
            .iter_mut()
            .filter(|text| text.page == page);
        page_texts.for_each(|text| shift(&mut text.bounds));
        let page_rules = parsed.graphics.iter_mut().filter(|rule| rule.page == page);
        page_rules.for_each(|rule| shift(&mut rule.bounds));
        let page_fills = parsed.fills.iter_mut().filter(|fill| fill.page == page);
        page_fills.for_each(|fill| shift(&mut fill.bounds));
        for (side, (x0, x1)) in [(split.tier.0, split.x()), (split.x(), split.tier.1)]
            .into_iter()
            .enumerate()
        {
            let shift = PARK_PT * (2 * index + 1 + side) as f32;
            tiers.push((x0 + shift, x1 + shift));
        }
    }
}

/// [`park`] で寄せた字を元の位置へ戻す。
pub(super) fn unpark(parsed: &mut ParsedDocument, page: usize) {
    let back = |bounds: &mut ParsedBounds| {
        let shift = PARK_PT * (bounds.x0 / PARK_PT + 0.25).floor();
        bounds.x0 -= shift;
        bounds.x1 -= shift;
    };
    let page_texts = parsed
        .text_elements
        .iter_mut()
        .filter(|text| text.page == page);
    page_texts.for_each(|text| back(&mut text.bounds));
    let page_rules = parsed.graphics.iter_mut().filter(|rule| rule.page == page);
    page_rules.for_each(|rule| back(&mut rule.bounds));
    let page_fills = parsed.fills.iter_mut().filter(|fill| fill.page == page);
    page_fills.for_each(|fill| back(&mut fill.bounds));
}

/// 段を積んだ後のページ `page` の小段。表をまたぐものは除く。
pub(super) fn stacked(
    parsed: &ParsedDocument,
    page: usize,
    tables: &[PositionedTable],
) -> Vec<SubTier> {
    let Some(source) = parsed
        .pages
        .iter()
        .find(|candidate| candidate.page_number == page && vertical_pages::is_vertical(candidate))
    else {
        return Vec::new();
    };
    let tiers = vertical_pages::tiers(parsed, source);
    let mut found = tiers
        .iter()
        .enumerate()
        .flat_map(|(index, &tier)| {
            find(parsed, page, &[tier])
                .into_iter()
                .filter(move |split| {
                    vertical_pages::tier_of(source, center(&split.rule).1) == index
                })
                .collect::<Vec<_>>()
        })
        .filter(|split| {
            !tables
                .iter()
                .filter(|table| table.page == page)
                .any(|table| {
                    let bounds = normalized_bounds(table.bounds);
                    split.meets(&bounds) && split.crosses(&bounds)
                })
        })
        .collect::<Vec<_>>();
    found.sort_by(|a, b| b.rule.y1.total_cmp(&a.rule.y1));
    found
}

/// 小段 `splits` の行をまとめる位置（最初のブロック）ごとの一行の表。
///
/// `tier_top` は段の番号からその段の上端を返す。段の頭の小段は、段の上端からの空きを置く。
pub(super) fn plans(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    splits: &[SubTier],
    tier_origin: impl Fn(usize) -> f32,
    tier_top: impl Fn(usize) -> f32,
) -> BTreeMap<usize, vertical_side_prose::Plan> {
    splits
        .iter()
        .filter_map(|split| plan(blocks, page, split, &tier_origin, &tier_top))
        .collect()
}

/// 小段 `split` の続くブロックを一行二セルの表にする。
fn plan(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    split: &SubTier,
    tier_origin: impl Fn(usize) -> f32,
    tier_top: impl Fn(usize) -> f32,
) -> Option<(usize, vertical_side_prose::Plan)> {
    let middle = |block: &StructuredBlock| match block {
        StructuredBlock::Paragraph { line, .. } => Some((
            f32::midpoint(line.left_x, line.right_x),
            line.top_y - structured_line_max_font_size(line) / 2.0,
        )),
        StructuredBlock::Table { table, .. } => Some(center(&normalized_bounds(table.bounds))),
        StructuredBlock::Image { .. } => None,
    };
    let inside = |block: &StructuredBlock| middle(block).is_some_and(|(_, y)| split.holds(y));
    let first = blocks.iter().position(inside)?;
    let last = first + blocks[first..].iter().take_while(|b| inside(b)).count() - 1;
    if blocks[last + 1..].iter().any(inside) {
        return None;
    }
    let members = &blocks[first..=last];
    let top = members
        .iter()
        .map(StructuredBlock::top_y)
        .fold(f32::NEG_INFINITY, f32::max);
    let tier = vertical_pages::tier_of(page, top);
    let origin = tier_origin(tier);
    let (mut upper, mut lower): (Vec<_>, Vec<_>) = members
        .iter()
        .cloned()
        .partition(|block| middle(block).is_some_and(|(x, _)| x < split.x()));
    for side in [&mut upper, &mut lower] {
        side.sort_by(|a, b| b.top_y().total_cmp(&a.top_y()));
    }
    if upper.is_empty() || lower.is_empty() {
        return None;
    }
    let end = split.tier.1 + LINE_END_ROOM_PT;
    // 上のセルは下の小段の字の始まりまで広げる。LibreOffice はセルの外の字を切るので、数字と和文の間の
    // 空きで長くなった行の最後の字が、罫線の位置のセルの端で欠ける（官報 0645）。
    let cut = lower
        .iter()
        .filter_map(|block| match block {
            StructuredBlock::Paragraph { line, .. } => Some(line.left_x),
            StructuredBlock::Table { table, .. } => {
                Some(normalized_bounds(positioned_table_layout_bounds(table)).x0)
            }
            StructuredBlock::Image { .. } => None,
        })
        .fold(split.x() + LINE_END_ROOM_PT, f32::min)
        .max(split.x());
    let widths = [
        pdf_points_to_twips(cut - origin)?,
        pdf_points_to_twips(end - cut)?,
    ];
    let cell = |index: usize| TableCell::new().width(widths[index], WidthType::Dxa);
    let cells = vec![
        prose(cell(0), upper, (origin, cut), top)?,
        prose(cell(1), lower, (cut, end), top)?,
    ];
    let above = first
        .checked_sub(1)
        .map(|index| blocks[index].bottom_y())
        .filter(|&bottom| vertical_pages::tier_of(page, bottom) == tier)
        .unwrap_or_else(|| tier_top(tier));
    let bottom = members
        .iter()
        .map(StructuredBlock::bottom_y)
        .fold(f32::INFINITY, f32::min);
    Some((
        first,
        vertical_side_prose::Plan {
            last,
            before: pdf_vertical_blank_gap_between_y(above, top).unwrap_or(0),
            bottom,
            table: vertical_table_pairs::without_borders(cells, widths.to_vec(), 0),
        },
    ))
}

/// 小段の行 `blocks` を、左右の範囲 `(origin, end)` のセルに、上端 `top` からの原本の空きで組む。
fn prose(
    mut cell: TableCell,
    blocks: Vec<StructuredBlock>,
    (origin, end): (f32, f32),
    top: f32,
) -> Option<TableCell> {
    let mut previous: Option<StructuredTextLine> = None;
    // 行の前の空きを測る、前の表の下端（または小段の上端）。
    let mut edge = top;
    let mut debt = 0;
    for block in joined_rows(blocks, origin) {
        let (mut line, tabs) = match block {
            StructuredBlock::Paragraph { line, tabs, .. } => (line, tabs),
            StructuredBlock::Table { table, .. } => {
                let bounds = normalized_bounds(positioned_table_layout_bounds(&table));
                table.table.validate().ok()?;
                let above = previous.take().map_or(edge, |line| {
                    line.top_y - structured_line_max_font_size(&line)
                });
                if let Some(gap) =
                    pdf_vertical_blank_gap_between_y(above, bounds.y1).filter(|&gap| gap > 0)
                {
                    cell = cell.add_paragraph(vertical_table_lanes::gap(gap));
                }
                cell = vertical_table_lanes::with_table(cell, &table, origin);
                edge = bounds.y0;
                continue;
            }
            StructuredBlock::Image { .. } => return None,
        };
        line.alignment = ParagraphAlignment::Left;
        let paragraph = match tabs {
            Some(tabs) => tabs.paragraph(&line),
            None => {
                if let Some(runs) = native_table_text::condensed_beyond(&line, end, -FIT_SLACK) {
                    line.runs = runs;
                }
                vertical_line_runs(&line)
            }
        };
        let before = match &previous {
            Some(previous) => overlap_carried_gap_twips(Some(previous), &line, &mut debt),
            None => pdf_vertical_blank_gap_between_y(edge, line.top_y),
        }
        .unwrap_or(0);
        let before = ruby::absorb_space_before(before, &line.runs);
        let spacing = native_line_pitch::spacing(structured_line_max_font_size(&line), before, 0)?;
        let paragraph = position_structured_paragraph(paragraph, &line, origin, None, None);
        cell = cell.add_paragraph(
            native_table_text::with_line_end_ems(paragraph, &line, LINE_END_ROOM_EM)
                .line_spacing(spacing),
        );
        previous = Some(line);
    }
    Some(cell)
}

/// 行の終わりとセルの終わりの間に残す余り（pt）。
const FIT_SLACK: f32 = 0.25;

/// 同じ行に離れて並ぶ断片を、原本の位置のタブで一つの段落にまとめる。
fn joined_rows(blocks: Vec<StructuredBlock>, origin: f32) -> Vec<StructuredBlock> {
    let mut rows: Vec<StructuredBlock> = Vec::new();
    for mut block in blocks {
        if let Some(last) = rows.last_mut()
            && let Some(stop) = same_row_stop(last, &block, origin)
            && split_body_row_tabs::merge_positioned_tab(last, &mut block, stop, TabValueType::Left)
        {
            continue;
        }
        rows.push(block);
    }
    rows
}

/// `right` が `left` と同じ行の後ろにあれば、セルの頭 `origin` からの位置（twips）。
fn same_row_stop(left: &StructuredBlock, right: &StructuredBlock, origin: f32) -> Option<usize> {
    let (
        StructuredBlock::Paragraph {
            line: a,
            tabs: None,
            ..
        },
        StructuredBlock::Paragraph {
            line: b,
            tabs: None,
            ..
        },
    ) = (left, right)
    else {
        return None;
    };
    let (size, other) = (
        structured_line_max_font_size(a),
        structured_line_max_font_size(b),
    );
    let offset = (a.top_y - size / 2.0) - (b.top_y - other / 2.0);
    (offset.abs() <= 0.25 * size && b.left_x >= a.right_x)
        .then(|| pdf_points_to_twips(b.left_x - origin))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用の罫線。
    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    /// テスト用の、段 (57, 420) の上下の小段に 4 行ずつ並ぶ回した座標のページ。
    fn split_page() -> ParsedDocument {
        let row = |body: &str, x0: f32, row: usize| {
            let y = 100.0 + 15.0 * row as f32;
            vertical_pages::tests::text(body, x0, y, x0 + 160.0, y + 8.0)
        };
        let mut parsed = vertical_pages::tests::document(
            (0..4)
                .flat_map(|index| [row("上の公告", 60.0, index), row("下の公告", 250.0, index)])
                .collect(),
        );
        parsed.graphics = vec![rule(235.0, 95.0, 235.0, 158.0)];
        parsed
    }

    /// 段の左右の範囲。
    const TIER: (f32, f32) = (57.0, 420.0);

    /// 段の一部の行だけを分ける罫線は小段の区切りで、字が横切る罫線は違う。
    #[test]
    fn a_rule_between_two_blocks_of_rows_splits_the_tier() {
        let mut parsed = split_page();
        assert_eq!(find(&parsed, 0, &[TIER]).len(), 1);
        parsed.text_elements.push(vertical_pages::tests::text(
            "罫線を横切る行",
            200.0,
            130.0,
            300.0,
            138.0,
        ));
        assert!(find(&parsed, 0, &[TIER]).is_empty());
    }

    /// 両端が直交する罫線に接する囲みの辺（官報 0463）は、小段の区切りにしない。
    #[test]
    fn a_side_of_a_box_is_not_a_separator() {
        let mut parsed = split_page();
        parsed.graphics.push(rule(235.0, 95.0, 400.0, 95.0));
        assert_eq!(find(&parsed, 0, &[TIER]).len(), 1);
        parsed.graphics.push(rule(235.0, 158.0, 400.0, 158.0));
        assert!(find(&parsed, 0, &[TIER]).is_empty());
    }

    /// 一方の端の開いた表の列の境（官報 0050）は、小段の区切りにしない。
    #[test]
    fn a_column_of_an_open_table_is_not_a_separator() {
        let mut parsed = split_page();
        parsed.graphics.push(rule(57.0, 95.0, 419.0, 95.0));
        assert_eq!(find(&parsed, 0, &[TIER]).len(), 1);
        parsed.graphics.push(rule(57.0, 95.0, 57.0, 158.0));
        parsed.graphics.push(rule(419.0, 95.0, 419.0, 158.0));
        assert!(find(&parsed, 0, &[TIER]).is_empty());
    }

    /// 同じ行を三つに分ける段（官報 0437）は二つのセルに組まない。
    #[test]
    fn three_blocks_in_a_tier_are_left_alone() {
        let mut parsed = split_page();
        parsed.graphics.push(rule(415.0, 95.0, 415.0, 158.0));
        for index in 0..4 {
            let y = 100.0 + 15.0 * index as f32;
            let body = vertical_pages::tests::text("三つ目", 430.0, y, 480.0, y + 8.0);
            parsed.text_elements.push(body);
        }
        assert!(find(&parsed, 0, &[(57.0, 500.0)]).is_empty());
    }

    /// 寄せた字は別の段に入り、戻すと元の位置に帰る。
    #[test]
    fn parked_text_returns_to_its_place() {
        let mut parsed = split_page();
        let before = parsed.text_elements.iter().map(|text| text.bounds);
        let before = before.collect::<Vec<_>>();
        let splits = find(&parsed, 0, &[TIER]);
        let mut tiers = vec![TIER];
        park(&mut parsed, 0, &splits, &mut tiers);
        for (index, text) in parsed.text_elements.iter().enumerate() {
            let (x0, x1) = tiers[1 + index % 2];
            assert!(text.bounds.x0 >= x0 && text.bounds.x1 <= x1);
        }
        unpark(&mut parsed, 0);
        let after = parsed.text_elements.iter().map(|text| text.bounds);
        for (before, after) in before.iter().zip(after) {
            assert!((before.x0 - after.x0).abs() < 0.01 && before.y0 == after.y0);
        }
    }

    /// 梱包した DOCX の本文の XML。
    fn document_xml(docx: impl Into<PreparedDocx>) -> String {
        let bytes = pack_docx_to_bytes(docx, &[]).unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        let mut part = archive.by_name("word/document.xml").unwrap();
        std::io::Read::read_to_string(&mut part, &mut xml).unwrap();
        xml
    }

    /// 上の小段の行に下の小段の行を続けず、上の小段を読み終えてから下の小段を読む
    /// （官報 0152・0288）。
    #[test]
    fn rows_of_the_two_blocks_are_not_joined() {
        let lead = "農業の担い手に対する経営安定のための交付金の交付に関する法律";
        let mut elements = (0..4)
            .map(|row| {
                let x = 500.0 + 15.0 * row as f32;
                vertical_pages::tests::text(lead, x, 420.0, x + 8.0, 780.0)
            })
            .collect::<Vec<_>>();
        for row in 0..4 {
            let x = 420.0 + 15.0 * row as f32;
            let upper = vertical_pages::tests::text("上の公告の行", x, 610.0, x + 8.0, 780.0);
            let lower = vertical_pages::tests::text("下の公告の行", x, 420.0, x + 8.0, 590.0);
            elements.extend([upper, lower]);
        }
        let mut parsed = vertical_pages::tests::document(elements);
        parsed.graphics = vec![rule(415.0, 600.0, 480.0, 600.0)];
        vertical_pages::rotate(&mut parsed, None);
        let docx =
            build_structured_docx_from_owned_images(&mut parsed, &None, &[], &Default::default())
                .unwrap();
        let xml = document_xml(docx);
        let joined = xml
            .split("</w:p>")
            .filter(|paragraph| paragraph.contains("上の公告") && paragraph.contains("下の公告"))
            .count();
        assert_eq!(joined, 0, "{xml}");
        assert_eq!(xml.matches("下の公告の行").count(), 4);
        assert!(xml.rfind("上の公告") < xml.find("下の公告"), "{xml}");
    }

    /// 上下の小段は一行二セルの表になり、それぞれのセルに自分の行だけを上から順に持つ。
    #[test]
    fn each_block_gets_its_own_cell() {
        let line = |text: &str, left_x: f32, top_y: f32| StructuredBlock::Paragraph {
            top_y,
            flow_index: 0,
            line: StructuredTextLine {
                top_y,
                left_x,
                right_x: left_x + 100.0,
                alignment: ParagraphAlignment::Left,
                text: text.into(),
                runs: vec![StructuredTextRun {
                    text: text.into(),
                    style: StructuredTextStyle {
                        font_size: 8.0,
                        ..Default::default()
                    },
                }],
                split_from_row: false,
                tab_baseline: None,
                algorithm_marker_baseline: None,
            },
            tabs: None,
        };
        let page = ParsedPage {
            page_number: 0,
            width: 842.0,
            height: 595.0,
            rotation: vertical_pages::MARK + 360,
        };
        let split = SubTier {
            rule: rule(235.0, 95.0, 235.0, 158.0).bounds,
            tier: TIER,
        };
        let blocks = vec![
            line("段の全体の行", 60.0, 180.0),
            line("上一", 60.0, 153.0),
            line("下一", 250.0, 153.0),
            line("上二", 60.0, 138.0),
            line("下二", 250.0, 136.0),
        ];
        let mut plans = plans(&blocks, &page, &[split], |_| 57.0, |_| 595.0);
        let plan = plans.remove(&1).expect("小段の表");
        assert_eq!(plan.last, 4);
        let xml = document_xml(Docx::new().add_table(plan.table));
        let cells = xml.split("</w:tc>").collect::<Vec<_>>();
        assert!(cells[0].contains("上一") && cells[0].contains("上二"));
        assert!(!cells[0].contains("下一") && !cells[0].contains("下二"));
        assert!(cells[1].find("下一") < cells[1].find("下二"));
        assert!(!cells[1].contains("上"));
    }
}
