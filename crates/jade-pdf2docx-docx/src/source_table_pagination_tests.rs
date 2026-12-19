//! 表の先頭行を後続行から切り離さない、一般的なWord改ページ指定の回帰。
use super::*;
use docx_rs::BuildXML;

/// 編集可能な二列の所有表から、Wordへ渡すXMLを取り出す。
fn table_xml(rows: usize, merged: bool) -> String {
    let mut table = OcrTable::new(
        (0..rows)
            .map(|r| vec![format!("left{r}"), format!("right{r}")])
            .collect(),
    );
    if merged && rows > 0 {
        table.spans[0][0] = OcrCellSpan::new(1, 2);
        table.rows[0][1].clear();
    }
    String::from_utf8(docx_table_from_ocr_table(&table).build()).unwrap()
}

/// 通常のデータ行を繰り返し見出しにせず、先頭行の段落だけ次へつなぐ。
#[test]
fn opening_table_row_stays_with_body_without_becoming_repeated_header() {
    let xml = table_xml(3, false);
    let rows = xml.split("<w:tr>").skip(1).collect::<Vec<_>>();
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows[0].matches("<w:keepNext").count(),
        2,
        "opening table cells must stay with the next row: {xml}"
    );
    assert!(!rows[1].contains("<w:keepNext"));
    assert!(!rows[2].contains("<w:keepNext"));
    assert!(!xml.contains("<w:tblHeader"));
    assert!(!xml.contains("<w:cantSplit"));
}

/// 横結合した先頭セルも、結合の構造を変えずに次の行へつなぐ。
#[test]
fn merged_opening_cell_keeps_its_span_and_next_row() {
    let xml = table_xml(2, true);
    let first = xml.split("<w:tr>").nth(1).unwrap();
    assert!(first.contains("<w:gridSpan w:val=\"2\""));
    assert_eq!(
        first.matches("<w:keepNext").count(),
        1,
        "merged opening cell must stay with the next row: {xml}"
    );
}

/// 一行だけの表に後続行を仮定して、後ろの本文を拘束しない。
#[test]
fn single_row_table_does_not_keep_unrelated_following_body() {
    assert!(!table_xml(1, false).contains("<w:keepNext"));
    assert!(!table_xml(1, true).contains("<w:keepNext"));
}

/// 切れた段の端を閉じた長い行は、文字を隠さずに分割・伸長できる最小高にする。
#[test]
fn long_rows_closed_at_a_tier_edge_can_grow() {
    let mut table =
        infer_positioned_tables_from_pdf_graphics(&source_grid_selection_tests::source())
            .into_iter()
            .next()
            .unwrap();
    assert_eq!(table.table.row_count(), 2);
    table.plain_source_grid = false;
    table.row_heights_are_minimums = false;
    table.row_heights_twips = vec![10_000.0, 10_000.0];
    table.native_cells[0][0]
        .as_mut()
        .unwrap()
        .closes_at_tier_edge = true;
    let xml = String::from_utf8(
        docx_table_from_structured_table(&table, table.bounds.x0, TablePlacement::Inline).build(),
    )
    .unwrap();
    assert_eq!(
        xml.matches(r#"w:val="10000" w:hRule="atLeast""#).count(),
        1,
        "{xml}"
    );
    assert_eq!(
        xml.matches(r#"w:val="10000" w:hRule="exact""#).count(),
        1,
        "{xml}"
    );
}

/// 行高を測れない高い親行が分割されるときだけ、子表の測定高を最小高にする。
#[test]
fn child_grid_preserves_heights_as_minimums_in_a_splittable_container() {
    let mut child =
        infer_positioned_tables_from_pdf_graphics(&source_grid_selection_tests::source())
            .into_iter()
            .next()
            .unwrap();
    child.bounds.y0 = 40.0;
    child.bounds.y1 = 100.0;
    child.row_heights_twips = vec![600.0; child.table.row_count()];
    child.row_heights_are_minimums = false;
    let mut parent = child.clone();
    parent.bounds.y0 = 0.0;
    parent.bounds.y1 = 300.0;
    parent.table = OcrTable::new(vec![vec![String::new()]]);
    parent.column_widths_twips = vec![4000];
    parent.docx_table = None;
    parent.native_cells.clear();
    parent.source_rule_grid = None;
    parent.row_heights_twips.clear();
    parent.source_row_heights_twips = None;
    parent.nested_tables = vec![child];

    let xml = |table: &PositionedTable| {
        String::from_utf8(
            docx_table_from_structured_table(table, table.bounds.x0, TablePlacement::Inline)
                .build(),
        )
        .unwrap()
    };
    let split = xml(&parent);
    let child_rows = parent.nested_tables[0].table.row_count();
    assert_eq!(
        split.matches("w:val=\"600\" w:hRule=\"atLeast\"").count(),
        child_rows,
        "{split}"
    );
    parent.bounds.y1 = 120.0;
    let unsplit = xml(&parent);
    assert_eq!(
        unsplit.matches("w:val=\"600\" w:hRule=\"exact\"").count(),
        child_rows,
        "{unsplit}"
    );
}

/// 縦書きのページの表（官報 0681 の新旧対照表）は原本の 1 ページに収まるので、高い親行が
/// 分割されうるときも子表の行は原本の高さに固定する（最小高にすると読み手がセルの余白を足して
/// 行を広げ、表がページからはみ出す）。
#[test]
fn child_grid_on_a_vertical_page_keeps_exact_heights_in_a_splittable_container() {
    let mut child =
        infer_positioned_tables_from_pdf_graphics(&source_grid_selection_tests::source())
            .into_iter()
            .next()
            .unwrap();
    child.bounds.y0 = 40.0;
    child.bounds.y1 = 100.0;
    child.row_heights_twips = vec![600.0; child.table.row_count()];
    child.row_heights_are_minimums = false;
    for cell in child.native_cells.iter_mut().flatten().flatten() {
        cell.on_vertical_page = true;
    }
    assert!(
        child
            .native_cells
            .iter()
            .flatten()
            .flatten()
            .next()
            .is_some()
    );
    let mut parent = child.clone();
    parent.bounds.y0 = 0.0;
    parent.bounds.y1 = 300.0;
    parent.table = OcrTable::new(vec![vec![String::new()]]);
    parent.column_widths_twips = vec![4000];
    parent.docx_table = None;
    parent.native_cells.clear();
    parent.source_rule_grid = None;
    parent.row_heights_twips.clear();
    parent.source_row_heights_twips = None;
    parent.nested_tables = vec![child];

    let xml = String::from_utf8(
        docx_table_from_structured_table(&parent, parent.bounds.x0, TablePlacement::Inline).build(),
    )
    .unwrap();
    let child_rows = parent.nested_tables[0].table.row_count();
    assert_eq!(
        xml.matches("w:val=\"600\" w:hRule=\"exact\"").count(),
        child_rows,
        "{xml}"
    );
}
