//! 明確な列を持つ長い一覧だけを、罫線のない編集可能なWord表にする。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::fmt::Write;
use std::io::{Cursor, Read};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 同じ高さに整列する30行の文字を、罫線を使わず配置する。
fn document_xml(columns: &[(i32, &str)]) -> String {
    let mut content = String::new();
    for row in 0..30 {
        let y = 735 - row * 16;
        let suffix = char::from(b'A' + (row % 26) as u8);
        let group = char::from(b'A' + (row / 26) as u8);
        for &(x, text) in columns {
            writeln!(
                content,
                "BT /F1 10 Tf 1 0 0 1 {x} {y} Tm ({text} {group}{suffix}) Tj ET"
            )
            .unwrap();
        }
    }
    let pdf = fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(&content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".into(),
    ]);
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("owned-list.pdf", &pdf).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 短い文字列が反復する一覧の各行、列、原本文字を保つ。
#[test]
fn thirty_rows_of_short_labels_keep_four_editable_columns() {
    let xml = document_xml(&[(30, "Code"), (155, "Name"), (280, "Maker"), (405, "City")]);
    assert_eq!(xml.matches("<w:tbl>").count(), 1);
    let table = xml
        .split_once("<w:tbl>")
        .unwrap()
        .1
        .split_once("</w:tbl>")
        .unwrap()
        .0;
    assert!(!table.contains("w:val=\"single\""));
    assert_eq!(
        table
            .matches("<w:trHeight w:val=\"320\" w:hRule=\"exact\"")
            .count(),
        29
    );
    let rows = table.split("<w:tr>").skip(1).collect::<Vec<_>>();
    assert_eq!(rows.len(), 30);
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row.matches("<w:tc>").count(), 4);
        let suffix = char::from(b'A' + (index % 26) as u8);
        let group = char::from(b'A' + (index / 26) as u8);
        for label in ["Code", "Name", "Maker", "City"] {
            assert!(row.contains(&format!("{label} {group}{suffix}")));
        }
    }
}

/// 同じ高さの長い本文行が3段に並ぶ場合は表へ昇格しない。
#[test]
fn aligned_prose_columns_stay_editable_as_prose() {
    let xml = document_xml(&[
        (30, "This is some source prose"),
        (225, "This line has several words"),
        (420, "This is a separate column"),
    ]);
    assert!(!xml.contains("<w:tbl>"));
    for line in [
        "This is some source prose",
        "This line has several words",
        "This is a separate column",
    ] {
        assert!(xml.contains(line));
    }
}
