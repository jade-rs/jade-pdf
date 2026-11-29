//! 原本で親文字の上に描いた小字を、編集可能なWordのルビへ戻す。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::io::{Cursor, Read};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 日本語のCIDと欧文の標準フォントを使った合成PDFを組み立てる。
fn document_xml(contents: &str) -> String {
    let pdf = fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 612 792] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /F 5 0 R /L 8 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(contents),
        "<< /Type /Font /Subtype /Type0 /BaseFont /NotoSansJP /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>".into(),
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /NotoSansJP /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 >>".into(),
        fixture::stream("1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n8 beginbfchar\n<524D> <524D>\n<6F22> <6F22>\n<5B57> <5B57>\n<5F8C> <5F8C>\n<304B> <304B>\n<3093> <3093>\n<3058> <3058>\n<3042> <3042>\nendbfchar"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ]);
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("owned-ruby.pdf", &pdf).unwrap();
    let mut xml = String::new();
    zip::ZipArchive::new(Cursor::new(bytes))
        .unwrap()
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 和文と欧文のルビは前後の本文と同じ段落内にあり、親文字と読みを別々に編集できる。
#[test]
fn drawing_between_body_runs_becomes_editable_ruby() {
    let xml = document_xml(concat!(
        "BT /F 12 Tf 30 400 Td <524D> Tj ET ",
        "BT /F 12 Tf 42 400 Td <6F225B57> Tj ET ",
        "BT /F 6 Tf 45 411 Td <304B30933058> Tj ET ",
        "BT /F 12 Tf 66 400 Td <5F8C> Tj ET ",
        "BT /L 12 Tf 20 340 Td (before:) Tj ET ",
        "BT /L 12 Tf 57.36 340 Td (BASE) Tj ET ",
        "BT /L 8 Tf 57.36 355 Td (ABC) Tj ET ",
        "BT /L 12 Tf 89.38 340 Td (tail) Tj ET"
    ));
    let matching: Vec<_> = xml
        .split("</w:p>")
        .filter(|paragraph| paragraph.contains("<w:ruby>"))
        .collect();
    assert_eq!(matching.len(), 2, "{xml}");
    for (paragraph, (before, base, guide, after)) in matching.iter().zip([
        ("前", "漢字", "かんじ", "後"),
        ("before:", "BASE", "ABC", "tail"),
    ]) {
        let (prefix, ruby) = paragraph.split_once("<w:ruby>").unwrap();
        let (ruby, suffix) = ruby.split_once("</w:ruby>").unwrap();
        let (_, guide_xml) = ruby.split_once("<w:rt>").unwrap();
        let (guide_xml, base_xml) = guide_xml.split_once("</w:rt>").unwrap();
        let (_, base_xml) = base_xml.split_once("<w:rubyBase>").unwrap();
        assert!(prefix.contains(before) && suffix.contains(after));
        assert!(guide_xml.contains(guide) && base_xml.contains(base));
        assert_eq!(xml.matches(&format!(">{guide}<")).count(), 1);
    }
}

/// 本文末尾の上付きや注記は、親文字の中央に重ならない限り普通の文字のまま残す。
#[test]
fn superscript_and_independent_note_keep_their_text() {
    let xml = document_xml(concat!(
        "BT /L 12 Tf 20 340 Td (before:) Tj ET ",
        "BT /L 12 Tf 57.36 340 Td (BASE) Tj ET ",
        "BT /L 8 Tf 88 345 Td (ABC) Tj ET ",
        "BT /L 12 Tf 110 340 Td (tail) Tj ET ",
        "BT /F 6 Tf 30 290 Td <3042> Tj ET"
    ));
    assert!(!xml.contains("<w:ruby>"));
    assert!(xml.contains("ABC") && xml.contains('あ'));
}
