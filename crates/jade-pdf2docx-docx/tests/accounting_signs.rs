//! 罫線のない原本の会計符号を、金額と同じ編集可能なWordセルに残す。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::io::{Cursor, Read};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 原本での符号の描き方。
#[derive(Clone, Copy, PartialEq, Eq)]
enum SignMode {
    /// 符号を付けない。
    None,
    /// 金額と別の文字列として描く。
    Detached,
    /// 金額と同じ文字列として描く。
    Attached,
}

/// 同じ金額列に正・負の額を描き、必要なら符号専用の見出しも置く。
fn source(right_aligned: bool, sign_header: bool, signs: SignMode) -> Vec<u8> {
    let mut content = String::new();
    if sign_header {
        content.push_str("BT /F1 10 Tf 20 181 Td (Item) Tj ET BT /F1 10 Tf 120 181 Td (Flag) Tj ET BT /F1 10 Tf 180 181 Td (Amount) Tj ET ");
    }
    for (y, label, sign, amount) in [
        (160, "Deposits", "-", "2,900,000"),
        (146, "Refunds", "", "2,900,000"),
        (132, "Securities", "-", "2,000,000"),
        (118, "Interest", "", "21,527"),
    ] {
        let attached_amount;
        let amount = if signs == SignMode::Attached && !sign.is_empty() {
            attached_amount = format!("{sign}{amount}");
            attached_amount.as_str()
        } else {
            amount
        };
        let x = if right_aligned {
            234 - 6 * amount.len()
        } else {
            180
        };
        content.push_str(&format!("BT /F1 10 Tf 20 {y} Td ({label}) Tj ET "));
        if signs == SignMode::Detached && !sign.is_empty() {
            content.push_str(&format!("BT /F1 10 Tf 120 {y} Td ({sign}) Tj ET "));
        }
        content.push_str(&format!("BT /F1 10 Tf {x} {y} Td ({amount}) Tj ET "));
    }
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(&content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".into(),
    ])
}

/// 公開変換で書かれた編集用の本文XMLを取り出す。
fn document(pdf: &[u8]) -> String {
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("owned-accounting.pdf", pdf).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut doc = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut doc)
        .unwrap();
    doc
}

/// 符号・金額を同じセルに残し、左右いずれの金額揃えでも元の組を保持する。
#[test]
fn detached_minus_signs_stay_in_the_editable_amount_cell() {
    for right in [false, true] {
        let doc = document(&source(right, false, SignMode::Detached));
        assert_eq!(doc.matches("<w:tbl>").count(), 1);
        assert_eq!(doc.matches("<w:tr>").count(), 4);
        for (i, row) in doc.split("<w:tr>").skip(1).enumerate() {
            let cells: Vec<_> = row
                .split("</w:tr>")
                .next()
                .unwrap()
                .split("<w:tc>")
                .skip(1)
                .collect();
            assert_eq!(cells.len(), 2);
            assert_eq!(cells[1].contains(">-</w:t>"), i % 2 == 0);
            assert!(cells[1].contains(if i == 2 {
                "2,000,000"
            } else if i == 3 {
                "21,527"
            } else {
                "2,900,000"
            }));
            if i % 2 == 0 {
                assert!(
                    cells[1].contains("<w:tab />"),
                    "the source sign-to-amount gap uses a tab"
                );
                assert!(cells[1].contains(r#"w:pos="1200""#));
            }
            if i == 3 {
                let indent = if right { 1560 } else { 1200 };
                assert!(cells[1].contains(&format!(r#"w:left="{indent}""#)));
            }
        }
    }
}

/// 符号の位置に見出しがある原本は、独立した列として扱う。
#[test]
fn an_explicit_flag_column_is_not_reinterpreted_as_an_amount_sign() {
    let doc = document(&source(false, true, SignMode::Detached));
    assert_eq!(doc.matches("<w:tbl>").count(), 1);
    let header = doc
        .split("<w:tr>")
        .nth(1)
        .unwrap()
        .split("</w:tr>")
        .next()
        .unwrap();
    assert_eq!(header.matches("<w:tc>").count(), 3);
    assert!(header.contains(">Flag</w:t>"));
}

/// 符号列がない金額表でも、字面の列原点と揃え方をWordに残す。
#[test]
fn amounts_without_detached_signs_keep_the_authored_column_anchor() {
    for (right, signs) in [
        (false, SignMode::None),
        (true, SignMode::None),
        (false, SignMode::Attached),
        (true, SignMode::Attached),
    ] {
        let doc = document(&source(right, false, signs));
        assert_eq!(doc.matches("<w:tbl>").count(), 1);
        assert_eq!(doc.matches("<w:tr>").count(), 4);
        assert_eq!(
            doc.matches(">-2,900,000</w:t>").count(),
            usize::from(signs == SignMode::Attached)
        );
        assert!(!doc.contains(r#"<w:top w:val="single""#));
        let widths = doc
            .split(r#"<w:gridCol w:w=""#)
            .skip(1)
            .map(|width| width.split('"').next().unwrap().parse::<usize>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(widths.len(), 2);
        for row in doc.split("<w:tr>").skip(1) {
            let amount = row
                .split("</w:tr>")
                .next()
                .unwrap()
                .split("<w:tc>")
                .nth(2)
                .unwrap();
            assert!(amount.contains("Courier New"), "{amount}");
            assert_eq!(amount.contains(r#"<w:jc w:val="right""#), right, "{amount}");
            let attribute = if right { r#"w:right=""# } else { r#"w:left=""# };
            let indent = amount.split_once(attribute).map_or(0, |(_, value)| {
                value.split('"').next().unwrap().parse::<usize>().unwrap()
            });
            let column_left = 400 + widths[0];
            let anchor = if right {
                column_left + widths[1] - indent
            } else {
                column_left + indent
            };
            let expected = if right { 4680 } else { 3600 };
            assert!(
                anchor.abs_diff(expected) <= 1,
                "{anchor} != {expected}: {amount}"
            );
        }
    }
}
