use std::io::{Cursor, Read};

use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;

mod support;

/// 中段の罫線の描画状態だけを変えて同じ表を出力する。
fn table(middle_state: &str, overlay: &str, resources: &str) -> String {
    let content = format!(
        "0.5 w 20 160 m 180 160 l S 20 100 m 180 100 l S
        20 100 m 20 160 l S 100 100 m 100 160 l S 180 100 m 180 160 l S
        q {middle_state} 20 130 m 180 130 l S Q {overlay}
        BT /F1 10 Tf 1 0 0 1 25 146 Tm (Head) Tj ET
        BT /F1 10 Tf 1 0 0 1 105 146 Tm (Value) Tj ET
        BT /F1 10 Tf 1 0 0 1 25 116 Tm (Alpha) Tj ET
        BT /F1 10 Tf 1 0 0 1 105 116 Tm (Beta) Tj ET"
    );
    let source =
        support::pdf_builders::pdf_with_page_resources(&content, true, 200, 200, resources);
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("dashed.pdf", source.as_bytes())
        .expect("表を変換できる");
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    assert!(xml.contains("<w:tbl>"), "{xml}");
    assert!(xml.contains("<w:top w:val=\"single\""), "{xml}");
    xml
}

/// 表の中央に重なりのない破線を置くと、その辺だけをWordの破線罫線にする。
#[test]
fn dashed_middle_rule_becomes_a_word_cell_border() {
    for (solid, expected) in [("", true), ("20 130 m 180 130 l S", false)] {
        let xml = table("[2 2] 0 d", solid, "");
        assert_eq!(
            xml.contains("<w:bottom w:val=\"dashed\""),
            expected,
            "{xml}"
        );
    }
}

/// ExtGStateによる破線指定・維持・解除をWordの罫線へ反映する。
#[test]
fn resource_dash_matches_the_equivalent_content_operator() {
    let resources =
        "/ExtGState << /Dashed << /D [[2 2] 0] >> /Neutral << /ca 1 >> /Solid << /D [[] 0] >> >>";
    let dashed = table("[2 2] 0 d", "", resources);
    assert_eq!(table("/Da#73hed gs", "", resources), dashed);
    assert_eq!(table("[2 2] 0 d /Neutral gs", "", resources), dashed);
    let solid = table("[] 0 d", "", resources);
    assert_ne!(dashed, solid);
    assert_eq!(table("[2 2] 0 d /Solid gs", "", resources), solid);
}

/// ExtGStateの線幅と破線を、同じwとd命令で描いたWordのセル罫線と照合する。
#[test]
fn resource_width_matches_the_equivalent_content_operator() {
    for (entry, operator, style) in [("", "", "single"), ("/D [[2 2] 0]", "[2 2] 0 d", "dashed")] {
        let resources = format!("/ExtGState << /Wide << /LW 1.5 {entry} >> >>");
        let expected = table(&format!("1.5 w {operator}"), "", &resources);
        assert!(expected.contains(&format!("<w:bottom w:val=\"{style}\" w:sz=\"12\"")));
        assert_eq!(table("/Wide gs", "", &resources), expected);
    }
}
