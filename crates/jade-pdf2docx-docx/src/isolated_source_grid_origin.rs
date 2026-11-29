//! 完成した小数gridだけのページで、Wordの罫線外側をsection原点へ合わせる。
use super::*;

/// section余白と同じ適用条件を確認し、表indentの基準にも原本の小数左辺を渡す。
pub(super) fn left_x(
    parsed: &ParsedDocument,
    tables: &[PositionedTable],
    page: &StructuredTextPage,
    chrome: &RepeatedPageChrome,
) -> Option<f32> {
    margins(parsed, tables, page, chrome)?;
    tables
        .iter()
        .find(|table| table.page == page.page)?
        .source_rule_grid
        .as_ref()
        .map(|grid| grid.bounds().x0)
}

/// 本文・画像・子表・結合のない、全セルと原本行高を確認した単一表だけを対象にする。
pub(super) fn margins(
    parsed: &ParsedDocument,
    tables: &[PositionedTable],
    page: &StructuredTextPage,
    chrome: &RepeatedPageChrome,
) -> Option<(i32, i32)> {
    if parsed.page_count != 1
        || parsed.pages.len() != 1
        || !page.lines.is_empty()
        || chrome.header.is_some()
        || chrome.footer.is_some()
        || parsed
            .image_elements
            .iter()
            .any(|image| image.page == page.page)
        || parsed
            .source_diagonals
            .iter()
            .any(|line| line.page == page.page)
    {
        return None;
    }
    let mut tables = tables.iter().filter(|table| table.page == page.page);
    let table = tables.next()?;
    if tables.next().is_some()
        || !table.nested_tables.is_empty()
        || table.table.row_count() < 2
        || table.table.col_count().is_none_or(|cols| cols < 2)
        || !source_grid_selection::verified(table)
    {
        return None;
    }
    let grid = table.source_rule_grid.as_ref()?;
    if table.column_widths_twips != grid.widths()
        || table.row_heights_twips != grid.heights(0.)?
        || table.docx_table.as_ref().is_some_and(|model| {
            model.rows.iter().flatten().any(|cell| {
                cell.grid_span != 1
                    || cell.vertical_merge.is_some()
                    || cell
                        .borders
                        .is_none_or(|b| !(b.top && b.left && b.bottom && b.right))
            })
        })
    {
        return None;
    }
    let source_page = parsed.pages.iter().find(|p| p.page_number == page.page)?;
    let bounds = grid.bounds();
    if source_page.rotation != 0
        || ![
            source_page.width,
            source_page.height,
            bounds.x0,
            bounds.x1,
            bounds.y0,
            bounds.y1,
        ]
        .iter()
        .all(|v| v.is_finite())
        || !(0. <= bounds.x0
            && bounds.x0 < bounds.x1
            && bounds.x1 <= source_page.width
            && 0. <= bounds.y0
            && bounds.y0 < bounds.y1
            && bounds.y1 <= source_page.height)
    {
        return None;
    }
    // 推定用の整数viewではなく、描画された原本の座標でページ外の別要素を排除する。
    let inside = |b: ParsedBounds| {
        [b.x0, b.x1, b.y0, b.y1].iter().all(|v| v.is_finite())
            && b.x0.min(b.x1) >= bounds.x0 - 0.001
            && b.x0.max(b.x1) <= bounds.x1 + 0.001
            && b.y0.min(b.y1) >= bounds.y0 - 0.001
            && b.y0.max(b.y1) <= bounds.y1 + 0.001
    };
    if parsed
        .graphics
        .iter()
        .filter(|g| g.page == page.page)
        .any(|g| !inside(g.bounds))
        || parsed
            .text_elements
            .iter()
            .filter(|t| t.page == page.page)
            // em boxはinkではない。全セルのfont・行容量と、既存の原本セル所有を使う。
            .any(|t| !t.text.trim().is_empty() && !text_element_is_in_table(parsed, t, table))
    {
        return None;
    }
    // w:szは1/8pt。原本の中心から、実際にWordへ出す罫線の半幅だけを引く。
    let border = u32::try_from(table_border_size_for_pdf_rule(table.stroke_width)).ok()?;
    let half_border = f64::from(border) / 16.;
    Some((
        twips(f64::from(bounds.x0) - half_border)?,
        twips(f64::from(source_page.height) - f64::from(bounds.y1) - half_border)?,
    ))
}

/// 有限かつ非負で、Wordの整数範囲内にある原本位置だけを一度丸める。
fn twips(points: f64) -> Option<i32> {
    let value = (points * 20.).round();
    (value.is_finite() && (0. ..=f64::from(i32::MAX)).contains(&value)).then_some(value as i32)
}
