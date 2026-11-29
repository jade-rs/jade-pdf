//! Wordが一字ずつ描いた縦書き本文を編集可能な段落へ復元する。
use jade_pdf2docx_docx::{
    MinimumPdfToDocxRequest, convert_minimum_pdf_bytes_to_docx_bytes, convert_minimum_pdf_to_docx,
};
use std::fmt::Write;
use std::io::{Cursor, Read};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 横書き用のフォントを描画し、ToUnicodeで各字を日本語へ対応させる合成PDF。
fn source(first: &str, second: Option<&str>) -> Vec<u8> {
    let kids = if second.is_some() {
        "3 0 R 8 0 R"
    } else {
        "3 0 R"
    };
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        format!("<< /Type /Pages /Count {} /Kids [{kids}] /MediaBox [0 0 300 400] >>", 1 + usize::from(second.is_some())),
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /J 5 0 R /L 7 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(first),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding /ToUnicode 6 0 R >>".into(),
        fixture::stream(concat!(
            "1 begincodespacerange\n<00> <FF>\nendcodespacerange\n10 beginbfchar\n",
            "<41> <3053>\n<42> <3093>\n<43> <306B>\n<44> <3061>\n<45> <306F>\n",
            "<46> <3055>\n<47> <3088>\n<48> <3046>\n<49> <306A>\n<4A> <3089>\nendbfchar"
        )),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    if let Some(second) = second {
        objects.extend([
            "<< /Type /Page /Parent 2 0 R /Resources << /Font << /J 5 0 R /L 7 0 R >> >> /Contents 9 0 R >>".into(),
            fixture::stream(second),
        ]);
    }
    fixture::pdf(&objects)
}

/// 一字ずつ独立した描画命令を並べる。
fn glyphs(text: &str, x: usize, y: usize, dx: usize, dy: usize) -> String {
    text.chars()
        .enumerate()
        .map(|(i, c)| {
            let code = b'A'
                + "こんにちはさようなら"
                    .chars()
                    .position(|ch| ch == c)
                    .unwrap() as u8;
            format!(
                "BT /J 12 Tf {} {} Td ({}) Tj ET\n",
                x + i * dx,
                y - i * dy,
                char::from(code)
            )
        })
        .collect()
}

/// 変換後のDOCXから指定XML partを取り出す。
fn xml(docx: &[u8], path: &str) -> String {
    let mut value = String::new();
    zip::ZipArchive::new(Cursor::new(docx))
        .unwrap()
        .by_name(path)
        .unwrap()
        .read_to_string(&mut value)
        .unwrap();
    value
}

/// pure bytes経路と、CLIが使うPDFiumのファイル経路の両方で変換する。
fn convert_both(pdf: &[u8]) -> [Vec<u8>; 2] {
    let memory = convert_minimum_pdf_bytes_to_docx_bytes("owned-prose.pdf", pdf).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let input_pdf_path = temp.path().join("prose.pdf");
    let output_docx_path = temp.path().join("prose.docx");
    std::fs::write(&input_pdf_path, pdf).unwrap();
    convert_minimum_pdf_to_docx(&MinimumPdfToDocxRequest {
        input_pdf_path,
        output_docx_path: output_docx_path.clone(),
        clean_output: true,
        ocr_text_lines: None,
        ocr_table: None,
    })
    .unwrap();
    [memory, std::fs::read(output_docx_path).unwrap()]
}

