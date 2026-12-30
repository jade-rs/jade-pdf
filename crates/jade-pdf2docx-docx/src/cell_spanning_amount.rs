//! 位置を確かめた一行だけの減の印つきの金額のうち、セルの左右の端までをほぼ埋めるもの（官報 1216 の
//! 「△81,304,372」。45pt のセルの左の罫線から 2pt、右の罫線まで 1pt）を、位置の分からない金額と
//! 同じく原本の右端にそろえ、セルに収めて組む。
//!
//! 原本の △ は字の枠より小さく描かれ、一emの △ で組むと行が原本より長くなる。原本の左の空きを
//! 字下げにすると最後の字が次の行へ折り返す。左右の空きが半em未満では、右にそろえる判定
//! （[`numeric_right_indent`] の右の空きが左の空きの半分未満）も誤差で外れる。セルを埋める金額に
//! 左の字下げの意味は無いので、右端にそろえて組む。印の無い金額は代替fontの字間の詰め
//! （[`half_em_digits`] など）で原本の長さに収まるので、書体を変えない。
use super::*;

/// セルを埋めるとみる、金額の行とセルの罫線の間の左右それぞれの空きの上限（字の大きさに対する比）。
const MAX_EDGE_GAP_EM: f32 = 0.5;

/// 金額だけの一行のセルの段落。原本の字下げを確かめた（`indented`）行は、減の印で始まり、セルの
/// 左右の端までを埋めるときだけ組み直す。
pub(crate) fn paragraph(cell: &Cell, indented: bool) -> Option<Paragraph> {
    if indented && !(signed(cell) && spans_cell(cell)) {
        return None;
    }
    unplaced_amount_paragraph(cell)
}

/// 一行だけのセルの行が減の印（△・▲）で始まるか。
fn signed(cell: &Cell) -> bool {
    single_line_text(cell).is_some_and(|text| text.trim_start().starts_with(['△', '▲']))
}

/// 一行だけのセルの行が、印の後が金額（数字と区切りの `,`・`.`）だけで、左右の罫線から
/// [`MAX_EDGE_GAP_EM`] 未満の所まで届き、その長さを字そのもの（印は一em、数字は半em、区切りは
/// 四分em）で埋めるか。印を欄の左端に、金額を右端に離して描いた行
/// （官報 0712 の「△　3,559」。[`signed_amount_tab`] の形）は、字の間の空きで届くので含めない。
fn spans_cell(cell: &Cell) -> bool {
    let [line] = cell.lines.as_slice() else {
        return false;
    };
    let Some(size) = line.runs.first().map(|run| run.style.font_size) else {
        return false;
    };
    let text = line_text(line);
    let body = text.trim().trim_start_matches(['△', '▲']);
    // 金額でない字（和字など）があれば、字そのものの長さを数えない。
    let Some(ems) = body
        .chars()
        .map(|ch| match ch {
            '0'..='9' => Some(0.5),
            ',' | '.' => Some(0.25),
            _ => None,
        })
        .sum::<Option<f32>>()
    else {
        return false;
    };
    let nominal = size * (1.0 + ems);
    let slack = MAX_EDGE_GAP_EM * size;
    let gaps = [line.left_x - cell.left, cell.right - line.right_x];
    size > 0.0
        && gaps.iter().all(|gap| *gap < slack)
        && line.right_x - line.left_x <= nominal + slack
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    /// 左端 `left_x`・右端 `right_x` の 8pt の一行を持つ、`left` から `right` までのセル。
    fn cell(left: f32, right: f32, left_x: f32, right_x: f32, text: &str) -> Cell {
        let run = StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_name: Some("Ryumin-Light".into()),
                font_size: 8.0,
                ..StructuredTextStyle::default()
            },
        };
        Cell {
            background: None,
            left,
            right,
            top: 300.0,
            bottom: 290.0,
            lines: vec![StructuredTextLine {
                top_y: 299.0,
                left_x,
                right_x,
                alignment: ParagraphAlignment::Left,
                runs: vec![run],
                split_from_row: false,
                text: text.into(),
                tab_baseline: None,
                algorithm_marker_baseline: None,
            }],
            single_line_runs: Vec::new(),
            fallback_runs: Vec::new(),
            logical_row_right_anchor: None,
            source_tabs: None,
            fitted_source_width: None,
            closes_at_tier_edge: false,
            on_vertical_page: false,
        }
    }

    /// 官報 1216：45pt のセルの左の罫線から 2pt、右の罫線まで 1pt の「△81,304,372」は、原本の
    /// 字下げがあっても右にそろえ、数字を Times にしてセルに収める。セルの中ほどに置いた金額は、
    /// 原本の字下げのまま組む。
    #[test]
    fn an_amount_spanning_its_cell_is_right_aligned_to_fit() {
        let spanning = cell(100.0, 145.0, 102.0, 144.0, "△81,304,372 ");
        let xml = String::from_utf8(paragraph(&spanning, true).unwrap().build()).unwrap();
        assert!(xml.contains(r#"<w:jc w:val="right" />"#), "{xml}");
        assert!(xml.contains(r#"w:right="20""#), "{xml}");
        assert!(xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
        assert!(xml.contains(">81,304,372</w:t>"), "{xml}");
        // (45 - 1 - 2) / 44 = 95%。
        assert!(xml.contains(r#"<w:w w:val="95" />"#), "{xml}");
        // 印を左端に、金額を右端に離して描いた行は扱わない。
        let apart = cell(100.0, 145.0, 101.0, 144.0, "△3,559");
        assert!(paragraph(&apart, true).is_none());
        // 印の無い金額は、セルを埋めても原本の字下げのまま組む。
        let unsigned = cell(100.0, 145.0, 102.0, 144.0, "2,239,498,070");
        assert!(paragraph(&unsigned, true).is_none());
        let inside = cell(100.0, 160.0, 110.0, 152.0, "△81,304,372");
        assert!(paragraph(&inside, true).is_none());
        assert!(paragraph(&inside, false).is_some());
    }

    /// 印の後が金額（数字と区切り）でない行は、セルを埋めても金額の長さとみない。和字は一字で
    /// 一em あり、UTF-8 の 3 byte を四分em ずつに数えると金額の長さに入ってしまう。
    #[test]
    fn a_signed_note_spanning_its_cell_is_not_an_amount() {
        assert!(spans_cell(&cell(100.0, 125.0, 101.0, 124.0, "△81,304")));
        assert!(!spans_cell(&cell(100.0, 125.0, 101.0, 124.0, "△印は")));
    }
}
