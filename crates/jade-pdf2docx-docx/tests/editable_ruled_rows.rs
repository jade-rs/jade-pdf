//! 罫線表の確定した複数行セルを、追記できるWord行として出力する。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::io::{Cursor, Read};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 20ptの見出しと40ptの本文行を持つ表を、指定した原本位置に描く。
fn table(left: i32, width: i32, bottom: i32) -> String {
    let right = left + width;
    let middle = left + width / 2;
    let center = bottom + 40;
    let top = center + 20;
    format!(
        "0.5 w {left} {top} m {right} {top} l S {left} {center} m {right} {center} l S
         {left} {bottom} m {right} {bottom} l S {left} {bottom} m {left} {top} l S
         {middle} {bottom} m {middle} {top} l S {right} {bottom} m {right} {top} l S
         BT /F1 10 Tf {text_left} {header} Td (Head) Tj ET
         BT /F1 10 Tf {text_right} {header} Td (HdrB) Tj ET
         BT /F1 10 Tf {text_left} {alpha} Td (alpha) Tj ET
         BT /F1 10 Tf {text_left} {beta} Td (beta) Tj ET
         BT /F1 10 Tf {text_right} {alpha} Td (other) Tj ET",
        text_left = left + 5,
        text_right = middle + 5,
        header = center + 6,
        alpha = bottom + 26,
        beta = bottom + 12,
    )
}

/// 原本ページの内容と標準fontを使って一ページPDFを組み立てる。
fn source(content: &str, font: &str) -> Vec<u8> {
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(content),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /{font} /Encoding /WinAnsiEncoding >>"),
    ])
}

/// 実際の編集用Word本文から、出力した物理行の高さと段落を確認する。
fn document(pdf: &[u8]) -> String {
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("editable-ruled-rows.pdf", pdf).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 既存段落が収まると確認できた本文行には、原本高を下限として追記を許す。
#[test]
fn a_verified_multiline_body_row_can_grow_when_edited() {
    for (font, height, header_height) in [("Courier", 810, 410), ("Helvetica", 800, 400)] {
        let xml = document(&source(&table(20, 200, 100), font));
        let rows = xml.split("<w:tr>").skip(1).collect::<Vec<_>>();
        assert_eq!(rows.len(), 2);
        assert!(
            rows[0].contains(&format!(
                r#"<w:trHeight w:val="{header_height}" w:hRule="exact""#
            )),
            "{font}: {}",
            rows[0]
        );
        assert!(
            rows[1].contains(&format!(
                r#"<w:trHeight w:val="{height}" w:hRule="atLeast""#
            )),
            "{font}: {}",
            rows[1]
        );
        let alpha = rows[1].find(">alpha</w:t>").unwrap();
        let beta = rows[1].find(">beta</w:t>").unwrap();
        assert!(rows[1][alpha..beta].contains("</w:p>"));
    }
}

/// ページ下端いっぱいの行には高さ制限を維持する。
#[test]
fn a_multiline_row_at_the_page_edge_stays_fixed() {
    let xml = document(&source(&table(20, 200, 0), "Courier"));
    let row = xml.split("<w:tr>").nth(2).unwrap();
    assert!(row.contains(r#"w:hRule="exact""#), "{row}");
}

/// 左右に固定配置する表は、独立したanchorで互いの高さを推測し直さない。
#[test]
fn a_floating_multiline_table_stays_fixed() {
    let content = format!("{} {}", table(20, 110, 100), table(170, 110, 100));
    let xml = document(&source(&content, "Courier"));
    assert_eq!(xml.matches("<w:tblpPr ").count(), 2);
    assert_eq!(xml.matches(r#"w:val="810" w:hRule="exact""#).count(), 2);
    assert!(!xml.contains(r#"w:hRule="atLeast""#));
}
