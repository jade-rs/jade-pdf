//! 縦書きの行の中の囲み（改正表の抜粋など）を、その行の前後の本文と同じ送り幅に置く。
//!
//! 囲みは表になり、行の前後の本文は表の前後の別の行になる。原本では囲みの幅の中に行が
//! 通るので、表・前の本文・後の本文を罫線の無い一行の表のセルに並べる。
use super::*;

use vertical_table_lanes::{prose, with_table};

/// 囲みの幅（行の幅の向き）の上限（字の大きさに対する比）。これより広い表は行の中の囲みではない。
/// 官報 1321 の 7 ページの改正表の抜粋は 18 行分ある。
const MAX_BOX_LINES: f32 = 20.0;

/// 囲みの表と、その送り幅に載る行の前後の本文をまとめる位置（最初のブロック）ごとの計画。
pub(super) fn plans(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    tiers: &[(f32, f32)],
    tier_origin: impl Fn(usize) -> f32,
) -> BTreeMap<usize, vertical_side_prose::Plan> {
    let mut plans = BTreeMap::new();
    let mut next = 0;
    // 直前の一行の表の最後のブロックと下端。
    let mut previous = None;
    for (index, block) in blocks.iter().enumerate() {
        let StructuredBlock::Table { table, .. } = block else {
            continue;
        };
        if index < next {
            continue;
        }
        let tier = vertical_pages::tier_of(page, block.top_y());
        let Some(&(_, limit)) = tiers.get(tier) else {
            continue;
        };
        if let Some((first, plan)) = assemble(
            blocks,
            index,
            table,
            (page, tier),
            tier_origin(tier),
            limit,
            previous,
        ) && first >= next
        {
            next = plan.last + 1;
            previous = Some((plan.last, plan.bottom));
            plans.insert(first, plan);
        }
    }
    plans
}

/// 囲み `bounds` の送り幅に収まり、囲みの前（真）または後（偽）に置かれた本文の行。
fn line_through(
    block: &StructuredBlock,
    bounds: ParsedBounds,
    origin: f32,
    limit: f32,
) -> Option<(&StructuredTextLine, bool)> {
    let StructuredBlock::Paragraph {
        line, tabs: None, ..
    } = block
    else {
        return None;
    };
    let size = structured_line_max_font_size(line);
    let inside = line.top_y <= bounds.y1 + 0.5
        && line.top_y - size >= bounds.y0 - 0.5
        && bounds.y1 - bounds.y0 <= MAX_BOX_LINES * size;
    let before = line.left_x >= origin - 0.5 && line.right_x <= bounds.x0 + size;
    let after = line.left_x >= bounds.x1 - size && line.right_x <= limit + 0.5;
    (inside && (before || after)).then_some((line, before))
}

/// 行の中の囲みの中央と、囲みへ入る行の字の中央のずれの許容（字の大きさに対する比）。
const CENTER_TOLERANCE: f32 = 0.3;

/// 行 `line` が囲み `bounds` の中央を通り、囲みの頭（前の本文 `before`）か尻（後の本文）に接するか。
///
/// 行の中の囲みには、囲みの中央の行が囲みの頭まで来て尻から続く。罫線の表の横に並ぶ本文の行
/// （段の中の別の表）は表に接しない。
fn runs_into(line: &StructuredTextLine, bounds: ParsedBounds, before: bool) -> bool {
    let size = structured_line_max_font_size(line);
    let center = line.top_y - size / 2.0;
    (center - (bounds.y0 + bounds.y1) / 2.0).abs() <= CENTER_TOLERANCE * size
        && if before {
            line.right_x >= bounds.x0 - size
        } else {
            line.left_x <= bounds.x1 + size
        }
}

/// 行 `line` を全角の送りで組んだ長さ。
fn full_width(line: &StructuredTextLine) -> f32 {
    let count = line
        .runs
        .iter()
        .map(|run| run.text.chars().filter(|ch| !ch.is_whitespace()).count())
        .sum::<usize>();
    count as f32 * structured_line_max_font_size(line)
}

