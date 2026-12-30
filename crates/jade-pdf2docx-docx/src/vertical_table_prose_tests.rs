//! 縦書きの段の下の小段の表と、その脇の上の小段の本文を同じ送り幅に置く回帰。
use super::*;

/// テスト用の、回した座標の本文の行（8pt）。
fn line(text: &str, top_y: f32, alignment: ParagraphAlignment) -> StructuredBlock {
    StructuredBlock::Paragraph {
        top_y,
        flow_index: 0,
        line: StructuredTextLine {
            text: text.into(),
            top_y,
            left_x: 10.,
            right_x: 10. + 8. * text.chars().count() as f32,
            alignment,
            runs: vec![StructuredTextRun {
                text: text.into(),
                style: StructuredTextStyle {
                    font_size: 8.,
                    ..Default::default()
                },
            }],
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
        },
        tabs: None,
    }
}

/// 下の段の x 300〜400・y 200〜300 に罫線の表を置いた原本。
fn source() -> (ParsedDocument, PositionedTable) {
    let mut parsed = page();
    parsed.graphics = rules(300., 400., 200., 300.);
    (parsed, table(300., 400., 200., 300.))
}

/// テスト用の、2 段の縦書きのページ（回した座標で高さ 800、1 段 400）。
fn page() -> ParsedDocument {
    let mut parsed = source_grid_selection_tests::source();
    parsed.pages[0].width = 600.;
    parsed.pages[0].height = 800.;
    parsed.pages[0].rotation = vertical_pages::MARK + 2 * 360;
    parsed.text_elements.clear();
    parsed
}

/// テスト用の、表の両端（回した座標の x0・x1）の y0〜y1 の縦罫線。
fn rules(x0: f32, x1: f32, y0: f32, y1: f32) -> Vec<ParsedGraphicElement> {
    [x0, x1]
        .into_iter()
        .map(|x| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                x1: x,
                y0,
                y1,
            },
            stroke_width: 0.5,
            dashed: false,
        })
        .collect()
}

/// テスト用の、回した座標の x0〜x1・y0〜y1 の 2 行 2 列の表。
fn table(x0: f32, x1: f32, y0: f32, y1: f32) -> PositionedTable {
    PositionedTable {
        page: 0,
        bounds: ParsedBounds { x0, y0, x1, y1 },
        stroke_width: 0.5,
        font_name: None,
        font_embedded: false,
        embedded_face: None,
        font_size: Some(8.),
        column_widths_twips: vec![(10. * (x1 - x0)) as usize; 2],
        source_rule_grid: None,
        row_heights_twips: vec![1000.; 2],
        legacy_source_grid_row_heights: None,
        source_row_heights_twips: None,
        table: OcrTable::new(vec![vec!["点".into(), "北緯".into()]; 2]),
        cell_underlines: vec![vec![None; 2]; 2],
        cell_alignments: vec![vec![ParagraphAlignment::Left; 2]; 2],
        plain_source_grid: false,
        row_heights_are_minimums: false,
        docx_table: None,
        native_cells: vec![vec![None; 2]; 2],
        source_cell_runs: Vec::new(),
        nested_tables: Vec::new(),
        tier_cut_edges: [None; 2],
        vertical_notice: None,
    }
}

/// 官報 0062 の下の段の告示第九百九十号は、下の小段の座標の表の脇に組む。見出しの行は回した
/// ページの中央に近いので中央寄せと推定され、末尾の署名の行は表の下端を数 pt 越える。どちらも
/// 表の脇の行で、表の前に別の行として積むと段の行が 4 行あふれる。
#[test]
fn centred_heading_and_signature_past_the_table_bottom_sit_beside_the_table() {
    let (parsed, table) = source();
    let blocks = vec![
        StructuredBlock::Table {
            order_index: 0,
            band_rank: (false, 0),
            top_y: 300.,
            table,
        },
        line("〇国土交通省告示", 298., ParagraphAlignment::Center),
        line("建設業法施行規則", 286., ParagraphAlignment::Left),
        line("令和八年七月", 274., ParagraphAlignment::Left),
        // 下端 197 は表の下端 200 より 3pt 下。
        line("国土交通大臣", 205., ParagraphAlignment::Left),
        line("次の告示", 150., ParagraphAlignment::Left),
    ];
    let page_rules = table_rule_topology::PageRules::new(&parsed);
    let plans = vertical_table_prose::plans(&blocks, &parsed.pages[0], &page_rules, |_| 0., false);
    assert_eq!(plans.get(&0).map(|plan| plan.last_line), Some(4));
}

