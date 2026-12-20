//! 縦書きの同じ横位置に並ぶ表を、原本の罫線位置で一行にまとめる。
use super::*;
use docx_rs::TableBorders;

/// 縦書き用の回転座標で、同じ段にある二つの罫線表が本文の送り幅を共有するか確かめる。
pub(super) fn table(
    first: &PositionedTable,
    second: &PositionedTable,
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
    origin: f32,
) -> Option<(Table, f32)> {
    let [a, b] = source_pair(first, second, page, page_rules, origin)?;
    second.table.validate().ok()?;

    let a_width = source_width(first, a)?;
    let b_width = source_width(second, b)?;
    let gap = pdf_points_to_twips(b.x0 - a.x0)?.checked_sub(a_width)?;
    let indent = pdf_points_to_indent_twips(a.x0 - origin)?;
    let widths = [a_width, gap, b_width];
    if widths.contains(&0) {
        return None;
    }
    let source_cell = |child, width, x| {
        TableCell::new()
            .width(width, WidthType::Dxa)
            .add_table(docx_table_from_structured_table(
                child,
                x,
                TablePlacement::Inline,
            ))
            .add_paragraph(page_end::empty_page(None))
    };
    let cells = vec![
        source_cell(first, a_width, a.x0),
        TableCell::new()
            .width(gap, WidthType::Dxa)
            .add_paragraph(page_end::empty_page(None)),
        source_cell(second, b_width, b.x0),
    ];
    Some((
        without_borders(cells, widths.to_vec(), indent),
        a.y0.min(b.y0),
    ))
}

/// 二つの表の境界が原本で並び、両端も原本で確認できるときの回転座標。
pub(super) fn source_pair(
    first: &PositionedTable,
    second: &PositionedTable,
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
    origin: f32,
) -> Option<[ParsedBounds; 2]> {
    let a = normalized_bounds(positioned_table_layout_bounds(first));
    let b = normalized_bounds(positioned_table_layout_bounds(second));
    let tier = vertical_pages::tier_of(page, a.y1);
    if !(a.x0 >= origin
        && a.x0 < a.x1
        && a.x1 < b.x0
        && b.x0 < b.x1
        && a.y0 < a.y1
        && b.y0 < b.y1
        && (a.y1 - b.y1).abs() <= 2.0
        && (a.y0 - b.y0).abs() <= 2.0
        && [a.y0, b.y0, b.y1]
            .into_iter()
            .all(|y| vertical_pages::tier_of(page, y) == tier)
        && first.nested_tables.is_empty()
        && second.nested_tables.is_empty()
        && first.vertical_notice.is_none()
        && second.vertical_notice.is_none())
    {
        return None;
    }
    let rules = page_rules.rules(page.page_number);
    if !has_source_ends(rules, a) || !has_source_ends(rules, b) {
        return None;
    }
    Some([a, b])
}

/// 原本の横幅を、そのまま出力する表の格子幅と照合する。
pub(super) fn source_width(table: &PositionedTable, bounds: ParsedBounds) -> Option<usize> {
    let width = pdf_points_to_twips(bounds.x1 - bounds.x0)?;
    (width > 0 && width == table.column_widths_twips.iter().sum::<usize>()).then_some(width)
}

/// 縦書きの同じ送り幅を共有する領域を、余白のない一行の表にする。
pub(super) fn without_borders(cells: Vec<TableCell>, widths: Vec<usize>, indent: i32) -> Table {
    Table::without_borders(vec![TableRow::new(cells)])
        .set_borders(TableBorders::new().clear_all())
        .align(TableAlignmentType::Left)
        .layout(TableLayoutType::Fixed)
        .margins(TableCellMargins::new().margin(0, 0, 0, 0))
        .indent(indent)
        .width(widths.iter().sum(), WidthType::Dxa)
        .set_grid(widths)
}

