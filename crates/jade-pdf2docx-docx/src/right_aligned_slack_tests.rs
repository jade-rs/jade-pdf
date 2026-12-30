//! 右寄せの行に、字の送りの丸めで折り返さないだけの余裕を残す回帰。
use super::*;
use docx_rs::BuildXML;

/// 右寄せの行の右の余白は、字面の右端までより字の半分だけ狭くする（官報 1166 など。字面の
/// 長さちょうどの行は、字の送りの丸めで最後の字が次の行へ折り返す）。
#[test]
fn right_aligned_lines_keep_half_a_glyph_of_slack() {
    let line = StructuredTextLine {
        top_y: 500.,
        left_x: 300.,
        right_x: 476.,
        alignment: ParagraphAlignment::Right,
        runs: vec![StructuredTextRun {
            text: "る同条第一項の規定による指定の期限の延長によ".into(),
            style: StructuredTextStyle {
                font_size: 8.0,
                ..StructuredTextStyle::default()
            },
        }],
        split_from_row: false,
        text: "る同条第一項の規定による指定の期限の延長によ".into(),
        tab_baseline: None,
        algorithm_marker_baseline: None,
    };
    let paragraph = position_structured_paragraph(Paragraph::new(), &line, 0.0, Some(530.), None);
    let xml = String::from_utf8(paragraph.build()).unwrap();
    // 530 - 476 - 4 = 50pt = 1000 twips（字の半分の余裕が無ければ 1080 twips）。
    assert!(xml.contains(r#"w:right="1000""#), "{xml}");
}

/// 右寄せと推定された URL だけの行は、原本の左端から左寄せで置く。URL は途中で折り返せず、代わりの
/// フォントの字幅が広いと、右の余白のために折り返して列が 1 つ増える（官報 0434 は 2 つの URL で後の
/// 列が 15pt ずれ、見出しの帯の罫線が字にかかった）。
#[test]
fn a_url_line_starts_at_its_source_edge() {
    let text = "https://www.example.jp/ir/s09674-63ron/";
    let line = StructuredTextLine {
        top_y: 500.,
        left_x: 310.,
        right_x: 460.,
        alignment: ParagraphAlignment::Right,
        runs: vec![StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_size: 8.0,
                ..StructuredTextStyle::default()
            },
        }],
        split_from_row: false,
        text: text.into(),
        tab_baseline: None,
        algorithm_marker_baseline: None,
    };
    let paragraph = position_structured_paragraph(Paragraph::new(), &line, 300., Some(530.), None);
    let xml = String::from_utf8(paragraph.build()).unwrap();
    assert!(xml.contains(r#"w:left="200" w:right="0""#), "{xml}");
    assert!(!xml.contains("w:jc"), "{xml}");
}