/// 官報 0085 の下の段は、下の小段の座標の表の脇に、上の小段の告示の末尾の行と上の小段の座標の
/// 表が続く。上の小段の表も表の脇の送り幅に入れ、表の後に積まない（積むと段の行が表の
/// 行の数だけ増え、ページが延びる）。
#[test]
fn a_table_after_the_side_prose_stays_beside_the_table() {
    let mut parsed = page();
    parsed.graphics = rules(300., 400., 100., 300.);
    parsed.graphics.extend(rules(20., 200., 100., 270.));
    let blocks = vec![
        StructuredBlock::Table {
            order_index: 0,
            band_rank: (false, 0),
            top_y: 300.,
            table: table(300., 400., 100., 300.),
        },
        line("設省告示第千七百", 298., ParagraphAlignment::Left),
        line("に掲げる土地", 286., ParagraphAlignment::Left),
        StructuredBlock::Table {
            order_index: 1,
            band_rank: (false, 0),
            top_y: 270.,
            table: table(20., 200., 100., 270.),
        },
        line("次の告示", 90., ParagraphAlignment::Left),
    ];
    let page_rules = table_rule_topology::PageRules::new(&parsed);
    let plans = vertical_table_prose::plans(&blocks, &parsed.pages[0], &page_rules, |_| 0., false);
    assert_eq!(plans.get(&0).map(|plan| plan.last_line), Some(3));
}

/// 官報 0064 の下の段は、上の小段の短い座標の表と下の小段の長い座標の表が同じ行から始まり、
/// 上の小段では表の後に告示が続く。短い表も告示とともに長い表の脇に置く（短い表を先に
/// 積むと、段の行が表の行の数だけ増える）。
#[test]
fn a_shorter_table_before_the_side_prose_stays_beside_the_longer_table() {
    let mut parsed = page();
    parsed.graphics = rules(300., 400., 100., 300.);
    parsed.graphics.extend(rules(20., 200., 250., 300.));
    let blocks = vec![
        StructuredBlock::Table {
            order_index: 0,
            band_rank: (false, 0),
            top_y: 300.,
            table: table(20., 200., 250., 300.),
        },
        StructuredBlock::Table {
            order_index: 1,
            band_rank: (false, 0),
            top_y: 300.,
            table: table(300., 400., 100., 300.),
        },
        line("〇国土交通省告示", 246., ParagraphAlignment::Left),
        line("砂防法", 234., ParagraphAlignment::Left),
        line("次の告示", 90., ParagraphAlignment::Left),
    ];
    let page_rules = table_rule_topology::PageRules::new(&parsed);
    let plans = vertical_table_prose::plans(&blocks, &parsed.pages[0], &page_rules, |_| 0., false);
    assert_eq!(plans.get(&0).map(|plan| plan.last_line), Some(3));
}

/// テスト用の、回した座標の x `left_x` から始まる本文の行（8pt）。
fn line_at(text: &str, top_y: f32, left_x: f32) -> StructuredBlock {
    let mut block = line(text, top_y, ParagraphAlignment::Left);
    if let StructuredBlock::Paragraph { line, .. } = &mut block {
        line.right_x += left_x - line.left_x;
        line.left_x = left_x;
    }
    block
}

/// 官報 0201 の上の段の左は、上の小段の座標の表（1〜10）の脇の下の小段に、告示第千三十号の
/// 末尾の行と下の小段の座標の表（1〜8）が並ぶ。下の小段の行と表を上の小段の表の脇に置く
/// （表の後に積むと、行が表の幅だけ先へ送られて段からあふれ、下の段が次のページへ出る）。
#[test]
fn side_prose_and_table_below_an_upper_table_stay_beside_it() {
    let mut parsed = page();
    parsed.graphics = rules(20., 200., 100., 300.);
    parsed.graphics.extend(rules(250., 380., 100., 270.));
    let blocks = vec![
        line_at("二　砂防法第二条の土地の表示", 310., 250.),
        StructuredBlock::Table {
            order_index: 0,
            band_rank: (false, 0),
            top_y: 300.,
            table: table(20., 200., 100., 300.),
        },
        line_at("静岡県伊豆の国市", 292., 260.),
        line_at("次の一点から八点までを順次結んだ", 280., 250.),
        StructuredBlock::Table {
            order_index: 1,
            band_rank: (false, 0),
            top_y: 270.,
            table: table(250., 380., 100., 270.),
        },
        line("次の告示", 90., ParagraphAlignment::Left),
    ];
    let page_rules = table_rule_topology::PageRules::new(&parsed);
    let plans = vertical_table_prose::plans(&blocks, &parsed.pages[0], &page_rules, |_| 0., false);
    assert_eq!(plans.get(&1).map(|plan| plan.last_line), Some(4));
    assert_eq!(
        plans.get(&1).and_then(|plan| plan.prose_origin()),
        Some(200.)
    );
    // 上段のセルは表の下端（x 200）まで。下段のセルは、最も長い行（x 250〜378）の終わりから
    // 1 字（8pt）先の x 386 まで。
    let mut plans = plans;
    let plan = plans.remove(&1).expect("plan");
    let container = plan.start(&table(20., 200., 100., 300.)).finish();
    assert_eq!(container.grid, vec![4000, 3720]);
}

