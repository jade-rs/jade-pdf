//! 段の流れの中で左右に並ぶ二つの表（決算公告の囲みの貸借対照表と損益計算書など）を、罫線の
//! 無い一行の外側の表のセルに並べる。順に積むと二表の高さの和を使い、段からあふれる。
use super::*;

/// 並べる二表の、短い方の高さに対する上下の重なりの最小の割合。
const MIN_OVERLAP_RATIO: f32 = 0.5;
/// 二表の間に要る最小の空き（pt）。
const MIN_GAP_PT: f32 = 2.0;

/// 並べられる二表を外側の表にまとめる。`blocks` は読む順に並んでいること。
pub(super) fn group(blocks: &mut Vec<StructuredBlock>, in_band_cell: bool) {
    let mut index = 0;
    while index < blocks.len() {
        let Some((partner, labels)) = partner(blocks, index, in_band_cell) else {
            index += 1;
            continue;
        };
        let headings = if labels.is_empty() {
            headings(blocks, index, partner)
        } else {
            Vec::new()
        };
        // 表の左外の縦の見出しは、外側の表の見出しの列へ移し、低い方の表の上の見出しは子表の
        // セルへ移す（読む順の文字片を取り除く）。
        let mut removed = labels.iter().chain(&headings).copied().collect::<Vec<_>>();
        removed.sort_unstable();
        let mut texts = Vec::new();
        let mut heading_lines = Vec::new();
        for &position in removed.iter().rev() {
            if let StructuredBlock::Paragraph { line, .. } = blocks.remove(position) {
                if headings.contains(&position) {
                    heading_lines.push(line);
                } else {
                    texts.push(line);
                }
            }
        }
        texts.reverse();
        heading_lines.reverse();
        let shift = |position: usize| position - removed.iter().filter(|&&r| r < position).count();
        index = shift(index);
        let partner = shift(partner);
        // 外側の表は後に読む表の位置に置く（二表の見出しの行が先に来る）。
        let StructuredBlock::Table { table: first, .. } = blocks.remove(index) else {
            unreachable!("candidate is a table");
        };
        let partner = partner - 1;
        if let StructuredBlock::Table { table, top_y, .. } = &mut blocks[partner] {
            let second = std::mem::replace(table, container(&first, table));
            let (left, right) = if first.bounds.x0 < second.bounds.x0 {
                (first, second)
            } else {
                (second, first)
            };
            if texts.is_empty() {
                table.column_widths_twips = widths(&left, &right);
            } else {
                labelled(table, &left, &right, &texts);
            }
            if !heading_lines.is_empty() {
                place_headings(table, &left, &right, heading_lines);
                *top_y = normalized_bounds(table.bounds).y1;
            }
            table.nested_tables = vec![left, right];
        }
    }
}

/// 二表の上端の差の高さに並ぶ、低い方の表の上の見出しの行の位置（官報 0954 の縦書きの公告の
/// 横の社名や「貸借対照表の要旨」）。外側の表の前に積むと、高い方の表がその行の分だけ下がり、
/// 囲みが原本より高くなる。行が高い方の表の側へ掛かるか、同じ高さに二つ並ぶときは移さない。
fn headings(blocks: &[StructuredBlock], index: usize, partner: usize) -> Vec<usize> {
    let (Some(first), Some(second)) = (candidate(&blocks[index]), candidate(&blocks[partner]))
    else {
        return Vec::new();
    };
    let (a, b) = (
        normalized_bounds(first.bounds),
        normalized_bounds(second.bounds),
    );
    let (left, right) = if a.x0 < b.x0 { (a, b) } else { (b, a) };
    let top = left.y1.max(right.y1);
    let lower = if left.y1 < right.y1 { left } else { right };
    if top - lower.y1 < 1.0 {
        return Vec::new();
    }
    let mut found: Vec<(usize, f32, f32)> = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        let StructuredBlock::Paragraph { line, .. } = block else {
            continue;
        };
        let size = structured_line_max_font_size(line);
        let middle = line.top_y - size / 2.0;
        if middle >= top || middle <= lower.y1 || line.right_x <= left.x0 || line.left_x >= right.x1
        {
            continue;
        }
        // 行は低い方の表のセル（左の表の左端から右の表の左端まで、または二表の間の溝から右の表の
        // 右端まで）に収まること。セルの左端より左から始まる行は左端へ寄せるので、寄せた分も
        // 含めて収まること。
        let (cell_left, cell_right) = if lower.x0 == left.x0 {
            (left.x0, right.x0)
        } else {
            (left.x1, right.x1)
        };
        // 右の表の右には子表が無いので、右端を越える見出しにはセルを広げる（[`place_headings`]）。
        let overhang = if lower.x0 == left.x0 { 1.0 } else { size };
        let beside_lower =
            line.right_x + (cell_left - line.left_x).max(0.0) <= cell_right + overhang;
        let bottom = line.top_y - size;
        if !beside_lower
            || found
                .iter()
                .any(|&(_, top_y, low)| line.top_y > low + 1.0 && bottom < top_y - 1.0)
        {
            return Vec::new();
        }
        found.push((i, line.top_y, bottom));
    }
    found.into_iter().map(|(i, _, _)| i).collect()
}

