//! 解析結果のJSONを経由しても、直接変換と同じDOCXになることを確認する。
#![cfg(not(target_arch = "wasm32"))]
use jade_pdf2docx_docx::{
    ConvertError, MinimumPdfToDocxRequest, ParseLimits, ParseOptions,
    convert_document_json_to_docx, convert_minimum_pdf_to_docx_with_options,
    export_pdf_to_document_json,
};
use std::{collections::BTreeMap, fs, io::Read, path::Path};

/// 文字・罫線・未対応画像を持つPDF。
fn pdf() -> Vec<u8> {
    let content = "BT /F1 12 Tf 20 160 Td (Alpha) Tj 80 0 Td (Beta) Tj ET\n10 150 m 190 150 l S\nq 40 0 0 40 20 20 cm /I Do Q";
    format!("%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /I 6 0 R >> >> >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n6 0 obj\n<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Length 3 >>\nstream\nabc\nendstream\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n", content.len()).into_bytes()
}

/// 指定した入出力だけを持つ変換要求。
fn request(input: &Path, output: &Path) -> MinimumPdfToDocxRequest {
    MinimumPdfToDocxRequest {
        input_pdf_path: input.into(),
        output_docx_path: output.into(),
        ocr_text_lines: None,
        ocr_table: None,
        clean_output: true,
    }
}

/// DOCXの全partを、process内で通し番号になる画像idを揃えて読む。
fn parts(path: &Path) -> BTreeMap<String, String> {
    let mut archive = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let first = |text: &str| {
        let mut output = String::new();
        let mut rest = text;
        while let Some(start) = rest.find("rIdImage") {
            let digits = start + "rIdImage".len();
            output.push_str(&rest[..digits]);
            rest = rest[digits..].trim_start_matches(|character: char| character.is_ascii_digit());
        }
        output + rest
    };
    (0..archive.len())
        .map(|index| {
            let mut entry = archive.by_index(index).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            (
                first(entry.name()),
                first(&bytes.escape_ascii().to_string()),
            )
        })
        .collect()
}

/// PDFから直接作ったDOCXと、JSONから作ったDOCXの全partが一致する。
#[test]
fn json_route_matches_direct_conversion() {
    let directory = tempfile::tempdir().unwrap();
    let path = |name: &str| directory.path().join(name);
    fs::write(path("source.pdf"), pdf()).unwrap();
    let options = ParseOptions::default();
    let direct = convert_minimum_pdf_to_docx_with_options(
        &request(&path("source.pdf"), &path("direct.docx")),
        &options,
    )
    .unwrap();
    let quality =
        export_pdf_to_document_json(&path("source.pdf"), &path("saved.json"), &options).unwrap();
    let restored = convert_document_json_to_docx(
        &request(&path("saved.json"), &path("restored.docx")),
        &options,
    )
    .unwrap();
    assert_eq!(quality, direct.quality);
    assert_eq!(restored.quality, direct.quality);
    assert_eq!(parts(&path("direct.docx")), parts(&path("restored.docx")));
    let json = fs::read_to_string(path("saved.json")).unwrap();
    assert!(json.contains("Alpha"));
    assert!(!json.contains(directory.path().to_str().unwrap()));
}

/// strict・上限超過・不正JSONは、既存の出力を変えずに拒否する。
#[test]
fn rejected_json_keeps_existing_output() {
    let directory = tempfile::tempdir().unwrap();
    let path = |name: &str| directory.path().join(name);
    fs::write(path("source.pdf"), pdf()).unwrap();
    export_pdf_to_document_json(
        &path("source.pdf"),
        &path("saved.json"),
        &ParseOptions::default(),
    )
    .unwrap();
    fs::write(path("broken.json"), "{").unwrap();
    fs::write(path("output.docx"), "previous").unwrap();
    let strict = ParseOptions {
        strict: true,
        ..Default::default()
    };
    let small = ParseOptions {
        limits: ParseLimits {
            max_total_decoded_bytes: 10,
            ..Default::default()
        },
        ..Default::default()
    };
    for (input, options) in [
        ("saved.json", &strict),
        ("saved.json", &small),
        ("broken.json", &ParseOptions::default()),
    ] {
        let error =
            convert_document_json_to_docx(&request(&path(input), &path("output.docx")), options)
                .unwrap_err();
        assert!(
            matches!(
                error,
                ConvertError::Parse(_) | ConvertError::DocumentJson(_)
            ),
            "{error}"
        );
        assert_eq!(fs::read(path("output.docx")).unwrap(), b"previous");
    }
}
