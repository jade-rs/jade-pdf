//! 本文の縦線が一本の表で、疎な数値行・名称だけの行・元の小注記と下線を保持する。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use proptest::prelude::*;
use quick_xml::{Reader, events::Event};
use std::io::{Cursor, Read};
#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 同じ物理範囲に三つの同期行と任意の疎な行・小注記・下線を描く。
fn source(
    dx: u8,
    dy: u8,
    scale: u8,
    sparse: bool,
    note: bool,
    underline: bool,
    spine: bool,
) -> Vec<u8> {
    source_with_label(
        (dx, dy, scale),
        (sparse, note, underline, spine),
        None,
        false,
    )
}

/// 名称列だけの実測基線差と、所属が曖昧になる数値行を独立して描く。
fn source_with_label(
    transform: (u8, u8, u8),
    flags: (bool, bool, bool, bool),
    label_delta: Option<f32>,
    ambiguous: bool,
) -> Vec<u8> {
    source_with_prefix(transform, flags, label_delta, ambiguous, None)
}

/// 名称と最初の数値列だけが僅かにずれた原本を、他の数値列と独立に描く。
fn source_with_prefix(
    transform: (u8, u8, u8),
    flags: (bool, bool, bool, bool),
    label_delta: Option<f32>,
    ambiguous: bool,
    prefix_delta: Option<f32>,
) -> Vec<u8> {
    source_with_sparse_label(transform, flags, label_delta, ambiguous, prefix_delta, None)
}

/// 独立した名称・一数値・微小にずれた訳語を、別々の原本命令として描く。
fn source_with_sparse_label(
    transform: (u8, u8, u8),
    flags: (bool, bool, bool, bool),
    label_delta: Option<f32>,
    ambiguous: bool,
    prefix_delta: Option<f32>,
    sparse_label: Option<(f32, f32)>,
) -> Vec<u8> {
    let (dx, dy, scale) = transform;
    let (sparse, note, underline, spine) = flags;
    let mut content = format!("q {scale} 0 0 {scale} {dx} {dy} cm 0.5 w ");
    for y in [20, 130, 170] {
        content.push_str(&format!("10 {y} m 80 {y} l S "));
    }
    let bottom = if spine { 20 } else { 130 };
    content.push_str(&format!(
        "20 150 m 80 150 l S 20 {bottom} m 20 170 l S 40 130 m 40 170 l S 60 130 m 60 170 l S "
    ));
    for y in [135, 155] {
        for x in [12, 22, 42, 62] {
            content.push_str(&format!("BT /F 6 Tf {x} {y} Td (10) Tj ET "));
        }
    }
    if sparse {
        if let Some((delta, shift)) = sparse_label {
            content.push_str(&format!(
                "BT /F 8 Tf 12 115 Td (Z) Tj ET BT /F 8 Tf {} 115 Td (99) Tj ET BT /F 8 Tf 16 {} Td (m) Tj ET ",
                22. + shift, 115. + delta,
            ));
            content.push_str("BT /F 8 Tf 12 40 Td (C) Tj ET ");
        } else {
            content.push_str(
                "BT /F 8 Tf 12 115 Td [(Z) -750 (99)] TJ ET BT /F 8 Tf 12 40 Td (C) Tj ET ",
            );
        }
    }
    for (y, values) in [
        (100, ["Y", "12", "34", "56"]),
        (80, ["A", "78", "11", "33"]),
        (60, ["B", "90", "22", "44"]),
    ] {
        for (x, text) in [12, 22, 42, 62].into_iter().zip(values) {
            let baseline = y as f32
                + if y == 100 && x <= 22 {
                    prefix_delta.unwrap_or(0.)
                } else {
                    0.
                };
            content.push_str(&format!("BT /F 8 Tf {x} {baseline} Td ({text}) Tj ET "));
        }
    }
    if note {
        content.push_str("BT /F 5 Tf 30.5 104 Td (1\x5c)) Tj ET ");
    }
    if let Some(delta) = label_delta {
        content.push_str(&format!("BT /F 8 Tf 16 {} Td (m) Tj ET ", 100. + delta));
    }
    if ambiguous {
        content.push_str("BT /F 8 Tf 22 100.3 Td (17) Tj ET BT /F 8 Tf 42 100.3 Td (18) Tj ET ");
    }
    if underline {
        content.push_str("22 58.5 m 30 58.5 l S ");
    }
    content.push('Q');
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>",
            100 * u16::from(scale) + u16::from(dx),
            200 * u16::from(scale) + u16::from(dy)
        ),
        fixture::stream(&content),
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths [{}] >>",
            vec!["500"; 95].join(" ")
        ),
    ])
}

