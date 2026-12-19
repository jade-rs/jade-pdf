//! 段の区切りの罫線の端を止めた、段をまたぐ表の枠の罫線（回した座標）を見つける。
//!
//! 区切りの罫線は、段をまたいで延びる表の枠の少し手前で止まる（官報 0052 は 3pt）。枠は区切りの
//! 罫線の行の範囲の余裕（[`REGION_SLACK_PT`]）の内側にあるので、字と同じ判定では段の行の図形と
//! みなされ、行の範囲に切り詰められて消える。
use super::*;

/// 区切りの罫線 `separator`（回した座標の縦の線）の端から [`TOUCH_PT`] より遠く
/// [`REGION_SLACK_PT`] 以内の先で、区切りの罫線の位置を横切る、ページの行の
/// [`SEPARATOR_SPAN`] 以上の長さの枠の罫線（回した座標の横の線）の y。
///
/// 枠の先の欄が区切りの罫線の行をまたぐときだけ返す。同じ行の罫線が枠から続く表（官報 0077 の
/// 改正後と改正前の境が区切りの罫線の延長にある表）は、枠の先の欄も段ごとに分かれている。
pub(super) fn spanning_frame(
    rules: &[ParsedBounds],
    separator: &ParsedBounds,
    width: f32,
) -> Option<f32> {
    let x = (separator.x0 + separator.x1) / 2.0;
    rules.iter().find_map(|border| {
        let y = (border.y0 + border.y1) / 2.0;
        // 区切りの罫線の y1 の端の先にあるか（そうでなければ y0 の端の先）。
        let past_y1 = y > separator.y1;
        let gap = if past_y1 {
            y - separator.y1
        } else {
            separator.y0 - y
        };
        let frame = gap > TOUCH_PT
            && gap <= REGION_SLACK_PT
            && border.y1 - border.y0 <= THIN_RULE_PT
            && border.x0 < x - CROSSING_PT
            && border.x1 > x + CROSSING_PT
            && border.x1 - border.x0 >= SEPARATOR_SPAN * width;
        let continued = rules.iter().any(|row| {
            let near = if past_y1 { row.y0 } else { row.y1 };
            row.x1 - row.x0 <= MAX_SEPARATOR_THICKNESS
                && ((row.x0 + row.x1) / 2.0 - x).abs() <= CROSSING_PT
                && (near - y).abs() <= TOUCH_PT
        });
        (frame && !continued).then_some(y)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 回した座標の罫線の矩形。
    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedBounds {
        ParsedBounds { x0, y0, x1, y1 }
    }

    /// 枠の先の欄が区切りの罫線の行をまたぐ表（官報 0052 の備考の欄）の枠を返す。区切りの
    /// 罫線の行の罫線が枠から続く表（官報 0077）や、枠に接する罫線・遠い罫線は枠とみない。
    #[test]
    fn the_frame_past_the_separator_end_is_found_when_its_column_spans_the_row() {
        let separator = rule(425.0, 46.0, 425.0, 307.0);
        let frame = rule(69.5, 310.0, 780.5, 310.0);
        let row_past_the_column = rule(425.0, 328.6, 425.0, 536.6);
        assert_eq!(
            spanning_frame(&[separator, frame, row_past_the_column], &separator, 842.0),
            Some(310.0)
        );
        let row_from_the_frame = rule(425.0, 310.0, 425.0, 434.5);
        assert_eq!(
            spanning_frame(&[separator, frame, row_from_the_frame], &separator, 842.0),
            None
        );
        let touching = rule(69.5, 307.5, 780.5, 307.5);
        assert_eq!(
            spanning_frame(&[separator, touching], &separator, 842.0),
            None
        );
        let far = rule(69.5, 315.0, 780.5, 315.0);
        assert_eq!(spanning_frame(&[separator, far], &separator, 842.0), None);
        // 上端の先の枠も同じ。
        let above = rule(69.5, 43.0, 780.5, 43.0);
        assert_eq!(
            spanning_frame(&[separator, above], &separator, 842.0),
            Some(43.0)
        );
    }
}
