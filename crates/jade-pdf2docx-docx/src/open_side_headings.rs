//! 行の罫線が一番外の縦罫線より先へ伸びた、罫線の無い外側の欄が、数行の字をまとめた各行の見出しか
//! を確かめる。
//!
//! 縦書きの表を回した座標では、原本の見出しの行（官報 0463 の上の囲み 1 の「項の職」）が外側の欄に
//! なる。表の欄は一つの行に数行の字を持ち、見出しはその最初の行の高さにだけある。字の行ごとに
//! 見出しを求めると欄とみなせないので、表の行ごとに一つの見出しが最初の行にあるかで確かめる。

use super::*;

/// 表の行 `ys` のうち表の欄に字のある行のどれにも、外側の欄 `strip` の字がちょうど一つあり、
/// その行の表の欄の一番上の字の行 `table_lines` と同じ高さにあるか（行の見出し）。
///
/// 外側の欄に二つ以上の字の行がある行は、字の行ごとに対になる欄の字とみなし、この確かめ方を
/// 使わない（欠けた字のある欄を見出しとして取り込まない）。
pub(super) fn head_every_row(ys: &[i32], table_lines: &[f32], strip: &[f32]) -> bool {
    let inside = |y: f32, band: &[i32]| y > band[0] as f32 && y < band[1] as f32;
    let mut headed_rows = 0;
    for band in ys.windows(2) {
        let Some(top) = table_lines
            .iter()
            .copied()
            .filter(|&y| inside(y, band))
            .reduce(f32::max)
        else {
            continue;
        };
        let mut band_heads = strip.iter().filter(|&&head| inside(head, band));
        match (band_heads.next(), band_heads.next()) {
            (Some(&head), None) if (head - top).abs() <= SAME_LINE_PT => headed_rows += 1,
            _ => return false,
        }
    }
    // 見出しの無い行の外側の字や表の行の外の字があれば、見出しの欄ではない。
    headed_rows >= 2 && headed_rows == strip.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用の原本の罫線を作る。
    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    /// 左端 `x0` から `x1` までの、下端 `y0` の 8pt の字の行を作る。
    fn line(value: &str, x0: f32, x1: f32, y0: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
            page: 0,
            text: value.into(),
            font_name: Some("Helvetica".into()),
            font_size: 8.,
            fill_color: Some("000000".into()),
            baseline_y: Some(y0 + 1.),
            bounds: ParsedBounds {
                x0,
                y0,
                x1,
                y1: y0 + 8.,
            },
        }
    }

    /// 行の罫線 3 本が左の縦罫線（x 97）より先の x 69 まで伸び、左に縦罫線の無い 2 行の表（官報
    /// 0463 の上の囲み 1 を回した形を模した自作の入力）。外側の欄の見出しは各行の最初の字の行の高さに
    /// あり、`headings` が偽なら置かない。
    fn source(headings: bool) -> ParsedDocument {
        let graphics = vec![
            rule(69., 641., 209., 641.),
            rule(69., 682., 209., 682.),
            rule(69., 731., 209., 731.),
            rule(97., 641., 97., 731.),
            rule(209., 641., 209., 731.),
        ];
        let mut text_elements = vec![
            line("Section thirteen, first item", 101., 205., 719.),
            line("of the regional office law", 101., 204., 711.),
            line("and the head of the", 101., 205., 703.),
            line("regional office", 101., 160., 695.),
            line("Section thirteen, first item", 101., 205., 670.),
            line("of the regional office law", 101., 204., 662.),
            line("the head", 101., 150., 654.),
        ];
        if headings {
            text_elements.push(line("Item", 74., 92., 719.));
            text_elements.push(line("Item", 74., 92., 670.));
        }
        ParsedDocument {
            source_diagonals: Vec::new(),
            quality: Default::default(),
            path: "open-side-headings.pdf".into(),
            byte_len: 1,
            header: "%PDF-1.7".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![ParsedPage {
                page_number: 0,
                width: 595.,
                height: 842.,
                rotation: 0,
            }],
            graphics,
            fills: Vec::new(),
            text_elements,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
        }
    }

    /// 罫線で囲んだ表の列幅（twips）。
    fn column_widths(headings: bool) -> Vec<usize> {
        let parsed = source(headings);
        infer_positioned_table_from_graphics(&parsed, 0, &parsed.graphics)
            .expect("ruled two-row table")
            .column_widths_twips
    }

    /// 行ごとに一つの見出しが開いた端の先にあれば、見出しの列として表に入れる（官報 0463）。
    #[test]
    fn the_heading_of_each_multi_line_row_becomes_a_column() {
        assert_eq!(column_widths(true), vec![560, 2240]);
    }

    /// 字の無い帯は表の外のまま。
    #[test]
    fn an_empty_strip_past_the_last_rule_stays_outside() {
        assert_eq!(column_widths(false), vec![2240]);
    }

    /// 見出しは、行ごとに一つ、その行の一番上の字の行の高さにあるときだけ認める。
    #[test]
    fn only_one_heading_at_the_top_line_of_each_row_heads_it() {
        let ys = [641, 682, 731];
        let table = [723., 715., 674., 666.];
        assert!(head_every_row(&ys, &table, &[723., 674.]));
        assert!(!head_every_row(&ys, &table, &[723.]));
        assert!(!head_every_row(&ys, &table, &[715., 674.]));
        assert!(!head_every_row(&ys, &table, &[723., 674., 666.]));
    }
}
