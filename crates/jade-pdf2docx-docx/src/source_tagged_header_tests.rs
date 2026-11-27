//! 原本の構造木と本文のMCIDが一致した先頭行だけ、編集可能なWord見出しへ渡す。
use super::*;
use std::io::{Cursor, Read};

#[path = "../../../tests/support/tagged_table_pdf.rs"]
mod fixture;
use fixture::pdf as source;

/// bytes解析から原本表の復元・製品梱包まで通し、Word本文を読む。
fn output(tagged: bool, header_row: usize, duplicate_mcid: bool) -> String {
    let bytes = source(tagged, header_row, duplicate_mcid);
    let parsed = jade_pdf2docx_parser::parse_pdf_bytes("owned-tagged-table.pdf", &bytes).unwrap();
    assert_eq!(
        parsed.source_table_header_rows.len(),
        usize::from(tagged && header_row == 0 && !duplicate_mcid),
        "header IR: {:?}",
        parsed.source_table_header_rows
    );
    word_xml(&parsed)
}

/// 解析済み原本を同じ製品builderと梱包へ渡し、Word本文を取得する。
fn word_xml(parsed: &ParsedDocument) -> String {
    let tables = infer_positioned_tables_from_pdf_graphics(parsed);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].table.rows.len(), 3);
    let docx =
        build_structured_docx_from_parsed(parsed, &Some(tables[0].table.clone()), &tables).unwrap();
    let bytes = package::pack_docx_to_bytes(docx, &parsed.embedded_fonts).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    assert_eq!(xml.matches("<w:tbl>").count(), 1);
    xml
}

/// 同じページの明示MCIDが全セルへ一意に結び付く、先頭TH行だけを見出しにする。
#[test]
fn source_tagged_header_reaches_the_packaged_word_table() {
    let xml = output(true, 0, false);
    assert_eq!(xml.matches("<w:tblHeader").count(), 1, "{xml}");
    let rows = xml.split("<w:tr>").skip(1).collect::<Vec<_>>();
    assert!(rows[0].contains("<w:tblHeader"));
    assert!(rows[1..].iter().all(|r| !r.contains("<w:tblHeader")));
}

/// 本文や無所属の構造木から、見出しを発明しない。
#[test]
fn source_tagged_header_is_absent_without_catalog_ownership() {
    assert!(!output(false, 0, false).contains("<w:tblHeader"));
}

/// 後ろにあるTH行を先頭の繰り返し見出しへ読み替えない。
#[test]
fn source_tagged_header_does_not_promote_a_later_row() {
    assert!(!output(true, 1, false).contains("<w:tblHeader"));
}

/// 同じページに重複したMCIDがあれば、片方を任意に選んで見出しにしない。
#[test]
fn source_tagged_header_rejects_ambiguous_content_ids() {
    assert!(!output(true, 0, true).contains("<w:tblHeader"));
}

/// 公開IRの非有限座標や隣セルへはみ出した根拠から、見出し対応を作らない。
#[test]
fn source_tagged_header_rejects_invalid_source_geometry() {
    for x in [f32::NAN, 20.] {
        let mut parsed =
            jade_pdf2docx_parser::parse_pdf_bytes("owned-tags.pdf", &source(true, 0, false))
                .unwrap();
        parsed.source_table_header_rows[0].cells[0][0].bounds.x0 = x;
        assert!(!word_xml(&parsed).contains("<w:tblHeader"), "x={x}");
    }
}

/// 確認済みbaselineがセル内なら、inkではないem概算矩形の上端を文字越境と混同しない。
#[test]
fn source_tagged_header_uses_the_confirmed_baseline_with_rough_bounds() {
    let bytes = fixture::pdf_with(true, 0, false, |objects| {
        let body = objects[4]
            .split_once("\nstream\n")
            .unwrap()
            .1
            .strip_suffix("endstream")
            .unwrap();
        let content = body.replace("12 Tf", "24 Tf");
        objects[4] = format!(
            "<< /Length {} >>\nstream\n{content}endstream",
            content.len()
        );
    });
    let parsed = jade_pdf2docx_parser::parse_pdf_bytes("owned-em-bounds.pdf", &bytes).unwrap();
    let header = &parsed.source_table_header_rows[0].cells[0][0];
    assert_eq!(header.baseline_y, Some(140.));
    assert!(header.bounds.y1 > 160.);
    assert_eq!(word_xml(&parsed).matches("<w:tblHeader").count(), 1);
}
