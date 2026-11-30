//! 左右の縦枠を持たない表でも、横罫線と部分縦罫線の列所有を保持する。
use jade_pdf2docx_docx::{
    convert_minimum_pdf_bytes_to_docx_bytes, infer_ocr_tables_from_pdf_graphics,
};
use jade_pdf2docx_parser::parse_pdf_bytes;
use proptest::prelude::*;
use quick_xml::{Reader, events::Event};
use std::io::{Cursor, Read};
#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 全幅の三本の横罫線、二本の内部縦線、見出し内だけの区切りから十三列を作る。
fn source(dx: u8, dy: u8, scale: u8) -> Vec<u8> {
    source_with_gap(dx, dy, scale, None)
}

/// 一つの物理行帯内でだけ内部縦線を中断し、横線をまたぐ欠落との違いを確かめる。
fn source_with_gap(dx: u8, dy: u8, scale: u8, gap: Option<(u16, u16)>) -> Vec<u8> {
    let mut content = format!("q {scale} 0 0 {scale} {dx} {dy} cm 0.5 w ");
    for y in [20, 130, 170] {
        content.push_str(&format!("10 {y} m 270 {y} l S "));
    }
    content.push_str("30 150 m 270 150 l S ");
    for x in (30..270).step_by(20) {
        if x == 90
            && let Some((bottom, top)) = gap
        {
            content.push_str(&format!("90 20 m 90 {bottom} l S 90 {top} m 90 170 l S "));
            continue;
        }
        let (bottom, top) = if [30, 90].contains(&x) {
            (20, 170)
        } else {
            (130, 150)
        };
        content.push_str(&format!("{x} {bottom} m {x} {top} l S "));
    }
    for y in [40, 135, 155] {
        for x in (14..270).step_by(20).chain([43]) {
            content.push_str(&format!("BT /F 6 Tf {x} {y} Td (12) Tj ET "));
        }
    }
    content.push('Q');
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>",
            300 * u16::from(scale) + u16::from(dx),
            200 * u16::from(scale) + u16::from(dy)
        ),
        fixture::stream(&content),
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths [{}] >>",
            vec!["500"; 95].join(" ")
        ),
    ])
}

/// 同じ行帯でだけ分かれた列線でも、二つの線分の実在する列位置を維持する。
#[test]
fn a_same_band_interruption_keeps_the_source_column() {
    let parsed = parse_pdf_bytes(
        "owned-open-side-interrupted-column.pdf",
        &source_with_gap(0, 0, 1, Some((35, 45))),
    )
    .unwrap();
    let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].col_count(), Some(13));
    assert_eq!(tables[0].row_count(), 3);
    assert_eq!(
        tables[0]
            .rows
            .iter()
            .flatten()
            .flat_map(|text| text.split_whitespace())
            .count(),
        42
    );
}

/// 横罫線をまたいで切れた二本の棒を、一続きの列と断定しない。
#[test]
fn an_interruption_across_a_source_row_boundary_is_not_a_column_proof() {
    let parsed = parse_pdf_bytes(
        "owned-open-side-unanchored-column.pdf",
        &source_with_gap(0, 0, 1, Some((145, 155))),
    )
    .unwrap();
    let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
    assert!(
        !tables
            .iter()
            .any(|table| table.col_count() == Some(13) && table.row_count() == 3)
    );
}

/// 各列の実在する見出し罫線を使い、外側の列と同一セル内の独立数値を保持する。
#[test]
fn open_sides_keep_all_thirteen_source_columns() {
    let parsed = parse_pdf_bytes("owned-open-side-header.pdf", &source(0, 0, 1)).unwrap();
    let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
    assert_eq!(tables.len(), 1, "source table disappeared: {tables:?}");
    assert_eq!(tables[0].col_count(), Some(13));
    assert_eq!(tables[0].row_count(), 3);
    for row in &tables[0].rows {
        assert_eq!(row[0], "12");
        assert_eq!(row[1].split_whitespace().collect::<Vec<_>>(), ["12", "12"]);
        assert!(row[2..].iter().all(|text| text == "12"));
    }
    assert_eq!(
        tables[0]
            .rows
            .iter()
            .flatten()
            .flat_map(|text| text.split_whitespace())
            .count(),
        42
    );
}

