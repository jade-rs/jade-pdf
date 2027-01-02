//! 本文に重なる透かしを、本文の行に混ぜず背面に置くことを確認する。
#![cfg(not(target_arch = "wasm32"))]
use jade_pdf2docx_docx::{
    MinimumPdfToDocxRequest, convert_minimum_pdf_bytes_to_docx_bytes, convert_minimum_pdf_to_docx,
};
use std::io::{Cursor, Read};

/// 12行の本文に続けて`extra`を描いたPDFを作る。
fn pdf(extra: &str) -> String {
    let mut content = String::from("BT /F1 10 Tf 14 TL 60 700 Td\n");
    for line in 1..=12 {
        content.push_str(&format!(
            "(Line {line} of the body text continues across most of the page width here.) Tj T*\n"
        ));
    }
    content.push_str("ET\n");
    content.push_str(extra);
    format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /I 6 0 R >> >> >>\nendobj\n4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n6 0 obj\n<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Length 3 >>\nstream\nabc\nendstream\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n",
        content.len()
    )
}

/// `extra`を描いたPDFをbytesのまま変換し、本文partを返す。
fn convert(extra: &str) -> String {
    document(convert_minimum_pdf_bytes_to_docx_bytes("overlay.pdf", pdf(extra).as_bytes()).unwrap())
}

/// `extra`を描いたPDFをファイルから変換し、本文partを返す。
fn convert_file(name: &str, extra: &str) -> String {
    let base = std::env::temp_dir().join(format!("jade-overlay-{}-{name}", std::process::id()));
    convert_source(&base, &pdf(extra))
}

/// PDFを一時ファイルに書いて変換し、本文partを返す。
fn convert_source(base: &std::path::Path, source: &str) -> String {
    let (input, output) = (base.with_extension("pdf"), base.with_extension("docx"));
    std::fs::write(&input, source).unwrap();
    convert_minimum_pdf_to_docx(&MinimumPdfToDocxRequest {
        input_pdf_path: input.clone(),
        output_docx_path: output.clone(),
        ocr_text_lines: None,
        ocr_table: None,
        clean_output: true,
    })
    .unwrap();
    let docx = std::fs::read(&output).unwrap();
    std::fs::remove_file(input).unwrap();
    std::fs::remove_file(output).unwrap();
    document(docx)
}

