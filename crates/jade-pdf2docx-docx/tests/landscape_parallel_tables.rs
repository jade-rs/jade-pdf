//! 横長の対照表のセルにある図と、表の下の本文を同じページへ配置する。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::{
    fmt::Write,
    io::{Cursor, Read},
};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 原本の表示座標で左右の表を描き、右の末行の図と欄間の罫線の有無を切り替える。
fn source(paired: bool, divided: bool) -> Vec<u8> {
    let mut content =
        String::from("q 595 0 0 842 0 0 cm /Background Do Q\nq 0 -1 1 0 0 842 cm 0.36 w\n");
    for left in [83, 439] {
        let right = left + 328;
        for x in [left, left + 120, left + 160, left + 272, right] {
            writeln!(content, "{x} 115 m {x} 549 l S").unwrap();
        }
        for y in [115, 132, 270, 410, 549] {
            writeln!(content, "{left} {y} m {right} {y} l S").unwrap();
        }
        for (row, y) in [133, 270, 410].into_iter().enumerate() {
            writeln!(
                content,
                "BT /F 8 Tf 1 0 0 1 {} {} Tm (Permit holder) Tj ET",
                left + 180,
                y + 120,
            )
            .unwrap();
            if paired || left == 83 || row != 2 {
                writeln!(
                    content,
                    "q 98 0 0 98 {} {} cm /Symbol Do Q",
                    left + 11,
                    y + 11
                )
                .unwrap();
            }
        }
        writeln!(
            content,
            "BT /F 8 Tf 1 0 0 1 {} 120 Tm (Continues) Tj ET",
            left + 10
        )
        .unwrap();
    }
    if divided {
        content.push_str("425 116 m 425 550 l S\n");
    }
    content.push_str("BT /F 8 Tf 1 0 0 1 83 100 Tm (Editable note) Tj ET\nQ");
    let image = |rgb| {
        format!(
            "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length 3 >>\nstream\n{rgb}\nendstream"
        )
    };
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] /Rotate 270 >>".into(),
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F 5 0 R >> /XObject << /Background 6 0 R /Symbol 7 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(&content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        image("zzz"),
        image("abc"),
    ])
}

/// bytes変換で梱包したWord本文を開く。
fn word_xml(paired: bool, divided: bool) -> String {
    let docx =
        convert_minimum_pdf_bytes_to_docx_bytes("parallel-tables.pdf", &source(paired, divided))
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

/// 対応する六枚の図を背景と同じ段落へ置き、二表と注記に原本用紙の位置を付ける。
#[test]
fn paired_illustrations_use_one_anchor_paragraph_and_two_editable_tables() {
    let xml = word_xml(true, true);
    assert_eq!(xml.matches("<w:tblpPr ").count(), 2);
    let first = xml.split("</w:p>").next().unwrap();
    assert_eq!(first.matches("<wp:anchor ").count(), 7);
    assert!(xml.contains("w:tblpX=\"1660\""));
    assert!(xml.contains("w:tblpX=\"8780\""));
    assert_eq!(xml.matches("<w:framePr ").count(), 1);
    assert_eq!(xml.matches("Editable note").count(), 1);
}

/// 欄の境界又は対応する図が確認できなければ従来の表の段落フローを使う。
#[test]
fn missing_pair_or_column_rule_keeps_existing_flow() {
    for (paired, divided) in [(false, true), (true, false)] {
        let xml = word_xml(paired, divided);
        assert!(!xml.contains("<w:tblpPr "));
        assert_eq!(xml.matches("Editable note").count(), 1);
    }
}