/// 公開byte変換のWordセル罫線を読み、表の範囲と描かれた辺を区別する。
fn word_cell_sides() -> Vec<(String, String)> {
    let docx =
        convert_minimum_pdf_bytes_to_docx_bytes("owned-open-side-borders.pdf", &source(0, 0, 1))
            .unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    let mut reader = Reader::from_str(&xml);
    let mut inside = false;
    let mut in_borders = false;
    let mut sides = (String::new(), String::new());
    let mut cells = Vec::new();
    loop {
        match reader.read_event().unwrap() {
            Event::Start(tag) if tag.name().as_ref() == b"w:tc" => {
                inside = true;
                in_borders = false;
                sides = (String::new(), String::new());
            }
            Event::Start(tag) if inside && tag.name().as_ref() == b"w:tcBorders" => {
                in_borders = true;
            }
            Event::End(tag) if tag.name().as_ref() == b"w:tcBorders" => {
                in_borders = false;
            }
            Event::Empty(tag)
                if inside
                    && in_borders
                    && [b"w:left".as_slice(), b"w:right".as_slice()]
                        .contains(&tag.name().as_ref()) =>
            {
                let value = tag
                    .attributes()
                    .map(Result::unwrap)
                    .find(|a| a.key.as_ref() == b"w:val")
                    .unwrap();
                let value = String::from_utf8(value.value.into_owned()).unwrap();
                if tag.name().as_ref() == b"w:left" {
                    sides.0 = value;
                } else {
                    sides.1 = value;
                }
            }
            Event::End(tag) if tag.name().as_ref() == b"w:tc" => {
                inside = false;
                cells.push(sides.clone());
            }
            Event::Eof => return cells,
            _ => {}
        }
    }
}

/// 復元した左右端や本文内の短い見出し線を、実在しないWordの縦罫線として描かない。
#[test]
fn open_side_geometry_does_not_invent_outer_or_body_borders() {
    let cells = word_cell_sides();
    assert_eq!(cells.len(), 39);
    for row in cells.chunks_exact(13) {
        assert_eq!(row[0].0, "nil");
        assert_eq!(row[12].1, "nil");
    }
    assert_eq!(cells[28], ("nil".into(), "nil".into()));
    assert_eq!(cells[27], ("single".into(), "nil".into()));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 平行移動と拡大でも、罫線のない外辺を含む十三列と全数値を保つ。
    #[test]
    fn open_side_columns_survive_transforms(dx in 0_u8..=20, dy in 0_u8..=20, scale in 1_u8..=2, interrupted in any::<bool>()) {
        let gap = interrupted.then_some((35, 45));
        let parsed = parse_pdf_bytes("owned-open-side-transform.pdf", &source_with_gap(dx, dy, scale, gap)).unwrap();
        let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
        prop_assert_eq!(tables.len(), 1);
        prop_assert_eq!(tables[0].col_count(), Some(13));
        prop_assert_eq!(tables[0].row_count(), 3);
        prop_assert_eq!(tables[0].rows.iter().flatten().flat_map(|text| text.split_whitespace()).count(), 42);
    }

    /// 移動・拡大しても、横線をまたぐ中断を原本の列の証拠として採用しない。
    #[test]
    fn cross_row_interruptions_remain_unproven_under_transforms(dx in 0_u8..=20, dy in 0_u8..=20, scale in 1_u8..=2) {
        let parsed = parse_pdf_bytes("owned-open-side-cross-row-transform.pdf", &source_with_gap(dx, dy, scale, Some((145, 155)))).unwrap();
        let tables = infer_ocr_tables_from_pdf_graphics(&parsed);
        prop_assert!(!tables.iter().any(|table| table.col_count() == Some(13) && table.row_count() == 3));
    }
}
