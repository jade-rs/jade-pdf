//! 90度回転の様式と注記を同じ表示ページの座標に置く。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::io::{Cursor, Read};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 全面の背景、原本の様式画像、回転相殺済みの注記を持つPDFを作る。
fn source(picture_height: u32, caption_bottom: u32) -> Vec<u8> {
    let content = format!(
        "q 600 0 0 840 0 0 cm /Backdrop Do Q\n\
         q 400 0 0 {picture_height} 100 100 cm /Form Do Q\n\
         BT /F 8 Tf 0 -1 1 0 {caption_bottom} 690 Tm (Editable caption) Tj ET"
    );
    let image = |rgb: &str| {
        format!(
            "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length 3 >>\nstream\n{rgb}\nendstream"
        )
    };
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 600 840] /Rotate 270 >>"
            .into(),
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F 5 0 R >> /XObject << /Backdrop 6 0 R /Form 7 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(&content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        image("abc"),
        image("xyz"),
    ])
}

/// 公開変換で作られたWord本文だけをZIPから取り出す。
fn word_document(pdf: &[u8]) -> String {
    let docx = convert_minimum_pdf_bytes_to_docx_bytes("rotated-form.pdf", pdf).unwrap();
    let mut package = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
    let mut xml = String::new();
    package
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 原本上から負になる回転前の位置を保存し、注記を編集可能な文字として一回だけ置く。
#[test]
fn editable_caption_and_rotated_picture_share_the_source_page() {
    let xml = word_document(&source(650, 70));
    assert_eq!(xml.matches("Editable caption").count(), 1);
    assert!(!xml.contains("<wp:inline "));
    let picture = xml.split(r#"relativeHeight="190518""#).nth(1).unwrap();
    assert!(picture.contains("<wp:posOffset>-317500</wp:posOffset>"));
    let box_contents = xml.split("<w:txbxContent>").nth(1).unwrap();
    assert!(
        box_contents
            .split("</w:txbxContent>")
            .next()
            .unwrap()
            .contains("Editable caption")
    );
}

/// 片側だけの図や本文が重なる原本では、既存の本文段組みと画像の組み方を保つ。
#[test]
fn single_column_and_overprinted_images_keep_the_existing_flow() {
    for (height, caption) in [(250, 70), (650, 300)] {
        let xml = word_document(&source(height, caption));
        assert_eq!(xml.matches("Editable caption").count(), 1);
        assert!(!xml.contains(r#"relativeHeight="190518""#));
        assert!(!xml.contains("<w:txbxContent>"));
    }
}
