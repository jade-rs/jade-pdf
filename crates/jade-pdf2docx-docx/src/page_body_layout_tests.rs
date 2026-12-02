//! 多ページ本文の判定に、対象ページ外の表を走査しないことを確認する。
use super::*;
use std::cell::Cell;

thread_local! {
    /// テスト中の本文と表との照合呼び出し回数。
    static TABLE_VISITS: Cell<Option<usize>> = const { Cell::new(None) };
}

/// 実際の本文トポロジーから照合された表を数える。
pub(super) fn record_table_visit() {
    TABLE_VISITS.with(|visits| {
        if let Some(count) = visits.get() {
            visits.set(Some(count + 1));
        }
    });
}

/// 非連続のページ番号・逆順の入力でも、本文と元のページの表だけを照合する。
#[test]
fn body_layout_only_visits_tables_on_the_current_page() {
    let template = source_grid_selection_tests::source();
    let mut parsed = template.clone();
    parsed.pages.clear();
    parsed.graphics.clear();
    parsed.text_elements.clear();
    const PAGES: usize = 40;
    parsed.page_count = PAGES * 3;
    for index in (0..PAGES).rev() {
        let page_number = index * 3;
        parsed.pages.push(ParsedPage {
            page_number,
            width: 260.,
            ..template.pages[0].clone()
        });
        parsed.graphics.extend(
            template
                .graphics
                .iter()
                .map(|graphic| ParsedGraphicElement {
                    page: page_number,
                    ..graphic.clone()
                }),
        );
        parsed
            .text_elements
            .extend(template.text_elements.iter().map(|text| ParsedTextElement {
                page: page_number,
                ..text.clone()
            }));
        parsed.text_elements.push(ParsedTextElement {
            page: page_number,
            text: "Body note".into(),
            font_name: None,
            bounds: ParsedBounds {
                x0: 182.,
                x1: 230.,
                y0: 103.,
                y1: 113.,
            },
            baseline_y: Some(103.),
            ..template.text_elements[0].clone()
        });
    }
    let tables = infer_positioned_tables_from_pdf_graphics(&parsed);
    assert_eq!(tables.len(), PAGES);
    TABLE_VISITS.with(|visits| visits.set(Some(0)));
    let pages = text_lines_by_page_from_pdf_text_elements(&parsed, &tables);
    let checked = TABLE_VISITS.with(|visits| visits.replace(None).unwrap());
    assert_eq!(pages.len(), PAGES);
    for (index, page) in pages.iter().enumerate() {
        assert_eq!(page.page, index * 3);
        assert_eq!(page.lines.len(), 1, "{}", page.page);
        assert_eq!(page.lines[0].text, "Body note");
    }
    assert_eq!(checked, PAGES * (template.text_elements.len() + 1));
}

/// 子表だけを出力する空の外枠内でも、子表の外にある本文は残す。
#[test]
fn an_empty_table_frame_only_claims_its_nested_table_text() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.pages[0].width = 260.;
    let [child]: [PositionedTable; 1] = infer_positioned_tables_from_pdf_graphics(&parsed)
        .try_into()
        .unwrap_or_else(|_| panic!("expected a single fixture table"));
    let mut frame = child.clone();
    frame.bounds = ParsedBounds {
        x0: 0.,
        y0: 0.,
        x1: 250.,
        y1: 120.,
    };
    frame.table = OcrTable::new(vec![vec![String::new()]]);
    frame.native_cells.clear();
    frame.source_cell_runs.clear();
    frame.nested_tables = vec![child];
    parsed.text_elements.push(ParsedTextElement {
        text: "Map label".into(),
        bounds: ParsedBounds {
            x0: 182.,
            x1: 230.,
            y0: 103.,
            y1: 113.,
        },
        baseline_y: Some(103.),
        ..parsed.text_elements[0].clone()
    });

    let pages = text_lines_by_page_from_pdf_text_elements(&parsed, &[frame]);
    let lines = &pages[0].lines;
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, "Map label");
}
