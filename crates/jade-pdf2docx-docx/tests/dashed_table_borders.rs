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
    let xml = document(&content, resources);
    assert!(xml.contains("<w:tbl>"), "{xml}");
    assert!(xml.contains("<w:top w:val=\"single\""), "{xml}");
    xml
}

/// 指定した描画命令から、書換えを加えずWord本文を得る。
fn document(content: &str, resources: &str) -> String {
    let source = support::pdf_builders::pdf_with_page_resources(content, true, 200, 200, resources);
    document_from_pdf(&source)
}

/// 完成したPDFを通常のAPIへ渡してWord本文を読む。
fn document_from_pdf(source: &str) -> String {
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("dashed.pdf", source.as_bytes())
        .expect("表を変換できる");
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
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

/// 閉じる演算子で描いた外枠にも、辺を明記した罫線と同じ表構造と線幅を付ける。
#[test]
fn closed_path_matches_the_editable_table_with_an_explicit_edge() {
    let frame = "1 g 1.5 w 20 100 m 180 100 l 180 160 l 20 160 l";
    let inner = "0.5 w 100 100 m 100 160 l S 20 130 m 180 130 l S
        0 g BT /F1 10 Tf 25 146 Td (Head) Tj ET BT /F1 10 Tf 105 146 Td (Value) Tj ET
        BT /F1 10 Tf 25 116 Td (Alpha) Tj ET BT /F1 10 Tf 105 116 Td (Beta) Tj ET";
    let expected = document(&format!("{frame} 20 100 l S {inner}"), "");
    assert_eq!(expected.matches("<w:tc>").count(), 4);
    assert!(expected.contains("<w:left w:val=\"single\" w:sz=\"12\""));
    for paint in ["h S", "s", "h B", "h B*", "b", "b*"] {
        assert_eq!(
            document(&format!("{frame} {paint} {inner}"), ""),
            expected,
            "{paint}"
        );
    }
}

/// 空の枠に、ページ中央の反対側にある別セルの本文を割り当てない。
#[test]
fn empty_box_does_not_duplicate_text_from_the_opposite_side_of_the_page() {
    let content = "0.75 w 20 20 460 460 re S 20 250 m 480 250 l S
        70 20 m 70 480 l S 100 350 330 35 re S
        BT /F1 10 Tf 25 370 Td (First) Tj ET BT /F1 10 Tf 75 295 Td (Top) Tj ET
        BT /F1 10 Tf 25 125 Td (Second) Tj ET BT /F1 10 Tf 110 125 Td (MirrorOnly) Tj ET";
    let source = support::pdf_builders::pdf_with_page_resources(content, true, 500, 500, "");
    let xml = document_from_pdf(&source);
    assert!(xml.contains("<w:tbl>"));
    assert_eq!(xml.matches(">MirrorOnly</w:t>").count(), 1);
}

/// 座標変換から得た縦横の線幅を、直接指定したWordセル罫線と照合する。
#[test]
fn transformed_frame_matches_explicit_vertical_and_horizontal_widths() {
    let direct = "2.25 w 72.25 590.25 m 272.25 590.25 l S 72.25 650.25 m 272.25 650.25 l S
        1.5 w 72.25 590.25 m 72.25 650.25 l S 272.25 590.25 m 272.25 650.25 l S";
    let transformed = "q 2 0 0 3 72.25 590.25 cm 0.75 w 0 0 m 100 0 l S 0 20 m 100 20 l S
        0 0 m 0 20 l S 100 0 m 100 20 l S Q";
    let inner = "0.5 w 171.75 590.25 m 171.75 650.25 l S 72.25 620.75 m 272.25 620.75 l S
        BT /F1 10 Tf 82 633 Td (Alpha) Tj ET BT /F1 10 Tf 82 603 Td (Beta) Tj ET
        BT /F1 10 Tf 182 603 Td (Control) Tj ET";
    let convert = |frame| {
        let source = support::pdf_builders::pdf_with_page_resources(
            &format!("{frame} {inner}"),
            true,
            612,
            792,
            "",
        );
        document_from_pdf(&source)
    };
    let expected = convert(direct);
    assert!(expected.contains("<w:left w:val=\"single\" w:sz=\"12\""));
    assert!(expected.contains("<w:top w:val=\"single\" w:sz=\"18\""));
    assert_eq!(convert(transformed), expected);
}

/// Resource幅で描いた長方形からも、直接指定した表と同じセル・罫線を生成する。
#[test]
fn rectangle_resource_width_preserves_the_editable_word_table() {
    let resources = "/ExtGState << /Wide << /L#57 1.5 >> >>";
    let strokes_and_text = "72.25 590.25 200 60 re S Q .5 w
        171.75 590.25 m 171.75 650.25 l S 72.25 620.75 m 272.25 620.75 l S
        BT /F1 10 Tf 82 633 Td (Alpha) Tj ET BT /F1 10 Tf 82 603 Td (Beta) Tj ET
        BT /F1 10 Tf 182 603 Td (Control) Tj ET";
    let convert = |stroke| {
        let source = support::pdf_builders::pdf_with_page_resources(
            &format!("q {stroke} {strokes_and_text}"),
            true,
            612,
            792,
            resources,
        );
        document_from_pdf(&source)
    };
    let expected = convert("1.5 w");
    assert_eq!(expected.matches("<w:tc>").count(), 4);
    assert!(expected.contains("<w:left w:val=\"single\" w:sz=\"12\""));
    assert_eq!(convert("/Wide gs"), expected);
}