/// 外側の表の二つのセル（左の表の左端からセルの境まで、セルの境から右の表の右端まで）に、
/// それぞれの子表の上に組む見出しの行を割り当てる。セルの境は右の表の左端か、右のセルの
/// 見出しがそれより左（二表の間の溝）から始まればその左端（右の表の左端で切ると見出しが
/// 折り返す。官報 0953）。
fn place_headings(
    table: &mut PositionedTable,
    left: &PositionedTable,
    right: &PositionedTable,
    lines: Vec<StructuredTextLine>,
) {
    let (l, r) = (
        normalized_bounds(left.bounds),
        normalized_bounds(right.bounds),
    );
    let top = l.y1.max(r.y1);
    let (on_left, on_right): (Vec<_>, Vec<_>) = lines
        .into_iter()
        .partition(|line| line.right_x <= r.x0 + 1.0);
    let split = on_right
        .iter()
        .map(|line| line.left_x)
        .fold(r.x0, f32::min)
        .max(l.x1);
    // 右の表の右端を越える見出しは、右のセルを広げて折り返さずに組む（官報 0630 の
    // 「貸借対照表の要旨(令和８年４月30日現在)」）。見出しを外側の表の前に積むと、高い方の表が
    // その行の分だけ下がり、ページからあふれる。
    let right_edge = on_right
        .iter()
        .map(|line| line.right_x + (split - line.left_x).max(0.0))
        .fold(r.x1, f32::max);
    let cell = |lines: Vec<StructuredTextLine>, x0: f32, x1: f32, y0: f32| {
        (!lines.is_empty()).then(|| {
            native_table_text::captions::cell(
                lines,
                ParsedBounds {
                    x0,
                    x1,
                    y0,
                    y1: top,
                },
            )
        })
    };
    table.native_cells = vec![vec![
        cell(on_left, l.x0, split, l.y0),
        cell(on_right, split, right_edge, r.y0),
    ]];
    table.column_widths_twips = [split - l.x0, right_edge - split]
        .into_iter()
        .filter_map(pdf_points_to_twips)
        .collect();
}

/// 二表それぞれの左外に縦に組んだ見出しの列を加える（新旧対照表の「三教育費」。官報 1114）。
fn labelled(
    table: &mut PositionedTable,
    left: &PositionedTable,
    right: &PositionedTable,
    labels: &[StructuredTextLine],
) {
    let (l, r) = (
        normalized_bounds(left.bounds),
        normalized_bounds(right.bounds),
    );
    let side = |t: ParsedBounds| {
        let lines = labels
            .iter()
            .filter(|line| side_label(line, t))
            .collect::<Vec<_>>();
        let x0 = lines.iter().map(|line| line.left_x).fold(t.x0, f32::min);
        let text = lines
            .iter()
            .map(|line| line.text.trim())
            .collect::<String>();
        (x0, text)
    };
    let ((lx, lt), (rx, rt)) = (side(l), side(r));
    let rx = rx.max(l.x1);
    table.bounds.x0 = table.bounds.x0.min(lx);
    table.table = OcrTable::new(vec![vec![lt, String::new(), rt, String::new()]]);
    table.cell_underlines = vec![vec![None; 4]];
    table.cell_alignments = vec![vec![ParagraphAlignment::Left; 4]];
    table.column_widths_twips = [l.x0 - lx, rx - l.x0, r.x0 - rx, r.x1 - r.x0]
        .into_iter()
        .filter_map(pdf_points_to_twips)
        .collect();
}

