//! 構造化JSONの項目と、JSONから作るDOCXを確認する。
#![cfg(not(target_arch = "wasm32"))]
use jade_pdf2docx_docx::{
    MinimumPdfToDocxRequest, ParseOptions, convert_extract_json_to_docx, export_pdf_to_extract_json,
};
use serde_json::{Value, json};
use std::{fs, io::Read, path::Path};

/// 見出し、2行2列の罫線表、画像を持つPDF。
fn pdf() -> Vec<u8> {
    let mut content = String::from("BT /F1 12 Tf 20 180 Td (Heading) Tj ET\n1 w\n");
    for y in [80, 110, 140] {
        content.push_str(&format!("20 {y} m 180 {y} l S\n"));
    }
    for x in [20, 100, 180] {
        content.push_str(&format!("{x} 80 m {x} 140 l S\n"));
    }
    for (text, x, y) in [
        ("A1", 30, 120),
        ("B1", 110, 120),
        ("A2", 30, 90),
        ("B2", 110, 90),
    ] {
        content.push_str(&format!("BT /F1 12 Tf {x} {y} Td ({text}) Tj ET\n"));
    }
    content.push_str("q 40 0 0 40 20 20 cm /I Do Q");
    format!("%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /I 6 0 R >> >> >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n6 0 obj\n<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Length 3 >>\nstream\nabc\nendstream\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n", content.len()).into_bytes()
}

/// JSONをDOCXへ変換し、本文partと画像の数を返す。
fn convert(input: &Path, output: &Path) -> (String, usize) {
    let request = MinimumPdfToDocxRequest {
        input_pdf_path: input.into(),
        output_docx_path: output.into(),
        ocr_text_lines: None,
        ocr_table: None,
        clean_output: true,
    };
    convert_extract_json_to_docx(&request, &ParseOptions::default()).unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(output).unwrap()).unwrap();
    let images = zip
        .file_names()
        .filter(|name| name.starts_with("word/media/") && name.ends_with(".png"))
        .count();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    (xml, images)
}

