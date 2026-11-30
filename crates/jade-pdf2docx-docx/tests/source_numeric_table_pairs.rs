//! 通常IRの結合を保ち、原本列と複数の数値行で確認したTJ断片だけをWordセルへ戻す。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use jade_pdf2docx_parser::parse_pdf_bytes;
use proptest::prelude::*;
use quick_xml::{Reader, events::Event};
use std::io::{Cursor, Read};
#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 左右の外枠がない十三列で、最初の二列の先頭二数値だけを一TJへまとめる。
fn source(dx: u8, dy: u8, scale: u8, witnesses: usize, literal: bool) -> Vec<u8> {
    source_with_witness_change(dx, dy, scale, witnesses, literal, "none")
}

/// 列の右端・基線・数値構文・一意性のどれかだけが異なる対照も正式なPDFへ組み立てる。
fn source_with_witness_change(
    dx: u8,
    dy: u8,
    scale: u8,
    witnesses: usize,
    literal: bool,
    change: &str,
) -> Vec<u8> {
    let mut content = format!("q {scale} 0 0 {scale} {dx} {dy} cm 0.5 w ");
    for y in [20, 130, 170] {
        content.push_str(&format!("10 {y} m 270 {y} l S "));
    }
    content.push_str("30 150 m 270 150 l S ");
    for x in (30..270).step_by(20) {
        let (bottom, top) = if [30, 90].contains(&x) {
            (20, 170)
        } else {
            (130, 150)
        };
        content.push_str(&format!("{x} {bottom} m {x} {top} l S "));
    }
    for y in [135, 155] {
        for x in (14..270).step_by(20) {
            content.push_str(&format!("BT /F 6 Tf {x} {y} Td (10) Tj ET "));
        }
    }
    let array = if literal {
        "[(12 34)]"
    } else {
        "[(12) -800 (34)]"
    };
    content.push_str(&format!("BT /F 8 Tf 20 100 Td {array} TJ ET "));
    if change == "wide-units" {
        content.push_str("BT /F 6 Tf 34 120 Td (Population) Tj ET BT /F 6 Tf 34 112 Td (Thousands) Tj ET BT /F 8 Tf 14 40 Td (All) Tj ET ");
    }
    for (i, y) in [80, 60].into_iter().take(witnesses).enumerate() {
        let (left, right) = if i == 0 { (56, 78) } else { (90, 11) };
        let right_x = if change == "right-edge" { 36.4 } else { 34.4 };
        let right_y = if change == "baseline" { y - 3 } else { y };
        let right = if change == "prose" {
            "aa".to_string()
        } else {
            right.to_string()
        };
        let draw = format!(
            "BT /F 8 Tf 20 {y} Td ({left}) Tj ET BT /F 8 Tf {right_x} {right_y} Td ({right}) Tj ET "
        );
        content.push_str(&draw);
        if change == "overprint" {
            content.push_str(&draw);
        }
    }
    for y in [100, 80, 60] {
        for x in (54..270).step_by(20) {
            content.push_str(&format!("BT /F 8 Tf {x} {y} Td (22) Tj ET "));
        }
    }
    content.push('Q');
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>",
            300 * u16::from(scale) + u16::from(dx),
            200 * u16::from(scale) + u16::from(dy)
        ),
        fixture::stream(&content),
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths [{}] >>",
            vec!["500"; 95].join(" ")
        ),
    ])
}