/// 詰めた行をセルに収めるときに残す余り（pt）。セルの幅いっぱいでは LibreOffice が最後の字を
/// 折り返す（官報 1321 の「」を」）。
const FIT_SLACK: f32 = 0.5;

/// 一字あたりに詰める字間の上限（字の大きさに対する比）。
const FIT_MAX_EM: f32 = 0.3;

/// 行 `line` を全角の送りで組んで `end` を越える分を、行の字に均した負の字間で詰めた写し。
///
/// 原本は約物を半角に詰めて囲みの頭までに収める。字間を持つ run・ルビ・字の大きさの違う run の
/// ある行と、一字あたり [`FIT_MAX_EM`] を越えて詰める行は組めない。
fn fitted(line: &StructuredTextLine, end: f32) -> Option<StructuredTextLine> {
    let size = structured_line_max_font_size(line);
    let count = line
        .runs
        .iter()
        .map(|run| run.text.chars().filter(|ch| !ch.is_whitespace()).count())
        .sum::<usize>();
    let deficit = count as f32 * size + FIT_SLACK - (end - line.left_x);
    let mut line = line.clone();
    if deficit <= 0.0 || count == 0 {
        return Some(line);
    }
    if deficit > FIT_MAX_EM * size * count as f32
        || line.runs.iter().any(|run| {
            run.style.source_spacing.is_some()
                || run.style.ruby.is_some()
                || (run.style.font_size - size).abs() > 0.01
        })
    {
        return None;
    }
    let spacing = -((deficit * 20.0 / count as f32).ceil() as i32);
    for run in &mut line.runs {
        run.style.source_spacing = Some(spacing);
    }
    Some(line)
}