/// 丸める前の実線と注記位置を独立に指定し、一文字分離れた参照番号を描く。
fn source_with_fractional_note(note_x: f32) -> Vec<u8> {
    source_with_fractional_note_and_sparse_rows(note_x, false)
}

/// 通常の同期行だけの場合と、原本同様の一数値行・名称だけの行がある場合を分ける。
fn source_with_fractional_note_and_sparse_rows(note_x: f32, sparse: bool) -> Vec<u8> {
    let mut content = String::from("0.5 w ");
    for y in [10.24, 80.24, 100.24] {
        content.push_str(&format!("10.24 {y} m 130.24 {y} l S "));
    }
    content.push_str("50.48 10.24 m 50.48 100.24 l S 90.48 80.24 m 90.48 100.24 l S ");
    for x in [14, 59, 100] {
        content.push_str(&format!("BT /F 6 Tf {x} 85 Td (H) Tj ET "));
    }
    if sparse {
        content.push_str("BT /F 10 Tf 14 70 Td (Z) Tj ET BT /F 10 Tf 59 70 Td (999) Tj ET BT /F 10 Tf 14 15 Td (C) Tj ET ");
    }
    for (y, values) in [
        (60, ["Y", "123", "456"]),
        (45, ["A", "789", "111"]),
        (30, ["B", "222", "333"]),
    ] {
        for (x, text) in [14, 59, 100].into_iter().zip(values) {
            content.push_str(&format!("BT /F 10 Tf {x} {y} Td ({text}) Tj ET "));
        }
    }
    content.push_str(&format!("BT /F 6 Tf {note_x} 63 Td (1\x5c)) Tj ET "));
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 160 130] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(&content),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths [{}] >>", vec!["500"; 95].join(" ")),
    ])
}

/// 描画後の文字位置を推測せず、実際のWord行・セル・runから読む結果。
#[derive(Default)]
struct Observation {
    /// 編集可能なWordの行。
    rows: Vec<Row>,
    /// 小注記の本文・元のhalf-point字高・基線位置。
    notes: Vec<(String, Option<u32>, Option<i32>)>,
}

/// Word行の総高と、その行の実在するセル。
#[derive(Default)]
struct Row {
    /// w:trHeightのtwip値。
    height: u32,
    /// 各w:tcの内容と描画辺。
    cells: Vec<Cell>,
}

/// 段落余白を罫線と取り違えずに確認したセル。
#[derive(Default)]
struct Cell {
    /// 空白だけを除いた編集可能な本文。
    text: String,
    /// 実際に指定された上辺。
    top: bool,
    /// 実際に指定された下辺。
    bottom: bool,
    /// 明示的なrunの下線。
    underlined: bool,
    /// 出力された文字列と、明示されたhalf-point字高。
    runs: Vec<(String, Option<u32>)>,
}

