//! 用紙端まで続く罫線と、実際に表が始まる高さを区別する。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::{
    fmt::Write,
    io::{Cursor, Read},
};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 左右の数値表のうち、右側の縦罫線だけを表示用紙の外まで続ける。
fn source(in_removed_strip: bool) -> Vec<u8> {
    let mut content =
        String::from("q 595 0 0 842 0 0 cm /Background Do Q\nq 0 -1 1 0 0 842 cm 0.36 w\n");
    for (left, bottom, top) in [(100, 44, 548), (470, 170, 630)] {
        let right = left + 300;
        for x in (left..=right).step_by(50) {
            writeln!(content, "{x} {bottom} m {x} {top} l S").unwrap();
        }
        if top == 548 {
            writeln!(content, "{left} 548 m {right} 548 l S").unwrap();
        } else {
            content.push_str("440 170 m 440 630 l S\n440 170 m 770 170 l S\n");
        }
        for y in (bottom..=530).step_by(18) {
            writeln!(content, "{left} {y} m {right} {y} l S").unwrap();
            for (column, x) in (left + 7..right).step_by(50).enumerate() {
                writeln!(
                    content,
                    "BT /F 8 Tf 1 0 0 1 {x} {} Tm ({}.25) Tj ET",
                    y + 6,
                    column + 1
                )
                .unwrap();
            }
        }
    }
    content.push_str("425 44 m 425 548 l S\nBT /F 8 Tf 1 0 0 1 450 150 Tm (Editable note) Tj ET\n");
    if in_removed_strip {
        content.push_str("BT /F 8 Tf 1 0 0 1 480 570 Tm (999) Tj ET\n");
    }
    content.push('Q');
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] /Rotate 270 >>".into(),
        "<< /Type /Page /Parent 2 0 R /CropBox [0 0 595 842] /Resources << /Font << /F 5 0 R >> /XObject << /Background 6 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(&content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length 3 >>\nstream\nzzz\nendstream".into(),
    ])
}

/// 公開PDF bytes変換で作成したWord本文XMLを読む。
fn word_xml(in_removed_strip: bool) -> String {
    let docx = convert_minimum_pdf_bytes_to_docx_bytes(
        "clipped-parallel-grids.pdf",
        &source(in_removed_strip),
    )
    .unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 二つのネイティブ表を同じ上端で固定し、右表の先頭行を実罫線の高さに戻す。
#[test]
fn clipped_empty_strip_defers_to_the_neighboring_grid_top() {
    let xml = word_xml(false);
    assert_eq!(xml.matches("<w:tblpPr ").count(), 2);
    let right = xml.split(r#"w:tblpX="8800""#).nth(1).unwrap();
    assert!(
        right
            .split("</w:trPr>")
            .next()
            .unwrap()
            .contains(r#"w:val="360""#)
    );
    assert_eq!(xml.matches("Editable note").count(), 1);
}

/// 切り直す範囲に原本文字があれば、先頭行を縮めずすべての文字を保つ。
#[test]
fn first_row_text_above_the_divider_top_preserves_existing_flow() {
    let xml = word_xml(true);
    assert!(!xml.contains("<w:tblpPr "));
    assert!(xml.contains(">999</w:t>"));
}
