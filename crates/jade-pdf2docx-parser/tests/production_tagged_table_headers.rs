//! 原本タグを公開IRへ渡すときの、所属・表示矩形・MCIDの退行。
use jade_pdf2docx_parser::{ParsedDocument, parse_pdf_bytes};
#[path = "../../../tests/support/tagged_table_pdf.rs"]
mod fixture;

/// 所有PDFのmetadataだけを変え、有効xrefを再生成して製品入口で読む。
fn parse(edit: impl FnOnce(&mut Vec<String>)) -> ParsedDocument {
    parse_pdf_bytes("owned-tags.pdf", &fixture::pdf_with(true, 0, false, edit)).unwrap()
}

/// 有効なTHであっても、切り抜きで見えなくなった行を可視見出しとして公開しない。
#[test]
fn cropped_source_tagged_header_is_not_published() {
    let p = parse(|objects| {
        objects[2] = objects[2].replace("/MediaBox", "/CropBox [0 0 300 120] /MediaBox");
    });
    assert!(p.text_elements.iter().any(|t| t.text == "Aleft"));
    assert!(
        p.source_table_header_rows.is_empty(),
        "{:?}",
        p.source_table_header_rows
    );
}
