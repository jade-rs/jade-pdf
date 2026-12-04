//! 原本タグを公開IRへ渡すときの、所属・表示矩形・MCIDの退行。
use jade_pdf2docx_parser::{ParsedDocument, parse_pdf_bytes};
#[path = "../../../tests/support/tagged_table_pdf.rs"]
mod fixture;

/// 所有PDFのmetadataだけを変え、有効xrefを再生成して製品入口で読む。
fn parse(edit: impl FnOnce(&mut Vec<String>)) -> ParsedDocument {
    parse_pdf_bytes("owned-tags.pdf", &fixture::pdf_with(true, 0, false, edit)).unwrap()
}

/// 先頭に連続する二つの全TH行と、途中で終わる見出し群を区別する。
#[test]
fn leading_header_group_keeps_both_rows() {
    let parsed = parse(|objects| {
        for cell in &mut objects[12..14] {
            *cell = cell.replace("/S /TD", "/S /TH");
        }
    });
    let rows = &parsed.source_table_header_rows;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].cells[0][0].text, "Hleft");
    assert_eq!(rows[1].cells[0][0].text, "Aleft");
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

/// PgをTRから継承し、任意のStructElem Typeの省略も正しく扱う。
#[test]
fn inherited_page_and_optional_structure_type_keep_both_header_cells() {
    let original = parse_pdf_bytes("tags.pdf", &fixture::pdf(true, 0, false)).unwrap();
    let p = parse(|objects| {
        for node in &mut objects[6..16] {
            *node = node.replace("/Type /StructElem", "");
        }
    });
    assert_eq!(
        p.source_table_header_rows,
        original.source_table_header_rows
    );
    let row = &p.source_table_header_rows[0];
    assert_eq!(row.cells.len(), 2);
    assert_eq!(
        row.cells[0]
            .iter()
            .map(|t| t.text.as_str())
            .collect::<String>(),
        "Hleft"
    );
    assert!(row.cells.iter().flatten().all(|text| text.page == 0));
    assert_eq!(p.text_elements, original.text_elements);
}

/// 直接MCRも、同じページ本文のMCIDなら整数Kと同じ文字へ対応する。
#[test]
fn page_content_reference_dictionary_has_the_same_header_text() {
    let p = parse(|objects| {
        objects[10] = objects[10].replace("/K 0", "/K << /Type /MCR /Pg 3 0 R /MCID 0 >>")
    });
    assert_eq!(p.source_table_header_rows.len(), 1);
    assert_eq!(p.source_table_header_rows[0].cells[0][0].text, "Hleft");
}

/// TRに付いた罫線描画だけを除外し、同じ位置に別本文があれば採用しない。
#[test]
fn filled_rule_marked_content_preserves_header_cells() {
    for (drawing, expected) in [
        (Some("40 159.5 200 0.5 re f* 39.5 159.5 0.5 0.5 re f*"), 1),
        (Some("BT /F1 12 Tf 50 145 Td (row level text) Tj ET"), 0),
        (Some("40 100 200 50 re f*"), 0),
        (None, 0),
    ] {
        let parsed = parse(|objects| {
            objects[7] = objects[7].replace("[11 0 R 12 0 R]", "[11 0 R 12 0 R 6]");
            objects[16] = objects[16].replace("16 0 R]]", "16 0 R 8 0 R]]");
            if let Some(drawing) = drawing {
                let content = objects[4]
                    .split_once("stream\n")
                    .unwrap()
                    .1
                    .strip_suffix("endstream")
                    .unwrap();
                let content = format!("{content}/P << /MCID 6 >> BDC {drawing} EMC\n");
                objects[4] = format!(
                    "<< /Length {} >>\nstream\n{content}endstream",
                    content.len()
                );
            }
        });
        assert_eq!(
            parsed.source_table_header_rows.len(),
            expected,
            "{drawing:?}"
        );
        if expected == 1 {
            assert_eq!(parsed.source_table_header_rows[0].cells.len(), 2);
            assert_eq!(parsed.source_table_header_rows[0].cells[0][0].text, "Hleft");
        }
    }
}

/// 同番号の別stream・重複役割・誤った親・循環を、通常本文を失わず拒否する。
#[test]
fn ambiguous_or_cyclic_structure_never_creates_header_metadata() {
    for variant in 0..6 {
        let p = parse(|objects| match variant {
            0 => objects[10] = objects[10].replace("/S /TH", "/S /TH /S /TD"),
            1 => objects[10] = objects[10].replace("/P 8 0 R", "/P 9 0 R"),
            2 => objects[10] = objects[10].replace("/K 0", "/K 2"),
            3 => objects[6] = objects[6].replace("[8 0 R 9 0 R 10 0 R]", "[7 0 R]"),
            4 => {
                objects[10] =
                    objects[10].replace("/K 0", "/K << /Type /MCR /Pg 3 0 R /Stm 5 0 R /MCID 0 >>")
            }
            _ => objects[10] = objects[10].replace("/K 0", "/A << /O /Table /ColSpan 2 >> /K 0"),
        });
        assert!(p.source_table_header_rows.is_empty(), "variant {variant}");
        assert_eq!(p.text_elements.len(), 6, "variant {variant}");
    }
}

/// page treeに属さないPageをPgに指定しても、番号や同じ座標から所有を補わない。
#[test]
fn unowned_page_is_not_a_header_source() {
    let p = parse(|objects| {
        objects.push("<< /Type /Page /MediaBox [0 0 300 200] >>".into());
        objects[10] = objects[10].replace("/K 0", "/Pg 18 0 R /K 0");
    });
    assert_eq!(p.page_count, 1);
    assert!(p.source_table_header_rows.is_empty());
}

/// 種類属性の重複やstream ownerの指定があれば、ページ本文へ読み替えない。
#[test]
fn ambiguous_type_or_stream_owner_is_not_header_evidence() {
    for variant in 0..2 {
        let p = parse(|objects| {
            if variant == 0 {
                objects[5] = objects[5].replace(
                    "/Type /StructTreeRoot",
                    "/Type /StructTreeRoot /Type /Other",
                );
            } else {
                objects[10] = objects[10].replace(
                    "/K 0",
                    "/K << /Type /MCR /Pg 3 0 R /StmOwn 5 0 R /MCID 0 >>",
                );
            }
        });
        assert!(p.source_table_header_rows.is_empty(), "variant {variant}");
    }
}
