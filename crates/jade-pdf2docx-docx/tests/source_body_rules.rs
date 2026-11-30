//! 本文を分ける独立した横罫線を、元の用紙位置で再現する。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use jade_pdf2docx_parser::parse_pdf_bytes;
use std::io::{Cursor, Read};

#[allow(dead_code)]
#[path = "support/pdf_builders.rs"]
mod fixture;

/// 横罫と前後の本文を持つ正式なページを生成する。
fn source(paint: &str) -> String {
    let content = format!(
        "BT /F1 16 Tf 40 380 Td (Before) Tj ET\n{paint}\nBT /F1 16 Tf 40 342 Td (After) Tj ET"
    );
    fixture::pdf_with_page(&content, true, 440, 440)
}

/// 公開変換の結果からWord本文XMLを取得する。
fn document(source: &str) -> String {
    let archive =
        convert_minimum_pdf_bytes_to_docx_bytes("body-rule.pdf", source.as_bytes()).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 独立した色付きの横罫をページ座標の図形にし、前後の段落を編集可能なまま保つ。
#[test]
fn body_separator_keeps_original_endpoints_and_paint() {
    let source = source(".2 .4 .6 RG 1.5 w 40 365 m 233 365 l S");
    let parsed = parse_pdf_bytes("body-rule.pdf", source.as_bytes()).unwrap();
    assert!(
        parsed.graphics.iter().any(|line| {
            line.bounds.x0 == 40. && line.bounds.x1 == 233. && line.bounds.y0 == 365.
        })
    );
    let xml = document(&source);
    for token in [
        "<wp:posOffset>508000</wp:posOffset>",
        "<wp:posOffset>952500</wp:posOffset>",
        "cx=\"2451100\"",
        "val=\"336699\"",
        "<a:ln w=\"19050\"",
        "behindDoc=\"1\"",
        "<w:t xml:space=\"preserve\">Before</w:t>",
        "<w:t xml:space=\"preserve\">After</w:t>",
    ] {
        assert!(xml.contains(token), "missing {token}");
    }
    assert_eq!(xml.matches("<wp:anchor ").count(), 1);
    assert!(!xml.contains("<w:tbl>"));
}

/// 下線、未確認の破線、クリップされる線を独立した本文罫へ格上げしない。
#[test]
fn non_separator_paints_keep_their_existing_representation() {
    for paint in [
        "40 379 m 88 379 l S",
        "[2 2] 0 d 40 365 m 233 365 l S",
        "q 100 350 40 30 re W n 40 365 m 233 365 l S Q",
        "40 365 m 233 365 l S q 1 g 38 362 200 6 re f Q",
    ] {
        assert!(!document(&source(paint)).contains("<wp:anchor "), "{paint}");
    }
}
