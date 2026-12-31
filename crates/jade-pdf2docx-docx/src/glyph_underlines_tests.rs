use super::*;

/// テスト用の文字片（8pt）。
fn text(font: &str, body: &str, bounds: (f32, f32, f32, f32)) -> ParsedTextElement {
    ParsedTextElement {
        horizontal_scale: None,
        baseline_y: None,
        page: 0,
        bounds: ParsedBounds {
            x0: bounds.0,
            y0: bounds.1,
            x1: bounds.2,
            y1: bounds.3,
        },
        font_size: 8.0,
        font_name: Some(font.to_string()),
        fill_color: None,
        text: body.to_string(),
        source_background: None,
        fill_stroke_width: None,
        font_weight: None,
        underline: None,
    }
}

/// 字の並びだけの文書。
fn document(text_elements: Vec<ParsedTextElement>) -> ParsedDocument {
    ParsedDocument {
        quality: QualityReport::default(),
        path: std::path::PathBuf::new(),
        byte_len: 0,
        header: "%PDF-1.4".into(),
        version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 4 },
        page_count: 1,
        pages: Vec::new(),
        graphics: Vec::new(),
        fills: Vec::new(),
        image_elements: Vec::new(),
        embedded_fonts: Vec::new(),
        text_preview: String::new(),
        text_elements,
        source_diagonals: Vec::new(),
    }
}

/// 描画の分かれ目の分からない文書で線を字に添える。
fn attach(parsed: &mut ParsedDocument) {
    attach_with(parsed, &|_| None);
}

const LINE_FONT: &str = "LACAIM+MFHSLine-W3";
const BODY_FONT: &str = "DFHSMinchoRPro6N-W3";

/// 文字片ごとの本文と下線。
fn styled(parsed: &ParsedDocument) -> Vec<(String, Option<TextUnderline>)> {
    parsed
        .text_elements
        .iter()
        .map(|text| (text.text.clone(), text.underline))
        .collect()
}

/// 横組みの行の末尾の語だけに引いた一重の下線（官報 1179「機構委託金」）は、その語だけを分けて
/// 下線にし、線の字は除く。
#[test]
fn horizontal_glyph_underline_marks_only_the_covered_words() {
    let mut parsed = document(vec![
        text(
            BODY_FONT,
            "未収金、前渡金、機構委託金",
            (139.2, 497.9, 243.2, 506.3),
        ),
        text(
            LINE_FONT,
            &"\u{E005}".repeat(5),
            (203.2, 493.05, 243.2, 500.05),
        ),
        text(
            BODY_FONT,
            "立替金、仮払金、未収収益",
            (139.2, 485.3, 235.2, 493.7),
        ),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("未収金、前渡金、".to_string(), None),
            ("機構委託金".to_string(), Some(TextUnderline::Single)),
            ("立替金、仮払金、未収収益".to_string(), None),
        ]
    );
}

