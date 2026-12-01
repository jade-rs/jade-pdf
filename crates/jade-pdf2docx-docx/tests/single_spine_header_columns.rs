//! 本文の縦罫線が一本だけの開いた表でも、見出し内の実線から列を復元する。
use jade_pdf2docx_docx::infer_ocr_tables_from_pdf_graphics;
use jade_pdf2docx_parser::parse_pdf_bytes;
use proptest::prelude::*;

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 一本の本文区切り、見出しの列線、共通端点を持つ三本の横罫線を描く。
fn source(cols: u8, dx: u8, dy: u8, scale: u8, spine: bool) -> Vec<u8> {
    source_with_layout(cols, dx, dy, scale, spine, 0, true)
}

/// 離れた下端罫線と、数値行または署名欄の本文を個別に指定する。
fn source_with_layout(
    cols: u8,
    dx: u8,
    dy: u8,
    scale: u8,
    spine: bool,
    overhang: u8,
    numeric_body: bool,
) -> Vec<u8> {
    let right = 10 + u16::from(cols) * 20;
    let mut content = format!("q {scale} 0 0 {scale} {dx} {dy} cm 0.5 w ");
    for y in [20, 130, 170] {
        let end = right + if y == 20 { u16::from(overhang) } else { 0 };
        content.push_str(&format!("10 {y} m {end} {y} l S "));
    }
    content.push_str(&format!("30 150 m {right} 150 l S "));
    for x in (30..right).step_by(20) {
        let bottom = if x == 30 && spine { 20 } else { 130 };
        content.push_str(&format!("{x} {bottom} m {x} 170 l S "));
    }
    for (row, y) in [40, 135, 155].into_iter().enumerate() {
        for col in 0..cols {
            let x = 14 + u16::from(col) * 20;
            let value = if row == 0 && !numeric_body {
                ["Sign", "Name", "Date", "ID"][usize::from(col)].to_string()
            } else {
                (100 + row * 20 + usize::from(col)).to_string()
            };
            content.push_str(&format!("BT /F 6 Tf {x} {y} Td ({value}) Tj ET "));
        }
    }
    content.push('Q');
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>",
            (right + 20) * u16::from(scale) + u16::from(dx),
            200 * u16::from(scale) + u16::from(dy)
        ),
        fixture::stream(&content),
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths [{}] >>",
            vec!["500"; 95].join(" ")
        ),
    ])
}

/// 本文一本と見出し内の九本から、実在する十一列すべてを保持する。
#[test]
fn one_body_separator_keeps_all_eleven_header_columns() {
    let parsed =
        parse_pdf_bytes("owned-single-spine-eleven.pdf", &source(11, 0, 0, 1, true)).unwrap();
    let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
    assert_eq!(tables.len(), 1, "source table disappeared: {tables:?}");
    assert_eq!(tables[0].col_count(), Some(11));
    assert_eq!(tables[0].row_count(), 3);
    for (row, cells) in tables[0].rows.iter().enumerate() {
        for (col, cell) in cells.iter().enumerate() {
            assert_eq!(cell, &(140 - row * 20 + col).to_string());
        }
    }
}

/// 少数列の文字クラスタより、原本罫線の三列を優先する。
#[test]
fn source_header_rules_precede_text_column_synthesis() {
    let parsed =
        parse_pdf_bytes("owned-single-spine-three.pdf", &source(3, 0, 0, 1, true)).unwrap();
    let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].col_count(), Some(3));
    assert_eq!(tables[0].rows[2], ["100", "101", "102"]);
}

/// 原本下線の張り出しがあっても、十列と元の数値のセル対応を維持する。
#[test]
fn bottom_rule_overhang_keeps_the_ten_source_columns() {
    let parsed = parse_pdf_bytes(
        "owned-single-spine-bottom-overhang.pdf",
        &source_with_layout(10, 0, 0, 1, true, 8, true),
    )
    .unwrap();
    let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].col_count(), Some(10));
    assert_eq!(tables[0].row_count(), 3);
    for (row, cells) in tables[0].rows.iter().enumerate() {
        for (col, cell) in cells.iter().enumerate() {
            assert_eq!(cell, &(140 - row * 20 + col).to_string());
        }
    }
}

/// 同じ開いた枠でも、署名欄を数値表の列へ分割しない。
#[test]
fn signature_band_does_not_prove_numeric_body_columns() {
    let bytes = source_with_layout(4, 0, 0, 1, true, 0, false);
    let parsed = parse_pdf_bytes("owned-signature-band.pdf", &bytes).unwrap();
    let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
    assert!(!tables.iter().any(|table| table.col_count() == Some(4)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 移動・拡大と列数が変わっても、原本の数値とセルの対応を維持する。
    #[test]
    fn single_spine_columns_survive_source_transforms(cols in 3u8..=11, dx in 0u8..=20, dy in 0u8..=20, scale in 1u8..=2) {
        let parsed = parse_pdf_bytes("owned-single-spine-transform.pdf", &source(cols, dx, dy, scale, true)).unwrap();
        let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
        prop_assert_eq!(tables.len(), 1);
        prop_assert_eq!(tables[0].col_count(), Some(usize::from(cols)));
        prop_assert_eq!(tables[0].row_count(), 3);
        for (row, cells) in tables[0].rows.iter().enumerate() {
            for (col, cell) in cells.iter().enumerate() {
                prop_assert_eq!(cell, &(140 - row * 20 + col).to_string());
            }
        }
    }

    /// 張り出し・移動・拡大・列数を変えても、見出しの列数と全数値の所属を保つ。
    #[test]
    fn bottom_overhang_survives_source_transforms(cols in 3u8..=11, dx in 0u8..=20, dy in 0u8..=20, scale in 1u8..=2, overhang in 2u8..=10) {
        let parsed = parse_pdf_bytes("owned-bottom-cover-transform.pdf", &source_with_layout(cols, dx, dy, scale, true, overhang, true)).unwrap();
        let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
        prop_assert_eq!(tables.len(), 1);
        prop_assert_eq!(tables[0].col_count(), Some(usize::from(cols)));
        prop_assert_eq!(tables[0].row_count(), 3);
        for (row, cells) in tables[0].rows.iter().enumerate() {
            for (col, cell) in cells.iter().enumerate() {
                prop_assert_eq!(cell, &(140 - row * 20 + col).to_string());
            }
        }
    }
}
