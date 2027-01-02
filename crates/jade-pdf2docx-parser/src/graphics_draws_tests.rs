//! 罫線抽出が、矩形のストロークや閉じたパスの辺も罫線として取り出すことを確認する。
use super::*;
use crate::{decode::DecodeBudget, limits::ParseLimits};

/// content stream から罫線を取り出し、丸めた座標で返す。
fn lines(content: &[u8]) -> Vec<(i32, i32, i32, i32)> {
    let budget = DecodeBudget::new(&ParseLimits::default());
    let mut output = Vec::new();
    append(&budget, 0, content, &mut output).expect("append");
    let mut lines = output
        .iter()
        .map(|graphic| {
            let b = graphic.bounds;
            (
                b.x0.round() as i32,
                b.y0.round() as i32,
                b.x1.round() as i32,
                b.y1.round() as i32,
            )
        })
        .collect::<Vec<_>>();
    lines.sort();
    lines
}

/// `h` で閉じたパスは、最後の点から始点へ戻る辺も罫線になる。
#[test]
fn closed_path_adds_closing_edge() {
    assert_eq!(
        lines(b"10 10 m 50 10 l 50 30 l 10 30 l h S"),
        vec![
            (10, 10, 10, 30),
            (10, 10, 50, 10),
            (10, 30, 50, 30),
            (50, 10, 50, 30)
        ]
    );
}

/// 塗りと線を同時に行う `B` も線として扱う。
#[test]
fn fill_and_stroke_draws_rules() {
    assert_eq!(lines(b"10 20 m 40 20 l B").len(), 1);
    assert_eq!(lines(b"10 10 m 50 10 l b").len(), 2);
}

/// 白以外の塗りつぶし矩形は塗り色つきで取り出し、白や細い矩形は除く。
#[test]
fn filled_rectangles_keep_their_color() {
    let budget = DecodeBudget::new(&ParseLimits::default());
    let mut output = Vec::new();
    let mut boxes = Boxes::default();
    append_filtered(
        &budget,
        0,
        b"0.85 g 10 20 30 40 re f 1 1 1 rg 0 0 50 50 re f 1 0 0 rg 0 0 50 0.5 re f",
        &mut output,
        &mut boxes,
        |_| false,
        || false,
        |_, _| None,
        PageFrame::Upright(None),
    )
    .expect("append");
    let fills = boxes.fills;
    assert_eq!(fills.len(), 1);
    assert_eq!(fills[0].color, "D9D9D9");
    assert_eq!(output.len(), 1, "thin red rectangle stays a rule");
}

/// 正の dash array で描いた線は破線、空の dash array に戻した線と `q`/`Q` で戻した線は実線になる。
#[test]
fn dash_pattern_marks_rules_as_dashed() {
    let budget = DecodeBudget::new(&ParseLimits::default());
    let mut output = Vec::new();
    append(
        &budget,
        0,
        b"q [3.96 1.92] 0 d 0 0 m 100 0 l S Q 0 10 m 100 10 l S [3] 0 d 0 20 m 100 20 l S [] 0 d 0 30 m 100 30 l S",
        &mut output,
    )
    .expect("append");
    let dashed = output
        .iter()
        .map(|graphic| (graphic.bounds.y0.round() as i32, graphic.dashed))
        .collect::<Vec<_>>();
    assert_eq!(
        dashed,
        vec![(0, true), (10, false), (20, true), (30, false)]
    );
}

/// clip で隠れた罫線の先が別の表の罫線をまたぐとき（横長のページで、隣の表の中まで伸ばして
/// 隠した縦罫線）だけ、見える範囲に切り詰める。何もまたがない隠れた先は残す。
#[test]
fn hidden_rule_ends_are_trimmed_only_where_they_cross_other_rules() {
    let content = b"q 0 0 200 50 re W n 0.36 w 100 0 m 100 100 l S 150 0 m 150 100 l S Q \
                    0.36 w 120 75 m 180 75 l S";
    let run = |trim| {
        let budget = DecodeBudget::new(&ParseLimits::default());
        let mut output = Vec::new();
        append_filtered(
            &budget,
            0,
            content,
            &mut output,
            &mut Default::default(),
            |_| false,
            || false,
            |_, _| None,
            if trim {
                PageFrame::Rotated
            } else {
                PageFrame::Upright(None)
            },
        )
        .expect("append");
        output
            .iter()
            .map(|rule| {
                (
                    rule.bounds.x0,
                    rule.bounds.y0,
                    rule.bounds.x1,
                    rule.bounds.y1,
                )
            })
            .collect::<Vec<_>>()
    };
    // 横罫線 y=75 をまたぐ x=150 の縦罫線だけ、clip の上端（50）まで。x=100 はまたがないので残す。
    assert_eq!(
        run(true),
        [
            (100., 0., 100., 100.),
            (150., 0., 150., 50.5),
            (120., 75., 180., 75.)
        ]
    );
    // 切り詰めないページでは元の長さのまま。
    assert_eq!(
        run(false),
        [
            (100., 0., 100., 100.),
            (150., 0., 150., 100.),
            (120., 75., 180., 75.)
        ]
    );
}

