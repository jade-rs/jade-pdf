//! 正立で組んだ字幅の狭い語（「ill」）を、縦書きの行の横倒しの単位（「MHz」）と取り違えて縮めないことを確認する。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::io::{Cursor, Read};
#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod page_attribute_pdf;

/// 書体を替えた「ill」を挟む横書きの 1 行。字の送りは Arial の幅（`i`・`l` は 0.222em）。
/// `rotation` が 90 のページは、表示したときに正立するように用紙の上で回して描く。
fn source(rotation: i32) -> Vec<u8> {
    let turn = if rotation == 90 {
        "0 1 -1 0 595 0 cm "
    } else {
        ""
    };
    let widths = ["222"; 95].join(" ");
    let regular = ["600"; 95].join(" ");
    let font = |name: &str, widths: &str| {
        format!(
            "<< /Type /Font /Subtype /TrueType /BaseFont /{name} /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths [{widths}] >>"
        )
    };
    page_attribute_pdf::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /Rotate {rotation} /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Contents 4 0 R >>"
        ),
        page_attribute_pdf::stream(&format!(
            "{turn}BT /F1 12 Tf 60 500 Td (was) Tj /F2 12 Tf 23.6 0 Td (ill) Tj /F1 12 Tf 10 0 Td (today) Tj ET"
        )),
        font("ArialMT", &regular),
        font("Arial-ItalicMT", &widths),
    ])
}

/// 回していないページでも、/Rotate で横長に見せる横書きのページでも、字の横倍率を付けない。
#[test]
fn a_narrow_upright_word_is_not_compressed() {
    for rotation in [0, 90] {
        let bytes =
            convert_minimum_pdf_bytes_to_docx_bytes("narrow.pdf", &source(rotation)).unwrap();
        let mut xml = String::new();
        zip::ZipArchive::new(Cursor::new(bytes))
            .unwrap()
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert!(xml.contains(">ill<"), "{rotation}: {xml}");
        assert!(!xml.contains("<w:w "), "{rotation}: {xml}");
    }
}
