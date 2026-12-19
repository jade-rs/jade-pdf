//! 縦書きで原本の上段に本文、同じ横位置の下段に表がある場合の配置と、上下を入れ替えた
//! （上段に表、下段に本文）配置。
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
    /// 計画の鍵の表が、上段の本文の前に置く短い表で、下段の表は次のブロックであるか。
    lead: bool,
    /// 本文を鍵の表の下（下段）に置くか。このとき `widths` は [本文, 表] のまま、セルは表、
    /// 本文の順に並べ、本文の行は `prose_x`（表の下端）からの字下げで組む。
    below: bool,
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
        .filter_map(|(index, _)| {
            above(
                blocks,
                index,
                page,
                page_rules,
                &tier_origin,
                has_section_end,
            )
            .or_else(|| {
                below(
                    blocks,
                    index,
                    page,
                    page_rules,
                    &tier_origin,
                    has_section_end,
                )
            })
            .map(|plan| (index, plan))
        })
        .collect()
}

/// ブロック `index` の下段の表と、その後に続く上段の本文の配置。
fn above(
    blocks: &[StructuredBlock],
    index: usize,
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
    tier_origin: &impl Fn(usize) -> f32,
    has_section_end: bool,
) -> Option<Plan> {
    let StructuredBlock::Table { table: first, .. } = blocks.get(index)? else {
        return None;
    };
    // 同じ行から始まる次の長い表（官報 0064 の下の小段の座標の表）があれば、それを
    // 下段の表にし、この短い表は上段の本文の前に置く。
    let lead = match blocks.get(index + 1) {
        Some(StructuredBlock::Table { table: next, .. }) => {
            leading_table(first, next, page, page_rules, &tier_origin)
        }
        _ => None,
    };
    let (main_index, table) = match (lead, blocks.get(index + 1)) {
        (Some(_), Some(StructuredBlock::Table { table: next, .. })) => (index + 1, next),
        _ => (index, first),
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

    let mut last_line = main_index;
    let mut bottom_y = lead.map_or(bounds.y1, |lead| lead.y0);
    for (offset, block) in blocks[main_index + 1..].iter().enumerate() {
        if block.top_y() <= bounds.y0 {
            break;
        }
        // 本文に続く上段の表（官報 0085 の上の小段の座標の表）も、表の脇に入る
        // なら上段のセルに置き、そこで上段を終える。下の表の端より先まで延びる上段の表
        // （官報 0015 の上の段の右の座標の表）は脇に入らないので、その手前で上段を終える。
        if let StructuredBlock::Table { table: side, .. } = block {
            let side_bounds = normalized_bounds(positioned_table_layout_bounds(side));
            if last_line > main_index
                && side_bounds.x1 < bounds.x0
                && side_bounds.y0 < bounds.y0 - 1.0
            {
                break;
            }
            if last_line == main_index
                || !side_table_fits(side, side_bounds, bounds, origin, bottom_y)
                || vertical_pages::tier_of(page, side_bounds.y1) != tier
                || !vertical_table_pairs::has_source_ends(
                    page_rules.rules(page.page_number),
                    side_bounds,
                )
            {
                return None;
            }
            last_line = main_index + 1 + offset;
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
        last_line = main_index + 1 + offset;
        bottom_y = line_bottom;
    }
    if last_line == main_index || (has_section_end && last_line + 1 == blocks.len()) {
        return None;
    }

    let prose_width = pdf_points_to_twips(bounds.x0 - origin)?;
    let table_width = pdf_points_to_twips(bounds.x1 - bounds.x0)?;
    if prose_width == 0
        || table_width == 0
        || table_width != table.column_widths_twips.iter().sum::<usize>()
        || !vertical_table_pairs::has_source_ends(page_rules.rules(page.page_number), bounds)
    {
        return None;
    }
    Some(Plan {
        last_line,
        bottom_y: bottom_y.min(bounds.y0),
        widths: [prose_width, table_width],
        table_x: bounds.x0,
        prose_x: origin,
        lead: lead.is_some(),
        below: false,
    })
}

/// ブロック `index` の上段の表と、その後に続き表の脇の下段に並ぶ本文（と、最後に続く下段の表）
/// の配置（官報 0201 の上の段の左の、上の小段の座標の表の脇の告示の末尾と下の小段の表）。
fn below(
    blocks: &[StructuredBlock],
    index: usize,
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
    tier_origin: &impl Fn(usize) -> f32,
    has_section_end: bool,
) -> Option<Plan> {
    let StructuredBlock::Table { table, .. } = blocks.get(index)? else {
        return None;
    };
    let bounds = normalized_bounds(positioned_table_layout_bounds(table));
    let tier = vertical_pages::tier_of(page, bounds.y1);
    let origin = tier_origin(tier);
    let rules = page_rules.rules(page.page_number);
    if !(bounds.x0 >= origin
        && bounds.x1 > bounds.x0
        && bounds.y1 > bounds.y0
        && vertical_pages::tier_of(page, bounds.y0) == tier
        && table.nested_tables.is_empty()
        && table.vertical_notice.is_none()
        && vertical_table_pairs::has_source_ends(rules, bounds))
    {
        return None;
    }
    let mut last_line = index;
    let mut bottom_y = bounds.y1;
    let mut right = bounds.x1;
    let mut lines = 0usize;
    for (offset, block) in blocks[index + 1..].iter().enumerate() {
        if block.top_y() <= bounds.y0 {
            break;
        }
        // 下段の本文に続く下段の表も表の脇に置き、そこで下段を終える。
        if let StructuredBlock::Table { table: side, .. } = block {
            let side_bounds = normalized_bounds(positioned_table_layout_bounds(side));
            if lines == 0
                || !(side.nested_tables.is_empty()
                    && side.vertical_notice.is_none()
                    && side_bounds.x0 >= bounds.x1
                    && side_bounds.x1 > side_bounds.x0
                    && side_bounds.y1 <= bottom_y + 1.0
                    && side_bounds.y0 >= bounds.y0 - 1.0
                    && vertical_pages::tier_of(page, side_bounds.y1) == tier
                    && vertical_table_pairs::has_source_ends(rules, side_bounds))
            {
                return None;
            }
            last_line = index + 1 + offset;
            bottom_y = side_bounds.y0;
            right = right.max(side_bounds.x1);
            break;
        }
        let StructuredBlock::Paragraph {
            line, tabs: None, ..
        } = block
        else {
            return None;
        };
        let line_bottom = block.bottom_y();
        // 表の端を 1 行に満たない分だけ越える行も、表の脇の行。
        if !(line.left_x >= bounds.x1
            && line.right_x > line.left_x
            && line.top_y <= bottom_y
            && line_bottom > bounds.y0 - structured_line_max_font_size(line)
            && vertical_pages::tier_of(page, line.top_y) == tier
            && vertical_pages::tier_of(page, line_bottom) == tier)
        {
            return None;
        }
        last_line = index + 1 + offset;
        bottom_y = line_bottom;
        // 上段の本文と同じく、行の終わりから 1 字分の余裕をセルに残す（行末を詰めた原本の行は、
        // セルの幅ちょうどでは折り返す）。
        right = right.max(line.right_x + structured_line_max_font_size(line));
        lines += 1;
    }
    if lines == 0 || (has_section_end && last_line + 1 == blocks.len()) {
        return None;
    }
    let table_width = pdf_points_to_twips(bounds.x1 - origin)?;
    let prose_width = pdf_points_to_twips(right - bounds.x1)?;
    (table_width > 0 && prose_width > 0).then_some(Plan {
        last_line,
        bottom_y: bottom_y.min(bounds.y0),
        widths: [prose_width, table_width],
        table_x: origin,
        prose_x: bounds.x1,
        lead: false,
        below: true,
    })
}

/// 表 `first` が、同じ行から始まる次の長い表 `next` の脇の、上段の本文の前に置く短い表なら、
/// その範囲。
fn leading_table(
    first: &PositionedTable,
    next: &PositionedTable,
    page: &ParsedPage,
    page_rules: &table_rule_topology::PageRules<'_>,
    tier_origin: impl Fn(usize) -> f32,
) -> Option<ParsedBounds> {
    let lead = normalized_bounds(positioned_table_layout_bounds(first));
    let bounds = normalized_bounds(positioned_table_layout_bounds(next));
    let tier = vertical_pages::tier_of(page, bounds.y1);
    (side_table_fits(first, lead, bounds, tier_origin(tier), bounds.y1)
        && (lead.y1 - bounds.y1).abs() <= 2.0
        && lead.y0 > bounds.y0 + 2.0
        && vertical_pages::tier_of(page, lead.y1) == tier
        && vertical_table_pairs::has_source_ends(page_rules.rules(page.page_number), lead))
    .then_some(lead)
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
    /// 計画の鍵の表が上段の本文の前に置く短い表で、下段の表が次のブロックであるか。
    pub(super) fn leads(&self) -> bool {
        self.lead
    }

    /// 本文を表の下（下段）に置く計画なら、本文の行の字下げの原点。
    pub(super) fn prose_origin(&self) -> Option<f32> {
        self.below.then_some(self.prose_x)
    }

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

    /// 上段の表（本文の前の短い表・本文に続く表）を、段の左端からの字下げで加える。
    pub(super) fn push_table(&mut self, table: &PositionedTable) {
        let table =
            docx_table_from_structured_table(table, self.plan.prose_x, TablePlacement::Inline);
        self.prose.push(TableCellContent::Table(Box::new(table)));
    }

    /// 本文段落と表を、両方の送り幅を共有する一行にする。
    pub(super) fn finish(self) -> Table {
        let [prose_width, table_width] = self.plan.widths;
        let mut prose_cell = TableCell::new().width(prose_width, WidthType::Dxa);
        prose_cell.children = self.prose;
        // セルの最後の子が表なら、セルを閉じる段落が要る。
        if matches!(prose_cell.children.last(), Some(TableCellContent::Table(_))) {
            prose_cell = prose_cell.add_paragraph(page_end::empty_page(None));
        }
        let table_cell = TableCell::new()
            .width(table_width, WidthType::Dxa)
            .add_table(self.table)
            .add_paragraph(page_end::empty_page(None));
        if self.plan.below {
            vertical_table_pairs::without_borders(
                vec![table_cell, prose_cell],
                vec![table_width, prose_width],
                0,
            )
        } else {
            vertical_table_pairs::without_borders(
                vec![prose_cell, table_cell],
                self.plan.widths.to_vec(),
                0,
            )
        }
    }
}
