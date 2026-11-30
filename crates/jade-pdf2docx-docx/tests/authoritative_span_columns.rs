//! 結合見出しの実在する列境界を、同じセル内の反復数値アンカーで置き換えない。
use jade_pdf2docx_docx::infer_ocr_tables_from_pdf_graphics;
use jade_pdf2docx_parser::parse_pdf_bytes;
use proptest::prelude::*;
#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 結合見出しと同じ部分縦罫線に、各帯六つの数値断片を置いた五列の所有PDF。
fn source(internal: bool, dx: u8, dy: u8, scale: u8) -> Vec<u8> {
    source_with_header(internal, dx, dy, scale, true)
}

/// 見出しが一つの文字群の場合と、独立した数値が隣接する場合を分ける。
fn source_with_header(internal: bool, dx: u8, dy: u8, scale: u8, split_header: bool) -> Vec<u8> {
    let mut content = format!("q {scale} 0 0 {scale} {dx} {dy} cm 0.5 w ");
    for y in [20, 130, 170] {
        content.push_str(&format!("10 {y} m 280 {y} l S "));
    }
    content.push_str("40 150 m 280 150 l S ");
    for x in [10, 280] {
        content.push_str(&format!("{x} 20 m {x} 170 l S "));
    }
    if internal {
        for (x, top) in [(40, 170), (120, 150), (160, 170), (240, 150)] {
            content.push_str(&format!("{x} 20 m {x} {top} l S "));
        }
    }
    for y in [30, 135, 155] {
        let anchors: &[u16] = if y == 155 && !split_header {
            &[20, 60, 185]
        } else {
            &[20, 60, 100, 140, 185, 250]
        };
        for x in anchors {
            content.push_str(&format!("BT /F 10 Tf {x} {y} Td (12) Tj ET "));
        }
    }
    content.push('Q');
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>",
            320 * u16::from(scale) + u16::from(dx),
            200 * u16::from(scale) + u16::from(dy)
        ),
        fixture::stream(&content),
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths [{}] >>",
            vec!["500"; 95].join(" ")
        ),
    ])
}

/// 部分縦罫線で決まる五列を保持し、隣接する独立数値の間に結合を推測しない。
#[test]
fn source_span_columns_survive_repeated_in_cell_numeric_anchors() {
    let parsed = parse_pdf_bytes("owned-span-columns.pdf", &source(true, 0, 0, 1)).unwrap();
    let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
    assert_eq!(tables.len(), 1, "source table disappeared: {tables:?}");
    assert_eq!(tables[0].col_count(), Some(5));
    assert_eq!(tables[0].row_count(), 3);
    assert_eq!(tables[0].spans[0][1].col_span, 1);
    assert_eq!(tables[0].spans[0][3].col_span, 1);
    assert_eq!(
        tables[0]
            .rows
            .iter()
            .flatten()
            .flat_map(|s| s.split_whitespace())
            .count(),
        18
    );
}

/// 一つの見出しだけが所有する範囲では、元の二列結合も保持する。
#[test]
fn a_single_header_keeps_the_source_column_spans() {
    let parsed = parse_pdf_bytes(
        "owned-single-span-header.pdf",
        &source_with_header(true, 0, 0, 1, false),
    )
    .unwrap();
    let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].col_count(), Some(5));
    assert_eq!(tables[0].spans[0][1].col_span, 2);
    assert_eq!(tables[0].spans[0][3].col_span, 2);
}

/// 内側縦罫線がない外枠では、反復文字から六列を補う既存の経路を維持する。
#[test]
fn an_outer_frame_still_uses_repeated_text_columns() {
    let parsed = parse_pdf_bytes("owned-span-outer-frame.pdf", &source(false, 0, 0, 1)).unwrap();
    let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].col_count(), Some(6));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 平行移動と拡大でも、実在する列と全数値を保持する。
    #[test]
    fn source_span_columns_remain_authoritative_under_transforms(dx in 0_u8..=20, dy in 0_u8..=20, scale in 1_u8..=2) {
        let parsed = parse_pdf_bytes("owned-transformed-span-columns.pdf", &source(true, dx, dy, scale)).unwrap();
        let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
        prop_assert_eq!(tables.len(), 1);
        prop_assert_eq!(tables[0].col_count(), Some(5));
        prop_assert_eq!(tables[0].row_count(), 3);
        prop_assert_eq!(tables[0].rows.iter().flatten().flat_map(|s| s.split_whitespace()).count(), 18);
    }
}