/// 二重の下線の字（U+E02D）は二重の下線になる（官報 1179 の題）。並びの終わりに重ねた 1 字
/// （矩形 8×7pt）も同じ線の一部とし、縦の線の候補にしない。
#[test]
fn double_glyph_underline_becomes_double() {
    let mut parsed = document(vec![
        text(BODY_FONT, "財務諸表目次", (167.2, 523.2, 215.2, 531.8)),
        text(
            LINE_FONT,
            &"\u{E02D}".repeat(6),
            (167.2, 517.77, 215.2, 524.77),
        ),
        text(LINE_FONT, "\u{E02D}", (207.24, 517.77, 215.27, 524.77)),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![("財務諸表目次".to_string(), Some(TextUnderline::Double))]
    );
}

/// 縦書きの列の右の傍線（U+F5A23。線は字の矩形の右端）は、その左の列の覆う字だけを下線にし、
/// 右の列には付けない（官報 1298）。
#[test]
fn vertical_side_line_marks_the_column_on_its_left() {
    let mut parsed = document(vec![
        // 上から 8 字の列。傍線は上の 4 字（y 560–592）だけ。
        text(BODY_FONT, "額の上限を百円と", (440.3, 528.0, 447.9, 592.0)),
        text(
            LINE_FONT,
            &"\u{F5A23}".repeat(4),
            (445.75, 560.0, 449.99, 592.0),
        ),
        text(BODY_FONT, "右の列の字です", (452.6, 536.0, 460.2, 592.0)),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("額の上限".to_string(), Some(TextUnderline::Single)),
            ("を百円と".to_string(), None),
            ("右の列の字です".to_string(), None),
        ]
    );
}

/// 列の最後の 1 字だけの傍線（官報 1323「…場合には、医」）は、空白の位置ではなくその字の前で
/// 分け、分けた片は隙間なく続く（間に空白を補わせない）。
#[test]
fn side_line_on_the_last_character_splits_before_it() {
    let mut parsed = document(vec![
        text(
            BODY_FONT,
            "） の提供を求められた場合には、医",
            (398.71, 423.17, 406.42, 546.69),
        ),
        text(LINE_FONT, "\u{F5A23}", (404.21, 422.74, 408.45, 430.87)),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("） の提供を求められた場合には、".to_string(), None),
            ("医".to_string(), Some(TextUnderline::Single)),
        ]
    );
    let (upper, lower) = (
        parsed.text_elements[0].bounds,
        parsed.text_elements[1].bounds,
    );
    assert_eq!((upper.y1, lower.y0), (546.69, 423.17));
    assert_eq!(upper.y0, lower.y1);
}

/// 隣に字の無い線の字（区切りの点線など）はそのまま残す。
#[test]
fn glyph_line_without_text_stays() {
    let mut parsed = document(vec![
        text(
            LINE_FONT,
            &"\u{F5A23}".repeat(50),
            (156.0, 213.0, 160.24, 621.1),
        ),
        text(BODY_FONT, "離れた列", (100.0, 500.0, 108.0, 532.0)),
    ]);
    let before = parsed.text_elements.clone();
    attach(&mut parsed);
    assert_eq!(parsed.text_elements, before);
}

/// 文字片を覆う線（縦中横の番号「(120)」の横の傍線。線は字の矩形より少し長い）では分けない。
#[test]
fn covering_line_does_not_split_the_text() {
    let mut parsed = document(vec![
        text(BODY_FONT, "(120)", (527.72, 383.14, 544.36, 390.47)),
        text(LINE_FONT, "\u{F5A23}", (542.04, 382.74, 546.28, 390.87)),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![("(120)".to_string(), Some(TextUnderline::Single))]
    );
}

/// 線の端が詰めた約物の手前にあっても、約物だけの片は作らず前の片に付ける（官報 0497
/// 「「知多交通圏」、」の読点が行の後ろへ回った）。
#[test]
fn punctuation_is_not_split_off_alone() {
    let mut parsed = document(vec![
        // 上から「知多交通圏」、尾張」。線は「知多交通圏」（7 字、56pt）まで。
        text(
            BODY_FONT,
            "「知多交通圏」、尾張",
            (440.0, 520.0, 448.0, 600.0),
        ),
        text(
            LINE_FONT,
            &"\u{F5A23}".repeat(7),
            (445.75, 541.0, 449.99, 600.0),
        ),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("「知多交通圏」、".to_string(), Some(TextUnderline::Single)),
            ("尾張".to_string(), None),
        ]
    );
}

/// 縦の行の横倒しの単位（官報 0831「MHz」、矩形は行の幅の 2 倍）の外に引いた傍線は、同じ行の
/// 字（行の中心が同じ）すべてに付ける。
#[test]
fn side_line_clearing_a_sideways_unit_marks_its_whole_line() {
    let mut parsed = document(vec![
        text(BODY_FONT, "八〇〇", (51.52, 679.55, 59.15, 702.07)),
        text("IPJEMO+MFRoman", "MHz", (46.51, 671.82, 64.67, 677.75)),
        text(BODY_FONT, "三次元測位", (51.52, 631.0, 59.21, 670.02)),
        text(BODY_FONT, "第四節", (70.0, 678.0, 78.0, 702.0)),
        text(
            LINE_FONT,
            &"\u{F5A23}".repeat(10),
            (62.52, 622.74, 66.76, 702.88),
        ),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("八〇〇".to_string(), Some(TextUnderline::Single)),
            ("MHz".to_string(), Some(TextUnderline::Single)),
            ("三次元測位".to_string(), Some(TextUnderline::Single)),
            ("第四節".to_string(), None),
        ]
    );
}

/// 字に戻す前の DynaFont の私用領域の字（U+E7D2 は「②」）にも下線を付ける（官報 0297）。
#[test]
fn underline_reaches_dynafont_private_use_characters() {
    let mut parsed = document(vec![
        text(BODY_FONT, "\u{E7D2}", (123.2, 59.0, 131.2, 67.0)),
        text(LINE_FONT, "\u{E005}", (123.2, 54.1, 131.3, 61.1)),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![("\u{E7D2}".to_string(), Some(TextUnderline::Single))]
    );
}

/// 線の端の推定が数字の途中に来ても、数字（「0.15」）を分けず、近い方の数字の端で分ける
/// （官報 1119）。
#[test]
fn numbers_are_not_split() {
    let mut parsed = document(vec![
        // 「同上640人まで」（8 字）と「0.15」。線は「0.15」の上の推定の位置から。
        text(BODY_FONT, "同上の数0.15", (100.0, 500.0, 154.0, 508.0)),
        text(
            LINE_FONT,
            &"\u{E005}".repeat(2),
            (138.0, 495.1, 154.0, 502.1),
        ),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("同上の数".to_string(), None),
            ("0.15".to_string(), Some(TextUnderline::Single)),
        ]
    );
}

/// 表の行の見出しと金額を一つの文字片につないだ行（官報 1122「４級地（旧６級地であつた地域）1.029」。
/// 見出しと金額は別の描画で、間が 70pt 空く）は、金額の描画の始まりで分け、金額全体を下線にする。
#[test]
fn amount_drawn_apart_from_its_label_is_underlined_whole() {
    let mut parsed = document(vec![
        text(
            BODY_FONT,
            "４級地（旧６級地であつた地域）1\u{EA74}029",
            (564.73, 515.19, 772.73, 523.19),
        ),
        text(
            LINE_FONT,
            &"\u{E005}".repeat(3),
            (754.73, 509.52, 772.73, 517.52),
        ),
    ]);
    let draws = vec![
        (0, (564.73, 684.73)),
        (15, (754.73, 758.73)),
        (16, (755.73, 763.73)),
        (17, (760.73, 772.73)),
    ];
    attach_with(&mut parsed, &|_| Some(draws.clone()));
    assert_eq!(
        styled(&parsed),
        vec![
            ("４級地（旧６級地であつた地域）".to_string(), None),
            ("1\u{EA74}029".to_string(), Some(TextUnderline::Single)),
        ]
    );
    // 金額の片は金額の描画から始まる。見出しの片は最後の字で終わる（金額の描画まで続くとすると、詰めて
    // 描いた見出しが欄の幅いっぱいに均等に空けた見出しに見える。官報 1065）。
    assert_eq!(parsed.text_elements[0].bounds.x1, 684.73);
    assert_eq!(parsed.text_elements[1].bounds.x0, 754.73);
}

/// 桁ごとに分けて描いた金額（官報 1143「利息の受取額7,688,231」）も、桁区切りの位置では分けず
/// 金額の最初の描画で分ける。線は欄の幅（金額より長い）。
#[test]
fn amount_drawn_digit_group_by_group_is_underlined_whole() {
    let mut parsed = document(vec![
        text(
            BODY_FONT,
            "利息の受取額7\u{EA75}688\u{EA75}231",
            (97.0, 212.62, 409.0, 220.62),
        ),
        text(
            LINE_FONT,
            &"\u{E005}".repeat(8),
            (353.0, 206.96, 409.0, 214.96),
        ),
    ]);
    let draws = vec![
        (0, (97.0, 145.0)),
        (6, (377.0, 381.0)),
        (7, (378.0, 386.0)),
        (8, (383.0, 395.0)),
        (11, (392.0, 400.0)),
        (12, (397.0, 409.0)),
    ];
    attach_with(&mut parsed, &|_| Some(draws.clone()));
    assert_eq!(
        styled(&parsed),
        vec![
            ("利息の受取額".to_string(), None),
            (
                "7\u{EA75}688\u{EA75}231".to_string(),
                Some(TextUnderline::Single)
            ),
        ]
    );
}

/// 傍線が開きの括弧の次の字から始まる（官報 0449「、「十二月二十」。行の終わりの 5 字だけに傍線。
/// 「、「」は詰めて組まれ、字数からの位置は 1 字ずれる）ときは、括弧を傍線に含めない。
#[test]
fn side_line_starting_after_an_opening_bracket_leaves_the_bracket() {
    let mut parsed = document(vec![
        text(
            BODY_FONT,
            "「十月十五日」とあるのは、 「十二月二十",
            (235.59, 435.74, 243.28, 573.38),
        ),
        text(
            LINE_FONT,
            &format!("{} ", "\u{F5A23}".repeat(6)),
            (241.09, 435.28, 245.33, 475.38),
        ),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("「十月十五日」とあるのは、 「".to_string(), None),
            ("十二月二十".to_string(), Some(TextUnderline::Single)),
        ]
    );
}

/// 列の頭の開きの括弧（官報 1095「（哺乳類に係るもの」。括弧の字の矩形は字の形だけで、送りより短い）
/// の次の字から始まる傍線は、括弧を傍線に含めない。
#[test]
fn side_line_after_a_leading_bracket_leaves_the_bracket() {
    let mut parsed = document(vec![
        text(
            BODY_FONT,
            "（哺乳類に係るもの",
            (482.77, 535.69, 490.39, 601.01),
        ),
        text(
            LINE_FONT,
            &"\u{F5A23}".repeat(9),
            (488.26, 534.74, 492.50, 598.87),
        ),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("（".to_string(), None),
            ("哺乳類に係るもの".to_string(), Some(TextUnderline::Single)),
        ]
    );
}

/// 詰めて組んだ「、「」の開きの括弧から始まる傍線（官報 0497「、「高山交」。傍線は括弧の半角の
/// 送りの頭から）でも、頭の「、」だけの片は作らない（行の後ろへ回る）。括弧は傍線に含める。
#[test]
fn side_line_starting_at_a_compressed_bracket_keeps_the_leading_comma() {
    let mut parsed = document(vec![
        text(BODY_FONT, "、 「高山交", (249.07, 531.08, 256.73, 562.29)),
        text(
            LINE_FONT,
            &format!("{} ", "\u{F5A23}".repeat(4)),
            (254.57, 530.82, 258.81, 558.88),
        ),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![("、 「高山交".to_string(), Some(TextUnderline::Single))]
    );
}

/// 縦の行の中に横に組んだ数字（官報 0077「1221」。矩形は行の向きに 6pt しかない）を覆う傍線は、
/// 字の送りで位置を推定せず、数字全体を下線にする。
#[test]
fn side_line_over_an_upright_number_marks_it_whole() {
    let mut parsed = document(vec![
        text(BODY_FONT, "1221 ", (293.13, 584.28, 307.56, 590.22)),
        text(LINE_FONT, "\u{F5A23}", (305.85, 583.02, 310.09, 591.15)),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![("1221 ".to_string(), Some(TextUnderline::Single))]
    );
}

/// 字の送りで分ける位置を決めた文字片（官報 0057「（各地方公共団体に交付すべき個人住民税」。座標の
/// 字送りは 7.68pt で字の大きさ 8pt より狭い）も、片の境は文字片の長さを字数の比で分けた位置に
/// 置く（字の送りの位置に置くと、括弧で始まる行の始まりが原本より上へ動く）。
#[test]
fn pieces_split_by_advances_are_placed_by_proportion() {
    let mut parsed = document(vec![
        text(
            BODY_FONT,
            "（各地方公共団体に交付すべき個人住民税",
            (272.93, 607.17, 280.62, 753.01),
        ),
        text(
            LINE_FONT,
            &format!("{} ", "\u{F5A23}".repeat(6)),
            (278.42, 606.78, 282.66, 646.87),
        ),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("（各地方公共団体に交付すべき".to_string(), None),
            ("個人住民税".to_string(), Some(TextUnderline::Single)),
        ]
    );
    let boundary = 753.01 - 14.0 * (753.01 - 607.17) / 19.0;
    assert!((parsed.text_elements[0].bounds.y0 - boundary).abs() < 0.01);
    assert!((parsed.text_elements[1].bounds.y1 - boundary).abs() < 0.01);
}

/// 文字片を覆う線の中に別の線の端があっても（官報 0350「（ラッフ」。前の列からの線が文字片を
/// 覆い、次の線が括弧の後から始まる）、下線の同じ片には分けない。
#[test]
fn covered_text_is_not_split_at_another_line_end() {
    let mut parsed = document(vec![
        text(BODY_FONT, "（ラッフ", (100.0, 633.2, 108.0, 659.79)),
        text(
            LINE_FONT,
            &"\u{F5A23}".repeat(16),
            (105.5, 628.1, 109.74, 750.87),
        ),
        text(
            LINE_FONT,
            &"\u{F5A23}".repeat(29),
            (106.0, 422.79, 110.24, 657.66),
        ),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![("（ラッフ".to_string(), Some(TextUnderline::Single))]
    );
}

/// 語ごとに別の線を引いた行（「甲乙　丙丁　戊己」の各語の下に 1 本ずつ）は、片をまとめても
/// どの語の下線も消さない。まとめた片の字の半分以上を、同じ本数の線のどれかが覆っていれば下線。
#[test]
fn separate_lines_under_adjacent_words_keep_every_word_underlined() {
    let line = |x0: f32, x1: f32| text(LINE_FONT, &"\u{E005}".repeat(2), (x0, 494.0, x1, 501.0));
    let mut parsed = document(vec![
        text(
            BODY_FONT,
            "甲乙\u{3000}丙丁\u{3000}戊己",
            (100.0, 500.0, 164.0, 508.0),
        ),
        line(100.0, 116.0),
        line(124.0, 140.0),
        line(148.0, 164.0),
    ]);
    attach(&mut parsed);
    let underlined = parsed
        .text_elements
        .iter()
        .filter(|text| text.underline == Some(TextUnderline::Single))
        .map(|text| text.text.as_str())
        .collect::<String>();
    assert_eq!(
        underlined,
        "甲乙\u{3000}丙丁\u{3000}戊己",
        "{:?}",
        styled(&parsed)
    );
}

/// 見出しと金額を離して描き、描画の分かれ目の記録が無い行（官報 1051「経常収益合計160,111,449,535」、
/// 1219「雑益9,690,239」）も、金額の下の線で金額を下線にする。字数の比で分けると金額の頭が見出しの
/// 中に来て、どの片も線に半分覆われず、線の字だけが消えていた。
#[test]
fn amount_apart_from_its_label_without_draws_is_underlined() {
    let cases = [
        (
            "経常収益合計",
            "160\u{EA75}111\u{EA75}449\u{EA75}535",
            (457.0, 229.7, 777.0, 237.7),
            (721.0, 224.0, 777.0, 232.0),
        ),
        (
            "雑益",
            "9\u{EA75}690\u{EA75}239",
            (89.0, 355.8, 337.0, 363.8),
            (273.0, 350.1, 337.0, 358.1),
        ),
    ];
    for (label, amount, body, line) in cases {
        let glyphs = ((line.2 - line.0) / 8.0) as usize;
        let mut parsed = document(vec![
            text(BODY_FONT, &format!("{label}{amount}"), body),
            text(LINE_FONT, &"\u{E005}".repeat(glyphs), line),
        ]);
        attach(&mut parsed);
        assert_eq!(
            styled(&parsed),
            vec![
                (label.to_string(), None),
                (amount.to_string(), Some(TextUnderline::Single)),
            ]
        );
    }
}

/// 傍線と本文の列の間のルビ（官報 1093「腔」の「くう」、字の大きさは本文の半分）は線に最も近いが、
/// 線は本文の字に付ける。ルビの字の側の本文はルビの距離で線に添う（ルビの分だけ線が離れる）。
#[test]
fn side_line_beyond_ruby_marks_the_base_text() {
    let mut parsed = document(vec![
        text(BODY_FONT, "・口", (396.7, 539.8, 403.5, 551.5)),
        text(
            LINE_FONT,
            &"\u{F5A23}".repeat(15),
            (405.2, 538.7, 409.5, 650.9),
        ),
        text(BODY_FONT, "腔", (396.7, 531.2, 404.4, 538.5)),
        ParsedTextElement {
            font_size: 4.0,
            ..text(BODY_FONT, "くう", (404.8, 531.0, 407.9, 538.5))
        },
        text(BODY_FONT, "連携体", (396.8, 507.2, 404.5, 530.5)),
        text(
            LINE_FONT,
            &"\u{F5A23}".repeat(5),
            (405.3, 506.7, 409.5, 538.9),
        ),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("・口".to_string(), Some(TextUnderline::Single)),
            ("腔".to_string(), Some(TextUnderline::Single)),
            ("くう".to_string(), None),
            ("連携体".to_string(), Some(TextUnderline::Single)),
        ]
    );
}

/// 頭の約物の後の 1 字だけの下線（官報 0121「．【８」の「８」）は、横組みでは約物だけの片を
/// 分けてその字に付ける。
#[test]
fn underline_after_leading_marks_marks_the_character() {
    let mut parsed = document(vec![
        text(BODY_FONT, "．【８", (83.24, 184.29, 107.24, 192.65)),
        text(LINE_FONT, "\u{E005}", (99.2, 179.4, 107.3, 186.4)),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("．【".to_string(), None),
            ("８".to_string(), Some(TextUnderline::Single)),
        ]
    );
}

/// 次の行へ続く下線が文字片の最後の読点から始まる（官報 0144「次のイ、」。線は読点の送りの頭から）
/// ときは、読点を下線にする。
#[test]
fn underline_starting_at_a_trailing_comma_marks_the_comma() {
    let mut parsed = document(vec![
        text(
            BODY_FONT,
            "認定を行うに当たっては、次のイ、",
            (291.25, 260.71, 419.25, 269.07),
        ),
        text(LINE_FONT, "\u{E005}", (411.2, 255.8, 419.3, 262.8)),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("認定を行うに当たっては、次のイ".to_string(), None),
            ("、".to_string(), Some(TextUnderline::Single)),
        ]
    );
}

/// 線が最後の読点の送りの中ほどから始まる（官報 0291「について、侵襲」。読点の字の形は送りの
/// 前半にあり、線はその後から）ときは、読点を下線にしない。
#[test]
fn underline_starting_after_the_comma_glyph_leaves_the_comma() {
    let mut parsed = document(vec![
        text(
            BODY_FONT,
            "研究計画書について、",
            (251.25, 376.88, 331.25, 385.26),
        ),
        text(LINE_FONT, "\u{E005}", (327.24, 372.0, 335.34, 379.0)),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![("研究計画書について、".to_string(), None)]
    );
}

/// 縦の行の最後の読点だけの傍線（官報 1199「規定に基づき、」）は、読点を下線にする（行の最後の
/// 約物だけの片は行の後ろにあり、動かない）。
#[test]
fn side_line_on_a_trailing_comma_marks_the_comma() {
    let mut parsed = document(vec![
        text(BODY_FONT, "規定に基づき、", (185.9, 334.8, 194.4, 390.8)),
        text(LINE_FONT, "\u{E005}", (181.1, 334.7, 188.1, 342.8)),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("規定に基づき".to_string(), None),
            ("、".to_string(), Some(TextUnderline::Single)),
        ]
    );
}

/// 漢数字の「〇」（U+3007）は約物ではない（官報 0781「平均である〇・五九」の傍線の頭の「〇」）。
#[test]
fn ideographic_zero_is_not_a_mark() {
    let mut parsed = document(vec![
        text(
            BODY_FONT,
            "の使用に係る原単位の平均である〇",
            (306.6, 631.5, 314.2, 757.5),
        ),
        text(
            LINE_FONT,
            &"\u{F5A23}".repeat(4),
            (312.0, 606.7, 316.3, 638.9),
        ),
    ]);
    attach(&mut parsed);
    assert_eq!(
        styled(&parsed),
        vec![
            ("の使用に係る原単位の平均である".to_string(), None),
            ("〇".to_string(), Some(TextUnderline::Single)),
        ]
    );
}
