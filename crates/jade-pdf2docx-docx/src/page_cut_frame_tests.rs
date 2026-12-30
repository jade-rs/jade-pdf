//! ページの頭で切れて、行の罫線が一部の列にしか無い表の回帰（官報 0327 の右の段の「対象入口・
//! 出口 IC」の表を模した自作の入力）。
use super::*;

/// 紙面の枠の上端（pt）。
const FRAME_TOP: f32 = 549.0;
/// 表の列の縦罫線の x（pt）。
const COLUMNS: [f32; 3] = [446.0, 612.0, 780.0];
/// 最後の行の上と下の、表の幅いっぱいの罫線の y（pt）。
const FULL_ROWS: [f32; 2] = [459.0, 441.0];

/// テスト用の原本の罫線を作る。
fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
    ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds { x0, y0, x1, y1 },
        stroke_width: 0.36,
        dashed: false,
    }
}

/// テスト用の 8pt の字を、下端 `y0` に作る。
fn text(value: &str, x0: f32, y0: f32) -> ParsedTextElement {
    ParsedTextElement {
        horizontal_scale: None,
        underline: None,
        source_background: None,
        fill_stroke_width: None,
        font_weight: None,
        page: 0,
        text: value.into(),
        font_name: Some("Helvetica".into()),
        font_size: 8.0,
        fill_color: Some("000000".into()),
        baseline_y: Some(y0 + 1.0),
        bounds: ParsedBounds {
            x0,
            y0,
            x1: x0 + 4.4 * value.len() as f32,
            y1: y0 + 8.0,
        },
    }
}

/// 紙面の左右の端の罫線と段の間の罫線、右の段の表を持つ 1 ページの原本を作る。表の列の縦罫線は
/// 上端 `top` まで続き、行の罫線は、最後の行の上下のほかは右の列にだけある。
fn source(top: f32) -> ParsedDocument {
    let mut graphics = vec![
        rule(57.0, 38.0, 57.0, 558.0),
        rule(793.0, 38.0, 793.0, 558.0),
        rule(425.0, 46.0, 425.0, FRAME_TOP),
    ];
    graphics.extend(COLUMNS.map(|x| rule(x, FULL_ROWS[1], x, top)));
    graphics.extend(FULL_ROWS.map(|y| rule(COLUMNS[0], y, COLUMNS[2], y)));
    graphics.extend([531.0, 513.0, 495.0, 477.0].map(|y| rule(COLUMNS[1], y, COLUMNS[2], y)));
    let mut text_elements = ["Ise", "Owase", "Kameyama", "Kobe", "Tsuruga"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| text(name, 616.0, 536.0 - 18.0 * index as f32))
        .collect::<Vec<_>>();
    text_elements.push(text("West lines", 450.0, 446.0));
    text_elements.push(text("All", 616.0, 446.0));
    ParsedDocument {
        source_diagonals: Vec::new(),
        quality: Default::default(),
        path: "page-cut-frame.pdf".into(),
        byte_len: 1,
        header: "%PDF-1.7".into(),
        version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
        page_count: 1,
        pages: vec![ParsedPage {
            page_number: 0,
            width: 842.0,
            height: 595.0,
            rotation: 0,
        }],
        graphics,
        fills: Vec::new(),
        text_elements,
        image_elements: Vec::new(),
        embedded_fonts: Vec::new(),
        text_preview: String::new(),
    }
}

/// 原本を上下に裏返し、表が紙面の枠の下端で切れたページにする。
fn upside_down(mut parsed: ParsedDocument) -> ParsedDocument {
    let height = parsed.pages[0].height;
    let flip = |b: &mut ParsedBounds| (b.y0, b.y1) = (height - b.y1, height - b.y0);
    parsed.graphics.iter_mut().for_each(|g| flip(&mut g.bounds));
    for text in &mut parsed.text_elements {
        flip(&mut text.bounds);
        text.baseline_y = Some(text.bounds.y0 + 1.0);
    }
    parsed
}

/// 用紙の端まで続く縦罫線の表は、切り抜きで隠れた部分を除き、紙面の枠の上端まで表に入れる。行の
/// 罫線が一部の列にしか無い行も落とさず、切れた端に原本に無い罫線を引かない。
#[test]
fn a_table_cut_at_the_page_head_keeps_its_partly_ruled_rows() {
    let tables = infer_positioned_tables_from_pdf_graphics(&source(595.0));
    let [table] = &tables[..] else {
        panic!("{} tables", tables.len());
    };
    assert_eq!(normalized_bounds(table.bounds).y1.round(), FRAME_TOP);
    let heights = table.source_row_heights_twips.as_ref().expect("heights");
    assert_eq!(heights[0], (FRAME_TOP - 531.0) * 20.0);
    let model = table.docx_table.as_ref().expect("cell borders");
    assert_eq!(model.rows.len(), 6);
    assert_eq!(table.table.rows[0].last().unwrap(), "Ise");
    assert_eq!(table.table.rows[5], vec!["West lines", "All"]);
    for cell in &model.rows[0] {
        let borders = cell.borders.expect("borders");
        assert!(!borders.top, "the cut end has no rule in the source");
        assert!(borders.left && borders.right);
    }
}