/// DOCXの本文partを読む。
fn document(docx: Vec<u8>) -> String {
    let mut xml = String::new();
    zip::ZipArchive::new(Cursor::new(docx))
        .unwrap()
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 描画の部分を除いた本文の文字を返す。
fn body(xml: &str) -> String {
    let mut text = String::new();
    for (index, part) in xml.split("<w:drawing>").enumerate() {
        let part = if index == 0 {
            part
        } else {
            part.split_once("</w:drawing>").unwrap().1
        };
        for run in part.split("<w:t xml:space=\"preserve\">").skip(1) {
            text.push_str(run.split("</w:t>").next().unwrap());
        }
    }
    text
}

/// 本文に重なる大きな字は背面のテキストボックスになり、本文の行は変わらない。
#[test]
fn text_over_the_body_is_placed_behind_it() {
    let plain = convert("");
    let marked = convert("0.8 g BT /F1 72 Tf 150 600 Td (DRAFT) Tj ET");
    assert_eq!(body(&marked), body(&plain));
    assert!(marked.contains("name=\"PDF overlay text\""));
    assert!(marked.contains(">DRAFT</w:t>"));
    assert!(marked.contains("behindDoc=\"1\""));
}

/// 斜めの透かしは、傾きと半透明の色を保った図形に沿う文字になる。
#[test]
fn slanted_text_keeps_its_angle() {
    let xml = convert("0.8 g BT /F1 72 Tf .7071 .7071 -.7071 .7071 180 540 Tm (DRAFT) Tj ET");
    assert!(xml.contains(">DRAFT</w:t>"), "{xml}");
    assert!(xml.contains("fromWordArt=\"1\""));
    let angle = xml.split("<a:xfrm rot=\"").nth(1).unwrap();
    let angle: f32 = angle.split('"').next().unwrap().parse().unwrap();
    assert!((angle / 60_000.0 - 315.0).abs() < 5.0, "{angle}");
}

/// 本文に重ならない大きな字は、見出しとして本文に残す。
#[test]
fn a_large_heading_stays_in_the_body() {
    let xml = convert("BT /F1 40 Tf 60 760 Td (Heading) Tj ET");
    assert!(!xml.contains("PDF overlay text"));
    assert!(body(&xml).contains("Heading"));
}

/// 行が縁をまたぐ画像は背面に浮かせ、本文と離れた画像は行の間に残す。
#[test]
fn an_image_crossed_by_lines_is_placed_behind_the_body() {
    let crossed = convert("q 120 0 0 100 150 590 cm /I Do Q");
    assert!(crossed.contains("behindDoc=\"1\""));
    assert_eq!(body(&crossed), body(&convert("")));
    let apart = convert("q 120 0 0 100 150 300 cm /I Do Q");
    assert!(!apart.contains("behindDoc=\"1\""));
}

/// 塗りつぶしの矩形は、白抜きの文字が読めるように本文の背面へ描く。細い罫線と白い矩形は描かない。
#[test]
fn filled_boxes_are_drawn_behind_the_body() {
    let xml = convert(
        "0 0.5 1 rg 100 300 80 40 re f 100 280 80 0.5 re f 1 g 300 300 80 40 re f \
         BT /F1 10 Tf 110 315 Td (Reversed) Tj ET",
    );
    assert_eq!(xml.matches("name=\"PDF filled box\"").count(), 1);
    assert!(
        xml.contains("<a:srgbClr val=\"0080FF\"/>") || xml.contains("<a:srgbClr val=\"007FFF\"/>")
    );
    assert!(xml.contains("cx=\"1016000\" cy=\"508000\""));
    assert!(body(&xml).contains("Reversed"));
}

/// 矩形に引いた線は、図形の枠線になる。白い塗りでも塗らない矩形でも、枠線があれば図形を置く。
#[test]
fn outlined_boxes_keep_their_border() {
    // 名前付きの色空間の線、塗りの後に引いた線、塗らない枠、枠の無い白い塗り、切り抜かれた枠の順。
    let xml = convert(
        "/C CS 0.02 0.02 0.02 SCN 2 w 0 0.5 1 rg 180 300 -80 40 re B \
         1 g 300 300 80 40 re B 400 300 60 40 re f 1 0 0 RG 400 300 60 40 re S \
         400 200 60 40 re S 480 300 60 40 re f q 100 200 40 40 re W n 100 200 80 40 re B Q",
    );
    assert_eq!(xml.matches("name=\"PDF filled box\"").count(), 4, "{xml}");
    let line = |color: &str| {
        format!("<a:ln w=\"25400\"><a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill>")
    };
    assert_eq!(xml.matches(&line("050505")).count(), 2, "{xml}");
    assert_eq!(xml.matches(&line("FF0000")).count(), 2, "{xml}");
}

/// 破線の枠は、線分の長さに合う種類の破線になる。
#[test]
fn dashed_boxes_keep_their_dash() {
    let xml = convert(
        "2 w [2 2] 0 d 100 300 60 40 re S [6 4] 0 d 200 300 60 40 re S \
         [10 4] 0 d 300 300 60 40 re S [20 4] 0 d 400 300 60 40 re S \
         [12 2 2 2] 0 d 100 200 60 40 re S",
    );
    for dash in ["sysDot", "sysDash", "dash", "lgDash", "dashDot"] {
        let found = xml
            .matches(&format!("<a:prstDash val=\"{dash}\"/>"))
            .count();
        assert_eq!(found, 1, "{dash}: {xml}");
    }
}

/// 線の色と太さは、同じページの次の命令列でも続く。
#[test]
fn an_outline_keeps_its_pen_across_content_streams() {
    let next = "1 g 100 300 80 40 re B";
    let source = pdf("0 0 1 RG 3 w")
        .replace("/Contents 4 0 R", "/Contents [4 0 R 7 0 R]")
        .replace(
            "trailer",
            &format!(
                "7 0 obj\n<< /Length {} >>\nstream\n{next}\nendstream\nendobj\ntrailer",
                next.len()
            ),
        );
    let xml =
        document(convert_minimum_pdf_bytes_to_docx_bytes("pen.pdf", source.as_bytes()).unwrap());
    assert!(
        xml.contains("<a:ln w=\"38100\"><a:solidFill><a:srgbClr val=\"0000FF\"/>"),
        "{xml}"
    );
}

/// 離れた矩形の中の文字は、タブで矩形の中に置く。
#[test]
fn texts_in_separate_boxes_stay_inside() {
    let xml = convert(
        "0 0.5 1 rg 100 300 80 40 re f 300 300 80 40 re f \
         1 g BT /F1 10 Tf 110 315 Td (First) Tj 200 0 Td (Second) Tj ET",
    );
    let between = xml.split(">First<").nth(1).expect("first text");
    let between = between.split(">Second<").next().unwrap();
    assert!(between.contains("<w:tab"), "{between}");
    assert!(xml.contains("<w:tab w:val=\"left\""), "{xml}");
}

/// 矩形で隠した文字はDOCXのどこにも残さず、矩形の上に後から描いた文字は残す。
#[test]
fn text_covered_by_a_box_is_not_written() {
    let hidden = convert_file(
        "hidden",
        "BT /F1 10 Tf 110 315 Td (Covered) Tj ET 0 g 100 300 80 40 re f \
         1 g BT /F1 10 Tf 110 315 Td (Label) Tj ET",
    );
    assert!(hidden.contains("PDF filled box"));
    assert!(!hidden.contains("Covered"));
    assert!(body(&hidden).contains("Label"));
    let label = convert_file(
        "label",
        "0 g 100 300 80 40 re f 1 g BT /F1 10 Tf 110 315 Td (Label) Tj ET",
    );
    assert!(label.contains("PDF filled box"));
    assert!(body(&label).contains("Label"));
}

/// 本文に重ならない斜めの文字も、行に組まずに原本の向きで置く。
#[test]
fn text_beside_the_body_keeps_its_slant() {
    let xml = convert_file(
        "slanted",
        "BT /F1 12 Tf .9848 -.1736 .1736 .9848 200 300 Tm (Falling) Tj ET",
    );
    let angle = xml.split("<a:xfrm rot=\"").nth(1).unwrap();
    let angle: f32 = angle.split('"').next().unwrap().parse().unwrap();
    assert!((angle / 60_000.0 - 10.0).abs() < 1.0, "{angle}");
    assert_eq!(xml.matches("Falling").count(), 1);
}

/// 斜めの文字しか無い文書は、原本の大きさの空のページに図形だけを置く。
#[test]
fn a_page_with_only_slanted_text_has_no_placeholder() {
    let source = pdf("").replace("(Line", "%(Line").replace(
        "ET\n",
        "ET BT /F1 72 Tf .9 .2 -.2 .9 80 200 Tm (Only) Tj ET\n",
    );
    let base = std::env::temp_dir().join(format!("jade-overlay-{}-only", std::process::id()));
    let xml = convert_source(&base, &source);
    assert!(xml.contains(">Only</w:t>"));
    assert!(!xml.contains("no extractable content"));
    assert!(xml.contains("w:w=\"11900\" w:h=\"16840\""));
}

/// 書き出しの行の右に並ぶ画像は浮かせ、行の間隔を原本のまま保つ。
#[test]
fn a_logo_beside_the_heading_does_not_push_lines_down() {
    let heading = "BT /F1 10 Tf 14 TL 60 780 Td (Office name) Tj T* (Street) Tj T* (City) Tj T* (Phone) Tj ET\n";
    let xml = convert(&format!("{heading}q 60 0 0 50 280 735 cm /I Do Q"));
    assert!(xml.contains("behindDoc=\"1\""));
    assert_eq!(body(&xml), body(&convert(heading)));
}

/// clipで見えない塗りは描かない。
#[test]
fn a_clipped_fill_is_not_drawn() {
    let xml = convert("q 0 0 20 20 re W n 0 0.5 1 rg 100 300 80 40 re f Q");
    assert!(!xml.contains("PDF filled box"));
}

/// 同じ大きさのページが続く文書でも、図形はそれぞれ元のページに置く。
#[test]
fn shapes_stay_on_their_own_page() {
    let page = |number: usize, label: &str| {
        let mut content = String::from("BT /F1 10 Tf 14 TL 60 700 Td\n");
        for line in 1..=12 {
            content.push_str(&format!(
                "(Page {label} line {line} continues across most of the page width.) Tj T*\n"
            ));
        }
        content.push_str(&format!(
            "ET 0.8 g BT /F1 72 Tf 150 600 Td (MARK{label}) Tj ET 0 0.5 1 rg 100 300 80 40 re f"
        ));
        format!(
            "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>\nendobj\n{} 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
            number,
            number + 1,
            number + 1,
            content.len()
        )
    };
    let source = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Count 3 /Kids [4 0 R 6 0 R 8 0 R] >>\nendobj\n3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n{}{}{}trailer\n<< /Root 1 0 R >>\n%%EOF\n",
        page(4, "A"),
        page(6, "B"),
        page(8, "C")
    );
    let xml =
        document(convert_minimum_pdf_bytes_to_docx_bytes("pages.pdf", source.as_bytes()).unwrap());
    let pages: Vec<_> = xml.split("w:type=\"page\"").collect();
    assert_eq!(pages.len(), 3);
    for (page, label) in pages.iter().zip(["A", "B", "C"]) {
        assert!(page.contains(&format!(">MARK{label}</w:t>")), "{label}");
        assert_eq!(page.matches("name=\"PDF filled box\"").count(), 1);
    }
}