/// 保存PDFやfontを追加せず、公開変換の実際のOOXMLだけを検査する。
fn inspect(bytes: &[u8]) -> Observation {
    let docx = convert_minimum_pdf_bytes_to_docx_bytes("owned-single-spine-source-rows.pdf", bytes)
        .unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    let mut reader = Reader::from_str(&xml);
    let mut result = Observation::default();
    let mut row = Row::default();
    let mut cell = Cell::default();
    let mut in_text = false;
    let mut in_borders = false;
    let mut run = (String::new(), None, None);
    loop {
        match reader.read_event().unwrap() {
            Event::Start(t) if t.name().as_ref() == b"w:tr" => row = Row::default(),
            Event::Start(t) if t.name().as_ref() == b"w:tc" => {
                cell = Cell::default();
                in_borders = false;
            }
            Event::Start(t) if t.name().as_ref() == b"w:tcBorders" => in_borders = true,
            Event::End(t) if t.name().as_ref() == b"w:tcBorders" => in_borders = false,
            Event::Start(t) if t.name().as_ref() == b"w:r" => run = (String::new(), None, None),
            Event::Start(t) if t.name().as_ref() == b"w:t" => in_text = true,
            Event::End(t) if t.name().as_ref() == b"w:t" => in_text = false,
            Event::Text(t) if in_text => {
                let text = t.decode().unwrap();
                cell.text
                    .extend(text.chars().filter(|c| !c.is_whitespace()));
                run.0.push_str(&text);
            }
            Event::Empty(t) => {
                let value = t
                    .attributes()
                    .map(Result::unwrap)
                    .find(|a| a.key.as_ref() == b"w:val")
                    .map(|a| String::from_utf8(a.value.into_owned()).unwrap());
                if let Some(v) = value {
                    match t.name().as_ref() {
                        b"w:trHeight" => row.height = v.parse().unwrap(),
                        b"w:top" if in_borders => cell.top = v != "nil",
                        b"w:bottom" if in_borders => cell.bottom = v != "nil",
                        b"w:u" => cell.underlined |= v != "none",
                        b"w:sz" => run.1 = Some(v.parse().unwrap()),
                        b"w:position" => run.2 = Some(v.parse().unwrap()),
                        _ => (),
                    }
                }
            }
            Event::End(t) if t.name().as_ref() == b"w:r" => {
                cell.runs.push((run.0.clone(), run.1));
                if run.0.trim() == "1)" {
                    result.notes.push(run.clone());
                }
            }
            Event::End(t) if t.name().as_ref() == b"w:tc" => {
                row.cells.push(std::mem::take(&mut cell))
            }
            Event::End(t) if t.name().as_ref() == b"w:tr" => {
                result.rows.push(std::mem::take(&mut row))
            }
            Event::Eof => return result,
            _ => (),
        }
    }
}

/// 小注記以外の文字を変更せず、所有する五つの本文行を一度ずつ確認する。
fn assert_rows(result: &Observation, note: bool) {
    assert_eq!(result.rows.len(), 7);
    let pop = if note { "121)" } else { "12" };
    for expected in [
        ["Z", "99", "", ""],
        ["Y", pop, "34", "56"],
        ["A", "78", "11", "33"],
        ["B", "90", "22", "44"],
        ["C", "", "", ""],
    ] {
        assert_eq!(
            result
                .rows
                .iter()
                .filter(|r| r.cells.iter().map(|c| c.text.as_str()).collect::<Vec<_>>() == expected)
                .count(),
            1,
            "missing source row {expected:?}"
        );
    }
}

/// 一数値だけの行と名称だけの行でも、元の空セルを埋めず全五行を保つ。
#[test]
fn sparse_and_label_only_source_rows_retain_empty_cells() {
    assert_rows(&inspect(&source(0, 0, 1, true, false, false, true)), false);
}

/// 小さい上付き注記を新しい行へせず、元の五pointと四pointの基線差をrunへ残す。
#[test]
fn source_note_keeps_its_cell_font_size_and_baseline_rise() {
    let result = inspect(&source(0, 0, 1, true, true, false, true));
    assert_rows(&result, true);
    assert_eq!(result.notes.len(), 1);
    assert_eq!(result.notes[0].1, Some(10));
    assert_eq!(result.notes[0].2, Some(8));
}

/// 一文字分離れた小注記も、独立数値行と同じ原本列で一意なら元の書式を保つ。
#[test]
fn source_note_after_one_em_retains_its_numeric_row_and_style() {
    let result = inspect(&source_with_fractional_note(84.));
    assert_eq!(result.rows.len(), 4);
    assert_eq!(
        result.rows[1]
            .cells
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>(),
        ["Y", "1231)", "456"]
    );
    assert_eq!(result.notes.len(), 1);
    assert_eq!(result.notes[0].1, Some(12));
    assert_eq!(result.notes[0].2, Some(6));
}