/// 表 `t` の左外に、表の高さの中で 1 字ずつ縦に組んだ見出しの文字片か。
fn side_label(line: &StructuredTextLine, t: ParsedBounds) -> bool {
    let text = line.text.trim();
    let size = structured_line_max_font_size(line).max(1.0);
    (1..=2).contains(&text.chars().count())
        && text
            .chars()
            .all(|ch| matches!(ch as u32, 0x3041..=0x30FA | 0x4E00..=0x9FFF))
        && line.right_x <= t.x0 + 1.0
        && line.left_x >= t.x0 - 2.5 * size
        && line.top_y <= t.y1 + 1.0
        && line.top_y - size >= t.y0 - 1.0
}

/// `index` の表と並べられる、後に続く表の位置。
fn partner(
    blocks: &[StructuredBlock],
    index: usize,
    in_band_cell: bool,
) -> Option<(usize, Vec<usize>)> {
    let first = candidate(&blocks[index])?;
    let (partner, second) = blocks
        .iter()
        .enumerate()
        .skip(index + 1)
        .find_map(|(i, block)| candidate(block).map(|table| (i, table)))?;
    let (a, b) = (
        normalized_bounds(first.bounds),
        normalized_bounds(second.bounds),
    );
    let overlap = a.y1.min(b.y1) - a.y0.max(b.y0);
    let shorter = (a.y1 - a.y0).min(b.y1 - b.y0);
    let taller = (a.y1 - a.y0).max(b.y1 - b.y0);
    let gap = (b.x0 - a.x1).max(a.x0 - b.x1);
    if first.page != second.page
        || shorter <= 0.0
        || overlap < MIN_OVERLAP_RATIO * shorter
        // 高さの大きく違う二表（大きな表の中の小さな部分表など）は並べない。縦書きの公告の
        // セルと横の囲みの表（官報 1271）は、高さが違っても並べる。
        || (shorter < MIN_OVERLAP_RATIO * taller
            && first.vertical_notice.is_none()
            && second.vertical_notice.is_none())
        || gap < MIN_GAP_PT
        // 段の区切りの両側の表は、段ごとに組む（段のセルの中では、すべて同じセルの表）。
        || (!in_band_cell
            && blocks[index].band_rank() != blocks[partner].band_rank()
            && !twins(first, second))
    {
        return None;
    }
    // 二表の間の本文や、二表の重なる高さで並ぶほかの表・画像があれば並べない。
    let area = union(a, b);
    let mut labels = Vec::new();
    let mut obstructed = false;
    for (i, block) in blocks.iter().enumerate().skip(index + 1) {
        if i == partner {
            continue;
        }
        obstructed |= match block {
            StructuredBlock::Paragraph { line, .. } => {
                if side_label(line, a) || side_label(line, b) {
                    labels.push(i);
                    continue;
                }
                let y = line.top_y - structured_line_max_font_size(line) / 2.0;
                let x = (line.left_x + line.right_x) / 2.0;
                y > a.y0.max(b.y0) && y < a.y1.min(b.y1) && x > area.x0 && x < area.x1
            }
            StructuredBlock::Table { table, .. } => {
                let t = normalized_bounds(table.bounds);
                t.y0 < area.y1 && t.y1 > area.y0 && t.x0 < area.x1 && t.x1 > area.x0
            }
            StructuredBlock::Image { image, .. } => {
                let t = normalized_bounds(image.bounds);
                t.y0 < area.y1 && t.y1 > area.y0 && t.x0 < area.x1 && t.x1 > area.x0
            }
        };
    }
    (!obstructed).then_some((partner, labels))
}

/// 同じ列幅・同じ行数の二表（新旧対照表の左右の欄。官報 1114）。段の区切りと読まれる中央の
/// 罫線の両側でも、一行に並べる。
fn twins(a: &PositionedTable, b: &PositionedTable) -> bool {
    a.column_widths_twips.len() >= 2
        && a.column_widths_twips == b.column_widths_twips
        && a.table.row_count() == b.table.row_count()
}

