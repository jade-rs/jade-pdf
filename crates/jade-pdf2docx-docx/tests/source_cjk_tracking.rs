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
    source_with_text(TEXT, content)
}

/// 指定した文字だけを持つ全角CID fontと、呼び出し側の描画命令を使う。
fn source_with_text(text: &str, content: impl FnOnce(&str) -> String) -> Vec<u8> {
    let mut codes = String::new();
    let mut unique = BTreeSet::new();
    for code in text.encode_utf16() {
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

/// 約物の後だけで半角に詰めた行は、詰めた幅を行の字に均した負の字間で組む
/// （官報の「，」「．」の詰め。全角で組むと行が長くなり、セルや段の終わりで折り返す）。
#[test]
fn lines_compressed_after_punctuation_keep_their_source_length() {
    // 「、」（10 字目）までを描き、次の文字片を半角（6pt）だけ前から描く（官報は約物の後で
    // 描画を分ける）。18 字に均して 1 字 7 twips。
    let pdf = source(|codes| {
        let (left, right) = codes.split_at(40);
        format!("BT /F 12 Tf 24 250 Td <{left}> Tj ET BT /F 12 Tf 138 250 Td <{right}> Tj ET")
    });
    let docx = convert_minimum_pdf_bytes_to_docx_bytes("owned-cjk-compressed.pdf", &pdf).unwrap();
    let xml = document_xml(Cursor::new(docx));
    let runs = xml
        .split("<w:r>")
        .skip(1)
        .filter_map(|run| run.split_once("</w:r>").map(|(run, _)| run))
        .filter(|run| run.contains("<w:t"))
        .collect::<Vec<_>>();
    let text = runs
        .iter()
        .filter_map(|run| run.split_once(r#"<w:t xml:space="preserve">"#))
        .filter_map(|(_, rest)| rest.split_once("</w:t>").map(|(text, _)| text))
        .collect::<String>();
    assert_eq!(text, TEXT, "{xml}");
    assert!(
        runs.iter()
            .all(|run| run.contains(r#"<w:spacing w:val="-7""#)),
        "{xml}"
    );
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

/// 二つの和文断片のほかに左余白を決める別の行を置く。
fn neighboring_text(first_spacing: f32, right: f32, authored_space: bool) -> Vec<u8> {
    let value = if authored_space {
        "　適用金額"
    } else {
        "適用金額"
    };
    source_with_text(&format!("項目番号{value}基点"), |codes| {
        let (first, rest) = codes.split_at(16);
        let (second, anchor) = rest.split_at(value.chars().count() * 4);
        format!(
            "BT /F 12 Tf {first_spacing} Tc 24 250 Td <{first}> Tj ET \
             BT /F 12 Tf -0.5 Tc {right} 250 Td <{second}> Tj ET \
             BT /F 12 Tf 0 Tc 12 285 Td <{anchor}> Tj ET"
        )
    })
}

/// 左余白12ptから126ptへのタブを出し、前後の原本字間と編集可能な文字を保持する。
#[test]
fn neighboring_cjk_fragments_keep_the_second_origin() {
    for spacing in [-1.25, 0., 11.5] {
        let input = neighboring_text(spacing, 126., false);
        let parsed = jade_pdf2docx_parser::parse_pdf_bytes("owned-neighbor.pdf", &input).unwrap();
        assert!(
            parsed
                .text_elements
                .iter()
                .any(|text| text.text == "適用金額"
                    && text.bounds.x0 == 126.
                    && text.baseline_y == Some(250.))
        );
        let docx = convert_minimum_pdf_bytes_to_docx_bytes("owned-neighbor.pdf", &input).unwrap();
        let xml = document_xml(Cursor::new(docx));
        let line = xml
            .split("</w:p>")
            .find(|line| line.contains("項目番号") && line.contains("適用金額"))
            .unwrap();
        assert!(line.contains(r#"w:pos="2280""#), "{line}");
        assert!(line.contains("<w:tab />"), "{line}");
        assert!(line.contains(r#"<w:spacing w:val="-10""#), "{line}");
        if spacing != 0. {
            assert!(
                line.contains(&format!(
                    r#"<w:spacing w:val="{}""#,
                    (spacing * 20.).round()
                )),
                "{line}"
            );
        }
    }
}

/// タブまでの余裕が足りない場合と、原文の空白がある場合はタブを出さない。
#[test]
fn neighboring_cjk_tabs_keep_authored_spaces_and_avoid_overrun() {
    for (input, value) in [
        (neighboring_text(11.5, 118., false), "適用金額"),
        (neighboring_text(0., 126., true), "　適用金額"),
    ] {
        let docx =
            convert_minimum_pdf_bytes_to_docx_bytes("owned-neighbor-control.pdf", &input).unwrap();
        let xml = document_xml(Cursor::new(docx));
        assert!(!xml.contains("<w:tabs>"), "{xml}");
        assert!(xml.contains("項目番号") && xml.contains(value), "{xml}");
    }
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
