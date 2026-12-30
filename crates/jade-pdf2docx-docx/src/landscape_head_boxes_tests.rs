//! 横長のページの柱を原本の位置のテキストボックスへ移す処理のテスト。
use super::*;
use crate::ParsedBounds;

/// 柱の字片（下端 `start` から上端 `end`、baseline は x = 51.6）。
fn piece(text: &str, size: f32, start: f32, end: f32) -> ParsedTextElement {
    ParsedTextElement {
        source_background: None,
        baseline_y: None,
        page: 0,
        bounds: ParsedBounds {
            x0: 51.6 - size,
            y0: start,
            x1: 51.6,
            y1: end,
        },
        font_size: size,
        font_weight: None,
        fill_stroke_width: None,
        font_name: None,
        fill_color: None,
        text: text.into(),
        underline: None,
        horizontal_scale: None,
    }
}

/// 組んだ字の始まりの位置（字の送りの見積もりと字間から求める）。
fn starts(content: &str) -> Vec<(char, f32)> {
    let (mut at, mut starts) = (0.0, Vec::new());
    for run in content.split("<w:r>").skip(1) {
        let number = |key: &str| {
            run.split_once(key)
                .and_then(|(_, rest)| rest.split_once('"'))
                .map_or(0.0, |(value, _)| value.parse::<f32>().unwrap())
        };
        let (size, spacing) = (
            number("<w:sz w:val=\"") / 2.0,
            number("<w:spacing w:val=\"") / 20.0,
        );
        let text = run.split_once("<w:t").unwrap().1.split_once('>').unwrap().1;
        for c in text.split_once("</w:t>").unwrap().0.chars() {
            starts.push((c, at));
            at += if c == ' ' {
                THIN_SPACE_PT
            } else {
                char_ems(c) * size
            } + spacing;
        }
    }
    starts
}

/// 一つの描画でつながった「8年10月2日金曜日」も、数字は全角、数字と和字の境は四分、残りの空きは
/// 曜日の前にあるとみて、原本の位置に置く（官報 0319）。
#[test]
fn one_long_piece_keeps_every_character_near_its_source_position() {
    let texts = [piece("8年10月2日金曜日", 10.0, 0.0, 135.0)];
    let mut heads = RunningHeads::default();
    heads.record(0, 595.0, &texts.iter().collect::<Vec<_>>());
    let style = r#"<w:sz w:val="20"/>"#;
    let chars = "8年10月2日金曜日"
        .chars()
        .map(|c| (c, style))
        .collect::<Vec<_>>();
    let content = paragraph(&heads.pages[&0], &chars, 360).unwrap();
    let found = starts(&content)
        .into_iter()
        .filter(|(c, _)| *c != ' ')
        .collect::<Vec<_>>();
    let expected = [0.0, 12.5, 25.0, 35.0, 47.5, 60.0, 72.5, 105.0, 115.0, 125.0];
    assert_eq!(found.len(), expected.len());
    for ((c, at), expected) in found.iter().zip(expected) {
        assert!(
            (at - expected).abs() < 0.5,
            "{c} at {at}, source {expected}: {content}"
        );
    }
}

/// 官報 0601 の柱の一部。
fn heads() -> RunningHeads {
    let texts = [
        piece("官", 12.0, 267.5, 279.5),
        piece("57", 10.0, 47.5, 57.5),
        piece("令和", 10.0, 87.5, 107.5),
        piece("8", 10.0, 110.0, 115.0),
        piece("年", 10.0, 117.5, 127.5),
    ];
    let mut heads = RunningHeads::default();
    heads.record(0, 595.0, &texts.iter().collect::<Vec<_>>());
    heads
}

const HEAD_PROPERTIES: &str = r#"<w:pPr><w:spacing w:line="240" w:lineRule="exact"/></w:pPr>"#;
const SECTION: &str = r#"<w:sectPr><w:pgSz w:w="16840" w:h="11900"/></w:sectPr>"#;

/// 柱の段落（空白を挟む run）。
fn head_paragraph() -> String {
    format!(
        concat!(
            r#"<w:p>{}<w:r><w:rPr><w:sz w:val="20"/></w:rPr><w:t xml:space="preserve">57 令和 8</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:sz w:val="20"/><w:u w:val="single"/></w:rPr><w:t> 年</w:t></w:r>"#,
            r#"<w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t> 官</w:t></w:r></w:p>"#,
        ),
        HEAD_PROPERTIES
    )
}

