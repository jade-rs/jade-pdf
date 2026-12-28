//! 表の列が、列の中の 1 行の字と両側のセルの余白を収められるかを測る。
//!
//! 字の範囲で列の端を決めた罫線の無い表（縦書きの財務諸表の要旨など）は、既定のセルの左右の
//! 余白を引くと列の中が字の行より狭くなり、金額の最後の字が次の行へ折り返す。
use super::PositionedTable;

/// 字の大きさ `font_size`（pt）で組む `text` の、最も長い行の長さ（twips）。和字を 1 字、
/// ASCII の字を半字と数える。
fn longest_line_twips(text: &str, font_size: f32) -> f32 {
    text.lines()
        .map(|line| {
            line.trim()
                .chars()
                .map(|ch| if ch.is_ascii() { 0.5 } else { 1.0 })
                .sum::<f32>()
        })
        .fold(0.0, f32::max)
        * font_size
        * 20.0
}

/// 表のどれかの列が、その列の最も長い 1 行と両側の余白 `margin`（twips）を収められないか。
/// 列の数と字の欄の数が合う行だけを測る。
pub(super) fn any_column_too_narrow(table: &PositionedTable, margin: usize) -> bool {
    let Some(font_size) = table
        .font_size
        .filter(|size| size.is_finite() && *size > 0.0)
    else {
        return false;
    };
    let widths = &table.column_widths_twips;
    table
        .table
        .rows
        .iter()
        .filter(|row| row.len() == widths.len())
        .any(|row| {
            row.iter().zip(widths).any(|(text, &width)| {
                let needed = longest_line_twips(text, font_size);
                needed > 0.0 && (width as f32) < needed + (2 * margin) as f32
            })
        })
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use docx_rs::BuildXML;

    /// 回した座標の 8pt の文字片。
    fn text(body: &str, x0: f32, y: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0: y,
                x1: x0 + 8.0 * body.chars().count() as f32,
                y1: y + 7.7,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 官報 0855 の上の段の貸借対照表の要旨は、罫線の無い科目と漢数字の金額の二欄の表。金額の
    /// 欄は金額の字の範囲に半字ずつ足した幅で、既定のセルの余白を両側に引くと「七〇、五〇四」が
    /// 収まらず、最後の字が次の行へ折り返して表が原本の倍の行数になる。列の中は 1 行の金額を
    /// 収める。
    #[test]
    fn statement_amount_column_holds_its_amount_on_one_line() {
        let mut texts = vec![
            text("貸借対照表の要旨", 85.0, 520.0),
            text("資産の部", 93.0, 510.0),
        ];
        for (index, (item, amount)) in [
            ("流動資産", "七〇、五〇四"),
            ("固定資産", "一、六〇九"),
            ("合計", "七二、一一四"),
            ("流動負債", "三九、八二〇"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 500.0 - 10.0 * index as f32;
            texts.push(text(item, 61.0, y));
            texts.push(text(amount, 236.0 - 8.0 * amount.chars().count() as f32, y));
        }
        let mut parsed = source_grid_selection_tests::source();
        parsed.pages[0].width = 842.0;
        parsed.pages[0].height = 595.0;
        parsed.pages[0].rotation = vertical_pages::MARK + 360;
        parsed.text_elements = texts;
        let table = statement_tables::infer(&parsed, 0).remove(0);
        let xml = String::from_utf8(
            apply_positioned_table_layout(Table::new(Vec::new()), &table, 57.0).build(),
        )
        .unwrap();
        let margin = xml
            .split("<w:left w:w=\"")
            .nth(1)
            .and_then(|tail| tail.split('"').next())
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap();
        let amount_column = table.column_widths_twips[1];
        assert!(
            amount_column >= 6 * 160 + 2 * margin,
            "column {amount_column} margin {margin}"
        );
    }
}