/// 実線の内側にある注記を、列端の整数化による小さいはみ出しで捨てない。
#[test]
fn source_note_inside_unrounded_rule_keeps_its_numeric_owner() {
    let result = inspect(&source_with_fractional_note(84.24));
    assert_eq!(result.rows.len(), 4);
    assert_eq!(
        result.rows[1]
            .cells
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>(),
        ["Y", "1231)", "456"]
    );
    assert_eq!(result.notes.len(), 1);
    assert_eq!(result.notes[0].1, Some(12));
    assert_eq!(result.notes[0].2, Some(6));
}

/// 疎な帯で実際の列境界を越える注記は、近い数値があっても確定した本文行へ戻さない。
#[test]
fn source_note_sparse_band_crossing_the_actual_rule_does_not_prove_row_ownership() {
    let result = inspect(&source_with_fractional_note_and_sparse_rows(84.6, true));
    assert!(!result.rows.iter().any(|row| {
        row.cells
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>()
            == ["Y", "1231)", "456"]
    }));
}

/// 拡大で四pointの旧分割閾値を超えた注記も、同じセルで元の字高と基線差を保持する。
#[test]
fn scaled_note_is_not_repartitioned_after_source_row_recovery() {
    let result = inspect(&source(0, 0, 2, true, true, false, true));
    assert_rows(&result, true);
    assert_eq!(result.notes.len(), 1);
    assert_eq!(result.notes[0].1, Some(20));
    assert_eq!(result.notes[0].2, Some(16));
}

/// 元の総高を保存し、追加行に横罫線や他の行への下線を発明しない。
#[test]
fn source_rows_preserve_total_height_and_only_original_rules() {
    let dense = inspect(&source(0, 0, 1, false, false, false, true));
    let result = inspect(&source(0, 0, 1, true, true, true, true));
    assert_rows(&result, true);
    assert_eq!(
        dense.rows.iter().map(|r| r.height).sum::<u32>(),
        result.rows.iter().map(|r| r.height).sum::<u32>()
    );
    assert!(
        result.rows[2..6]
            .iter()
            .flat_map(|r| &r.cells)
            .all(|c| !c.bottom)
    );
    assert!(
        result.rows[3..7]
            .iter()
            .flat_map(|r| &r.cells)
            .all(|c| !c.top)
    );
    for row in &result.rows[2..] {
        for cell in &row.cells {
            assert_eq!(cell.underlined, cell.text == "90");
        }
    }
}

/// 見出し内の棒だけでは、疎な本文を同じ列の論理行として復元しない。
#[test]
fn header_stubs_without_a_body_spine_do_not_prove_sparse_rows() {
    let result = inspect(&source(0, 0, 1, true, false, false, false));
    assert!(!result.rows.iter().any(
        |r| r.cells.iter().map(|c| c.text.as_str()).collect::<Vec<_>>() == ["Z", "99", "", ""]
    ));
}

/// 疎な原本行を含む帯でも、一文字分離れた注記を独立数値行へ戻して書式を保持する。
#[test]
fn source_note_sparse_band_after_one_em_keeps_the_source_row() {
    let result = inspect(&source_with_fractional_note_and_sparse_rows(84., true));
    assert_eq!(result.rows.len(), 6);
    assert_eq!(
        result
            .rows
            .iter()
            .filter(|row| row
                .cells
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                == ["Y", "1231)", "456"])
            .count(),
        1
    );
    assert_eq!(result.notes.len(), 1);
    assert_eq!(result.notes[0].1, Some(12));
    assert_eq!(result.notes[0].2, Some(6));
}

/// 疎な原本行と小数座標の罫線があっても、丸める前の実線内にある注記だけを保つ。
#[test]
fn source_note_sparse_band_inside_unrounded_rule_keeps_the_source_row() {
    let result = inspect(&source_with_fractional_note_and_sparse_rows(84.24, true));
    assert_eq!(result.rows.len(), 6);
    assert_eq!(
        result
            .rows
            .iter()
            .filter(|row| row
                .cells
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                == ["Y", "1231)", "456"])
            .count(),
        1
    );
    assert_eq!(result.notes.len(), 1);
    assert_eq!(result.notes[0].1, Some(12));
    assert_eq!(result.notes[0].2, Some(6));
}