/// ページの下端で切れた表も、行の罫線が一部の列にしか無い行を枠の下端まで表に入れる（官報 1218）。
#[test]
fn a_table_cut_at_the_page_foot_keeps_its_partly_ruled_rows() {
    let tables = infer_positioned_tables_from_pdf_graphics(&upside_down(source(FRAME_TOP)));
    let [table] = &tables[..] else {
        panic!("{} tables", tables.len());
    };
    assert_eq!(normalized_bounds(table.bounds).y0, 595.0 - FRAME_TOP);
    let model = table.docx_table.as_ref().expect("cell borders");
    assert_eq!(model.rows.len(), 6);
    assert_eq!(table.table.rows[0], vec!["West lines", "All"]);
    let last = model.rows[5].last().unwrap();
    assert_eq!(last.text, "Ise");
    assert!(!last.borders.expect("borders").bottom);
}

/// 紙面の枠の端でない高さで終わる縦罫線は、切れた端とみない（官報 0704）。
#[test]
fn rules_ending_inside_the_page_frame_are_not_a_cut() {
    assert!(closed_ends(&source(538.0).graphics, &[], 595.0).is_empty());
}

/// 下端で切れた表の辺は、枠の端より下へ出る最後の行の字の下端に置く（官報 1120）。
#[test]
fn a_bottom_cut_reaches_below_the_last_line() {
    let mut graphics = vec![
        rule(57.0, 38.0, 57.0, 558.0),
        rule(793.0, 38.0, 793.0, 558.0),
        rule(425.0, 46.0, 425.0, FRAME_TOP),
    ];
    graphics.extend(COLUMNS.map(|x| rule(x, 46.0, x, 300.0)));
    graphics.push(rule(COLUMNS[0], 300.0, COLUMNS[2], 300.0));
    let last = ParsedBounds {
        x0: 616.0,
        y0: 43.4,
        x1: 640.0,
        y1: 51.4,
    };
    let ends = closed_ends(&graphics, &[last], 595.0);
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0].edge.bounds.y0, 43.0);
    ends[0].align_rules(&mut graphics);
    assert!(
        graphics
            .iter()
            .filter(|rule| rule.bounds.x0 == COLUMNS[1])
            .all(|rule| rule.bounds.y0 == 43.0)
    );
}

/// 用紙の両端まで続く縦罫線は、両端とも紙面の枠までに縮める（官報 0495）。
#[test]
fn rules_running_past_both_paper_edges_are_cut_at_both_frame_ends() {
    let mut graphics = vec![
        rule(57.0, 38.0, 57.0, 558.0),
        rule(793.0, 38.0, 793.0, 558.0),
        rule(425.0, 46.0, 425.0, FRAME_TOP),
    ];
    graphics.extend(COLUMNS.map(|x| rule(x, 0.0, x, 595.0)));
    graphics.push(rule(COLUMNS[0], 300.0, COLUMNS[2], 300.0));
    let ends = closed_ends(&graphics, &[], 595.0);
    assert_eq!(ends.len(), 2);
    ends[1].align_rules(&mut graphics);
    for rule in graphics
        .iter()
        .filter(|rule| COLUMNS.contains(&rule.bounds.x0))
    {
        if rule.bounds.x0 == rule.bounds.x1 {
            assert_eq!((rule.bounds.y0, rule.bounds.y1), (46.0, FRAME_TOP));
        }
    }
}

/// 列の罫線をまたぐ字がある帯は、表の本体ではないので閉じない（官報 0704 の表の上の告示文）。
#[test]
fn text_across_the_column_rules_is_not_a_cut_table_body() {
    let parsed = source(595.0);
    let across = text("A notice across the column rules", 560.0, 500.0).bounds;
    assert_eq!(closed_ends(&parsed.graphics, &[], 595.0).len(), 1);
    assert!(closed_ends(&parsed.graphics, &[across], 595.0).is_empty());
}

/// 欄いっぱいの金額が列の罫線の 1 本に掛かっても、切れた表の本体とみる（官報 0323）。
#[test]
fn an_amount_touching_one_of_the_column_rules_is_still_a_table_body() {
    let mut parsed = source(595.0);
    parsed
        .graphics
        .push(rule(700.0, FULL_ROWS[1], 700.0, 595.0));
    let amount = text("31,809,628,947", 660.0, 500.0).bounds;
    assert_eq!(closed_ends(&parsed.graphics, &[amount], 595.0).len(), 1);
}
