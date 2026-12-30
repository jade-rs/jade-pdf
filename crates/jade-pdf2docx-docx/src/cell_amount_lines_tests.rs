//! 見出しと離れた金額を持つセルの行の回帰（官報 1123・1125・1128 の基準財政需要額の表を模した
//! 自作の入力）。
use super::*;
use docx_rs::BuildXML;

/// テスト用の字の並びを、8pt の字で `x0` から `x1` に組んだ run にする。
fn run(text: &str, top: f32, (x0, x1): (f32, f32)) -> StructuredTextRun {
    StructuredTextRun {
        text: text.into(),
        style: StructuredTextStyle {
            font_size: 8.0,
            source_rect: Some(ParsedBounds {
                x0,
                y0: top - 8.0,
                x1,
                y1: top,
            }),
            ..StructuredTextStyle::default()
        },
    }
}

/// `top` から組んだ、セルの中の一行。
fn line(top: f32, runs: Vec<StructuredTextRun>) -> StructuredTextLine {
    let rect = |run: &StructuredTextRun| run.style.source_rect.unwrap();
    StructuredTextLine {
        top_y: top,
        left_x: rect(&runs[0]).x0,
        right_x: rect(&runs[runs.len() - 1]).x1,
        alignment: ParagraphAlignment::Left,
        text: runs.iter().map(|run| run.text.as_str()).collect(),
        runs,
        split_from_row: false,
        tab_baseline: None,
        algorithm_marker_baseline: None,
    }
}

/// 見出しと、右端 196pt の金額の行。
fn amount_line(top: f32, label: &str, amount: &str) -> StructuredTextLine {
    line(
        top,
        vec![
            run(
                label,
                top,
                (10.0, 10.0 + 8.0 * label.chars().count() as f32),
            ),
            run(amount, top, (178.0, 196.0)),
        ],
    )
}

/// 左右 0〜200pt、下端 60pt、上端 `top` のセル。
fn cell(top: f32, lines: Vec<StructuredTextLine>) -> Cell {
    super::captions::cell(
        lines,
        ParsedBounds {
            x0: 0.0,
            y0: 60.0,
            x1: 200.0,
            y1: top,
        },
    )
}

/// 一行だけのセルの金額も、原本の右端のタブに置く。縦書きのページのセルは扱わない。
#[test]
fn a_single_line_cell_puts_its_amount_at_the_source_end() {
    let mut single = cell(72.0, vec![amount_line(70.0, "無級地", "0.002")]);
    let output = table_cell(&single, None, true).unwrap();
    let xml = String::from_utf8(output.build()).unwrap();
    assert!(
        xml.contains(r#"<w:tab w:val="right" w:pos="3920" />"#),
        "{xml}"
    );
    single.on_vertical_page = true;
    assert!(table_cell(&single, None, true).is_none());
}

/// 二つの行の間に組んだ波括弧の見出しの後の行は、原本の高さに戻る（官報 1123 の「10種地」）。
#[test]
fn lines_after_a_label_between_two_lines_return_to_their_source_height() {
    let cell = cell(
        120.0,
        vec![
            amount_line(118.0, "特別区", "0.388"),
            line(112.0, vec![run("10種地", 112.0, (10.0, 34.0))]),
            amount_line(98.0, "指定都市", "0.406"),
            amount_line(84.0, "９種地", "0.387"),
        ],
    );
    let bottoms = line_boxes(&cell)
        .map(|line| line.unwrap().2)
        .collect::<Vec<_>>();
    // 上端 120pt から、最後の行の下端 76pt まで。
    assert_eq!(bottoms[2], 600);
    assert_eq!(bottoms[3], 880);
}

/// 次のページへ続くセルの、下端に触れる最後の金額の行も、行ごとの段落に組む（官報 1128）。
#[test]
fn an_open_bottom_keeps_the_grazing_amount_line_apart() {
    let cell = cell(
        100.0,
        vec![
            amount_line(98.0, "十万人", "0.950"),
            amount_line(67.5, "超える数", "0.930"),
        ],
    );
    let output = table_cell(&cell, None, false).unwrap();
    assert_eq!(output.children.len(), 2);
}

/// 波括弧の見出しが最後の二行の間にあって行の積み重ねがあふれるセルは、近い行間から詰めて行ごとの
/// 段落に組む（官報 1125）。
#[test]
fn an_overflow_from_a_label_between_lines_is_taken_from_the_nearest_gaps() {
    let cell = cell(
        100.0,
        vec![
            amount_line(98.0, "10種地", "0.541"),
            amount_line(78.0, "一般", "0.525"),
            line(73.0, vec![run("９種地", 73.0, (10.0, 34.0))]),
            amount_line(68.0, "二般", "0.541"),
        ],
    );
    let output = table_cell(&cell, None, false).unwrap();
    assert_eq!(output.children.len(), 4);
    let used: u32 = tight_cell_spacings(&cell, false)
        .unwrap()
        .map(|line| {
            let (before, height) = line.unwrap();
            before + height as u32
        })
        .sum();
    assert_eq!(used, 800);
}

/// ページの下端で切れた高いセルの一行の金額は、セルの中央ではなく原本の高さに置く（官報 1218 の
/// 「流動資産合計」の行の金額）。上下とも罫線の無いセルは、いままでどおり中央にそろえる。
#[test]
fn a_single_line_in_a_cell_cut_at_the_page_end_keeps_its_source_height() {
    let cell = cell(
        260.0,
        vec![line(200.0, vec![run("773", 200.0, (180.0, 192.0))])],
    );
    let cut = DocxCellBorders {
        bottom: false,
        ..DocxCellBorders::all()
    };
    let spacing = single_line_vertical_spacing(&cell, cut).expect("source height");
    let xml = String::from_utf8(Paragraph::new().line_spacing(spacing).build()).unwrap();
    assert!(xml.contains(r#"w:before="1200""#), "{xml}");
    let open = DocxCellBorders { top: false, ..cut };
    assert!(single_line_vertical_spacing(&cell, open).is_none());
}