/// 罫線に触れる矩形や、塗りの多いページでも、文字を隠す矩形は落とさない。
#[test]
fn a_covering_box_survives_rules_and_crowded_pages() {
    let covered = "BT /F1 10 Tf 110 315 Td (Covered) Tj ET 0 g 100 300 80 40 re f";
    let crowd: String = (0..70)
        .map(|index| format!(" 0 0.5 1 rg {} 100 9 9 re f", 20 + index * 7))
        .collect();
    for (name, extra) in [
        ("ruled", " 0 G 1 w 50 300 m 400 300 l S".to_string()),
        ("crowded", crowd),
    ] {
        let xml = convert_file(name, &format!("{covered}{extra}"));
        assert_eq!(
            xml.matches("<a:srgbClr val=\"000000\"/>").count(),
            1,
            "{name}"
        );
        assert!(!xml.contains("Covered"), "{name}");
    }
}

/// 回転したページでは、表示する用紙の位置に隠す矩形を置く。
#[test]
fn a_covering_box_follows_page_rotation() {
    let covered = "BT /F1 10 Tf 110 315 Td (Covered) Tj ET 0 g 100 300 80 40 re f";
    let base = std::env::temp_dir().join(format!("jade-overlay-{}-rotated", std::process::id()));
    let source = pdf(covered).replace("/MediaBox", "/Rotate 90 /MediaBox");
    let xml = convert_source(&base, &source);
    let shape = xml.split("behindDoc=\"1\"").nth(1).unwrap();
    assert!(!xml.contains("Covered"));
    // 左端から300 pt、上端から100 pt。幅と高さは入れ替わる。
    assert!(shape.contains("<wp:posOffset>3810000</wp:posOffset></wp:positionH>"));
    assert!(shape.contains("<wp:posOffset>1270000</wp:posOffset></wp:positionV>"));
    assert!(shape.contains("cx=\"508000\" cy=\"1016000\""));
}

