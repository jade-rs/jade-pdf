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

/// 共通の副目盛りと、間隔が異なる主目盛りを持つ原本を作る。
fn unequal_scales(frame: bool, right_mark: bool) -> String {
    let mut body = String::from("BT /F1 12 Tf 52 734 Td (Unequal source scales) Tj ET\n");
    if frame {
        body.push_str(".9 w 52 585 m 602 585 l S 52 699 m 602 699 l S 306 584.5 m 306 699 l S\n");
    }
    body.push_str(".55 G .45 w\n");
    for (x, levels, label) in [
        (312, &[600, 608, 616, 635, 654, 673][..], 81003),
        (450, &[600, 608, 616, 625, 644, 663, 682][..], 82003),
    ] {
        for y in levels {
            writeln!(body, "{x} {y} m {} {y} l S", x + 126).unwrap();
        }
        writeln!(body, "BT /F1 7 Tf {} 623 Td ({label}) Tj ET", x + 129).unwrap();
    }
    body.push_str(".08 .55 .31 RG 1 w 314 628 m 339 651 375 630 420 661 c S\n");
    if right_mark {
        body.push_str(".24 .32 .75 RG 1 w 452 628 m 477 651 513 630 558 661 c S\n");
    }
    body.push_str("BT /F1 11 Tf 52 570 Td (Following paragraph) Tj ET\n");
    pdf_builders::pdf_with_page(&body, true, 612, 792)
}

/// 公開のバイト変換からWord本文のXMLを読む。
fn unequal_scales_xml(frame: bool, right_mark: bool) -> String {
    let source = unequal_scales(frame, right_mark);
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("scales.pdf", source.as_bytes()).unwrap();
    let mut package = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    package
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 同じ枠の両方のグラフと目盛りを対応するページ座標に置く。
#[test]
fn independently_scaled_charts_keep_both_plots_and_labels() {
    let xml = unequal_scales_xml(true, true);
    assert_eq!(xml.matches("<wpg:wgp>").count(), 1);
    assert_eq!(xml.matches("<a:cubicBezTo>").count(), 2);
    for color in ["148C4F", "3D52BF"] {
        assert!(xml.contains(&format!("<a:srgbClr val=\"{color}\"")));
    }
    for label in [
        "Unequal source scales",
        "81003",
        "82003",
        "Following paragraph",
    ] {
        let label_text = format!(">{label}</w:t>");
        let paragraph = xml
            .split("</w:p>")
            .find(|p| p.contains(&label_text))
            .expect(label);
        assert!(paragraph.contains("<w:pPr><w:framePr "), "{paragraph}");
    }
}

/// 共通枠または片側のデータが確認できない場合、罫線をグラフとして復元しない。
#[test]
fn independent_scales_require_a_shared_frame_and_data_in_both_plots() {
    for (frame, right_mark) in [(false, true), (true, false)] {
        let xml = unequal_scales_xml(frame, right_mark);
        assert!(!xml.contains("<wpg:wgp>"), "{frame} {right_mark}");
        assert!(!xml.contains("<w:framePr "), "{frame} {right_mark}");
        assert!(xml.contains("Following paragraph"));
    }
}

/// ラベルを一つのTJにまとめ、罫線だけの対照も当該描画命令のまま作る。
fn chart_label_spacing(with_data: bool) -> String {
    let mut body = String::from("BT /F1 12 Tf 52 730 Td (Chart overview) Tj ET\n0.55 G 0.5 w\n");
    for (left, right) in [(310, 420), (454, 564)] {
        for y in (604..=668).step_by(16) {
            writeln!(body, "{left} {y} m {right} {y} l S").unwrap();
        }
    }
    if with_data {
        body.push_str(".08 .55 .31 RG 1.5 w 313 629 m 332 657 365 620 390 645 c 415 661 l S\n");
        body.push_str(".24 .32 .75 RG 1 w 457 618 m 479 654 513 620 560 657 c S\n");
    }
    body.push_str(concat!(
        "BT /F1 8 Tf 312 678 Td [(Alpha Chart) -13000 (Beta Chart)] TJ ET\n",
        "BT /F1 6 Tf 463 598 Td [(JAN) -940 (FEB) -1650 (MAR)] TJ ET\n",
        "BT /F1 8 Tf 315 662 Td [(Char) -50 (t)] TJ ET\n",
        "BT /F1 8 Tf 52 661 Td [(Side note) -3500 (still flowing)] TJ ET\n",
        "BT /F1 8 Tf 315 546 Td [(Below both) -6000 (still flowing)] TJ ET\n",
    ));
    pdf_builders::pdf_with_page(&body, true, 612, 792)
}

/// グラフの見出しと月目盛りを、個々の原本X座標を持つ編集可能な段落へ分ける。
#[test]
fn chart_tj_gaps_keep_independent_editable_labels() {
    use jade_pdf2docx_parser::{ParseOptions, parse_pdf_bytes_for_word_with_spacing};

    let source = chart_label_spacing(true);
    let (parsed, spacing) = parse_pdf_bytes_for_word_with_spacing(
        "chart-gaps.pdf",
        source.as_bytes(),
        &ParseOptions::default(),
    )
    .unwrap();
    assert!(!spacing.chart_vectors().is_empty());
    let bytes =
        convert_minimum_pdf_bytes_to_docx_bytes("chart-gaps.pdf", source.as_bytes()).unwrap();
    let mut package = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    package
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();

    for (label, expected_x) in [
        ("Alpha Chart", 312.),
        ("Beta Chart", 458.240),
        ("JAN", 463.),
        ("FEB", 479.974),
        ("MAR", 501.544),
    ] {
        let element = parsed
            .text_elements
            .iter()
            .find(|text| text.text == label)
            .unwrap_or_else(|| panic!("independent source label {label}"));
        assert!(
            (element.bounds.x0 - expected_x).abs() < 0.04,
            "{label}: {:?}",
            element.bounds
        );
        let paragraph = xml
            .split("</w:p>")
            .find(|p| p.contains(&format!(">{label}</w:t>")))
            .unwrap_or_else(|| panic!("editable Word label {label}"));
        let x = (expected_x * 20.0_f32).round() as u32;
        let properties = paragraph
            .split("<w:pPr>")
            .nth(1)
            .unwrap()
            .split("</w:pPr>")
            .next()
            .unwrap();
        assert!(properties.contains("<w:framePr"), "{label}: {properties}");
        assert!(
            properties.contains(&format!("w:x=\"{x}\"")),
            "{label}: {properties}"
        );
    }
    for text in [
        "Chart",
        "Side note still flowing",
        "Below both still flowing",
    ] {
        assert!(
            parsed
                .text_elements
                .iter()
                .any(|element| element.text == text),
            "{text}"
        );
    }

    let control = chart_label_spacing(false);
    let (parsed, spacing) = parse_pdf_bytes_for_word_with_spacing(
        "rules-only.pdf",
        control.as_bytes(),
        &ParseOptions::default(),
    )
    .unwrap();
    assert!(spacing.chart_vectors().is_empty());
    assert!(
        parsed
            .text_elements
            .iter()
            .any(|text| text.text == "Alpha Chart Beta Chart")
    );
}
