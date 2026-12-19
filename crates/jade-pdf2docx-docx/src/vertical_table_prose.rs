//! 縦書きで原本の上段に本文、同じ横位置の下段に表がある場合の配置。
use super::*;
use docx_rs::TableCellContent;

/// 原本で同じ送り幅を共有する表と本文の配置。
pub(super) struct Plan {
    /// 上段の最後の本文ブロック。
    pub(super) last_line: usize,
    /// 原本で両方のセルを置いた後の送り位置。
    pub(super) bottom_y: f32,
    /// 下段の表の左端までの幅と、表自体の幅。
    widths: [usize; 2],
    /// 下段セル内で表の字下げを求める原点。
    table_x: f32,
    /// 上段セル内で、本文に続く表の字下げを求める原点（段の左端）。
    prose_x: f32,
}

/// 原本の表の縦位置と、直後に並ぶ上段の本文を照合する。
pub(super) fn plans(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
    tier_origin: impl Fn(usize) -> f32,
    has_section_end: bool,
) -> BTreeMap<usize, Plan> {
    blocks
        .iter()
        .enumerate()
        .filter_map(|(index, block)| {
            let StructuredBlock::Table { table, .. } = block else {
                return None;
            };
            let bounds = normalized_bounds(positioned_table_layout_bounds(table));
            let tier = vertical_pages::tier_of(page, bounds.y1);
            let origin = tier_origin(tier);
            if !(bounds.x0 > origin
                && bounds.x1 > bounds.x0
                && bounds.y1 > bounds.y0
                && vertical_pages::tier_of(page, bounds.y0) == tier
                && table.nested_tables.is_empty()
                && table.vertical_notice.is_none())
            {
                return None;
            }

            let mut last_line = index;
            let mut bottom_y = bounds.y1;
            for (offset, block) in blocks[index + 1..].iter().enumerate() {
                if block.top_y() <= bounds.y0 {
                    break;
                }
                // 本文に続く上段の表（官報 0085 の上の小段の座標の表）も、表の脇に入る
                // なら上段のセルに置き、そこで上段を終える。
                if let StructuredBlock::Table { table: side, .. } = block {
                    let side_bounds = normalized_bounds(positioned_table_layout_bounds(side));
                    if last_line == index
                        || !side_table_fits(side, side_bounds, bounds, origin, bottom_y)
                        || vertical_pages::tier_of(page, side_bounds.y1) != tier
                        || !vertical_table_pairs::has_source_ends(
                            page_rules.rules(page.page_number),
                            side_bounds,
                        )
                    {
                        return None;
                    }
                    last_line = index + 1 + offset;
                    bottom_y = side_bounds.y0;
                    break;
                }
                let StructuredBlock::Paragraph {
                    line, tabs: None, ..
                } = block
                else {
                    return None;
                };
                let font_size = structured_line_max_font_size(line);
                let line_bottom = block.bottom_y();
                // 中央寄せと推定した行も、回したページ全体の中央との比較なので、段の中では
                // 原本の位置の字下げで組める。表の下端を 1 行に満たない分だけ越える行（署名）も、
                // 表の脇の行。
                if !(matches!(
                    line.alignment,
                    ParagraphAlignment::Left | ParagraphAlignment::Center
                ) && line.left_x >= origin
                    && line.right_x > line.left_x
                    && line.right_x + font_size <= bounds.x0
                    && line.top_y <= bottom_y
                    && line_bottom > bounds.y0 - font_size
                    && vertical_pages::tier_of(page, line.top_y) == tier
                    && vertical_pages::tier_of(page, line_bottom) == tier)
                {
                    return None;
                }
                last_line = index + 1 + offset;
                bottom_y = line_bottom;
            }
            if last_line == index || (has_section_end && last_line + 1 == blocks.len()) {
                return None;
            }

            let prose_width = pdf_points_to_twips(bounds.x0 - origin)?;
            let table_width = pdf_points_to_twips(bounds.x1 - bounds.x0)?;
            if prose_width == 0
                || table_width == 0
                || table_width != table.column_widths_twips.iter().sum::<usize>()
                || !vertical_table_pairs::has_source_ends(
                    page_rules.rules(page.page_number),
                    bounds,
                )
            {
                return None;
            }
            Some((
                index,
                Plan {
                    last_line,
                    bottom_y: bottom_y.min(bounds.y0),
                    widths: [prose_width, table_width],
                    table_x: bounds.x0,
                    prose_x: origin,
                },
            ))
        })
        .collect()
}

/// 上段の表 `side`（範囲 `side_bounds`）が、下段の表（範囲 `bounds`）の脇の、段の左端
/// `origin` から本文の下端 `bottom_y` より後に収まるか。
fn side_table_fits(
    side: &PositionedTable,
    side_bounds: ParsedBounds,
    bounds: ParsedBounds,
    origin: f32,
    bottom_y: f32,
) -> bool {
    side.nested_tables.is_empty()
        && side.vertical_notice.is_none()
        && side_bounds.x0 >= origin
        && side_bounds.x1 < bounds.x0
        && side_bounds.y1 <= bottom_y + 1.0
        && side_bounds.y0 >= bounds.y0 - 1.0
        && side_bounds.y1 > side_bounds.y0
}

impl Plan {
    /// 下段の表を確保し、上段は本来の段落生成処理から受け取る。
    pub(super) fn start(self, table: &PositionedTable) -> Pending {
        let table = docx_table_from_structured_table(table, self.table_x, TablePlacement::Inline);
        Pending {
            plan: self,
            table,
            prose: Vec::new(),
        }
    }
}

/// 下段の表と、上段の本文として生成された段落。
pub(super) struct Pending {
    /// 上下段の配置。
    pub(super) plan: Plan,
    /// 下段に置く表。
    table: Table,
    /// 上段に置く本文段落と、それに続く表。
    prose: Vec<TableCellContent>,
}

impl Pending {
    /// 上段の本文段落を加える。
    pub(super) fn push_paragraph(&mut self, paragraph: Paragraph) {
        self.prose
            .push(TableCellContent::Paragraph(Box::new(paragraph)));
    }

    /// 本文に続く上段の表を、段の左端からの字下げで加える。
    pub(super) fn push_table(&mut self, table: &PositionedTable) {
        let table =
            docx_table_from_structured_table(table, self.plan.prose_x, TablePlacement::Inline);
        self.prose.push(TableCellContent::Table(Box::new(table)));
        self.push_paragraph(page_end::empty_page(None));
    }

    /// 本文段落と表を、両方の送り幅を共有する一行にする。
    pub(super) fn finish(self) -> Table {
        let [prose_width, table_width] = self.plan.widths;
        let mut prose_cell = TableCell::new().width(prose_width, WidthType::Dxa);
        prose_cell.children = self.prose;
        let table_cell = TableCell::new()
            .width(table_width, WidthType::Dxa)
            .add_table(self.table)
            .add_paragraph(page_end::empty_page(None));
        vertical_table_pairs::without_borders(
            vec![prose_cell, table_cell],
            self.plan.widths.to_vec(),
            0,
        )
    }
}