/// 外側の表にまとめられる、子表を持たない複数行の表と、縦書きの公告のセルの表（囲みの中で
/// 貸借対照表の横に置いた合併公告など。官報 0953）。
fn candidate(block: &StructuredBlock) -> Option<&PositionedTable> {
    let StructuredBlock::Table { table, .. } = block else {
        return None;
    };
    (table.nested_tables.is_empty()
        && (table.vertical_notice.is_some() || table.table.row_count() >= 2)
        && [
            table.bounds.x0,
            table.bounds.x1,
            table.bounds.y0,
            table.bounds.y1,
        ]
        .iter()
        .all(|value| value.is_finite()))
    .then_some(table)
}

/// 外側の表（本文を持たない 1 行 2 列の表）。
fn container(first: &PositionedTable, second: &PositionedTable) -> PositionedTable {
    let mut table = parent_container_table_from_component(first);
    table.bounds = union(first.bounds, second.bounds);
    table.stroke_width = 0.0;
    table.table = OcrTable::new(vec![vec![String::new(), String::new()]]);
    table.cell_underlines = vec![vec![None, None]];
    table.cell_alignments = vec![vec![ParagraphAlignment::Left; 2]];
    table.source_row_heights_twips = None;
    table
}

/// 罫線も本文も持たず、左右の子表に原本幅を割り当てるだけの外側の表か。
pub(super) fn is_layout_wrapper(table: &PositionedTable) -> bool {
    table.stroke_width == 0.0
        && table.source_rule_grid.is_none()
        && match (table.table.rows.as_slice(), table.nested_tables.as_slice()) {
            ([cells], [left, right]) if cells.len() == 2 => {
                cells.iter().all(String::is_empty)
                    && table.column_widths_twips == widths(left, right)
            }
            // 見出しの列を持つ外側の表（見出し・左の表・見出し・右の表）。
            ([cells], [_, _]) => cells.len() == 4 && cells[1].is_empty() && cells[3].is_empty(),
            _ => false,
        }
}

/// 左の表の左端から右の表の左端までと、右の表の幅（twips）。
fn widths(left: &PositionedTable, right: &PositionedTable) -> Vec<usize> {
    let (l, r) = (
        normalized_bounds(left.bounds),
        normalized_bounds(right.bounds),
    );
    [r.x0 - l.x0, r.x1 - r.x0]
        .into_iter()
        .filter_map(pdf_points_to_twips)
        .collect()
}

