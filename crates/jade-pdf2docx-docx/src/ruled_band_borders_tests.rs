//! 見出しの帯の上下の罫線を段落の罫線で写し、字の位置を保つ回帰（官報 0181・0196 の
//! 「官庁報告」を模した自作の入力）。
use super::*;
use docx_rs::BuildXML;
use std::io::{Cursor, Read};

/// 横組みの 1 行の字片。`y0` は字の下端（em 枠の下端）。
fn text(body: &str, x0: f32, y0: f32, font_size: f32) -> ParsedTextElement {
    ParsedTextElement {
        baseline_y: Some(y0),
        page: 0,
        bounds: ParsedBounds {
            x0,
            y0,
            x1: x0 + font_size * body.chars().count() as f32,
            y1: y0 + font_size,
        },
        font_size,
        font_name: None,
        fill_color: None,
        text: body.to_string(),
        source_background: None,
        fill_stroke_width: None,
        font_weight: None,
        underline: None,
        horizontal_scale: None,
    }
}

/// 横の実線。
fn rule(x0: f32, x1: f32, y: f32, stroke_width: f32) -> ParsedGraphicElement {
    ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds {
            x0,
            y0: y,
            x1,
            y1: y,
        },
        stroke_width,
        dashed: false,
    }
}

/// 字の上下 1pt と 3.2pt に、帯の左右の端のそろう二重の線（外が太い）を引いた見出しの帯。
fn banner_rules(x0: f32, x1: f32, em_bottom: f32, em_top: f32) -> Vec<ParsedGraphicElement> {
    vec![
        rule(x0, x1, em_bottom - 3.2, 1.08),
        rule(x0, x1, em_bottom - 1.0, 0.36),
        rule(x0, x1, em_top + 1.0, 0.36),
        rule(x0, x1, em_top + 3.2, 1.08),
    ]
}

/// 本文の行・帯の見出し・本文の行を縦に並べた 1 ページ（縦置き、回転なし）。
fn banner_page(graphics: Vec<ParsedGraphicElement>) -> ParsedDocument {
    ParsedDocument {
        source_diagonals: Vec::new(),
        quality: Default::default(),
        path: "ruled-band-borders.pdf".into(),
        byte_len: 1,
        header: "%PDF-1.7".into(),
        version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
        page_count: 1,
        pages: vec![ParsedPage {
            page_number: 0,
            width: 595.,
            height: 842.,
            rotation: 0,
        }],
        graphics,
        fills: Vec::new(),
        text_elements: vec![
            text("前の段落の本文の行です。", 72., 700., 10.),
            text("官庁報告", 116., 660., 14.),
            text("次の段落の本文の行です。", 72., 620., 10.),
        ],
        image_elements: Vec::new(),
        embedded_fonts: Vec::new(),
        text_preview: String::new(),
    }
}

/// 変換して梱包した DOCX の本文 XML。
fn document_xml(mut parsed: ParsedDocument) -> String {
    let docx =
        build_structured_docx_from_owned_images(&mut parsed, &None, &[], &Default::default())
            .unwrap();
    let mut archive =
        zip::ZipArchive::new(Cursor::new(pack_docx_to_bytes(docx, &[]).unwrap())).unwrap();
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// `needle` を含む段落の `w:pPr`。
fn paragraph_properties<'a>(xml: &'a str, needle: &str) -> &'a str {
    let at = xml.find(needle).expect("paragraph text");
    let start = xml[..at].rfind("<w:pPr>").expect("paragraph properties");
    let end = start + xml[start..].find("</w:pPr>").expect("closed properties");
    &xml[start..end]
}

/// `w:pPr` の属性 `name` の数値。
fn attribute(properties: &str, element: &str, name: &str) -> i32 {
    let start = properties
        .find(&format!("<{element} "))
        .unwrap_or_else(|| panic!("{element} in {properties}"));
    let element = &properties[start..start + properties[start..].find('>').unwrap()];
    let key = format!(" {name}=\"");
    let value = &element[element
        .find(&key)
        .unwrap_or_else(|| panic!("{name} in {element}"))
        + key.len()..];
    value[..value.find('"').unwrap()].parse().unwrap()
}