/// 本文 `body` の 1 ページの文書へ柱を移した結果。
fn applied(body: &str) -> String {
    let mut xml = format!("<w:document><w:body>{body}{SECTION}</w:body></w:document>").into_bytes();
    apply(&mut xml, &heads(), 1).unwrap();
    String::from_utf8(xml).unwrap()
}

/// 要素 `w:t` の字をつなぐ。
fn text(xml: &str) -> String {
    xml.split("<w:t>")
        .skip(1)
        .filter_map(|rest| rest.split_once("</w:t>"))
        .map(|(text, _)| text)
        .collect()
}

#[test]
fn a_left_margin_head_moves_to_an_upward_text_box_at_its_source_position() {
    let xml = applied(&format!(
        "{}<w:p><w:r><w:t>本文</w:t></w:r></w:p>",
        head_paragraph()
    ));
    assert!(xml.contains(r#"vert="vert270""#), "{xml}");
    // 12pt の字の行は 18pt で、baseline は箱の左端から 14.4pt。箱の下端は柱の始まり。
    let x = pdf_points_to_emu(51.6 - 14.4).unwrap();
    assert!(
        xml.contains(&format!("<wp:posOffset>{x}</wp:posOffset>")),
        "{xml}"
    );
    let value = |key: &str| -> i32 {
        let rest = xml.split_once(key).unwrap().1;
        rest[..rest.find(|c: char| !c.is_ascii_digit()).unwrap()]
            .parse()
            .unwrap()
    };
    let top = xml.split("<wp:positionV").nth(1).unwrap();
    let top: i32 = top
        .split("posOffset>")
        .nth(1)
        .unwrap()
        .trim_end_matches("</wp:")
        .parse()
        .unwrap();
    assert_eq!(
        top + value(r#"" cy=""#),
        pdf_points_to_emu(595.0 - 47.5).unwrap()
    );
    // 字は続けて並べ、離れた字片は前の字の字間で原本の位置に置く。
    let content = xml.split_once("<w:txbxContent>").unwrap().1;
    let content = content.split_once("</w:txbxContent>").unwrap().0;
    assert_eq!(text(content), "57令和8年官");
    assert!(!xml.contains("<w:tab"), "{xml}");
    // 「年」の後は「官」の始まりの 267.5 まで 140pt。
    assert!(
        content.contains(r#"<w:spacing w:val="2800"/>"#),
        "{content}"
    );
    // 字の書式は変えない。
    assert_eq!(xml.matches("<w:u ").count(), 1);
}

#[test]
fn the_emptied_line_keeps_its_height_so_the_body_does_not_move() {
    let xml = applied(&head_paragraph());
    assert!(
        xml.contains(&format!("<w:p>{HEAD_PROPERTIES}<w:r><mc:AlternateContent>")),
        "{xml}"
    );
    assert!(
        xml.contains(&format!("</mc:AlternateContent></w:r></w:p>{SECTION}")),
        "{xml}"
    );
}

#[test]
fn a_head_inside_a_table_is_anchored_outside_it() {
    let xml = applied(&format!(
        "<w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl><w:p><w:r><w:t>本文</w:t></w:r></w:p>",
        head_paragraph()
    ));
    let table_end = xml.find("</w:tbl>").unwrap();
    assert!(xml.find("<wp:anchor").unwrap() > table_end, "{xml}");
    assert!(
        xml[..table_end].contains(&format!("{HEAD_PROPERTIES}</w:p>")),
        "{xml}"
    );
}

#[test]
fn a_first_line_that_is_not_the_head_stays() {
    let body = "<w:p><w:r><w:t>本文</w:t></w:r></w:p>".to_owned() + &head_paragraph();
    assert!(!applied(&body).contains("<wp:anchor"));
}

/// 柱の段落やその前の段落に付いたテキストボックスの中の字は、柱の字に数えずそのまま残す
/// （官報 0529 の様式の表題）。
#[test]
fn text_boxes_around_the_head_line_are_kept_apart() {
    let form = "<w:r><w:drawing><w:txbxContent><w:p><w:r><w:t>備考</w:t></w:r></w:p></w:txbxContent></w:drawing></w:r>";
    let head = head_paragraph();
    let carrying = head.replacen("</w:p>", &format!("{form}</w:p>"), 1);
    for body in [format!("<w:p>{form}</w:p>{head}"), carrying] {
        let xml = applied(&body);
        assert_eq!(xml.matches("<wp:anchor").count(), 1, "{xml}");
        assert_eq!(xml.matches(form).count(), 1, "{xml}");
    }
}
