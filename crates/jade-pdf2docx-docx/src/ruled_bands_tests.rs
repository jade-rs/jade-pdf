use super::*;

/// テスト用の文字片。
fn text(body: &str, x0: f32, x1: f32, y0: f32, font_size: f32, height: f32) -> ParsedTextElement {
    ParsedTextElement {
        baseline_y: None,
        page: 0,
        bounds: ParsedBounds {
            x0,
            y0,
            x1,
            y1: y0 + height,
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

/// テスト用の実線。
fn line(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
    ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds { x0, y0, x1, y1 },
        stroke_width: 0.36,
        dashed: false,
    }
}

#[test]
fn heading_banner_bottom_rule_is_not_an_underline() {
    // 見出しの帯「官庁報告」。上下の二重の線が同じ幅で字を挟み、縦の辺は無い（官報 0181）。
    let graphics = [
        line(91.0, 259.8, 211.0, 259.8),
        line(91.0, 262.0, 211.0, 262.0),
        line(91.0, 278.0, 211.0, 278.0),
        line(91.0, 280.2, 211.0, 280.2),
    ];
    assert!(!parsed_text_has_underline(
        &text("官庁報告", 116.0, 185.0, 263.0, 14.0, 13.6),
        &graphics,
        &[]
    ));
}

#[test]
fn errata_header_row_rule_is_not_an_underline() {
    // 正誤表の「正　誤」の行。行の上下の罫線だけで縦の罫線は無い（官報 0075）。
    let graphics = [
        line(613.0, 132.0, 789.0, 132.0),
        line(613.0, 149.0, 789.0, 149.0),
    ];
    assert!(!parsed_text_has_underline(
        &text("誤", 676.0, 684.0, 136.0, 9.0, 8.6),
        &graphics,
        &[]
    ));
}

#[test]
fn inner_fraction_bar_under_an_outer_bar_stays_an_underline() {
    // 分母の中の分数。上の線は外の分数の線で、字の下の線と幅が違う（官報 0377）。
    let graphics = [
        line(525.0, 460.0, 757.0, 460.0),
        line(551.0, 449.0, 707.0, 449.0),
    ];
    assert!(parsed_text_has_underline(
        &text(
            "第17号に規定する利回り＋募入利回り格差",
            553.0,
            705.0,
            450.1,
            8.0,
            8.4
        ),
        &graphics,
        &[]
    ));
}

#[test]
fn rule_below_a_vertical_column_is_not_an_underline() {
    // 縦組みの欄の名前「負債及び純資産の部」の下を通る枠の間の区切り線（官報 0038）。
    let graphics = [line(387.0, 601.0, 549.0, 601.0)];
    assert!(!parsed_text_has_underline(
        &text("負債及び純資産の部", 400.3, 416.0, 627.5, 8.0, 55.3),
        &graphics,
        &[]
    ));
}

#[test]
fn page_head_rule_half_an_em_below_is_not_an_underline() {
    // 柱の下の線。柱の字の下端から字の大きさの半分ほど離れて引く（官報 0020）。
    let graphics = [line(38.0, 785.0, 558.0, 785.0)];
    assert!(!parsed_text_has_underline(
        &text("令和8年7月21日火曜日", 88.0, 232.0, 790.4, 10.0, 10.0),
        &graphics,
        &[]
    ));
}

#[test]
fn fraction_bar_between_numerator_and_denominator_stays_an_underline() {
    // 分子と分母の間の線。分子の下端から字の大きさの 0.4 倍ほど下にある（官報 0306）。
    let graphics = [line(99.0, 352.0, 419.0, 352.0)];
    assert!(parsed_text_has_underline(
        &text(
            "基準に基づく消費者物価指数に基づき算出される各日における適用",
            179.0,
            419.0,
            355.2,
            8.0,
            8.5
        ),
        &graphics,
        &[]
    ));
}

#[test]
fn errata_band_top_rule_is_not_an_underline_of_the_column_beside_it() {
    // 正誤表の「正　誤」の帯の辺に接して組んだ隣の列の署名（官報 0434）。帯の反対の辺は
    // 同じ端で 19pt 下にあり、線は帯の辺で署名の下線ではない。
    let graphics = [
        line(613.0, 145.0, 789.0, 145.0),
        line(613.0, 126.0, 789.0, 126.0),
    ];
    assert!(!parsed_text_has_underline(
        &text("取締役　", 709.4, 741.3, 148.0, 8.0, 7.6),
        &graphics,
        &[&text("正　誤", 680.0, 722.0, 131.5, 9.0, 8.6)]
    ));
}

#[test]
fn rule_with_a_differently_ended_rule_below_stays_an_underline() {
    // 下に端のそろわない線（表の上の辺など）があっても、字の下の線は下線のまま。
    let graphics = [
        line(613.0, 145.0, 789.0, 145.0),
        line(560.0, 126.0, 800.0, 126.0),
    ];
    assert!(parsed_text_has_underline(
        &text("取締役　", 709.4, 741.3, 148.0, 8.0, 7.6),
        &graphics,
        &[]
    ));
}

#[test]
fn stacked_fraction_bars_stay_underlines() {
    // 上下に積んだ分数の線。端がそろい 22pt 離れるが、線の長さが間隔ほどで帯ではない（官報 0482）。
    let graphics = [
        line(170.0, 475.0, 191.0, 475.0),
        line(171.0, 453.0, 190.0, 453.0),
    ];
    assert!(parsed_text_has_underline(
        &text("ρ", 175.6, 180.1, 475.7, 8.0, 7.6),
        &graphics,
        &[]
    ));
}

#[test]
fn second_rule_without_text_between_does_not_hide_an_underline() {
    // 下線の 24pt 下に、同じ端の何も書いていない線がある（書き込み欄の続きの線など）。
    let graphics = [
        line(100.0, 99.0, 200.0, 99.0),
        line(100.0, 75.0, 200.0, 75.0),
    ];
    let name = text("John Smith", 100.0, 200.0, 100.0, 10.0, 10.0);
    assert!(parsed_text_has_underline(&name, &graphics, &[&name]));
    // 次の書き込み欄に字があっても、その字は下の線に載っていて、帯の中には組まれていない。
    let street = text("12 Main St", 100.0, 160.0, 76.0, 10.0, 10.0);
    assert!(parsed_text_has_underline(
        &name,
        &graphics,
        &[&name, &street]
    ));
}

#[test]
fn heading_centered_in_a_loose_band_marks_the_top_rule_of_the_column_beside_it() {
    // 「改正後欄」の帯（官報 0349）。上下の空きは字の大きさの 0.6 倍ずつで、隣の列の最後の行は帯の
    // 上の辺に接する。
    let graphics = [
        line(61.5, 472.8, 772.5, 472.8),
        line(61.5, 456.1, 772.5, 456.1),
    ];
    let column = text("これを加える。", 86.0, 704.9, 476.1, 8.0, 7.9);
    let heading = text("改", 299.6, 306.9, 460.4, 8.0, 7.7);
    assert!(!parsed_text_has_underline(
        &column,
        &graphics,
        &[&column, &heading]
    ));
}

#[test]
fn underlines_of_consecutive_justified_lines_are_not_a_band() {
    // 幅のそろった続く行の下線。行送りによって、下の行は上の行の下線と自分の下線に挟まれる。
    for pitch in [12.0, 15.0, 18.0, 24.0] {
        let lines = [0.0, 1.0, 2.0].map(|index| {
            let y0 = 500.0 - index * pitch;
            [
                text("underlined", 100.0, 180.0, y0, 10.0, 10.0),
                text("paragraph", 183.0, 300.0, y0, 10.0, 10.0),
            ]
        });
        let graphics = [0.0, 1.0, 2.0].map(|index| {
            let y = 499.0 - index * pitch;
            line(100.0, y, 300.0, y)
        });
        let page_texts = lines.iter().flatten().collect::<Vec<_>>();
        for text in &page_texts {
            assert!(
                parsed_text_has_underline(text, &graphics, &page_texts),
                "{pitch}: {text:?}"
            );
            assert_eq!(
                ruled_bands::band_around(text, &graphics, &page_texts),
                None,
                "{pitch}: {text:?}"
            );
        }
    }
}
