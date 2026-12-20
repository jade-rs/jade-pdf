//! 段の区切りの罫線の端を止めた、段をまたぐ表の枠の罫線（回した座標）を見つける。
//!
//! 区切りの罫線は、段をまたいで延びる表の枠の少し手前で止まる（官報 0052 は 3pt）。枠は区切りの
//! 罫線の行の範囲の余裕（[`REGION_SLACK_PT`]）の内側にあるので、字と同じ判定では段の行の図形と
//! みなされ、行の範囲に切り詰められて消える。
use super::*;

/// 区切りの罫線 `separator`（回した座標の縦の線）の端から [`TOUCH_PT`] より遠く
/// [`REGION_SLACK_PT`] 以内の先で、区切りの罫線の位置を横切る、ページの行の
/// [`SEPARATOR_SPAN`] 以上の長さの枠の罫線（回した座標の横の線）。
///
/// 同じ行の罫線が枠から続く表（官報 0077 の改正後と改正前の境が区切りの罫線の延長にある表）の
/// 枠も、段をまたぐ表の枠として返す。
pub(super) fn spanning_frame(
    rules: &[ParsedBounds],
    separator: &ParsedBounds,
    width: f32,
) -> Option<ParsedBounds> {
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
        frame.then_some(*border)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 回した座標の罫線の矩形。
    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedBounds {
        ParsedBounds { x0, y0, x1, y1 }
    }

    /// 枠の先の欄が区切りの罫線の行をまたぐ表（官報 0052 の備考の欄）と、区切りの罫線の行の
    /// 罫線が枠から続く表（官報 0077）の枠を返す。枠に接する罫線・遠い罫線は枠とみない。
    #[test]
    fn the_frame_just_past_the_separator_end_is_found() {
        let separator = rule(425.0, 46.0, 425.0, 307.0);
        let frame = rule(69.5, 310.0, 780.5, 310.0);
        let row_past_the_column = rule(425.0, 328.6, 425.0, 536.6);
        assert_eq!(
            spanning_frame(&[separator, frame, row_past_the_column], &separator, 842.0),
            Some(frame)
        );
        let row_from_the_frame = rule(425.0, 310.0, 425.0, 434.5);
        assert_eq!(
            spanning_frame(&[separator, frame, row_from_the_frame], &separator, 842.0),
            Some(frame)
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
            Some(above)
        );
    }
}
