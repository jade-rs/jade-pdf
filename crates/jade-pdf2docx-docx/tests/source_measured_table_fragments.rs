//! 実測した複数描画の断片を、原本罫線と別の同期数値行で確認したセルへだけ戻す。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use jade_pdf2docx_parser::{ParseOptions, parse_pdf_bytes_for_word_with_spacing};
use proptest::prelude::*;
use quick_xml::{Reader, events::Event};
use std::io::{Cursor, Read};
#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 最初の数値だけを狭い列間隔に置き、本文の部分罫線では分離できない三数値を描く。
fn source(dx: u8, dy: u8, scale: u8, witnesses: usize, change: &str) -> Vec<u8> {
    let mut content = format!("q {scale} 0 0 {scale} {dx} {dy} cm 0.5 w ");
    for y in [20, 130, 170] {
        content.push_str(&format!("10 {y} m 80 {y} l S "));
    }
    content.push_str(
        "20 150 m 80 150 l S 20 20 m 20 170 l S 40 130 m 40 170 l S 60 130 m 60 170 l S ",
    );
    for y in [135, 155] {
        for x in [12, 22, 42, 62] {
            content.push_str(&format!("BT /F 6 Tf {x} {y} Td (10) Tj ET "));
        }
    }
    if change == "literal" {
        content.push_str("BT /F 8 Tf 12 100 Td (Y12 34 56) Tj ET ");
    } else if change.starts_with("label-pair") {
        content.push_str("BT /F 8 Tf 12 100 Td [(Y) -750 (12)] TJ ET BT /F 8 Tf 42 100 Td (34) Tj ET BT /F 8 Tf 62 100 Td (56) Tj ET ");
    } else if change == "numeric-pairs" {
        content.push_str("BT /F 8 Tf 12 100 Td (Y) Tj ET BT /F 8 Tf 31.9 100 Td [(12) -262.5 (34)] TJ ET BT /F 8 Tf 62 100 Td (56) Tj ET ");
    } else {
        let tail = if change == "cell-gap" {
            "[-12.5 (6)]"
        } else {
            "[(6)]"
        };
        content.push_str(&format!(
            "BT /F 8 Tf 12 100 Td [(Y) -750 (12) -1500 (34) -1500 (5)] TJ 0.0003 Tc {tail} TJ ET "
        ));
    }
    for (index, y) in [80, 60].into_iter().take(witnesses).enumerate() {
        let label = if index == 0 { "A" } else { "B" };
        if change != "label-pair-no-labels" {
            let x = if change == "label-pair-shifted-labels" {
                12.8
            } else {
                12.
            };
            content.push_str(&format!("BT /F 8 Tf {x} {y} Td ({label}) Tj ET "));
        }
        let values = if index == 0 {
            ["78", "11", "33"]
        } else {
            ["90", "22", "44"]
        };
        if change == "numeric-pairs" {
            content.push_str(&format!(
                "BT /F 8 Tf 31.9 {y} Td [({}) -262.5 ({})] TJ ET BT /F 8 Tf 62 {y} Td ({}) Tj ET ",
                values[0], values[1], values[2]
            ));
            continue;
        }
        for ((column, x), value) in [22., 42., 62.].into_iter().enumerate().zip(values) {
            let x = if change == "right-edge" && column == 1 {
                x + 0.8
            } else {
                x
            };
            let y = if change == "baseline" && column == 1 {
                y as f32 - 0.3
            } else {
                y as f32
            };
            let value = if change == "prose" && column == 1 {
                "aa"
            } else {
                value
            };
            let draw = format!("BT /F 8 Tf {x} {y} Td ({value}) Tj ET ");
            content.push_str(&draw);
            if change == "overprint" {
                content.push_str(&format!("0.25 g {draw} 0 g "));
            } else if change == "identical-overprint" {
                content.push_str(&draw);
            }
        }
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

/// 公開変換から実際の編集可能なWordセル本文を読む。
fn rows(bytes: &[u8]) -> Vec<Vec<String>> {
    let docx = convert_minimum_pdf_bytes_to_docx_bytes("owned-measured-table-fragments.pdf", bytes)
        .unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    let mut reader = Reader::from_str(&xml);
    let mut result = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut in_text = false;
    loop {
        match reader.read_event().unwrap() {
            Event::Start(t) if t.name().as_ref() == b"w:tr" => row.clear(),
            Event::Start(t) if t.name().as_ref() == b"w:tc" => cell.clear(),
            Event::Start(t) if t.name().as_ref() == b"w:t" => in_text = true,
            Event::End(t) if t.name().as_ref() == b"w:t" => in_text = false,
            Event::Text(t) if in_text => cell.push_str(&t.decode().unwrap()),
            Event::End(t) if t.name().as_ref() == b"w:tc" => row.push(cell.clone()),
            Event::End(t) if t.name().as_ref() == b"w:tr" => result.push(row.clone()),
            Event::Eof => return result,
            _ => (),
        }
    }
}

/// 他の二行が全数値列の右端と基線を裏付けるとき、ラベルと途中で分かれた数値を戻す。
#[test]
fn measured_mixed_row_returns_to_its_four_source_cells() {
    let bytes = source(0, 0, 1, 2, "none");
    let (parsed, proof) = parse_pdf_bytes_for_word_with_spacing(
        "owned-table-fragments.pdf",
        &bytes,
        &ParseOptions::default(),
    )
    .unwrap();
    let owner = parsed
        .text_elements
        .iter()
        .find(|t| t.text.starts_with('Y') && t.text.contains("12"))
        .expect("joined mixed source owner");
    assert_eq!(proof.measured_text_fragments(owner).unwrap().len(), 5);
    let rows = rows(&bytes);
    for expected in [
        ["Y", "12", "34", "56"],
        ["A", "78", "11", "33"],
        ["B", "90", "22", "44"],
    ] {
        assert_eq!(
            rows.iter()
                .filter(|r| r.iter().map(String::as_str).collect::<Vec<_>>() == expected)
                .count(),
            1,
            "{rows:?}"
        );
    }
}

/// 注記で後続数値と分かれた名称と一数値も、別の二名称行と数値右端で照合する。
#[test]
fn measured_label_and_one_number_keep_their_two_columns() {
    let rows = rows(&source(0, 0, 1, 2, "label-pair"));
    assert_eq!(
        rows.iter()
            .filter(|r| r == &&["Y", "12", "34", "56"])
            .count(),
        1,
        "{rows:?}"
    );
}

/// 裏付け側も元の数値対として結合している場合、実測済みの各列を相互に照合する。
#[test]
fn measured_numeric_pairs_can_use_other_measured_rows_as_witnesses() {
    let rows = rows(&source(0, 0, 1, 2, "numeric-pairs"));
    assert_eq!(
        rows.iter()
            .filter(|r| r == &&["Y", "12", "34", "56"])
            .count(),
        1,
        "{rows:?}"
    );
}

/// 数値の右端だけでは名称の所属を断定せず、同じ左端の別名称行も必要とする。
#[test]
fn label_pairs_require_independent_label_anchors() {
    for change in ["label-pair-no-labels", "label-pair-shifted-labels"] {
        let rows = rows(&source(0, 0, 1, 2, change));
        assert!(
            !rows.iter().any(|r| r.first().is_some_and(|s| s == "Y")),
            "{change}: {rows:?}"
        );
    }
}

/// literalの空白や不足する裏付けを、数値を別セルへ分ける根拠にしない。
#[test]
fn literal_and_insufficient_witnesses_do_not_split_mixed_source_text() {
    for (witnesses, change) in [(2, "literal"), (0, "none"), (1, "none")] {
        assert!(
            !rows(&source(0, 0, 1, witnesses, change))
                .iter()
                .any(|r| r == &["Y", "12", "34", "56"])
        );
    }
}

/// 右端・基線・数値構文・重ね刷りが一致しない行を独立した裏付けとして数えない。
#[test]
fn shifted_staggered_prose_and_duplicate_rows_are_not_witnesses() {
    for change in ["right-edge", "baseline", "prose", "overprint", "cell-gap"] {
        assert!(
            !rows(&source(0, 0, 1, 2, change))
                .iter()
                .any(|r| r == &["Y", "12", "34", "56"]),
            "{change}"
        );
    }
}

/// 一つの可視描画に正規化できた同じ色・字形の重ね刷りは、元の行の裏付けを保つ。
#[test]
fn identical_overprint_keeps_the_same_visible_row_witness() {
    let ordinary = rows(&source(0, 0, 1, 2, "none"));
    assert_eq!(rows(&source(0, 0, 1, 2, "identical-overprint")), ordinary);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 原点・倍率を変えても、実際のWordセルと元の数値の対応を保つ。
    #[test]
    fn source_cell_associations_survive_transforms(dx in 0u8..=20,dy in 0u8..=20,scale in 1u8..=2){
        let rows=rows(&source(dx,dy,scale,2,"none"));
        prop_assert_eq!(rows.iter().filter(|r|r==&&["Y","12","34","56"]).count(),1);
    }

    /// 移動・拡大しても、二断片だけの名称対と数値対を原本のセルへ戻す。
    #[test]
    fn two_fragment_cells_survive_transforms(dx in 0u8..=20,dy in 0u8..=20,scale in 1u8..=2,numeric in any::<bool>()) {
        let change=if numeric {"numeric-pairs"}else{"label-pair"};
        let rows=rows(&source(dx,dy,scale,2,change));
        prop_assert_eq!(rows.iter().filter(|r|r==&&["Y","12","34","56"]).count(),1);
    }
}
