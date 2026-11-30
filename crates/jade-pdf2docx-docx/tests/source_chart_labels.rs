//! 原本でグリッドが並走するときだけ、目盛りを編集可能なページ固定段落にする。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::fmt::Write as _;
use std::io::{Cursor, Read};

#[path = "support/pdf_builders.rs"]
mod pdf_builders;

/// 目盛りの間に通常段落があるPDFを、同じ文字内容で作る。
fn source(offset: i32) -> String {
    let mut content = "0.5 w BT /F1 14 Tf 52 750 Td (Measurements) Tj ET\n".to_owned();
    for group in 0..3 {
        let top = 711 - 126 * group;
        writeln!(content, "BT /F1 10 Tf 52 {top} Td (Group {group}) Tj ET").unwrap();
        writeln!(content, "BT /F1 10 Tf 319 {top} Td (First panel) Tj ET").unwrap();
        writeln!(content, "BT /F1 10 Tf 468 {top} Td (Second panel) Tj ET").unwrap();
        for tick in 0..8 {
            let y = top - 9 - 12 * tick;
            let rule = y - offset;
            writeln!(content, "311 {y} m 412 {y} l S 455 {rule} m 550 {rule} l S").unwrap();
            writeln!(
                content,
                "BT /F1 7 Tf 416 {} Td ({}) Tj ET",
                y - 2,
                81100 + group * 10 + tick
            )
            .unwrap();
            writeln!(
                content,
                "BT /F1 7 Tf 557 {} Td ({}) Tj ET",
                y - 4,
                92100 + group * 10 + tick
            )
            .unwrap();
        }
        for line in 0..6 {
            let y = top - 17 - 13 * line;
            writeln!(
                content,
                "BT /F1 10 Tf 52 {y} Td (Check {group}.{line} reading) Tj ET"
            )
            .unwrap();
            writeln!(
                content,
                "BT /F1 10 Tf 170 {y} Td (Recorded sample {group}.{line}) Tj ET"
            )
            .unwrap();
        }
    }
    content.push_str("BT /F1 10 Tf 52 180 Td (Source flow continues) Tj ET\n");
    pdf_builders::pdf_with_page(&content, true, 612, 792)
}

/// 実際のbyte変換で梱包した本文XMLを開く。
fn document(source: &str) -> String {
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("charts.pdf", source.as_bytes()).unwrap();
    let mut package = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    package
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 両方の目盛りを原本基線の高さで置き、前後の通常本文を固定段落へ移さない。
#[test]
fn paired_grid_labels_use_page_coordinates() {
    let xml = document(&source(2));
    for group in 0..3 {
        for tick in 0..8 {
            for start in [81100, 92100] {
                let label = format!(">{}</w:t>", start + group * 10 + tick);
                let paragraph = xml.split("</w:p>").find(|p| p.contains(&label)).unwrap();
                assert!(paragraph.contains("<w:framePr"), "{paragraph}");
            }
        }
    }
    for (text, x, y) in [("81100", 8320, 1728), ("92100", 11140, 1768)] {
        let label = format!(">{text}</w:t>");
        let paragraph = xml.split("</w:p>").find(|p| p.contains(&label)).unwrap();
        for attribute in [
            "w:hAnchor=\"page\"".to_owned(),
            "w:vAnchor=\"page\"".to_owned(),
            format!("w:x=\"{x}\""),
            format!("w:y=\"{y}\""),
        ] {
            assert!(paragraph.contains(&attribute), "{paragraph}");
        }
    }
    for text in ["Measurements", "Source flow continues"] {
        let paragraph = xml.split("</w:p>").find(|p| p.contains(text)).unwrap();
        assert!(!paragraph.contains("<w:framePr"));
    }
}

/// 高さが対応しない二組の水平線には、同じ値があっても通常段落を使う。
#[test]
fn unrelated_rule_sets_do_not_anchor_text() {
    let xml = document(&source(6));
    assert!(!xml.contains("<w:framePr"));
    for text in ["81100", "92100", "Source flow continues"] {
        assert!(xml.contains(text));
    }
}
