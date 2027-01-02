//! 罫線の手前から描かれる欄の始まりの減の印（官報 0324）を、後の金額に付ける。
use super::*;

fn text(body: &str, x0: f32, x1: f32) -> ParsedTextElement {
    ParsedTextElement {
        horizontal_scale: None,
        underline: None,
        source_background: None,
        fill_stroke_width: None,
        page: 0,
        text: body.into(),
        font_name: None,
        font_size: 8.,
        font_weight: None,
        fill_color: None,
        baseline_y: Some(100.),
        bounds: ParsedBounds {
            x0,
            y0: 100.,
            x1,
            y1: 108.,
        },
    }
}

/// 前の欄の末尾に残った印は、同じ基線ですぐ右の金額の前へ移す。
#[test]
fn a_trailing_sign_moves_to_the_amount_on_its_right() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.text_elements = vec![
        text("2,228,367,390\u{E888}", 231., 289.),
        text("839,236,580", 299., 339.),
    ];
    move_trailing_minus_signs(&mut parsed);
    assert_eq!(parsed.text_elements[0].text, "2,228,367,390");
    assert_eq!(parsed.text_elements[1].text, "\u{E888}839,236,580");
}

/// 印の右に金額が無い（離れた字や文の字）ときは動かさない。
#[test]
fn a_trailing_sign_without_an_amount_beside_it_stays() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.text_elements = vec![
        text("2,228,367,390△", 231., 289.),
        text("839,236,580", 340., 380.),
        text("12△", 400., 420.),
        text("合計", 424., 440.),
    ];
    move_trailing_minus_signs(&mut parsed);
    assert_eq!(parsed.text_elements[0].text, "2,228,367,390△");
    assert_eq!(parsed.text_elements[2].text, "12△");
}

/// 罫線の 1.5pt 手前から描いた印で始まる描画は、その罫線では分けない。途中の印は印の手前で
/// 分け、印を後の金額に付ける。
#[test]
fn a_sign_drawn_just_before_a_rule_stays_with_the_amount_after_it() {
    let leading = text("\u{E888}39,370,265,581", 224., 282.);
    assert!(
        split_at_draw_starts(&leading, &[(0, 224.), (1, 232.)], &[225.5])
            .is_some_and(|pieces| pieces.len() == 1 && pieces[0].text == "\u{E888}39,370,265,581")
    );
    let middle = text("39,370,265,581\u{E888}39,370,265,581", 175., 282.);
    let pieces = split_at_draw_starts(&middle, &[(0, 175.), (14, 224.), (15, 232.)], &[225.5])
        .expect("split at the rule");
    let texts = pieces
        .iter()
        .map(|piece| piece.text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(texts, ["39,370,265,581", "\u{E888}39,370,265,581"]);
}

/// 金額の無い欄の「－」と一緒に描いた次の欄の印は、離れた短い金額へ移す（官報 0712 の「－△｜297」）。
#[test]
fn a_sign_drawn_with_the_dash_of_an_empty_cell_moves_to_the_next_amount() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.text_elements = vec![text("－△", 446.5, 456.), text("297", 478.5, 490.5)];
    move_trailing_minus_signs(&mut parsed);
    assert_eq!(parsed.text_elements[0].text, "－");
    assert_eq!(parsed.text_elements[1].text, "△297");
}