/// 通常字高の名称の微小な基線差だけを、同じ数値行の名称セルへ戻す。
#[test]
fn measured_label_baseline_offset_keeps_one_numeric_row() {
    for scale in [1, 2] {
        for delta in [-0.125, 0.125] {
            let result = inspect(&source_with_label(
                (0, 0, scale),
                (true, true, false, true),
                Some(delta),
                false,
            ));
            assert_eq!(result.rows.len(), 7);
            assert_eq!(
                result
                    .rows
                    .iter()
                    .filter(|r| {
                        r.cells.iter().map(|c| c.text.as_str()).collect::<Vec<_>>()
                            == ["Ym", "121)", "34", "56"]
                    })
                    .count(),
                1,
                "scale={scale}, delta={delta}"
            );
            assert_eq!(result.notes.len(), 1);
            assert_eq!(result.notes[0].2, Some(8 * i32::from(scale)));
        }
    }
}

/// 遠い名称や二つの候補行がある名称を、近さだけで数値行へ結び付けない。
#[test]
fn distant_or_ambiguous_label_baselines_do_not_prove_a_row() {
    for (delta, ambiguous) in [(0.4, false), (0.125, true)] {
        let result = inspect(&source_with_label(
            (0, 0, 1),
            (true, false, false, true),
            Some(delta),
            ambiguous,
        ));
        assert!(!result.rows.iter().any(|r| {
            r.cells.iter().map(|c| c.text.as_str()).collect::<Vec<_>>() == ["Ym", "12", "34", "56"]
        }));
    }
}

/// 名称と人口列の基線が他の二列より僅かにずれても、元の一行と数値を保つ。
#[test]
fn measured_prefix_baseline_offset_keeps_one_numeric_row() {
    for scale in [1, 2] {
        for delta in [-0.0625, 0.0625] {
            let result = inspect(&source_with_prefix(
                (0, 0, scale),
                (true, false, false, true),
                Some(0.125),
                false,
                Some(delta),
            ));
            assert_eq!(result.rows.len(), 7, "scale={scale}, delta={delta}");
            assert_eq!(
                result
                    .rows
                    .iter()
                    .filter(|r| {
                        r.cells.iter().map(|c| c.text.as_str()).collect::<Vec<_>>()
                            == ["Ym", "12", "34", "56"]
                    })
                    .count(),
                1
            );
        }
    }
}

/// 部分行の小注記も、同じ人口セルの本文・元の字高・基線差を保持する。
#[test]
fn offset_numeric_prefix_preserves_its_source_note() {
    for scale in [1, 2] {
        let result = inspect(&source_with_prefix(
            (0, 0, scale),
            (true, true, false, true),
            Some(0.125),
            false,
            Some(-0.0625),
        ));
        assert_eq!(result.rows.len(), 7);
        assert_eq!(
            result
                .rows
                .iter()
                .filter(|r| {
                    r.cells.iter().map(|c| c.text.as_str()).collect::<Vec<_>>()
                        == ["Ym", "121)", "34", "56"]
                })
                .count(),
            1
        );
        assert_eq!(result.notes.len(), 1);
        assert_eq!(result.notes[0].1, Some(10 * u32::from(scale)));
        assert_eq!(result.notes[0].2, Some(8 * i32::from(scale)));
    }
}

/// 名称断片を基線順に回収しても、セル内では原本の横順と明示字高を失わない。
#[test]
fn recovered_prefix_label_retains_explicit_source_run_sizes() {
    for scale in [1, 2] {
        let result = inspect(&source_with_prefix(
            (0, 0, scale),
            (true, true, false, true),
            Some(0.125),
            false,
            Some(-0.0625),
        ));
        let cell = result
            .rows
            .iter()
            .flat_map(|r| &r.cells)
            .find(|c| c.text == "Ym")
            .unwrap();
        assert_eq!(
            cell.runs
                .iter()
                .flat_map(|r| r.0.chars())
                .filter(|c| !c.is_whitespace())
                .collect::<String>(),
            "Ym"
        );
        assert!(
            cell.runs.iter().all(|r| r.1 == Some(16 * u32::from(scale))),
            "scale={scale}, runs={:?}",
            cell.runs
        );
    }
}

