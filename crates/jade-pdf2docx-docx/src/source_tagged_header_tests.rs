//! 原本の構造木と本文のMCIDが一致した先頭行だけ、編集可能なWord見出しへ渡す。
use super::*;
use std::io::{Cursor, Read};

/// xref・ParentTreeを持つ二列三行の所有PDFを、保存fixtureなしで作る。
fn source(tagged: bool, header_row: usize, duplicate_mcid: bool) -> Vec<u8> {
    let mut content = String::from(
        "0.5 w 40 40 m 240 40 l S 40 80 m 240 80 l S 40 120 m 240 120 l S 40 160 m 240 160 l S 40 40 m 40 160 l S 140 40 m 140 160 l S 240 40 m 240 160 l S\n",
    );
    for (i, text) in ["Hleft", "Hright", "Aleft", "Aright", "Bleft", "Bright"]
        .iter()
        .enumerate()
    {
        let mcid = if duplicate_mcid && i == 1 { 0 } else { i };
        content.push_str(&format!(
            "/P << /MCID {mcid} >> BDC BT /F1 12 Tf 1 0 0 1 {} {} Tm ({text}) Tj ET EMC\n",
            50 + i % 2 * 100,
            140 - i / 2 * 40
        ));
    }
    let mut objects = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {} >>", if tagged { "/StructTreeRoot 6 0 R /MarkInfo << /Marked true >>" } else { "" }),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R /StructParents 0 >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
        "<< /Type /StructTreeRoot /K 7 0 R /ParentTree 17 0 R >>".into(),
        "<< /Type /StructElem /S /Table /P 6 0 R /K [8 0 R 9 0 R 10 0 R] >>".into(),
    ];
    for row in 0..3 {
        objects.push(format!(
            "<< /Type /StructElem /S /TR /P 7 0 R /Pg 3 0 R /K [{} 0 R {} 0 R] >>",
            11 + row * 2,
            12 + row * 2
        ));
    }
    for i in 0..6 {
        objects.push(format!(
            "<< /Type /StructElem /S /{} /P {} 0 R /K {i} >>",
            if i / 2 == header_row { "TH" } else { "TD" },
            8 + i / 2
        ));
    }
    objects.push("<< /Nums [0 [11 0 R 12 0 R 13 0 R 14 0 R 15 0 R 16 0 R]] >>".into());
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = vec![0];
    for (i, body) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for offset in &offsets[1..] {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    bytes
}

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
    let tables = infer_positioned_tables_from_pdf_graphics(&parsed);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].table.rows.len(), 3);
    eprintln!(
        "header plans {} native {:?}",
        tagged_table_headers::plans(&parsed, &tables).len(),
        tables[0].native_cells
    );
    let docx = build_structured_docx_from_parsed(&parsed, &Some(tables[0].table.clone()), &tables)
        .unwrap();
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
