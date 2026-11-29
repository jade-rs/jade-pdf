//! PDFで明示した和文の字間と通常の全角送りを区別する。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{Cursor, Read};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

const TEXT: &str = "「短い見出し」では、句読点を詰める。";

/// 原本の全角送りを固定し、文字送りの命令だけをテスト側で指定する。
fn source(content: impl FnOnce(&str) -> String) -> Vec<u8> {
    let mut codes = String::new();
    let mut unique = BTreeSet::new();
    for code in TEXT.encode_utf16() {
        write!(codes, "{code:04X}").unwrap();
        unique.insert(code);
    }
    let mut cmap = format!(
        "1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n{} beginbfchar\n",
        unique.len()
    );
    for code in unique {
        writeln!(cmap, "<{code:04X}> <{code:04X}>").unwrap();
    }
    cmap.push_str("endbfchar");
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(&content(&codes)),
        "<< /Type /Font /Subtype /Type0 /BaseFont /HeiseiKakuGo-W5 /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>".into(),
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /HeiseiKakuGo-W5 /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 >>".into(),
        fixture::stream(&cmap),
    ])
}

/// 変換済みDOCXから編集可能な段落のXMLを取り出す。
fn document_xml(docx: impl Read + std::io::Seek) -> String {
    let mut zip = zip::ZipArchive::new(docx).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 元の文字列が編集可能で、各runが期待する字間だけを持つことを確認する。
fn check_spacing(xml: &str, expected: Option<i32>) {
    let runs = xml
        .split("<w:r>")
        .skip(1)
        .filter_map(|run| run.split_once("</w:r>").map(|(run, _)| run))
        .filter(|run| run.contains(TEXT))
        .collect::<Vec<_>>();
    assert!(!runs.is_empty(), "{xml}");
    for run in runs {
        if let Some(expected) = expected {
            assert!(
                run.contains(&format!(r#"<w:spacing w:val="{expected}""#)),
                "{run}"
            );
        } else {
            assert!(!run.contains("<w:spacing"), "{run}");
        }
    }
}

/// byte APIの実際のパッケージから和文の字間を調べる。
fn check_bytes(pdf: &[u8], expected: Option<i32>) {
    let docx = convert_minimum_pdf_bytes_to_docx_bytes("owned-cjk-tracking.pdf", pdf).unwrap();
    check_spacing(&document_xml(Cursor::new(docx)), expected);
}

/// 拡大と詰めの字間を保存し、通常の全角送りは既定のままにする。
#[test]
fn cjk_body_retains_explicit_source_character_spacing() {
    for (spacing, width, expected) in [
        (0., 216., None),
        (-1.25, 194.75, Some(-25)),
        (1.25, 237.25, Some(25)),
    ] {
        let pdf = source(|codes| format!("BT /F 12 Tf {spacing} Tc 24 250 Td <{codes}> Tj ET"));
        let parsed = jade_pdf2docx_parser::parse_pdf_bytes("owned-cjk-tracking.pdf", &pdf).unwrap();
        assert_eq!(parsed.text_elements.len(), 1);
        let bounds = parsed.text_elements[0].bounds;
        assert_eq!(bounds.x1 - bounds.x0, width);
        check_bytes(&pdf, expected);
    }
}

/// 元のadvanceが連続するときだけ、複数の文字operandへ共通のTcを使う。
#[test]
fn tj_adjustments_are_distinguished_from_uniform_tracking() {
    for (adjustment, expected) in [(0, Some(-25)), (50, None)] {
        let pdf = source(|codes| {
            let (left, right) = codes.split_at(36);
            format!("BT /F 12 Tf -1.25 Tc 24 250 Td [<{left}> {adjustment} <{right}>] TJ ET")
        });
        check_bytes(&pdf, expected);
    }
}

/// 同じ原点・本文・fontでも、重ね刷りの複数要素へ字間を誤って再利用しない。
#[test]
fn ambiguous_overprint_does_not_reuse_tracking() {
    let pdf = source(|codes| {
        let same = format!("BT /F 12 Tf -1.25 Tc 24 250 Td <{codes}> Tj ET");
        format!("{same}\n{same}")
    });
    let parsed = jade_pdf2docx_parser::parse_pdf_bytes("owned-cjk-overprint.pdf", &pdf).unwrap();
    assert_eq!(parsed.text_elements.len(), 2);
    check_bytes(&pdf, None);
}

/// Pdfium照合とファイル出力を経ても、原本と同じ水平文字要素は字間を保持する。
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_file_retains_confirmed_cjk_tracking() {
    use jade_pdf2docx_docx::{MinimumPdfToDocxRequest, convert_minimum_pdf_to_docx};
    let pdf = source(|codes| format!("BT /F 12 Tf -1.25 Tc 24 250 Td <{codes}> Tj ET"));
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("owned-cjk-tracking.pdf");
    let output = directory.path().join("converted.docx");
    std::fs::write(&input, pdf).unwrap();
    convert_minimum_pdf_to_docx(&MinimumPdfToDocxRequest {
        input_pdf_path: input,
        output_docx_path: output.clone(),
        ocr_text_lines: None,
        ocr_table: None,
        clean_output: true,
    })
    .unwrap();
    check_spacing(
        &document_xml(std::fs::File::open(output).unwrap()),
        Some(-25),
    );
}