/// 実際のDOCXにある編集可能なセルの本文を行順で読み、描画前の文字列だけで判定しない。
fn rows(bytes: &[u8]) -> Vec<Vec<String>> {
    let xml = document_xml(bytes);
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

/// 編集可能なセルと描画辺の検査へ、同じ公開変換の実際のXMLを渡す。
fn document_xml(bytes: &[u8]) -> String {
    let docx =
        convert_minimum_pdf_bytes_to_docx_bytes("owned-numeric-table-pair.pdf", bytes).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 行高と、各セルの横結合・上辺・下辺。余白要素を罫線とは読まない。
type Geometry = Vec<(u32, Vec<(usize, bool, bool)>)>;

/// 実際のWord行から、元の総高を変えず内側の横辺を加えないことを調べる。
fn geometry(bytes: &[u8]) -> Geometry {
    let xml = document_xml(bytes);
    let mut reader = Reader::from_str(&xml);
    let mut result = Vec::new();
    let mut row = (0, Vec::new());
    let mut cell = (1, false, false);
    let mut in_borders = false;
    loop {
        match reader.read_event().unwrap() {
            Event::Start(t) if t.name().as_ref() == b"w:tr" => row = (0, Vec::new()),
            Event::Start(t) if t.name().as_ref() == b"w:tc" => {
                cell = (1, false, false);
                in_borders = false;
            }
            Event::Start(t) if t.name().as_ref() == b"w:tcBorders" => in_borders = true,
            Event::End(t) if t.name().as_ref() == b"w:tcBorders" => in_borders = false,
            Event::Empty(t) => {
                if let Some(v) = t
                    .attributes()
                    .map(Result::unwrap)
                    .find(|a| a.key.as_ref() == b"w:val")
                {
                    let v = std::str::from_utf8(&v.value).unwrap();
                    match t.name().as_ref() {
                        b"w:trHeight" => row.0 = v.parse().unwrap(),
                        b"w:gridSpan" => cell.0 = v.parse().unwrap(),
                        b"w:top" if in_borders => cell.1 = v != "nil",
                        b"w:bottom" if in_borders => cell.2 = v != "nil",
                        _ => (),
                    }
                }
            }
            Event::End(t) if t.name().as_ref() == b"w:tc" => row.1.push(cell),
            Event::End(t) if t.name().as_ref() == b"w:tr" => result.push(row.clone()),
            Event::Eof => return result,
            _ => (),
        }
    }
}

/// 同じ実測位置に二行の裏付けがあれば、先頭数値対もそれぞれの列へ戻す。
#[test]
fn measured_pair_belongs_to_two_verified_source_columns() {
    let bytes = source(0, 0, 1, 2, false);
    let parsed = parse_pdf_bytes("owned-ordinary-numeric-table.pdf", &bytes).unwrap();
    assert!(parsed.text_elements.iter().any(|t| t.text == "12 34"));
    let rows = rows(&bytes);
    let mut expected = vec!["12".to_string(), "34".to_string()];
    expected.extend(vec!["22".to_string(); 11]);
    assert_eq!(
        rows.iter().filter(|r| **r == expected).count(),
        1,
        "{rows:?}"
    );
}

/// 文字列内の空白や一行だけの近似では、別セルへの分割を証明しない。
#[test]
fn literal_space_and_insufficient_witnesses_do_not_split_a_pair() {
    for (witnesses, literal) in [(0, false), (1, false), (2, true)] {
        let rows = rows(&source(0, 0, 1, witnesses, literal));
        assert!(
            !rows
                .iter()
                .any(|r| r.len() == 13 && r[0] == "12" && r[1] == "34")
        );
        assert!(
            rows.iter().flatten().any(|s| s.contains("12 34")),
            "{rows:?}"
        );
    }
}

/// 二列が同じ帯の同じ数値配置を一意に裏付けない場合、元の結合本文を保持する。
#[test]
fn shifted_staggered_prose_and_overprinted_witnesses_do_not_prove_columns() {
    for change in ["right-edge", "baseline", "prose", "overprint"] {
        let rows = rows(&source_with_witness_change(0, 0, 1, 2, false, change));
        assert!(
            !rows
                .iter()
                .any(|r| r.len() == 13 && r[0] == "12" && r[1] == "34"),
            "{change}: {rows:?}"
        );
        assert!(
            rows.iter().flatten().any(|s| s.contains("12 34")),
            "{change}: {rows:?}"
        );
    }
}

/// 数値列をまたぐ小さい単位二行があっても、下の数値の原本行を揃えたまま編集可能にする。
#[test]
fn wide_unit_headings_do_not_displace_numeric_body_rows() {
    let rows = rows(&source_with_witness_change(0, 0, 1, 2, false, "wide-units"));
    let mut expected = vec!["12".to_string(), "34".to_string()];
    expected.extend(vec!["22".to_string(); 11]);
    assert_eq!(
        rows.iter().filter(|r| **r == expected).count(),
        1,
        "{rows:?}"
    );
    assert!(
        rows.iter().any(|r| r.iter().any(|s| s == "Population")),
        "{rows:?}"
    );
    assert!(
        rows.iter().any(|r| r.iter().any(|s| s == "Thousands")),
        "{rows:?}"
    );
}

/// 名称しかない原本行も独立した十三セルに保ち、前後の数値へずらして対応付けない。
#[test]
fn a_label_only_source_row_keeps_twelve_empty_numeric_cells() {
    let rows = rows(&source_with_witness_change(0, 0, 1, 2, false, "wide-units"));
    assert_eq!(
        rows.iter()
            .filter(|r| r.len() == 13 && r[0] == "All" && r[1..].iter().all(String::is_empty))
            .count(),
        1,
        "{rows:?}"
    );
}

/// 単位見出しを三列へ結合しても総高を増やさず、本文の論理行に架空の横辺を加えない。
#[test]
fn wide_unit_spans_preserve_total_height_and_absent_body_rules() {
    let before = geometry(&source(0, 0, 1, 2, false));
    let after = geometry(&source_with_witness_change(0, 0, 1, 2, false, "wide-units"));
    assert_eq!(
        before.iter().map(|r| r.0).sum::<u32>(),
        after.iter().map(|r| r.0).sum::<u32>()
    );
    assert_eq!(after.len(), 8);
    for row in &after[2..4] {
        assert!(row.1.iter().any(|c| c.0 == 3));
    }
    assert!(after[3..7].iter().flat_map(|r| &r.1).all(|c| !c.1 && !c.2));
    assert!(after[7].1.iter().all(|c| c.2));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 移動・一様拡大でも、文字列から座標を推定せず同じ列と論理行へ所有を戻す。
    #[test]
    fn numeric_pair_column_ownership_follows_source_transform(dx in 0u8..25,dy in 0u8..25,scale in 1u8..3) {
        let rows = rows(&source(dx,dy,scale,2,false));
        prop_assert_eq!(rows.iter().filter(|r| r.len()==13 && r[0]=="12" && r[1]=="34" && r[2..].iter().all(|s| s=="22")).count(),1);
    }

    /// 幅広見出し・三行の数値・名称だけの行を、移動と拡大でも同じ所有に保つ。
    #[test]
    fn wide_headings_and_ragged_rows_follow_source_transform(dx in 0u8..25,dy in 0u8..25,scale in 1u8..3) {
        let rows=rows(&source_with_witness_change(dx,dy,scale,2,false,"wide-units"));
        prop_assert_eq!(rows.iter().filter(|r| r.len()==13 && r[0]=="12" && r[1]=="34" && r[2..].iter().all(|s| s=="22")).count(),1);
        prop_assert_eq!(rows.iter().filter(|r| r.len()==13 && r[0]=="All" && r[1..].iter().all(String::is_empty)).count(),1);
    }
}
