//! 原本で前の行に重なった行の分を、後の行間から返す回帰。
use super::*;

fn line_at(top_y: f32) -> StructuredTextLine {
    StructuredTextLine {
        top_y,
        left_x: 100.,
        right_x: 200.,
        alignment: ParagraphAlignment::Left,
        runs: vec![StructuredTextRun {
            text: "生第110196号".into(),
            style: StructuredTextStyle {
                font_size: 8.0,
                ..StructuredTextStyle::default()
            },
        }],
        split_from_row: false,
        text: "生第110196号".into(),
        tab_baseline: None,
        algorithm_marker_baseline: None,
    }
}

/// 表の行の中で高さをずらして置いた 2 行目（官報 0003 の登録一覧など）は Word では 1 行を取る。
/// 重なった 5pt を次の行間 6pt から返し、その次の行は原本の位置に戻る。
#[test]
fn overlapping_line_is_repaid_from_the_next_gap() {
    let first = line_at(500.);
    let staggered = line_at(497.);
    let next = line_at(483.);
    let mut debt = 0;
    assert_eq!(overlap_carried_gap_twips(None, &first, &mut debt), None);
    // 前の行の下端 492 より 5pt 上から始まる。
    assert_eq!(
        overlap_carried_gap_twips(Some(&first), &staggered, &mut debt),
        Some(0)
    );
    assert_eq!(debt, 100);
    // 原本の空白 489 - 483 = 6pt（120 twips）から 100 twips を返す。
    assert_eq!(
        overlap_carried_gap_twips(Some(&staggered), &next, &mut debt),
        Some(20)
    );
    assert_eq!(debt, 0);
}

/// 前の行が無い（段や表の頭）ときは、ためた分を捨てる。
#[test]
fn debt_is_dropped_without_a_previous_line() {
    let mut debt = 60;
    assert_eq!(
        overlap_carried_gap_twips(None, &line_at(500.), &mut debt),
        None
    );
    assert_eq!(debt, 0);
}

/// 同じ高さにある別欄の注記と金額は、次の公告の前の空白を減らさない。
#[test]
fn side_by_side_fragments_do_not_change_the_next_block_gap() {
    let note = line_at(500.);
    let mut amount = line_at(499.7);
    amount.left_x = 250.0;
    amount.right_x = 290.0;
    let heading = line_at(471.7);
    let mut debt = 0;
    overlap_carried_gap_twips(Some(&note), &amount, &mut debt);
    let before = overlap_carried_gap_twips(Some(&amount), &heading, &mut debt);
    assert_eq!(
        before,
        pdf_vertical_blank_gap_twips(Some(&amount), &heading)
    );
    assert_eq!(debt, 0);
}

/// 横の範囲が離れていても、高さをずらして置いた行は重なった分を後で返す。
#[test]
fn staggered_fragments_still_repay_the_overlap() {
    let first = line_at(500.0);
    let mut second = line_at(497.0);
    second.left_x = 250.0;
    second.right_x = 290.0;
    let next = line_at(483.0);
    let mut debt = 0;
    assert_eq!(
        overlap_carried_gap_twips(Some(&first), &second, &mut debt),
        Some(0)
    );
    assert_eq!(
        overlap_carried_gap_twips(Some(&second), &next, &mut debt),
        Some(20)
    );
}
