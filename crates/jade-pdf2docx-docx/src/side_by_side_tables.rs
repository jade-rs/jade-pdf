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
        let Some(partner) = partner(blocks, index, in_band_cell) else {
            index += 1;
            continue;
        };
        // 外側の表は後に読む表の位置に置く（二表の見出しの行が先に来る）。
        let StructuredBlock::Table { table: first, .. } = blocks.remove(index) else {
            unreachable!("candidate is a table");
        };
        let partner = partner - 1;
        if let StructuredBlock::Table { table, .. } = &mut blocks[partner] {
            let second = std::mem::replace(table, container(&first, table));
            let (left, right) = if first.bounds.x0 < second.bounds.x0 {
                (first, second)
            } else {
                (second, first)
            };
            table.column_widths_twips = widths(&left, &right);
            table.nested_tables = vec![left, right];
        }
    }
}

/// `index` の表と並べられる、後に続く表の位置。
fn partner(blocks: &[StructuredBlock], index: usize, in_band_cell: bool) -> Option<usize> {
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
        || (!in_band_cell && blocks[index].band_rank() != blocks[partner].band_rank())
    {
        return None;
    }
    // 二表の間の本文や、二表の重なる高さで並ぶほかの表・画像があれば並べない。
    let area = union(a, b);
    let between = blocks[index + 1..partner]
        .iter()
        .chain(&blocks[partner + 1..]);
    let obstructed = between.into_iter().any(|block| match block {
        StructuredBlock::Paragraph { line, .. } => {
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
    });
    (!obstructed).then_some(partner)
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
    table.cell_underlines = vec![vec![false, false]];
    table.cell_alignments = vec![vec![ParagraphAlignment::Left; 2]];
    table.source_row_heights_twips = None;
    table
}

/// 罫線も本文も持たず、左右の子表に原本幅を割り当てるだけの外側の表か。
pub(super) fn is_layout_wrapper(table: &PositionedTable) -> bool {
    table.stroke_width == 0.0
        && table.source_rule_grid.is_none()
        && matches!(table.table.rows.as_slice(), [cells] if cells.len() == 2 && cells.iter().all(String::is_empty))
        && matches!(table.nested_tables.as_slice(), [left, right] if table.column_widths_twips == widths(left, right))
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