/// 横罫線の描画結果から、両端の範囲を描画順に読む。
fn horizontal_extents(content: &[u8]) -> Vec<(f32, f32)> {
    let budget = DecodeBudget::new(&ParseLimits::default());
    let mut output = Vec::new();
    append_filtered(
        &budget,
        0,
        content,
        &mut output,
        &mut Default::default(),
        |_| false,
        || false,
        |_, _| None,
        PageFrame::Upright(None),
    )
    .expect("append");
    output
        .iter()
        .map(|line| (line.bounds.x0, line.bounds.x1))
        .collect()
}

/// 隣接する欄で同じ長さの平行な罫線が反対の端から切られる場合、双方を表示区間にそろえる。
#[test]
fn paired_clips_use_the_visible_spans_of_parallel_rules() {
    let content = b"q 50 0 120 200 re W n 0.36 w \
        0 30 m 170 30 l S 0 80 m 170 80 l S 0 130 m 170 130 l S \
        0 160 m 180 160 l S Q \
        q 75 210 94.5 200 re W n 0.36 w \
        90 230 m 260 230 l S 90 280 m 260 280 l S 90 330 m 260 330 l S Q \
        0 430 m 170 430 l S";
    assert_eq!(
        horizontal_extents(content),
        [
            (49.5, 170.),
            (49.5, 170.),
            (49.5, 170.),
            (0., 180.),
            (90., 170.),
            (90., 170.),
            (90., 170.),
            (0., 170.),
        ]
    );
}

/// 一つの欄しかない場合は、従来どおり孤立した表の元の罫線を使う。
#[test]
fn an_isolated_clip_keeps_legacy_rule_geometry() {
    let content = b"q 50 0 120 200 re W n 0.36 w \
        0 30 m 170 30 l S 0 80 m 170 80 l S 0 130 m 170 130 l S \
        0 160 m 180 160 l S Q 0 180 m 170 180 l S";
    assert_eq!(
        horizontal_extents(content),
        [(0., 170.), (0., 170.), (0., 170.), (0., 180.), (0., 170.)]
    );
}

/// 一つの線の重ね描きは、別々の行の罫線として数えない。
#[test]
fn repeated_paint_at_one_position_does_not_establish_a_shared_span() {
    let content = b"q 50 0 120 200 re W n 0.36 w \
        0 30 m 170 30 l S 0 30 m 170 30 l S 0 80 m 170 80 l S Q \
        q 75 210 94.5 200 re W n 0.36 w \
        90 230 m 260 230 l S 90 280 m 260 280 l S 90 330 m 260 330 l S Q";
    assert_eq!(
        horizontal_extents(content),
        [
            (0., 170.),
            (0., 170.),
            (0., 170.),
            (90., 260.),
            (90., 260.),
            (90., 260.),
        ]
    );
}

/// 表の外枠の縦罫線（x=332）を clip の端に置き、横罫線をその外（x=296）まで伸ばして隠した表は、
/// 外枠で横罫線を切り詰める（官報 0199 の上の小段の座標の表。隠れた先は隣の告示の行に重なり、
/// 残すと表がその行を取り込む）。外枠の無い端で隠れた罫線は元の長さのまま。
#[test]
fn hidden_rule_ends_beyond_a_closing_border_are_trimmed() {
    let table = b"q 332 61 138 176 re W n 0.36 w \
                  296 69.5 m 458.6 69.5 l S 296 92.5 m 458.6 92.5 l S \
                  296 160.5 m 458.6 160.5 l S 296 228.5 m 458.6 228.5 l S \
                  332.2 69.5 m 332.2 228.5 l S Q";
    assert_eq!(
        horizontal_extents(table)
            .into_iter()
            .filter(|(x0, x1)| x0 != x1)
            .collect::<Vec<_>>(),
        [(331.5, 458.6); 4]
    );
    let open = b"q 332 61 138 176 re W n 0.36 w \
                 296 69.5 m 458.6 69.5 l S 296 92.5 m 458.6 92.5 l S \
                 296 160.5 m 458.6 160.5 l S 296 228.5 m 458.6 228.5 l S Q";
    assert_eq!(horizontal_extents(open), [(296., 458.6); 4]);
}