/// 官報 0015 の上の段の右は、下の小段の座標の表（13〜18）の脇に上の小段の告示の行が並び、
/// その後に続く上の小段の座標の表（1〜10）は下の表の端より先まで延びる。脇に入らない表の
/// 手前で上段を終え、行は表の脇に置く（計画を捨てると、行が下の表の幅だけ先へ送られる）。
#[test]
fn side_prose_ends_before_an_upper_table_that_runs_past_the_lower_table() {
    let mut parsed = page();
    parsed.graphics = rules(300., 400., 200., 300.);
    parsed.graphics.extend(rules(20., 200., 50., 210.));
    let blocks = vec![
        StructuredBlock::Table {
            order_index: 0,
            band_rank: (false, 0),
            top_y: 300.,
            table: table(300., 400., 200., 300.),
        },
        line("砂防法第二条", 298., ParagraphAlignment::Left),
        line("荒神沢", 286., ParagraphAlignment::Left),
        StructuredBlock::Table {
            order_index: 1,
            band_rank: (false, 0),
            top_y: 210.,
            table: table(20., 200., 50., 210.),
        },
        line("次の告示", 40., ParagraphAlignment::Left),
    ];
    let page_rules = table_rule_topology::PageRules::new(&parsed);
    let plans = vertical_table_prose::plans(&blocks, &parsed.pages[0], &page_rules, |_| 0., false);
    assert_eq!(plans.get(&0).map(|plan| plan.last_line), Some(2));
}

/// 官報 0371 の上の段の左は、上の小段の座標の表（1〜12）の脇の下の小段に告示第千百十二号が
/// 並び、最後の行（一五番一八号）の下端は表の端を 0.3pt 越える。1 行に満たない越えは表の脇の
/// 行とみる（上段に本文を置く配置の署名の行と同じ）。
#[test]
fn a_lower_line_just_past_the_upper_table_end_stays_beside_it() {
    let mut parsed = page();
    parsed.graphics = rules(20., 200., 100., 300.);
    let blocks = vec![
        StructuredBlock::Table {
            order_index: 0,
            band_rank: (false, 0),
            top_y: 300.,
            table: table(20., 200., 100., 300.),
        },
        line_at("〇国土交通省告示", 290., 250.),
        // 下端 99.7 は表の端 100 より 0.3pt 先。
        line_at("一五番一八号", 107.7, 260.),
        line("次の告示", 90., ParagraphAlignment::Left),
    ];
    let page_rules = table_rule_topology::PageRules::new(&parsed);
    let plans = vertical_table_prose::plans(&blocks, &parsed.pages[0], &page_rules, |_| 0., false);
    assert_eq!(plans.get(&0).map(|plan| plan.last_line), Some(2));
}

/// 段の頭の見出しの枠（帯の線を用紙に固定して描く「政令」など）は、段の上端からの原本の空きの後に
/// 置く。置かないと見出しの字が帯の線にかかる（官報 0006）。
#[test]
fn a_heading_frame_at_the_head_of_a_tier_keeps_its_source_gap() {
    let gap_before_heading = |borders: bool| {
        let mut parsed = page();
        let glyphs = |text: &str, top: f32| ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0: 10.,
                x1: 200.,
                y0: top - 8.,
                y1: top,
            },
            font_size: 8.,
            font_name: None,
            fill_color: None,
            text: text.into(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        // 1 段目は上端 790 から始まるので、2 段目の上端は 390。
        parsed.text_elements = vec![
            glyphs("一段目の本文の一行目の字の並び", 790.),
            glyphs("一段目の本文の二行目の字の並び", 778.),
            glyphs("二段目の見出しの後の本文の並び", 350.),
        ];
        let mut heading = table(300., 420., 364., 384.);
        heading.column_widths_twips = vec![2400];
        heading.row_heights_twips = vec![400.];
        heading.table = OcrTable::new(vec![vec!["政令".into()]]);
        heading.cell_underlines = vec![vec![None]];
        heading.cell_alignments = vec![vec![ParagraphAlignment::Left]];
        heading.native_cells = vec![vec![None]];
        let mut model = docx_table_model_from_ocr_table(&heading.table);
        for edges in model.rows[0][0].borders.iter_mut() {
            (edges.top, edges.left, edges.bottom, edges.right) =
                (borders, borders, borders, borders);
        }
        heading.docx_table = Some(model);
        let docx = build_structured_docx_from_owned_images(
            &mut parsed,
            &None,
            &[heading],
            &Default::default(),
        )
        .unwrap();
        let bytes = pack_docx_to_bytes(docx, &[]).unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut archive.by_name("word/document.xml").unwrap(), &mut xml)
            .unwrap();
        let (_, tier) = xml.split_once(r#"<w:br w:type="column""#).unwrap();
        tier[..tier.find("<w:tbl>").unwrap()].contains(r#"w:line="120""#)
    };
    assert!(gap_before_heading(false));
    assert!(!gap_before_heading(true));
}