/// 回転前の上端と下端を、推定の表枠とは別に原本の罫線で確認する。
///
/// 端の罫線の無い側（前のページから続く表の上端。官報 0463 の上の囲み 1）は、表の両外側の行の
/// 罫線がそろってそこで終わることで確認する。
pub(super) fn has_source_ends(rules: &[&ParsedGraphicElement], bounds: ParsedBounds) -> bool {
    [bounds.x0, bounds.x1]
        .into_iter()
        .all(|edge| covered_edge(rules, bounds, edge) || ends_outer_row_rules(rules, bounds, edge))
}

/// 表の外側の二本の行の罫線（`bounds` の y0 と y1）が、どちらも `edge` で終わり表の内側へ伸びるか。
fn ends_outer_row_rules(rules: &[&ParsedGraphicElement], bounds: ParsedBounds, edge: f32) -> bool {
    let inward = if (edge - bounds.x0).abs() <= 1.0 {
        bounds.x1
    } else {
        bounds.x0
    };
    let ends_at = |y: f32| {
        rules.iter().any(|rule| {
            let line = normalized_bounds(rule.bounds);
            let (near, far) = if inward > edge {
                (line.x0, line.x1)
            } else {
                (line.x1, line.x0)
            };
            line.y1 - line.y0 <= 0.25
                && (line.y0 - y).abs() <= 1.0
                && (near - edge).abs() <= 1.0
                && (far - inward).abs() <= 1.0
        })
    };
    ends_at(bounds.y0) && ends_at(bounds.y1)
}

/// 原本で別々に描かれた縦線を、実際につながる端だけで連結する。
fn covered_edge(rules: &[&ParsedGraphicElement], bounds: ParsedBounds, edge: f32) -> bool {
    let at_edge = || {
        rules.iter().filter_map(|rule| {
            let line = normalized_bounds(rule.bounds);
            (line.x1 - line.x0 <= 0.25
                && (line.x0 - edge).abs() <= 1.0
                && line.y1 > bounds.y0
                && line.y0 < bounds.y1)
                .then_some(line)
        })
    };
    let lower = bounds.y0 + 2.0;
    let upper = bounds.y1 - 2.0;
    if at_edge().any(|line| line.y0 <= lower && line.y1 >= upper) {
        return true;
    }
    let mut segments = at_edge().collect::<Vec<_>>();
    segments.sort_unstable_by(|a, b| a.y0.total_cmp(&b.y0));
    let mut end = lower;
    for line in segments {
        if line.y0 > end + 0.25 {
            break;
        }
        end = end.max(line.y1);
        if end >= upper {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用の原本の罫線を作る（回した座標）。
    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    /// 前のページから続く表（官報 0463 の上の囲み 1 を回した形）。行の罫線 3 本が x 69 から
    /// x 209 まで伸び、x 69 の側には縦罫線が無い。
    fn open_top_rules() -> Vec<ParsedGraphicElement> {
        vec![
            rule(69., 641., 209., 641.),
            rule(69., 682., 209., 682.),
            rule(69., 731., 209., 731.),
            rule(97., 641., 97., 731.),
            rule(209., 641., 209., 731.),
        ]
    }

    /// 上の端が開いた表の範囲（回した座標）。
    const TABLE: ParsedBounds = ParsedBounds {
        x0: 69.,
        y0: 641.,
        x1: 209.,
        y1: 731.,
    };

    /// 両外側の行の罫線がそこで終わる、罫線の無い端は原本の端とみる（官報 0463）。
    #[test]
    fn an_open_edge_where_both_outer_row_rules_end_is_a_source_end() {
        let rules = open_top_rules();
        let rules = rules.iter().collect::<Vec<_>>();
        assert!(has_source_ends(&rules, TABLE));
    }

    /// 外側の行の罫線の片方が手前で止まる端は、原本の端とみない。
    #[test]
    fn an_open_edge_past_one_outer_row_rule_is_not_a_source_end() {
        let mut rules = open_top_rules();
        rules[2] = rule(97., 731., 209., 731.);
        let rules = rules.iter().collect::<Vec<_>>();
        assert!(!has_source_ends(&rules, TABLE));
    }
}