/// 原本のページ（幅 595pt）より外まで伸ばした横罫線を、clip で表の欄（x≦460.75）だけ見せる表は、
/// 外枠が無くても見える範囲に切り詰める（官報 0201 の右上の小段の座標の表の 11〜13 の行。
/// 隠れた先は x=700.9 まで伸び、隣の告示の行に重なる。残すと表がその行の後半を取り込み、
/// 告示の冒頭が表の前後に 2 回出る）。ページの中で止まる隠れた先は元の長さのまま。
#[test]
fn hidden_rule_ends_running_off_the_page_are_trimmed() {
    let run = |content: &[u8]| {
        let budget = DecodeBudget::new(&ParseLimits::default());
        let mut output = Vec::new();
        append_filtered(
            &budget,
            0,
            content,
            &mut output,
            &mut Default::default(),
            |_| false,
            || false,
            |_, _| None,
            PageFrame::Upright(Some([0., 0., 595., 842.])),
        )
        .expect("append");
        output
            .iter()
            .filter(|rule| rule.bounds.y0 == rule.bounds.y1)
            .map(|rule| (rule.bounds.x0, rule.bounds.x1))
            .collect::<Vec<_>>()
    };
    let off_page = b"q 392.8 245 67.95 176 re W n 0.36 w \
                     403.8 253.5 m 700.9 253.5 l S 403.8 276.5 m 700.9 276.5 l S \
                     403.8 344.5 m 700.9 344.5 l S 403.8 412.5 m 700.9 412.5 l S Q \
                     403.8 253.5 m 403.8 412.5 l S";
    assert_eq!(run(off_page), [(403.8, 461.25); 4]);
    let on_page = b"q 392.8 245 67.95 176 re W n 0.36 w \
                    403.8 253.5 m 560 253.5 l S 403.8 276.5 m 560 276.5 l S \
                    403.8 344.5 m 560 344.5 l S 403.8 412.5 m 560 412.5 l S Q";
    assert_eq!(run(on_page), [(403.8, 560.); 4]);
}

/// 横に倒したページの横罫線を描き、両端の範囲を描画順に読む。
fn rotated_horizontal_extents(content: &[u8]) -> Vec<(f32, f32)> {
    let budget = DecodeBudget::new(&ParseLimits::default());
    let mut output = Vec::new();
    append_filtered(
        &budget,
        0,
        content,
        &mut output,
        &mut Default::default(),
        |_| false,
        || false,
        |_, _| None,
        PageFrame::Rotated,
    )
    .expect("append");
    output
        .iter()
        .map(|rule| (rule.bounds.x0, rule.bounds.x1))
        .collect()
}

/// 横に倒したページで、1 回描いた表を二つの clip で同じ位置（x=46 から）に並べて見せるときは、
/// 両方の罫線を見える範囲に切り詰める（官報 0324 のキャッシュ・フロー計算書。左の半分は表の後ろ、
/// 右の半分は表の前を見せ、罫線の隠れた先は x=-116 と x=335.857 まで伸びる。残すと隠れた先が
/// 表の行を原本の約 1.4 倍に広げ、本体の行が 2 ページ目へ出る）。
#[test]
fn a_rotated_table_shown_twice_side_by_side_is_trimmed_to_each_clip() {
    let content = b"q 219 781 -173 -360 re W n 0.36 w \
                    -116 772.5 m 173.857 772.5 l S -116 500.5 m 173.857 500.5 l S \
                    -116 429.5 m 173.857 429.5 l S Q \
                    q 207.75 413 -172.75 -360 re W n 0.36 w \
                    46 404.5 m 335.857 404.5 l S 46 132.5 m 335.857 132.5 l S \
                    46 61.5 m 335.857 61.5 l S Q";
    assert_eq!(
        rotated_horizontal_extents(content),
        [
            (45.5, 173.857),
            (45.5, 173.857),
            (45.5, 173.857),
            (46., 208.25),
            (46., 208.25),
            (46., 208.25),
        ]
    );
}

