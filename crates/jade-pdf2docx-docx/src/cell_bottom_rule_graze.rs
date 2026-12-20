//! 下の罫線に触れる最後の行の字の箱を、セルの内側の行とみなす許容。
//!
//! 行の箱は字の大きさ（em）で測るので、字面の無い下の端が罫線の中心を少し越えることがある
//! （官報 0624 の損益計算書は金額の行の箱が下の罫線を 0.5pt 越え、金額の欄が 1 段落に潰れて
//! いた）。下の辺に罫線が無いセル（ページで切れて続く表の最後の行）の下端は表の切れ目なので、
//! 越えた行はそこで描画が切れる（官報 0688）。許容は罫線を描くセルに限る。
use super::*;

/// 行の字の大きさの箱が、描いた下の罫線を越えてよい上限（pt）。詰めて収める行の積み重ねの
/// あふれの上限（20 twips）と同じ 1pt。
const BOTTOM_RULE_GRAZE_PT: f32 = 1.0;

/// 行の字の大きさの箱がセルの内側にあるかを返す。`bottom_rule` のセルだけ、下の罫線を
/// [`BOTTOM_RULE_GRAZE_PT`] まで越える箱も内側とみなす。
pub(super) fn line_inside(cell: &Cell, line: &StructuredTextLine, bottom_rule: bool) -> bool {
    let graze = if bottom_rule {
        BOTTOM_RULE_GRAZE_PT
    } else {
        0.0
    };
    line.top_y <= cell.top
        && line.top_y - structured_line_max_font_size(line) >= cell.bottom - graze
        && line.left_x >= cell.left
        && line.right_x <= cell.right
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 8pt の行を `top` から組んだ、セルの中の一行。
    fn line(top: f32, text: &str) -> StructuredTextLine {
        StructuredTextLine {
            top_y: top,
            left_x: 10.0,
            right_x: 40.0,
            alignment: ParagraphAlignment::Left,
            runs: vec![StructuredTextRun {
                text: text.into(),
                style: StructuredTextStyle {
                    font_size: 8.0,
                    ..StructuredTextStyle::default()
                },
            }],
            split_from_row: false,
            text: text.into(),
            tab_baseline: None,
            algorithm_marker_baseline: None,
        }
    }

    /// 最後の行の箱が下端（y 60）を 0.5pt 越える、高さ 40pt の金額の欄。
    fn grazing_cell() -> Cell {
        let bounds = ParsedBounds {
            x0: 0.0,
            y0: 60.0,
            x1: 50.0,
            y1: 100.0,
        };
        super::super::captions::cell(
            vec![
                line(99.0, "113,191"),
                line(90.0, "86,469"),
                line(67.5, "26,735"),
            ],
            bounds,
        )
    }

    /// 下の罫線を描くセルは、罫線に触れる最後の行も分けた行のまま組む（官報 0624）。
    #[test]
    fn ruled_bottom_keeps_the_grazing_line_apart() {
        let cell = grazing_cell();
        let output = table_cell(&cell, None, TablePlacement::Inline, true).unwrap();
        assert_eq!(output.children.len(), 3);
    }

    /// 下の辺に罫線の無いセルは、下端を越える行を詰めて収めない（官報 0688）。
    #[test]
    fn open_bottom_leaves_the_overhanging_line_to_the_fallback() {
        let cell = grazing_cell();
        assert!(table_cell(&cell, None, TablePlacement::Inline, false).is_none());
    }
}
