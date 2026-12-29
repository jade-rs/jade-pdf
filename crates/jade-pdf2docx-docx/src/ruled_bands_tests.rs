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
        &graphics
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
        &graphics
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
        &graphics
    ));
}

#[test]
fn rule_below_a_vertical_column_is_not_an_underline() {
    // 縦組みの欄の名前「負債及び純資産の部」の下を通る枠の間の区切り線（官報 0038）。
    let graphics = [line(387.0, 601.0, 549.0, 601.0)];
    assert!(!parsed_text_has_underline(
        &text("負債及び純資産の部", 400.3, 416.0, 627.5, 8.0, 55.3),
        &graphics
    ));
}
