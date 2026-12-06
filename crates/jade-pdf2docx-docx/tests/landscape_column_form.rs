//! 片側の欄を占める様式図を置きながら、左右の注記の段落を用紙内に保つ。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::{
    fmt::Write,
    io::{Cursor, Read},
};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 図と同じ欄で、長い注記が図の片側にあるか両側にあるかを切り替える。
fn source(prose_above: bool, prose_below: bool, divider: bool) -> Vec<u8> {
    let mut content = String::from(
        "q 595 0 0 842 0 0 cm /Background Do Q\n\
         q 235 0 0 344 181 423 cm /Form Do Q\n\
         q 0 -1 1 0 0 842 cm\n",
    );
    if divider {
        content.push_str("0.36 w 425 46 m 425 549 l S\n");
    }
    for (x, y, label) in [
        (430, 500, Some("Right column original note")),
        (430, 488, Some("Right column following note")),
        (
            83,
            506,
            prose_above.then_some("Left column heading and note"),
        ),
        (83, 494, prose_above.then_some("Left column following note")),
        (83, 160, prose_below.then_some("Left column continued note")),
        (83, 148, prose_below.then_some("Left column closing note")),
    ] {
        if let Some(label) = label {
            writeln!(
                content,
                "BT /F 12 Tf 1 0 0 1 {x} {y} Tm ({label} with an editable paragraph) Tj ET"
            )
            .unwrap();
        }
    }
    content.push('Q');
    let image = |rgb| {
        format!(
            "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length 3 >>\nstream\n{rgb}\nendstream"
        )
    };
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] /Rotate 270 >>".into(),
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F 5 0 R >> /XObject << /Background 6 0 R /Form 7 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(&content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        image("zzz"),
        image("abc"),
    ])
}

/// bytes変換のDOCXから本文部品を取り出す。
fn document_xml(above: bool, below: bool, divider: bool) -> String {
    let docx =
        convert_minimum_pdf_bytes_to_docx_bytes("two-columns.pdf", &source(above, below, divider))
            .unwrap();
    let mut package = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
    let mut xml = String::new();
    package
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 図の上下どちらに本文があるときも、両欄の原本の段落と画像アンカーを保つ。
#[test]
fn forms_above_or_below_notes_keep_both_columns_editable() {
    for (above, below) in [(true, false), (false, true)] {
        let xml = document_xml(above, below, true);
        assert!(xml.contains(r#"relativeHeight="190518""#));
        assert!(!xml.contains("<wp:inline "));
        assert_eq!(xml.matches("<w:framePr ").count(), 4);
        assert_eq!(xml.matches("editable paragraph").count(), 4);
    }
}

/// 欄の途中にある図又は境界のない段組は、従来の本文配置で編集できる。
#[test]
fn prose_on_both_ends_or_no_divider_keeps_the_previous_flow() {
    for (above, below, divider) in [(true, true, true), (true, false, false)] {
        let xml = document_xml(above, below, divider);
        assert!(!xml.contains(r#"relativeHeight="190518""#));
        assert!(!xml.contains("<w:framePr "));
    }
}