/// 文字認識を指定した変換でも、隠す矩形と透かしを本文から分けて置く。
#[test]
fn ocr_conversion_keeps_covering_boxes_and_watermarks() {
    let base = std::env::temp_dir().join(format!("jade-overlay-{}-ocr", std::process::id()));
    let (input, output) = (base.with_extension("pdf"), base.with_extension("docx"));
    let extra = "BT /F1 10 Tf 110 315 Td (Covered) Tj ET 0 g 100 300 80 40 re f \
                 0.8 g BT /F1 72 Tf 150 600 Td (DRAFT) Tj ET";
    std::fs::write(&input, pdf(extra)).unwrap();
    jade_pdf2docx_docx::convert_minimum_pdf_to_docx_with_page_ocr(
        &MinimumPdfToDocxRequest {
            input_pdf_path: input.clone(),
            output_docx_path: output.clone(),
            ocr_text_lines: None,
            ocr_table: None,
            clean_output: true,
        },
        &Default::default(),
        |_| panic!("no page needs recognition"),
    )
    .unwrap();
    let xml = document(std::fs::read(&output).unwrap());
    std::fs::remove_file(input).unwrap();
    std::fs::remove_file(output).unwrap();
    assert!(xml.contains("PDF filled box"));
    assert!(!xml.contains("Covered"));
    assert!(!body(&xml).contains("DRAFT"));
    assert!(xml.contains(">DRAFT</w:t>"));
}
