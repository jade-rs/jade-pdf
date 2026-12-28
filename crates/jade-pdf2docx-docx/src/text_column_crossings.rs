//! 縦罫線の無い表で字の行の中心から推定した列の境界のうち、どの行でも字の行がまたぐものを除く。
//!
//! 一つのセルの段落は、最後の行や割注の手前で切れた行が短い。行の中心は行の長さで動くので、
//! 長い行と短い行の中心が二つの群に分かれ、その間に罫線の無い列の境界を推定してしまう
//! （官報 0463 の上の囲み 1。5 行の縦書きのセルが 900 と 1340 twips の二列に割れ、13 字の行が
//! 67pt の列で折り返して exact の行の下に隠れた）。字の行がすべての行でまたぐ境界は、
//! どの行でも字を分けていないので、列の境界ではない。

use super::*;

/// 境界 `x` が、格子 `xs`・`ys` の行のどれか一つで字の行にまたがれずに字を分けているか。
///
/// 字の幅の半分を超えて両側に出ている字の行だけをまたいだとみなす（はみ出しは除く）。
pub(super) fn separates_some_row<'a>(
    texts: impl Iterator<Item = &'a ParsedTextElement>,
    x: f32,
    xs: &[i32],
    ys: &[i32],
) -> bool {
    let (Some(&left), Some(&right)) = (xs.first(), xs.last()) else {
        return true;
    };
    let rows = ys.len().saturating_sub(1);
    let mut crossed = vec![false; rows];
    for text in texts {
        let bounds = normalized_bounds(text.bounds);
        let center_x = (bounds.x0 + bounds.x1) / 2.0;
        if center_x < left as f32 - 1.0 || center_x > right as f32 + 1.0 {
            continue;
        }
        let Some(row) = row_index_for_y((bounds.y0 + bounds.y1) / 2.0, ys) else {
            continue;
        };
        let reach = text.font_size.max(1.0) / 2.0;
        if bounds.x0 < x - reach && bounds.x1 > x + reach {
            crossed[row] = true;
        }
    }
    crossed.iter().any(|crossed| !crossed)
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

    /// 左右の縦罫線だけで内側に縦罫線の無い 2 行の囲みに、字の行 `text_elements` を置く。
    fn source(text_elements: Vec<ParsedTextElement>) -> ParsedDocument {
        let graphics = vec![
            rule(100., 600., 100., 700.),
            rule(212., 600., 212., 700.),
            rule(100., 600., 212., 600.),
            rule(100., 650., 212., 650.),
            rule(100., 700., 212., 700.),
        ];
        ParsedDocument {
            source_diagonals: Vec::new(),
            quality: Default::default(),
            path: "text-column-crossings.pdf".into(),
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

    /// 罫線で囲んだ表の、`text_elements` から推定した列幅（twips）。
    fn column_widths(text_elements: Vec<ParsedTextElement>) -> Vec<usize> {
        let parsed = source(text_elements);
        infer_positioned_table_from_graphics(&parsed, 0, &parsed.graphics)
            .expect("ruled two-row box")
            .column_widths_twips
    }

    /// 各行のセルは同じ左端から組んだ段落で、長い行と最後の短い行を持つ（官報 0463 の上の囲み 1 を
    /// 回した形を模した自作の入力）。
    #[test]
    fn a_short_last_line_does_not_split_its_cell_into_columns() {
        let widths = column_widths(vec![
            line("Section thirteen, first item", 104., 208., 688.),
            line("of the regional office law", 104., 207., 679.),
            line("and the head of the", 104., 208., 670.),
            line("office", 104., 128., 661.),
            line("Section thirteen, first item", 104., 208., 638.),
            line("of the regional office law", 104., 207., 629.),
            line("the head", 104., 134., 620.),
        ]);
        assert_eq!(widths, vec![2240]);
    }

    /// 罫線の無い列の境界の両側に、どの行でも字が分かれて並ぶ表は、二列のまま。
    #[test]
    fn unruled_columns_clear_of_text_stay_split() {
        let widths = column_widths(vec![
            line("Head", 104., 128., 688.),
            line("Office", 104., 130., 679.),
            line("Section thirteen", 150., 208., 688.),
            line("first item", 150., 190., 679.),
            line("Head", 104., 128., 638.),
            line("Office", 104., 130., 629.),
            line("Section twelve", 150., 205., 638.),
            line("second item", 150., 196., 629.),
        ]);
        assert_eq!(widths.len(), 2);
    }
}
