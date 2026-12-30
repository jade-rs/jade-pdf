use super::*;

/// テスト用の 8pt の文字片。
fn text(body: &str, x0: f32, x1: f32, y0: f32) -> ParsedTextElement {
    ParsedTextElement {
        baseline_y: None,
        page: 0,
        bounds: ParsedBounds {
            x0,
            y0,
            x1,
            y1: y0 + 8.0,
        },
        font_size: 8.0,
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

/// テスト用の線。
fn line(x0: f32, y0: f32, x1: f32, y1: f32, dashed: bool) -> ParsedGraphicElement {
    ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds { x0, y0, x1, y1 },
        stroke_width: 0.5,
        dashed,
    }
}

#[test]
fn standalone_rule_under_text_is_an_underline() {
    let graphics = [line(100.0, 99.0, 160.0, 99.0, false)];
    assert!(parsed_text_has_underline(
        &text("改正部分", 100.0, 160.0, 100.0),
        &graphics,
        &[]
    ));
}

#[test]
fn table_rule_met_by_column_rules_is_not_an_underline() {
    // 日付の欄の下の行の罫線。列の罫線が途中と端で交わる（官報 0322）。
    let graphics = [
        line(70.0, 99.0, 400.0, 99.0, false),
        line(70.0, 40.0, 70.0, 200.0, false),
        line(200.0, 40.0, 200.0, 200.0, false),
        line(400.0, 40.0, 400.0, 200.0, false),
    ];
    assert!(!parsed_text_has_underline(
        &text(
            "（令和７年４月１日～令和８年３月31日）",
            210.0,
            380.0,
            100.0
        ),
        &graphics,
        &[]
    ));
}

#[test]
fn dashed_field_border_is_not_an_underline() {
    // 複数行の記入欄の破線の枠の下の辺（官報 0133）。
    let graphics = [
        line(217.0, 57.0, 349.0, 57.0, true),
        line(217.0, 57.0, 217.0, 120.0, true),
        line(349.0, 57.0, 349.0, 120.0, true),
        line(217.0, 120.0, 349.0, 120.0, true),
    ];
    assert!(!parsed_text_has_underline(
        &text("申請者の連絡先", 219.0, 275.0, 58.4),
        &graphics,
        &[]
    ));
}

#[test]
fn one_line_enclosure_bottom_stays_an_underline() {
    // 1 行の語を囲む破線の囲みの下の辺は、囲んだ語の下線に残す（官報 1179）。
    let graphics = [
        line(100.0, 99.0, 160.0, 99.0, true),
        line(100.0, 99.0, 100.0, 110.0, true),
        line(160.0, 99.0, 160.0, 110.0, true),
        line(100.0, 110.0, 160.0, 110.0, true),
    ];
    assert!(parsed_text_has_underline(
        &text("支払基金委託金", 101.0, 159.0, 100.0),
        &graphics,
        &[]
    ));
}

#[test]
fn one_line_enclosure_inside_a_cell_border_stays_an_underline() {
    // 囲みの右の辺の 1pt 外に表の欄の罫線がある（官報 1179）。
    let graphics = [
        line(479.0, 157.0, 539.0, 157.0, true),
        line(479.0, 157.0, 479.0, 169.0, true),
        line(539.0, 157.0, 539.0, 169.0, true),
        line(479.0, 169.0, 539.0, 169.0, true),
        line(540.0, 141.0, 540.0, 203.0, false),
    ];
    assert!(parsed_text_has_underline(
        &text("支払基金委託金", 480.5, 536.5, 157.9),
        &graphics,
        &[]
    ));
}

#[test]
fn rule_one_point_short_of_a_rotated_column_rule_is_not_an_underline() {
    // 回した縦書きの対照表の枠。交わる縦の罫線が 1pt 離れて始まる（官報 0052）。
    let graphics = [
        line(70.0, 329.0, 781.0, 329.0, false),
        line(425.0, 330.0, 425.0, 591.0, false),
    ];
    assert!(!parsed_text_has_underline(
        &text("複数事業労働者障害年金前払一時金", 429.0, 788.0, 330.0),
        &graphics,
        &[]
    ));
}

#[test]
fn stroke_one_point_above_a_child_table_top_stays_an_underline() {
    // 子表の上辺の 1pt 上に別に引いた線。子表の縦の罫線は上辺で終わり、線とは接しない。
    let graphics = [
        line(100.0, 137.0, 160.0, 137.0, false),
        line(100.0, 136.0, 160.0, 136.0, false),
        line(100.0, 104.0, 100.0, 136.0, false),
        line(130.0, 104.0, 130.0, 136.0, false),
        line(160.0, 104.0, 160.0, 136.0, false),
    ];
    assert!(parsed_text_has_underline(
        &text("Body Right", 104.0, 150.0, 140.0),
        &graphics,
        &[]
    ));
}

#[test]
fn stroke_beside_the_text_is_not_an_underline() {
    // 字の右隣の外字を細い線で描いた字形の横の画（官報 0019 の「末吉 利教」の「利」の右）。
    // 線は字の下に無いので下線ではない。
    let graphics = [line(192.0, 746.0, 195.0, 746.0, false)];
    assert!(!parsed_text_has_underline(
        &text("利", 184.0, 192.0, 743.4),
        &graphics,
        &[]
    ));
}