/// 横に倒したページで、表の前と後ろを別々の位置（x=46 からと x=369.5 から）に流して見せる clip は、
/// 罫線の長さを変えない（官報 0194。切り詰めると表の欄の見出しが表から外れ、表が 2 ページ目へ出る）。
#[test]
fn a_rotated_table_continued_further_along_keeps_its_rules() {
    let content = b"q 46 421 151.5 360 re W n 0.36 w \
                    -133.4 772.5 m 186.5 772.5 l S -133.4 601 m 186.5 601 l S \
                    -133.4 429.5 m 186.5 429.5 l S Q \
                    q 358.5 53 190.2 360 re W n 0.36 w \
                    369.5 404.5 m 689.5 404.5 l S 369.5 233 m 689.5 233 l S \
                    369.5 61.5 m 689.5 61.5 l S Q";
    assert_eq!(
        rotated_horizontal_extents(content),
        [
            (-133.4, 186.5),
            (-133.4, 186.5),
            (-133.4, 186.5),
            (369.5, 689.5),
            (369.5, 689.5),
            (369.5, 689.5),
        ]
    );
}

/// 正立のページで、見える部分が縦罫線の格子をなす表の行の罫線を clip の外（隣の囲み）まで伸ばして
/// 隠し、隠れた先が囲みの縦罫線をまたぐか、その端に接するときは、見える範囲に切り詰める（官報 0371
/// の下の段の座標の表の 6〜20。行の罫線は x=459.4 まで伸び、x=433・458 の囲みの罫線に届く。残すと
/// 下端の罫線が囲みの下辺とつながり、表が罫線を失って字の行になる）。見える部分に縦罫線の無い罫線
/// （官報 0200 の二つの欄に流した改正表）は元の長さのまま。
#[test]
fn upright_hidden_rule_ends_reaching_another_box_are_trimmed() {
    let rows = b"q 231 53 108.8 176 re W n 0.36 w \
                 242 61.5 m 459.4 61.5 l S 242 129.5 m 459.4 129.5 l S \
                 242 197.5 m 459.4 197.5 l S 242 220.5 m 459.4 220.5 l S Q \
                 0.36 w 433 61.5 m 433 404.5 l S 458 61.5 m 458 404.5 l S \
                 433 61.5 m 549 61.5 l S ";
    let rounded = |content: &[u8]| {
        horizontal_extents(content)
            .into_iter()
            .filter(|(x0, x1)| x0 != x1)
            .map(|(x0, x1)| ((x0 * 10.).round() / 10., (x1 * 10.).round() / 10.))
            .collect::<Vec<_>>()
    };
    let gridded = [
        rows.as_slice(),
        b"242 61.5 m 242 220.5 l S 320.6 61.5 m 320.6 220.5 l S",
    ]
    .concat();
    assert_eq!(
        rounded(&gridded),
        [
            (242., 340.3),
            (242., 340.3),
            (242., 340.3),
            (242., 340.3),
            (433., 549.)
        ]
    );
    assert_eq!(
        rounded(rows),
        [
            (242., 459.4),
            (242., 459.4),
            (242., 459.4),
            (242., 459.4),
            (433., 549.)
        ]
    );
}

/// 横に倒したページで、枠の外まで長い表を clip で欄の分だけ見せ、隠れた先に続きの行の罫線があるとき、
/// 長さの同じ仲間が三本に満たない列の罫線も、見える範囲を残す（官報 0328 の左下の表。左右の枠と
/// 中の三本で長さが違い、並べて見せた表かを調べた跡で中の三本が消えていた）。
#[test]
fn a_rotated_clipped_table_keeps_columns_of_unlike_length() {
    let content = b"q 46 421 206 360 re W n 0.36 w \
                    -66.9 772.5 m 209.1 772.5 l S -66.9 429.5 m 209.1 429.5 l S \
                    -50 670 m 193.2 670 l S -50 567.5 m 177.3 567.5 l S \
                    -66.9 498.5 m 193.2 498.5 l S \
                    10 429.5 m 10 772.5 l S 209.1 429.5 m 209.1 772.5 l S Q";
    let columns = rotated_horizontal_extents(content)
        .into_iter()
        .filter(|(x0, x1)| x0 != x1)
        .collect::<Vec<_>>();
    assert_eq!(
        columns,
        [
            (-66.9, 209.1),
            (-66.9, 209.1),
            (45.5, 193.2),
            (45.5, 177.3),
            (45.5, 193.2),
        ]
    );
}