/// 遠い部分行や二つの同期行に近い部分行を、同じ記録だと推測しない。
#[test]
fn distant_or_ambiguous_numeric_prefix_does_not_prove_a_row() {
    for (delta, ambiguous) in [(0.4, false), (0.125, true)] {
        let result = inspect(&source_with_prefix(
            (0, 0, 1),
            (true, false, false, true),
            Some(0.125),
            ambiguous,
            Some(delta),
        ));
        assert!(!result.rows.iter().any(|r| {
            r.cells.iter().map(|c| c.text.as_str()).collect::<Vec<_>>() == ["Ym", "12", "34", "56"]
        }));
    }
}

/// 一数値だけの疎な行でも、複数の独立行と左右端がそろう場合だけ名称を戻す。
#[test]
fn sparse_label_offset_uses_independent_edge_witnesses() {
    for scale in [1, 2] {
        let result = inspect(&source_with_sparse_label(
            (0, 0, scale),
            (true, false, false, true),
            None,
            false,
            None,
            Some((0.125, 0.)),
        ));
        assert_eq!(result.rows.len(), 7);
        assert_eq!(
            result
                .rows
                .iter()
                .filter(|r| {
                    r.cells.iter().map(|c| c.text.as_str()).collect::<Vec<_>>()
                        == ["Zm", "99", "", ""]
                })
                .count(),
            1
        );
    }
}

/// 同じ列内にあるだけの不整列数値や遠い訳語を、疎な名称行へ結び付けない。
#[test]
fn misaligned_or_distant_sparse_labels_do_not_prove_a_row() {
    for (delta, shift) in [(0.125, 2.), (0.4, 0.)] {
        let result = inspect(&source_with_sparse_label(
            (0, 0, 1),
            (true, false, false, true),
            None,
            false,
            None,
            Some((delta, shift)),
        ));
        assert!(!result.rows.iter().any(|r| {
            r.cells.iter().map(|c| c.text.as_str()).collect::<Vec<_>>() == ["Zm", "99", "", ""]
        }));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 移動・拡大しても、空欄を含む行と元の注記の所属を保つ。
    #[test]
    fn sparse_source_rows_survive_transforms(dx in 0u8..=20,dy in 0u8..=20,scale in 1u8..=2,note in any::<bool>()){
        let result=inspect(&source(dx,dy,scale,true,note,false,true));assert_rows(&result,note);
    }

    /// 移動・拡大しても、先頭二列と残りの同期数値列を同じ記録のセルへ保つ。
    #[test]
    fn offset_prefix_survives_transforms(dx in 0u8..=20,dy in 0u8..=20,scale in 1u8..=2,negative in any::<bool>()){
        let delta=if negative {-0.0625}else{0.0625};
        let result=inspect(&source_with_prefix((dx,dy,scale),(true,false,false,true),Some(0.125),false,Some(delta)));
        prop_assert_eq!(result.rows.len(),7);
        prop_assert!(result.rows.iter().any(|r|r.cells.iter().map(|c|c.text.as_str()).collect::<Vec<_>>()==["Ym","12","34","56"]));
    }

    /// 移動・拡大しても、独立した左右端の証拠がある疎な行の空欄を埋めない。
    #[test]
    fn sparse_offset_label_survives_transforms(dx in 0u8..=20,dy in 0u8..=20,scale in 1u8..=2){
        let result=inspect(&source_with_sparse_label((dx,dy,scale),(true,false,false,true),None,false,None,Some((0.125,0.))));
        prop_assert_eq!(result.rows.len(),7);
        prop_assert!(result.rows.iter().any(|r|r.cells.iter().map(|c|c.text.as_str()).collect::<Vec<_>>()==["Zm","99","",""]));
    }

    /// 原本座標の移動と二倍までの拡大で、名称の微小な基線差を行数へ変えない。
    #[test]
    fn offset_labels_survive_transforms(dx in 0u8..=20,dy in 0u8..=20,scale in 1u8..=2,negative in any::<bool>()){
        let delta=if negative {-0.125}else{0.125};
        let result=inspect(&source_with_label((dx,dy,scale),(true,false,false,true),Some(delta),false));
        prop_assert_eq!(result.rows.len(),7);
        prop_assert!(result.rows.iter().any(|r|r.cells.iter().map(|c|c.text.as_str()).collect::<Vec<_>>()==["Ym","12","34","56"]));
    }
}