/// 罫線 1 辺が段落を広げる長さ（twips）。二重線（1/8pt 単位の太さの 3 本分）と罫線の前の空き。
fn border_extent(properties: &str, side: &str) -> i32 {
    attribute(properties, side, "w:sz") * 3 * 20 / 8 + attribute(properties, side, "w:space") * 20
}

#[test]
fn heading_banner_becomes_paragraph_borders_without_moving_text() {
    let plain = document_xml(banner_page(Vec::new()));
    let banded = document_xml(banner_page(banner_rules(91., 211., 660., 674.)));
    let heading = paragraph_properties(&banded, "官庁報告");
    // 帯は二重の線の上下の罫線。帯の左右の端まで引き、行頭は原本の位置に保つ。
    assert!(heading.contains("<w:top w:val=\"double\""), "{heading}");
    assert!(heading.contains("<w:bottom w:val=\"double\""), "{heading}");
    let plain_heading = paragraph_properties(&plain, "官庁報告");
    assert_eq!(
        attribute(heading, "w:ind", "w:left") + attribute(heading, "w:ind", "w:firstLine"),
        attribute(plain_heading, "w:ind", "w:left"),
        "{heading}\n{plain_heading}"
    );
    assert_eq!(attribute(heading, "w:ind", "w:firstLine"), (116 - 91) * 20);
    // 上の罫線が広げる分を見出しの前の空きから、下の罫線の分を次の段落の前の空きから引く。
    assert_eq!(
        attribute(heading, "w:spacing", "w:before") + border_extent(heading, "w:top"),
        attribute(plain_heading, "w:spacing", "w:before")
    );
    let next = paragraph_properties(&banded, "次の段落");
    let plain_next = paragraph_properties(&plain, "次の段落");
    assert_eq!(
        attribute(next, "w:spacing", "w:before") + border_extent(heading, "w:bottom"),
        attribute(plain_next, "w:spacing", "w:before")
    );
}

#[test]
fn heading_banner_frame_spans_the_band_and_rises_by_the_top_border() {
    // 原本の位置に枠で置く横長のページの見出しの帯（官報 0196）。「公」「告」は別の行。
    let page = |graphics| {
        let mut parsed = banner_page(graphics);
        parsed.text_elements = vec![text("公", 300., 527., 14.), text("告", 356., 527., 14.)];
        text_lines_by_page_from_pdf_text_elements(&parsed, &[])
            .remove(0)
            .lines
    };
    let xml = |lines: &[StructuredTextLine]| {
        landscape_positioned_page::paragraphs(lines, 595., 842., &[], |_| false)
            .expect("framed lines")
            .into_iter()
            .map(|(_, paragraph)| String::from_utf8(paragraph.build()).unwrap())
            .collect::<Vec<_>>()
    };
    let banded = xml(&page(banner_rules(275., 395., 527., 541.)));
    let plain = xml(&page(Vec::new()));
    let first = banded
        .iter()
        .position(|paragraph| paragraph.contains("<w:pBdr>"))
        .expect("bordered frame");
    // 罫線は帯の幅の枠に 1 度だけ引き、同じ帯の他の行の枠は元のまま。
    assert_eq!(
        banded
            .iter()
            .filter(|paragraph| paragraph.contains("<w:pBdr>"))
            .count(),
        1
    );
    assert_eq!(attribute(&banded[first], "w:framePr", "w:x"), 275 * 20);
    assert_eq!(attribute(&banded[first], "w:framePr", "w:w"), 120 * 20);
    assert_eq!(
        attribute(&banded[first], "w:framePr", "w:y") + border_extent(&banded[first], "w:top"),
        attribute(&plain[first], "w:framePr", "w:y")
    );
    for (index, (banded, plain)) in banded.iter().zip(&plain).enumerate() {
        if index != first {
            assert_eq!(banded, plain);
        }
    }
}

#[test]
fn single_rules_around_a_table_row_make_a_single_band() {
    // 縦の罫線の無い正誤表の「正　誤」の行（官報 0075）。上下とも 1 本の細い線。
    let graphics = [
        rule(613.0, 789.0, 132.0, 0.36),
        rule(613.0, 789.0, 149.0, 0.36),
    ];
    let band = ruled_bands::band_around(&text("誤", 676.0, 136.0, 9.0), &graphics, &[])
        .expect("errata header band");
    assert!(!band.top.double && !band.bottom.double);
    assert_eq!((band.x0, band.x1), (613.0, 789.0));
}