fn union(a: ParsedBounds, b: ParsedBounds) -> ParsedBounds {
    let (a, b) = (normalized_bounds(a), normalized_bounds(b));
    ParsedBounds {
        x0: a.x0.min(b.x0),
        y0: a.y0.min(b.y0),
        x1: a.x1.max(b.x1),
        y1: a.y1.max(b.y1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    fn table(x0: f32, y0: f32, x1: f32, y1: f32) -> StructuredBlock {
        let parsed = source_grid_selection_tests::source();
        let mut table = infer_positioned_tables_from_pdf_graphics(&parsed).remove(0);
        table.bounds = ParsedBounds { x0, y0, x1, y1 };
        StructuredBlock::Table {
            order_index: 0,
            band_rank: (false, 0),
            top_y: y1,
            table,
        }
    }

    fn nested(block: &StructuredBlock) -> usize {
        match block {
            StructuredBlock::Table { table, .. } => table.nested_tables.len(),
            _ => 0,
        }
    }

    /// 決算公告の囲みで下端のそろう貸借対照表と損益計算書（官報 0022）は、外側の表の二つの
    /// セルに並べ、後に読む表の位置に置く。
    #[test]
    fn neighbouring_statements_share_one_row() {
        let mut blocks = vec![table(267., 612., 369., 726.), table(55., 612., 261., 706.)];
        group(&mut blocks, false);
        assert_eq!(blocks.len(), 1);
        assert_eq!(nested(&blocks[0]), 2);
        let StructuredBlock::Table { table, .. } = &blocks[0] else {
            unreachable!()
        };
        // 左の表は右の表の左端まで、右の表は自分の幅。
        assert_eq!(table.column_widths_twips, vec![4240, 2040]);
        let output = docx_table_from_structured_table(table, 55.0, TablePlacement::Inline);
        let properties = String::from_utf8(output.property.build()).unwrap();
        assert!(
            properties.contains(r#"<w:left w:w="0" w:type="dxa" />"#),
            "{properties}"
        );
        assert!(
            properties.contains(r#"<w:right w:w="0" w:type="dxa" />"#),
            "{properties}"
        );
    }

    /// 高さの大きく違う二表（大きな表の中の小さな部分表）や、間に本文のある二表は並べない。
    #[test]
    fn inner_parts_stay_apart() {
        let mut inner = vec![table(630., 46., 742., 549.), table(142., 219., 526., 360.)];
        group(&mut inner, false);
        assert_eq!(inner.len(), 2);
    }

    /// 新旧対照表の左右の欄（同じ列幅の二表）は、中央の罫線で段が分かれて読まれても一行に
    /// 並べ、各表の左外に 1 字ずつ縦に組んだ見出し（官報 1114 の「三教育費」）は見出しの列に
    /// 移す。
    #[test]
    fn comparison_halves_keep_their_side_labels() {
        let label = |text: &str, x: f32, top_y: f32| StructuredBlock::Paragraph {
            top_y,
            flow_index: 0,
            line: StructuredTextLine {
                top_y,
                left_x: x,
                right_x: x + 8.,
                alignment: ParagraphAlignment::Left,
                runs: vec![StructuredTextRun {
                    text: text.into(),
                    style: StructuredTextStyle {
                        font_size: 8.,
                        ..StructuredTextStyle::default()
                    },
                }],
                split_from_row: false,
                text: text.into(),
                tab_baseline: None,
                algorithm_marker_baseline: None,
            },
            tabs: None,
        };
        let with_rank = |mut block: StructuredBlock, rank: usize| {
            if let StructuredBlock::Table { band_rank, .. } = &mut block {
                *band_rank = (false, rank);
            }
            block
        };
        let mut blocks = vec![
            with_rank(table(87., 46., 419., 549.), 0),
            label("三", 76., 544.),
            label("教", 76., 529.),
            with_rank(table(443., 46., 775., 549.), 1),
            label("三", 432., 544.),
            label("教", 432., 529.),
        ];
        group(&mut blocks, false);
        assert_eq!(blocks.len(), 1);
        let StructuredBlock::Table { table, .. } = &blocks[0] else {
            unreachable!()
        };
        assert_eq!(table.nested_tables.len(), 2);
        assert_eq!(table.table.rows[0], ["三教", "", "三教", ""]);
        assert_eq!(table.column_widths_twips, vec![220, 6900, 220, 6640]);
        assert!(is_layout_wrapper(table));
    }

    /// `left_x`〜`right_x`、上端 `top_y` の 8pt の見出しの行。
    fn heading(text: &str, left_x: f32, right_x: f32, top_y: f32) -> StructuredBlock {
        StructuredBlock::Paragraph {
            top_y,
            flow_index: 0,
            line: StructuredTextLine {
                top_y,
                left_x,
                right_x,
                alignment: ParagraphAlignment::Left,
                runs: vec![StructuredTextRun {
                    text: text.into(),
                    style: StructuredTextStyle {
                        font_size: 8.,
                        ..StructuredTextStyle::default()
                    },
                }],
                split_from_row: false,
                text: text.into(),
                tab_baseline: None,
                algorithm_marker_baseline: None,
            },
            tabs: None,
        }
    }

    /// 縦書きの公告のセル（上端 440）の横で、低い表（上端 400）の上に並ぶ社名や「貸借対照表の
    /// 要旨」の行（官報 0954 の第 10 期決算公告）は、外側の表の前に積まず、表と同じセルの表の上に
    /// 組む。外側の表は公告の上端から始まる。公告より上の題は外側の表の前に残す。
    #[test]
    fn headings_beside_a_taller_notice_go_into_the_table_cell() {
        let line = |text: &str, x: f32, top_y: f32| heading(text, x, x + 90., top_y);
        let mut notice = table(216., 300., 357., 440.);
        if let StructuredBlock::Table { table, .. } = &mut notice {
            table.vertical_notice = Some(Box::new(Table::new(Vec::new())));
        }
        let mut blocks = vec![
            line("第十期決算公告", 60., 452.),
            line("株式会社小谷流美術館", 100., 430.),
            line("貸借対照表の要旨", 100., 410.),
            table(55., 300., 200., 400.),
            notice,
        ];
        group(&mut blocks, true);
        assert_eq!(blocks.len(), 2);
        let StructuredBlock::Table { table, top_y, .. } = &blocks[1] else {
            panic!("expected the container after the title");
        };
        assert_eq!(*top_y, 440.);
        let xml = String::from_utf8(
            docx_table_from_structured_table(table, 55.0, TablePlacement::Inline).build(),
        )
        .unwrap();
        let heading = xml
            .find("貸借対照表の要旨")
            .expect("heading in the container");
        let nested = xml[xml.find("<w:tc>").unwrap()..].find("<w:tbl>").unwrap()
            + xml.find("<w:tc>").unwrap();
        assert!(xml.find("株式会社小谷流美術館").unwrap() < heading && heading < nested);
    }

    /// 低い右の表（損益計算書、左端 438）の上の見出しが、左の表の右端（432）と右の表の左端の
    /// 間から始まる（官報 0953 の第２期決算公告の「（自 令和７年12月１日」）。見出しは右の表の
    /// セルへ移し、セルの境は見出しの左端に寄せる（右の表の左端で切ると見出しが折り返す）。
    /// 上下の行の字の枠がわずかに重なっても、同じ高さに並ぶ行とはみなさない。セルの幅を大きく
    /// 越える見出しは移さない。
    #[test]
    fn a_heading_starting_in_the_gutter_goes_into_the_right_cell() {
        let mut blocks = vec![
            heading("貸借対照表の要旨", 226., 432., 368.),
            // 字の枠は上下の行と 0.2pt 重なる（原本の行送りは字の大きさより狭い）。
            heading("損益計算書の要旨", 457., 521., 360.),
            heading("（自 令和７年12月１日", 433., 537., 352.2),
            table(226., 242., 432., 360.),
            table(438., 242., 540., 328.),
        ];
        group(&mut blocks, true);
        assert_eq!(blocks.len(), 2, "both headings move into the right cell");
        let StructuredBlock::Table {
            table: container,
            top_y,
            ..
        } = &blocks[1]
        else {
            panic!("expected the container after the left caption");
        };
        assert_eq!(*top_y, 360.);
        assert_eq!(container.column_widths_twips, vec![4140, 2140]);

        // 右の表の右端を 1 字以内で越える見出し（官報 0229 の「貸借対照表の要旨(令和７年７月31日
        // 現在)」）は、セルを見出しの右端まで広げて移す。それより長い見出しは移さない。
        let mut blocks = vec![
            heading("損益計算書の要旨", 457., 545., 360.),
            table(226., 242., 432., 360.),
            table(438., 242., 540., 328.),
        ];
        group(&mut blocks, true);
        assert_eq!(blocks.len(), 1, "the heading moves into the wider cell");
        let StructuredBlock::Table { table: wide, .. } = &blocks[0] else {
            panic!("expected the container");
        };
        assert_eq!(wide.column_widths_twips, vec![4240, 2140]);
        let mut blocks = vec![
            heading("損益計算書の要旨", 457., 560., 360.),
            table(226., 242., 432., 360.),
            table(438., 242., 540., 328.),
        ];
        group(&mut blocks, true);
        assert_eq!(
            blocks.len(),
            2,
            "the long heading stays before the container"
        );
        assert!(matches!(blocks[0], StructuredBlock::Paragraph { .. }));
    }

    /// 縦書きの公告のセルと、その横の低い囲みの表（官報 1271 の第 22 期決算公告）は、高さが
    /// 違っても一行に並べる。
    #[test]
    fn a_vertical_notice_sits_beside_a_shorter_table() {
        let mut notice = table(339., 237., 497., 405.);
        if let StructuredBlock::Table { table, .. } = &mut notice {
            table.vertical_notice = Some(Box::new(Table::new(Vec::new())));
        }
        let mut blocks = vec![table(98., 238., 329., 314.), notice];
        group(&mut blocks, true);
        assert_eq!(blocks.len(), 1);
        assert_eq!(nested(&blocks[0]), 2);
    }
}
