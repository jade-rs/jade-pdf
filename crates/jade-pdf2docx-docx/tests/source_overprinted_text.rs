//! 原本の同色の重ね描きと、独立した文字の描画を区別する。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use jade_pdf2docx_parser::parse_pdf_bytes;
use std::io::{Cursor, Read};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 同じ文字列を二度描き、二度目の位置と塗りを個別に指定する。
fn source(x: f32, y: f32, first_paint: &str, second_paint: &str) -> Vec<u8> {
    source_with_crop(x, y, first_paint, second_paint, "")
}

/// 必要なら同じ原本へ表示範囲を指定する。
fn source_with_crop(x: f32, y: f32, first_paint: &str, second_paint: &str, crop: &str) -> Vec<u8> {
    let content = format!(
        "{first_paint} BT /F 16 Tf 40 350 Td (Owned overprint) Tj ET \
         {second_paint} BT /F 16 Tf {x} {y} Td (Owned overprint) Tj ET"
    );
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 440 440] {crop} /Contents 4 0 R \
             /Resources << /Font << /F 5 0 R >> /ExtGState << /Half << /ca .5 >> >> >> >>"
        ),
        fixture::stream(&content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".into(),
    ])
}

/// 実際のWord本文に現れる同じ文字列の件数を数える。
fn word_count(source: &[u8]) -> usize {
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("owned-overprint.pdf", source).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml.matches("Owned overprint").count()
}

/// 同色・不透明の重ね描きを一つの編集可能な文字列にし、raw解析は原本の二描画を返す。
#[test]
fn same_opaque_paint_is_one_editable_text() {
    for (x, y, second) in [(40., 350., ""), (40.18, 350.09, ""), (40.18, 350.09, "0 g")] {
        let source = source(x, y, "", second);
        let raw = parse_pdf_bytes("owned-overprint.pdf", &source).unwrap();
        let copies: usize = raw
            .text_elements
            .iter()
            .map(|text| text.text.matches("Owned overprint").count())
            .sum();
        assert_eq!(copies, 2);
        assert_eq!(word_count(&source), 1, "x={x}, y={y}");
    }
}

/// 色・透明度・行が異なる場合は、原本にある二つの文字を保持する。
#[test]
fn separate_rows_and_different_paints_keep_both_draws() {
    for (x, y, first, second) in [
        (40.18, 350.09, "0 0 1 rg", "1 0 0 rg"),
        (40.18, 350.09, "/Half gs", "/Half gs"),
        (40.18, 350.09, "", "40 350 5 5 re f"),
        (40., 320., "", ""),
    ] {
        assert_eq!(word_count(&source(x, y, first, second)), 2);
    }
}

/// 二度目だけがCropBoxと交差する場合は、その表示文字を除去しない。
#[test]
fn later_paint_at_crop_edge_remains_visible() {
    assert_eq!(
        word_count(&source_with_crop(
            39.82,
            350.,
            "",
            "",
            "/CropBox [0 0 39.95 440]"
        )),
        1
    );
}
