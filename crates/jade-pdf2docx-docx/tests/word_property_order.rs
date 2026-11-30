//! 公開変換で生成されたWordの書式が、定義順と元の内容を守ることを確認する。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::io::{Cursor, Read};
use zip::ZipArchive;

#[path = "support/pdf_builders.rs"]
mod pdf_builders;

/// 生成したDOCXのXML部品を取得する。
fn xml_part(package: &mut ZipArchive<Cursor<Vec<u8>>>, name: &str) -> String {
    let mut xml = String::new();
    package
        .by_name(name)
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 生成XMLに含まれる指定要素の内側を取得する。
fn element<'a>(xml: &'a str, name: &str) -> &'a str {
    let (_, start) = xml.split_once(&format!("<w:{name}")).unwrap();
    let (_, body) = start.split_once('>').unwrap();
    body.split_once(&format!("</w:{}>", name.trim_end()))
        .unwrap()
        .0
}

/// 指定した要素が同じ範囲で定義順に並ぶことを確かめる。
fn in_order(xml: &str, names: &[&str]) {
    let positions: Vec<_> = names
        .iter()
        .map(|name| xml.find(&format!("<w:{name}")).unwrap())
        .collect();
    assert!(
        positions.windows(2).all(|p| p[0] < p[1]),
        "{names:?}: {xml}"
    );
}

/// PDFの色やフォントを保ち、Wordの本文・既定書式・設定を定義順に保存する。
#[test]
fn exported_package_orders_word_properties() {
    let source = pdf_builders::pdf_with_page(
        "0.2 0.4 0.6 rg BT /F1 12 Tf 52 734 Td (Schema order sample) Tj ET\n",
        true,
        612,
        792,
    );
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("order.pdf", source.as_bytes()).unwrap();
    let mut package = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let document = xml_part(&mut package, "word/document.xml");
    assert!(document.contains(">Schema order sample</w:t>"));
    let run_props = document
        .split("<w:rPr>")
        .filter_map(|run| run.split_once("</w:rPr>").map(|(props, _)| props))
        .find(|props| props.contains("w:val=\"336699\""))
        .unwrap();
    in_order(run_props, &["rFonts", "color", "sz ", "szCs"]);

    let styles = xml_part(&mut package, "word/styles.xml");
    let default_paragraph = element(&styles, "pPrDefault");
    assert!(!default_paragraph.contains("<w:rPr"), "{default_paragraph}");
    in_order(default_paragraph, &["autoSpaceDE", "autoSpaceDN"]);
    let style = element(&styles, "style ");
    in_order(style, &["name", "qFormat", "pPr", "rPr"]);
    assert!(!element(style, "pPr").contains("<w:rPr"));

    let settings = xml_part(&mut package, "word/settings.xml");
    in_order(&settings, &["zoom", "defaultTabStop", "compat"]);
}