/// 表 `index` の前後に続く、表の送り幅に収まる行（前の本文・後の本文）を集めて一行の表にする。
///
/// `previous` は直前の一行の表の最後のブロックと下端。そのすぐ後に続く表の前の空きは、前の
/// ブロック（前の表の行の後の本文）でなく前の表の下端から測る。表が段 `tier` の頭にあり、前の
/// ブロックが前の段にあれば、空きは置かない。
fn assemble(
    blocks: &[StructuredBlock],
    index: usize,
    table: &PositionedTable,
    (page, tier): (&ParsedPage, usize),
    origin: f32,
    limit: f32,
    previous: Option<(usize, f32)>,
) -> Option<(usize, vertical_side_prose::Plan)> {
    let bounds = normalized_bounds(positioned_table_layout_bounds(table));
    if !table.nested_tables.is_empty()
        || table.vertical_notice.is_some()
        || table.table.validate().is_err()
    {
        return None;
    }
    let width = vertical_table_pairs::source_width(table, bounds)?;
    let through = |block| line_through(block, bounds, origin, limit);
    let first = index
        - blocks[..index]
            .iter()
            .rev()
            .take_while(|block| through(block).is_some())
            .count();
    let last = index
        + blocks[index + 1..]
            .iter()
            .take_while(|block| through(block).is_some())
            .count();
    if first == last
        || !blocks[first..=last]
            .iter()
            .filter_map(through)
            .any(|(line, before)| runs_into(line, bounds, before))
    {
        return None;
    }
    let (before, after): (Vec<_>, Vec<_>) = blocks[first..=last]
        .iter()
        .filter_map(through)
        .partition(|(_, before)| *before);
    // 後の本文は全角の送りの長さまで取る（段の終わりまで）。
    let end = after
        .iter()
        .map(|(line, _)| line.right_x.max(line.left_x + full_width(line)))
        .fold(bounds.x1, f32::max)
        .min(limit);
    let before = before
        .into_iter()
        .map(|(line, _)| fitted(line, bounds.x0))
        .collect::<Option<Vec<_>>>()?;
    let after = after
        .into_iter()
        .map(|(line, _)| fitted(line, end))
        .collect::<Option<Vec<_>>>()?;
    let widths = [
        pdf_points_to_twips(bounds.x0 - origin)?,
        width,
        pdf_points_to_twips(end - bounds.x1)?,
    ];
    let cell = |width: usize| TableCell::new().width(width, WidthType::Dxa);
    let (lead, lead_bottom) = prose(
        cell(widths[0]),
        &before.iter().collect::<Vec<_>>(),
        origin,
        bounds.y1,
    )?;
    let (tail, tail_bottom) = prose(
        cell(widths[2]),
        &after.iter().collect::<Vec<_>>(),
        bounds.x1,
        bounds.y1,
    )?;
    let cells = vec![lead, with_table(cell(width), table, bounds.x0), tail];
    let previous_bottom = match previous {
        Some((last, bottom)) if last + 1 == first => Some(bottom),
        _ => first.checked_sub(1).map(|i| blocks[i].bottom_y()),
    }
    .filter(|&bottom| vertical_pages::tier_of(page, bottom) == tier);
    let gap = previous_bottom
        .and_then(|bottom| pdf_vertical_blank_gap_between_y(bottom, bounds.y1))
        .unwrap_or(0);
    Some((
        first,
        vertical_side_prose::Plan {
            last,
            before: gap,
            bottom: bounds.y0.min(lead_bottom).min(tail_bottom),
            table: vertical_table_pairs::without_borders(cells, widths.to_vec(), 0),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用の 1 行の段落ブロック（回した座標）。
    fn line(text: &str, left_x: f32, right_x: f32, top_y: f32) -> StructuredBlock {
        StructuredBlock::Paragraph {
            top_y,
            flow_index: 0,
            line: StructuredTextLine {
                top_y,
                left_x,
                right_x,
                alignment: ParagraphAlignment::Left,
                text: text.into(),
                runs: vec![StructuredTextRun {
                    text: text.into(),
                    style: StructuredTextStyle {
                        font_size: 8.,
                        ..Default::default()
                    },
                }],
                split_from_row: false,
                tab_baseline: None,
                algorithm_marker_baseline: None,
            },
            tabs: None,
        }
    }

    /// テスト用の囲みの表（1 行 2 列、回した座標）。欄の幅の和は囲みの長さ。
    fn boxed(bounds: ParsedBounds) -> StructuredBlock {
        let table = PositionedTable {
            page: 0,
            bounds,
            stroke_width: 0.3,
            font_name: None,
            font_embedded: false,
            embedded_face: None,
            font_size: Some(8.),
            column_widths_twips: {
                let width = ((bounds.x1 - bounds.x0) * 20.0).round() as usize;
                vec![width / 2, width - width / 2]
            },
            source_rule_grid: None,
            row_heights_twips: vec![500.],
            legacy_source_grid_row_heights: None,
            source_row_heights_twips: None,
            table: OcrTable::new(vec![vec![
                "及びデジタル庁".into(),
                "、デジタル庁及び復興庁".into(),
            ]]),
            cell_underlines: vec![vec![false; 2]],
            cell_alignments: vec![vec![ParagraphAlignment::Left; 2]],
            plain_source_grid: false,
            row_heights_are_minimums: false,
            docx_table: None,
            native_cells: vec![vec![None; 2]],
            source_cell_runs: Vec::new(),
            nested_tables: Vec::new(),
            tier_cut_edges: [None; 2],
            vertical_notice: None,
        };
        StructuredBlock::Table {
            order_index: 0,
            top_y: bounds.y1,
            table,
            band_rank: (false, 0),
        }
    }

    /// テスト用の回した 1 段のページ。
    fn page() -> ParsedPage {
        ParsedPage {
            page_number: 0,
            width: 842.0,
            height: 595.0,
            rotation: 0,
        }
    }

    /// 表の行のセルの数。
    fn cell_count(table: &Table) -> usize {
        let docx_rs::TableChild::TableRow(row) = &table.rows[0];
        row.cells.len()
    }

    /// 官報 0005 の 2 行分の囲み（回した座標）。囲みの前の「…の事務」に、「」と後の「」を「及び防災」は
    /// 囲みと同じ送り幅の一行の表のセルになり、次の行はまとめない。官報 1321 の 19 ページの
    /// 「…総所得金額…」の囲みも同じ形。
    #[test]
    fn a_box_and_the_line_through_it_share_one_row() {
        let bounds = ParsedBounds {
            x0: 193.5,
            y0: 451.5,
            x1: 368.5,
            y1: 476.5,
        };
        let blocks = vec![
            line("に、「各府省及びデジタル庁」を", 74.9, 420.0, 487.2),
            boxed(bounds),
            line("「、防災庁及び復興庁の事務」に、「", 74.9, 200.0, 467.9),
            line("」を「及び防災", 369.1, 428.0, 467.9),
            line("庁、防災庁及び復興庁」に改め", 69.0, 428.0, 443.6),
        ];
        let plans = plans(&blocks, &page(), &[(66.0, 430.0)], |_| 66.0);
        let plan = &plans[&1];
        assert_eq!(plan.last, 3);
        assert_eq!(cell_count(&plan.table), 3);
    }

    /// 囲みの前の本文は、原本で約物を半角に詰めて囲みの頭までに収めている。全角の送りでは囲みの頭を
    /// 越えてセルの中で折り返すので、越えた分を字間で詰める（官報 0005）。
    #[test]
    fn the_line_before_a_box_fits_before_the_box() {
        use docx_rs::BuildXML;
        let bounds = ParsedBounds {
            x0: 193.5,
            y0: 451.5,
            x1: 368.5,
            y1: 476.5,
        };
        let lead = "「、防災庁及び復興庁の事務」に、「";
        let blocks = vec![
            boxed(bounds),
            line(lead, 74.9, 200.0, 467.9),
            line("」を「及び防災", 369.1, 428.0, 467.9),
        ];
        let plans = plans(&blocks, &page(), &[(66.0, 430.0)], |_| 66.0);
        let xml = String::from_utf8(plans[&0].table.build()).unwrap();
        let spacing = xml
            .split(r#"<w:spacing w:val=""#)
            .nth(1)
            .and_then(|tail| tail.split('"').next())
            .and_then(|value| value.parse::<f32>().ok())
            .unwrap();
        let advance = lead.chars().count() as f32 * (8.0 + spacing / 20.0);
        assert!(advance <= bounds.x0 - 74.9, "{advance}");
    }

    /// 官報 1321 の 19 ページの 10 行分の囲み（幅 81pt、回した座標）。何行分の囲みでも、囲みの
    /// 中央を通る行の「一条第一号の項中「」と「」を「」は囲みと同じ送り幅の一行の表のセルになる。
    #[test]
    fn a_wide_box_and_the_line_through_it_share_one_row() {
        let bounds = ParsedBounds {
            x0: 130.0,
            y0: 872.0,
            x1: 385.0,
            y1: 953.0,
        };
        let blocks = vec![
            boxed(bounds),
            line("一条第一号の項中「", 64.2, 132.0, 916.4),
            line("」を「", 385.1, 400.8, 915.8),
        ];
        let plans = plans(&blocks, &page(), &[(57.0, 425.0)], |_| 57.0);
        assert_eq!(plans[&0].last, 2);
    }

    /// 官報 1321 の 7 ページの 18 行分の囲み（幅 145pt、回した座標）。「二百六十一条第一号の項中「」が
    /// 囲みの中央に入るので、囲みと同じ送り幅の一行の表にする。
    #[test]
    fn an_eighteen_line_box_and_its_lead_share_one_row() {
        let bounds = ParsedBounds {
            x0: 162.0,
            y0: 641.0,
            x1: 417.0,
            y1: 786.0,
        };
        let blocks = vec![
            line("二百六十一条第一号の項中「", 62.3, 160.8, 717.4),
            boxed(bounds),
        ];
        let plans = plans(&blocks, &page(), &[(57.0, 425.0)], |_| 57.0);
        assert_eq!(plans[&0].last, 1);
    }

    /// 官報 1321 の 7 ページの続く二つの囲み（4 行分と 18 行分、回した座標）。後の囲みの前の空きは、
    /// 前の囲みの行の後の本文「」に改め、同表第」（下端 802）からでなく、前の一行の表の下端（前の囲みの
    /// 尻 790）から測る（4pt）。
    #[test]
    fn a_band_right_after_another_band_starts_from_its_bottom() {
        let blocks = vec![
            boxed(ParsedBounds {
                x0: 110.0,
                y0: 790.0,
                x1: 365.0,
                y1: 823.0,
            }),
            line("譲渡所」を「", 61.3, 113.1, 810.04),
            line("」に改め、同表第", 365.06, 420.55, 809.97),
            boxed(ParsedBounds {
                x0: 162.0,
                y0: 641.0,
                x1: 417.0,
                y1: 786.0,
            }),
            line("二百六十一条第一号の項中「", 62.3, 160.8, 717.4),
        ];
        let plans = plans(&blocks, &page(), &[(57.0, 425.0)], |_| 57.0);
        assert_eq!(plans[&3].before, 80);
    }

    /// 官報 1321 の 7 ページの下の段の頭の 18 行分の囲み（回した座標、2 段のページ）。直前のブロックは
    /// 上の段の最後の「」」で、段をまたいだ空き（91pt）を囲みの前に置かない。
    #[test]
    fn a_band_at_the_head_of_a_tier_has_no_gap_from_the_tier_above() {
        let page = ParsedPage {
            page_number: 0,
            width: 842.0,
            height: 1190.0,
            rotation: vertical_pages::MARK + 720,
        };
        let blocks = vec![
            line("」", 417.1, 424.0, 648.4),
            boxed(ParsedBounds {
                x0: 446.0,
                y0: 404.0,
                x1: 701.0,
                y1: 549.0,
            }),
            line("を「", 429.6, 444.8, 479.3),
            line("」に改める。", 701.1, 748.0, 479.9),
        ];
        let plans = plans(&blocks, &page, &[(57.0, 425.0), (429.0, 793.0)], |tier| {
            [57.0, 429.0][tier]
        });
        assert_eq!(plans[&1].before, 0);
    }

    /// 何行分もの罫線の表の横に並ぶ本文の行は、表の中央を通っても表に接しないので、行の中の
    /// 囲みではない（段の中の別の表）。
    #[test]
    fn lines_beside_a_wide_table_that_do_not_run_into_it_stay() {
        let bounds = ParsedBounds {
            x0: 340.0,
            y0: 500.0,
            x1: 540.0,
            y1: 560.0,
        };
        let blocks = vec![
            line("上の段の一行目", 62.0, 174.0, 548.0),
            line("上の段の二行目", 62.0, 174.0, 534.0),
            boxed(bounds),
        ];
        assert!(plans(&blocks, &page(), &[(57.0, 560.0)], |_| 57.0).is_empty());
    }

    /// 官報 1321 の 7 ページの 4 行分の囲み（回した座標）。囲みの前の「配当所」と「譲渡所」を「」は
    /// 字の大きさと同じ送りのベタ組みで、字の枠が丸めで 0.14pt 重なる。重なっても前の本文のセルに
    /// 2 行とも組み、囲みと同じ送り幅の一行の表にする。
    #[test]
    fn solid_set_lines_before_a_box_share_its_row() {
        let bounds = ParsedBounds {
            x0: 110.0,
            y0: 790.0,
            x1: 365.0,
            y1: 823.0,
        };
        let blocks = vec![
            boxed(bounds),
            line("配当所", 61.4, 84.6, 817.9),
            line("譲渡所」を「", 61.3, 113.1, 810.04),
            line("」に改め、同表第", 365.06, 420.55, 809.97),
        ];
        let plans = plans(&blocks, &page(), &[(57.0, 425.0)], |_| 57.0);
        assert_eq!(plans[&0].last, 3);
    }

    /// 囲みの送り幅に本文の無い表（独立した表）はまとめない。
    #[test]
    fn a_table_without_a_line_through_it_stays() {
        let bounds = ParsedBounds {
            x0: 193.5,
            y0: 451.5,
            x1: 368.5,
            y1: 476.5,
        };
        let blocks = vec![
            line("に、「各府省及びデジタル庁」を", 74.9, 420.0, 487.2),
            boxed(bounds),
            line("庁、防災庁及び復興庁」に改め", 69.0, 428.0, 443.6),
        ];
        assert!(plans(&blocks, &page(), &[(66.0, 430.0)], |_| 66.0).is_empty());
    }
}
