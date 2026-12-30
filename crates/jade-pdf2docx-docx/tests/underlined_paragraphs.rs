//! 続く行に引いた下線を、行を上下から挟む帯の罫線と取り違えずに、すべての行の下線として出すことを確認する。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::io::{Cursor, Read};
#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod page_attribute_pdf;

/// 各行に同じ幅の下線を引いた 3 行の段落。`pitch` は行送り（pt）。
fn source(pitch: i32) -> Vec<u8> {
    let content = ["first", "again", "third"]
        .iter()
        .zip(0..)
        .map(|(word, index)| {
            let y = 700 - index * pitch;
            format!(
                "BT /F1 12 Tf 60 {y} Td (The quick brown fox jumps {word}) Tj ET .6 w 60 {0} m 283.2 {0} l S\n",
                y - 2
            )
        })
        .collect::<String>();
    page_attribute_pdf::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
            .into(),
        page_attribute_pdf::stream(&content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".into(),
    ])
}

/// 行送りが 1.2 倍から 2.5 倍まで、どの行にも下線が付き、段落の罫線は付かない。
#[test]
fn every_line_of_an_underlined_paragraph_is_underlined() {
    for pitch in [14, 18, 24, 30] {
        let bytes =
            convert_minimum_pdf_bytes_to_docx_bytes("underlined.pdf", &source(pitch)).unwrap();
        let mut xml = String::new();
        zip::ZipArchive::new(Cursor::new(bytes))
            .unwrap()
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert_eq!(
            xml.matches("<w:u w:val=\"single\"").count(),
            3,
            "{pitch}: {xml}"
        );
        assert!(!xml.contains("<w:pBdr>"), "{pitch}: {xml}");
    }
}
