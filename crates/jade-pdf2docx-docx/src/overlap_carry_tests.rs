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