/// 本文・セル・画像を構造の場所付きで書き、同じ内容の表と画像へ戻せる。
#[test]
fn elements_keep_structure_and_convert_back() {
    let directory = tempfile::tempdir().unwrap();
    let path = |name: &str| directory.path().join(name);
    fs::write(path("source.pdf"), pdf()).unwrap();
    export_pdf_to_extract_json(
        &path("source.pdf"),
        &path("extract.json"),
        &ParseOptions::default(),
    )
    .unwrap();
    let value: Value = serde_json::from_slice(&fs::read(path("extract.json")).unwrap()).unwrap();
    assert_eq!(value["extended_metadata"]["page_count"], 1);
    assert_eq!(value["pages"][0]["width"], 200.0);
    let elements = value["elements"].as_array().unwrap();
    let texts: Vec<_> = elements
        .iter()
        .filter(|element| element["Text"].is_string())
        .map(|element| {
            (
                element["Path"].as_str().unwrap(),
                element["Text"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        texts,
        [
            ("//Document/P", "Heading"),
            ("//Document/Table/TR/TD/P", "A1"),
            ("//Document/Table/TR/TD[2]/P", "B1"),
            ("//Document/Table/TR[2]/TD/P", "A2"),
            ("//Document/Table/TR[2]/TD[2]/P", "B2"),
        ]
    );
    let table = elements
        .iter()
        .find(|element| element["Path"] == "//Document/Table")
        .unwrap();
    assert_eq!(table["attributes"]["NumRow"], 2);
    assert_eq!(table["attributes"]["NumCol"], 2);
    let (xml, images) = convert(&path("extract.json"), &path("output.docx"));
    assert_eq!(xml.matches("<w:tbl>").count(), 1);
    assert_eq!(xml.matches("<w:tc>").count(), 4);
    for text in ["Heading", "A1", "B1", "A2", "B2"] {
        assert_eq!(xml.matches(&format!(">{text}<")).count(), 1, "{text}");
    }
    assert_eq!(images, 1);
}

/// 一段落だけを持つ、ほかの項目も含むJSONを作る。
fn document(page: usize, bounds: Value) -> String {
    json!({
        "version": {"json_export": "1", "schema": "1.1.0"},
        "extended_metadata": {"pdf_version": "1.6", "is_encrypted": "false"},
        "elements": [{
            "Bounds": bounds, "HasClip": false, "Page": page,
            "Path": "//Document/Sect/P", "Text": "Paragraph text", "TextSize": 12.0,
            "Font": {"name": "ABCDEF+Sample", "weight": 400, "italic": false},
            "attributes": {"LineHeight": 14.0}
        }],
        "pages": [{"height": 842.0, "page_number": 0, "rotation": 0, "width": 595.0, "boxes": {}}]
    })
    .to_string()
}

/// セルの中の表とページ番号も省かずに書く。
#[test]
fn nested_tables_and_page_numbers_are_written() {
    let mut content = String::from("1 w\n");
    let mut grid = |xs: &[i32], ys: &[i32]| {
        for y in ys {
            content.push_str(&format!("{} {y} m {} {y} l S\n", xs[0], xs[xs.len() - 1]));
        }
        for x in xs {
            content.push_str(&format!("{x} {} m {x} {} l S\n", ys[0], ys[ys.len() - 1]));
        }
    };
    grid(&[50, 550], &[400, 700]);
    grid(&[100, 200, 300], &[450, 500, 550]);
    for (text, x, y) in [
        ("Outer", 60, 680),
        ("N1", 110, 520),
        ("N2", 210, 520),
        ("N3", 110, 470),
        ("N4", 210, 470),
        ("7", 297, 30),
    ] {
        content.push_str(&format!("BT /F1 12 Tf {x} {y} Td ({text}) Tj ET\n"));
    }
    let source = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n",
        content.len()
    );
    let directory = tempfile::tempdir().unwrap();
    let path = |name: &str| directory.path().join(name);
    fs::write(path("source.pdf"), source).unwrap();
    export_pdf_to_extract_json(
        &path("source.pdf"),
        &path("extract.json"),
        &ParseOptions::default(),
    )
    .unwrap();
    let value: Value = serde_json::from_slice(&fs::read(path("extract.json")).unwrap()).unwrap();
    let texts: Vec<_> = value["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|element| Some((element["Path"].as_str()?, element["Text"].as_str()?)))
        .collect();
    assert_eq!(
        texts,
        [
            ("//Document/Table/TR/TD/P", "Outer"),
            ("//Document/Table/TR/TD/Table/TR/TD/P", "N1"),
            ("//Document/Table/TR/TD/Table/TR/TD[2]/P", "N2"),
            ("//Document/Table/TR/TD/Table/TR[2]/TD/P", "N3"),
            ("//Document/Table/TR/TD/Table/TR[2]/TD[2]/P", "N4"),
            ("//Document/P", "7"),
        ]
    );
}

/// 変換に使わない項目があるJSONも読む。
#[test]
fn foreign_fields_are_ignored() {
    let directory = tempfile::tempdir().unwrap();
    let path = |name: &str| directory.path().join(name);
    // 送り幅のない結合文字だけの行は、左右が同じ位置になる。
    for right in [300.0, 20.0] {
        let source = document(0, json!([20.0, 700.0, right, 712.0]));
        fs::write(path("valid.json"), source).unwrap();
        let (xml, _) = convert(&path("valid.json"), &path("valid.docx"));
        assert!(xml.contains("Paragraph text"));
    }
}

/// 置き場所の分からない本文は、黙って省かずに失敗させる。
#[test]
fn text_without_a_usable_position_is_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = |name: &str| directory.path().join(name);
    for source in [
        document(1, json!([20.0, 700.0, 300.0, 712.0])),
        document(0, json!([20.0, 700.0, 280.0, 12.0])),
        document(0, Value::Null),
    ] {
        fs::write(path("invalid.json"), source).unwrap();
        let request = MinimumPdfToDocxRequest {
            input_pdf_path: path("invalid.json"),
            output_docx_path: path("invalid.docx"),
            ocr_text_lines: None,
            ocr_table: None,
            clean_output: true,
        };
        assert!(convert_extract_json_to_docx(&request, &ParseOptions::default()).is_err());
        assert!(!path("invalid.docx").exists());
    }
}
