//! ページ末尾の通常表で、原本下端を越えて描くWord下罫線の容量を確保する。
use super::*;

/// 表の後で改ページを確定する段落に必要な高さ（twips）。
/// 段落は1twipで出力するが、Jadeのexact行高は最低1ptを使う。
const SECTION_MARKER_BUDGET_TWIPS: i32 = 20;

/// 行高か上余白のどちらかで確保できるページ下端の容量。
enum Space {
    /// 末尾行の空きを減らした後の行高（twips）。
    RowHeights(Vec<f32>),
    /// 表全体より上の空きを減らす量（twips）。
    TopMargin(i32),
}

/// 下罫線がページ下端に触れる表には、固有のページ余白と小さいsection境界を使う。
pub(super) fn needs_sections(
    parsed: &ParsedDocument,
    tables: &[PositionedTable],
    pages: &[StructuredTextPage],
) -> bool {
    tables.iter().any(|table| {
        if !can_reserve(table) {
            return false;
        }
        let b = positioned_table_layout_bounds(table);
        let default_rule = table_border_size_for_pdf_rule(table.stroke_width);
        let Some(bottom_rule) = bottom_rule(table, default_rule) else {
            return false;
        };
        let required = bottom_rule as f64 * 2.5 + f64::from(SECTION_MARKER_BUDGET_TWIPS);
        if !(0.0..required).contains(&(f64::from(b.y0) * 20.0)) {
            return false;
        }
        let Some(page) = pages.iter().find(|page| page.page == table.page) else {
            return false;
        };
        page.lines.iter().all(|line| line.top_y >= b.y1)
            && tables
                .iter()
                .filter(|other| other.page == table.page && !std::ptr::eq(*other, table))
                .all(|other| positioned_table_layout_bounds(other).y1 > b.y1)
            && !parsed
                .image_elements
                .iter()
                .any(|image| image.page == table.page && !image.floating && image.bounds.y1 <= b.y1)
            && source_grid_selection::verified(table)
    })
}

/// 既存の下側余白で不足する分だけを、確認済みの末尾行の空きから確保する。
pub(super) fn reserve(table: &mut PositionedTable, top_allowance: f32, section_marker: bool) {
    if let Some(Space::RowHeights(heights)) = space(table, top_allowance, section_marker) {
        table.row_heights_twips = heights;
    }
}

/// ページに単独で置かれた表は、末尾行が詰まっていれば空いている上余白を使う。
pub(super) fn additional_top_allowance(
    parsed: &ParsedDocument,
    tables: &[PositionedTable],
    page: &StructuredTextPage,
    chrome: &RepeatedPageChrome,
    top_allowance: f32,
    top_margin: i32,
) -> i32 {
    if top_margin <= 0 || !page.lines.is_empty() || chrome.header.is_some() {
        return 0;
    }
    let mut tables = tables.iter().filter(|table| table.page == page.page);
    let Some(table) = tables.next() else {
        return 0;
    };
    if tables.next().is_some()
        || parsed
            .image_elements
            .iter()
            .any(|image| image.page == page.page)
    {
        return 0;
    }
    let section_marker = parsed
        .pages
        .last()
        .is_some_and(|last| last.page_number != page.page);
    match space(table, top_allowance, section_marker) {
        Some(Space::TopMargin(needed)) if needed <= top_margin => needed,
        _ => 0,
    }
}

/// 原本の線と個別の行高を実際に出力する通常表だけを対象にする。
fn can_reserve(table: &PositionedTable) -> bool {
    table.nested_tables.is_empty()
        && table.source_cell_runs.is_empty()
        && table.stroke_width.is_finite()
        && table.stroke_width > 0.0
        && !table.row_heights_twips.is_empty()
        && table.row_heights_twips.len() == table.table.row_count()
}

/// 末尾行で出力する下罫線の最大幅（1/8pt）を返す。
fn bottom_rule(table: &PositionedTable, default_rule: usize) -> Option<usize> {
    let Some(model) = &table.docx_table else {
        return Some(default_rule);
    };
    model
        .rows
        .last()?
        .iter()
        .filter_map(|cell| cell.borders)
        .filter(|border| border.bottom)
        .map(|border| border.source_side_sizes[2].unwrap_or(default_rule))
        .max()
}

/// 描画に必要な高さを計算し、原本のセル内容を保てる調整先を選ぶ。
fn space(table: &PositionedTable, top_allowance: f32, section_marker: bool) -> Option<Space> {
    let bounds = positioned_table_layout_bounds(table);
    if !can_reserve(table) || !bounds.y0.is_finite() || bounds.y0 < 0.0 {
        return None;
    }
    let default_rule = table_border_size_for_pdf_rule(table.stroke_width);
    let bottom_rule = bottom_rule(table, default_rule)?;
    let required = bottom_rule as f64 * 2.5
        + f64::from(i32::from(section_marker) * SECTION_MARKER_BUDGET_TWIPS);
    if (f64::from(bounds.y0) + f64::from(top_allowance)) * 20.0 >= required {
        return None;
    }
    let occupied = table
        .row_heights_twips
        .iter()
        .copied()
        .map(f64::from)
        .sum::<f64>();
    let available = (f64::from(bounds.y1) + f64::from(top_allowance)) * 20.0 - occupied;
    if !available.is_finite() || available < 0.0 || available >= required {
        return None;
    }
    let derived;
    let model = if let Some(model) = &table.docx_table {
        model
    } else {
        derived = docx_table_model_from_ocr_table(&table.table);
        &derived
    };
    if !native_table_text::fractional_geometry_is_safe(&table.native_cells, model) {
        return None;
    }
    // 既存の余白を差し引き、不足する高さをtwip単位で切り上げる。
    let shortfall = (required - available).ceil() as i32;
    let mut heights = table.row_heights_twips.clone();
    let last = heights.last_mut()?;
    *last -= shortfall as f32;
    if *last > 0.0
        && verified_source_grid_heights::model_cells_fit(
            model,
            &table.native_cells,
            &heights,
            default_rule as f32 * 2.5,
        )
    {
        Some(Space::RowHeights(heights))
    } else {
        Some(Space::TopMargin(shortfall))
    }
}
