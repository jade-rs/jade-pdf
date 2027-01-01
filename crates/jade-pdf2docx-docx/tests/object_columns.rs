//! 表を段の中に置いた段組みを、段ごとに読む順で組むことを確認する。
#![cfg(not(target_arch = "wasm32"))]
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::io::{Cursor, Read};

/// 左右の段に10行ずつ、その間に罫線の表を置いたページを作る。
fn content(right: f32, table: bool) -> String {
    let mut content = String::from("0.5 w\n");
    for (name, x, gap_after) in [("Left", 50.0, 6), ("Right", right, 3)] {
        for line in 0..14 {
            let shift = if table && line >= gap_after {
                60.0
            } else {
                0.0
            };
            let y = 760.0 - 14.0 * line as f32 - shift;
            content.push_str(&format!(
                "BT /F1 10 Tf {x} {y} Td ({name}{line:02} has a sentence that fills the column) Tj ET\n"
            ));
        }
        if table {
            let top = 760.0 - 14.0 * gap_after as f32 + 4.0;
            for row in 0..3 {
                let y = top - 18.0 * row as f32;
                content.push_str(&format!("{x} {y} m {} {y} l S\n", x + 150.0));
            }
            for column in 0..3 {
                let x = x + 75.0 * column as f32;
                content.push_str(&format!("{x} {top} m {x} {} l S\n", top - 36.0));
            }
            for (row, column) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                content.push_str(&format!(
                    "BT /F1 10 Tf {} {} Td ({name}Cell{row}{column}) Tj ET\n",
                    x + 6.0 + 75.0 * column as f32,
                    top - 13.0 - 18.0 * row as f32
                ));
            }
        }
    }
    content
}

/// ページ内容を変換し、本文の文字を出力順に返す。
fn text(content: &str) -> String {
    let pdf = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n",
        content.len()
    );
    let docx = convert_minimum_pdf_bytes_to_docx_bytes("columns.pdf", pdf.as_bytes()).unwrap();
    let mut xml = String::new();
    zip::ZipArchive::new(Cursor::new(docx))
        .unwrap()
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml.split("<w:t xml:space=\"preserve\">")
        .skip(1)
        .map(|run| run.split("</w:t>").next().unwrap())
        .collect()
}

/// 左の段の行と表をすべて読み終えてから、右の段を読む。
#[test]
fn columns_holding_tables_are_read_one_after_another() {
    let text = text(&content(310.0, true));
    let at = |word: &str| text.find(word).unwrap_or_else(|| panic!("{word}: {text}"));
    for line in 1..14 {
        for side in ["Left", "Right"] {
            assert!(at(&format!("{side}{:02}", line - 1)) < at(&format!("{side}{line:02}")));
        }
    }
    assert!(at("Left05") < at("LeftCell00") && at("LeftCell11") < at("Left06"));
    assert!(at("Left13") < at("Right00"));
    assert!(at("Right02") < at("RightCell00") && at("RightCell11") < at("Right03"));
}
