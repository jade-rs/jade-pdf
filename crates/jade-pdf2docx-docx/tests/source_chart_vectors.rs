//! 原本のグラフを、用紙の後ろに置いたWord編集可能な図形として確認する。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use std::fmt::Write as _;
use std::io::{Cursor, Read};

#[path = "support/pdf_builders.rs"]
mod pdf_builders;

/// 同一用紙で、有効・clip表示外・別領域のpaintを識別できる原本を作る。
fn source() -> String {
    let mut body =
        String::from("BT /F1 12 Tf 50 730 Td (Body stays editable) Tj ET\n0.55 G 0.5 w\n");
    for (left, right) in [(310, 420), (454, 564)] {
        for y in (604..=668).step_by(16) {
            writeln!(body, "{left} {y} m {right} {y} l S").unwrap();
        }
    }
    body.push_str(concat!(
        "q 310 604 110 64 re W n 1 j 1 J\n",
        ".73 .75 .77 rg 313 607 m 313 625 l 350 640 l 414 654 l 414 607 l h f\n",
        ".08 .55 .31 RG 1.5 w 313 629 m 332 657 365 620 390 645 c 415 661 l S\n",
        "q 325 610 4 12 re W n .2 .42 .68 rg 322 609 6 20 re f Q\n",
        "q 310 604 110 44 re W n 1 0 1 rg 315 651 8 4 re f Q Q\n",
        "1 0 0 rg 45 620 9 14 re f\n",
        "BT /F1 12 Tf 50 545 Td (Following body) Tj ET\n",
    ));
    pdf_builders::pdf_with_page(&body, true, 612, 792)
}

/// 色のある編集可能な図形と、そのページ座標を公開変換の出力で確認する。
#[test]
fn visible_chart_paints_are_editable_page_drawings() {
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("chart.pdf", source().as_bytes()).unwrap();
    let mut package = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert!(
        !package
            .file_names()
            .any(|name| name.starts_with("word/media/"))
    );
    let mut xml = String::new();
    package
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    for expected in [
        "<a:cubicBezTo>",
        "val=\"148C4F\"",
        "val=\"BABFC4\"",
        "val=\"336BAD\"",
        "behindDoc=\"1\"",
        "Body stays editable",
        "Following body",
        "<wp:posOffset>3937000</wp:posOffset>",
        "<wpg:wgp>",
        "<a:off x=\"38100\"",
        "<a:path w=\"38100\" h=\"152400\" fill=\"norm\" stroke=\"0\">",
    ] {
        assert!(xml.contains(expected), "missing {expected}");
    }
    assert_eq!(xml.matches("<wp:anchor ").count(), 1);
    for excluded in ["FF00FF", "FF0000"] {
        assert!(
            !xml.contains(&format!("<a:srgbClr val=\"{excluded}\"")),
            "unexpected chart paint {excluded}"
        );
    }
    assert!(!xml.contains("_JadePdfChart_"));
}

/// グリッドのみの同じ入力からは新しい図形を生成しない。
#[test]
fn grid_rules_alone_do_not_add_a_chart_group() {
    let mut body = String::from("BT /F1 12 Tf 50 730 Td (Unchanged body) Tj ET\n0.55 G 0.5 w\n");
    for (left, right) in [(310, 420), (454, 564)] {
        for y in (604..=668).step_by(16) {
            writeln!(
                body,
                "{left} {y} m {right} {y} l S {left} {y} {} .5 re f",
                right - left
            )
            .unwrap();
        }
    }
    let source = pdf_builders::pdf_with_page(&body, true, 612, 792);
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("grid.pdf", source.as_bytes()).unwrap();
    let mut package = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    package
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    assert!(!xml.contains("<wpg:wgp>"));
    assert!(xml.contains("Unchanged body"));
}