/// PDFの描画順と異なっていても縦の列を右から左へ読み、次ページを横書きで開く。
#[test]
fn vertical_prose_keeps_columns_and_does_not_turn_the_next_page() {
    let first = [
        glyphs("さようなら", 210, 310, 0, 12),
        glyphs("こんにちは", 232, 322, 0, 12),
        "BT /L 12 Tf 40 368 Td (Vertical title) Tj ET\n".into(),
        "BT /L 12 Tf 40 24 Td (Vertical footer) Tj ET\n".into(),
    ]
    .concat();
    let pdf = source(
        &first,
        Some("BT /L 12 Tf 40 320 Td (Horizontal page) Tj ET"),
    );
    for docx in convert_both(&pdf) {
        let document = xml(&docx, "word/document.xml");
        assert_eq!(document.matches("w:val=\"tbRl\"").count(), 1, "{document}");
        let right = document.find("こんにちは").unwrap();
        let left = document.find("さようなら").unwrap();
        let horizontal = document.find("Horizontal page").unwrap();
        assert!(right < left && left < horizontal);
        assert!(!document[horizontal..].contains("w:val=\"tbRl\""));
        assert!(document[..right].contains("w:after=\"200\""));
        assert!(document[right..left].contains("w:left=\"240\""));
        assert!(document[horizontal..].contains("w:val=\"nextPage\""));
        assert!(xml(&docx, "word/header1.xml").contains("Vertical title"));
        assert!(xml(&docx, "word/footer1.xml").contains("Vertical footer"));
        assert!(!xml(&docx, "word/header2.xml").contains("Vertical title"));
        assert!(!xml(&docx, "word/footer2.xml").contains("Vertical footer"));
    }
}

/// 一字ずつ描いた横書きの行が、密な縦組みの候補に数えられない。
#[test]
fn tightly_aligned_horizontal_rows_keep_their_direction() {
    let first = [
        glyphs("こんにちは", 42, 322, 12, 0),
        glyphs("さようなら", 42, 308, 12, 0),
        glyphs("こんにちは", 42, 294, 12, 0),
    ]
    .concat();
    let pdf = source(&first, None);
    for docx in convert_both(&pdf) {
        let document = xml(&docx, "word/document.xml");
        assert!(!document.contains("w:val=\"tbRl\""));
        let text = document
            .split("<w:t ")
            .skip(1)
            .map(|run| {
                run.split_once('>')
                    .unwrap()
                    .1
                    .split_once("</w:t>")
                    .unwrap()
                    .0
            })
            .collect::<String>();
        assert_eq!(text, "こんにちはさようならこんにちは");
    }
}

/// 同じ高さで横に離れて並ぶ長い縦書き列も、本文の向きを保つ。
#[test]
fn long_spaced_vertical_columns_stay_prose() {
    let right = "こんにちは".repeat(6);
    let left = "さようなら".repeat(6);
    let content = [
        glyphs(&left, 40, 370, 0, 11),
        glyphs(&right, 95, 370, 0, 11),
        glyphs(&left, 150, 370, 0, 11),
        glyphs(&right, 205, 370, 0, 11),
    ]
    .concat();
    for docx in convert_both(&source(&content, None)) {
        let document = xml(&docx, "word/document.xml");
        assert!(document.contains("w:val=\"tbRl\""));
        assert!(!document.contains("<w:tbl>"));
        assert_eq!(document.matches(&right).count(), 2);
        assert_eq!(document.matches(&left).count(), 2);
    }
}

/// 短い和文の項目が横書きで並ぶ長い一覧は、全経路で編集可能な表になる。
#[test]
fn long_japanese_item_rows_keep_four_editable_columns() {
    let mut content = String::new();
    for row in 0..30 {
        let y = 370 - row * 11;
        for (x, text) in [(15, "ABCDE"), (90, "FGHIJ"), (165, "ABCDE"), (240, "FGHIJ")] {
            writeln!(content, "BT /J 12 Tf {x} {y} Td ({text}) Tj ET").unwrap();
        }
    }
    for docx in convert_both(&source(&content, None)) {
        let document = xml(&docx, "word/document.xml");
        assert_eq!(document.matches("<w:tbl>").count(), 1);
        assert_eq!(document.matches("<w:tr>").count(), 30);
        assert_eq!(document.matches("<w:tc>").count(), 120);
        assert_eq!(document.matches("こんにちは").count(), 60);
        assert_eq!(document.matches("さようなら").count(), 60);
    }
}
