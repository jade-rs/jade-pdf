//! 下の罫線の無い（次のページへ続く）表の行の高さを、原本の横罫線から測る。
use super::*;

/// 下端の横罫線だけが無い表は、下端を整数の格子から取り、ほかの境界は原本の罫線の位置を使う。
/// すべての境界を罫線で確かめた格子（`fractional_table_rules::physical_grid`）が無いと、行の
/// 高さが全く付かず、見出しの行が字の高さまで縮む（官報 0688 の 2 つ目の新旧対照表: 18pt → 11pt）。
/// 返す高さは上の行から順の twips。
pub(super) fn heights(
    graphics: &[ParsedGraphicElement],
    xs: &[i32],
    ys: &[i32],
    page: Option<usize>,
) -> Option<Vec<f32>> {
    let (&bottom, above) = ys.split_first()?;
    let grid = fractional_table_rules::physical_grid(graphics, xs, above, page)?;
    let lowest = *grid.ys.first()?;
    let last = ((lowest - bottom as f32) * 20.).round();
    let mut heights = grid.heights(0.)?;
    heights.push((last > 0.).then_some(last)?);
    Some(heights)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 原本の罫線（下から上への座標）。
    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    /// 見出しの行の下の罫線と上の罫線はあるが、表の下端に罫線が無い（次のページへ続く）。
    /// 見出しの行は原本の 18pt、本文の行は下端までの残り。
    #[test]
    fn an_open_bottom_keeps_the_measured_rows_above_it() {
        let graphics = vec![
            rule(10., 0., 10., 100.),
            rule(200., 0., 200., 100.),
            rule(10., 100., 200., 100.),
            rule(10., 82., 200., 82.),
        ];
        let (xs, ys) = ([10, 200], [0, 82, 100]);
        assert_eq!(
            fractional_table_rules::physical_grid(&graphics, &xs, &ys, Some(0)),
            None
        );
        assert_eq!(
            heights(&graphics, &xs, &ys, Some(0)),
            Some(vec![360., 1640.])
        );
        // 縦の罫線が足りない表は測らない。
        assert_eq!(heights(&graphics[1..], &xs, &ys, Some(0)), None);
    }

    /// セルの字（下から上への座標）。
    fn text(body: &str, x0: f32, y1: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0: y1 - 8.,
                x1: x0 + 8. * body.chars().count() as f32,
                y1,
            },
            font_size: 8.,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 次のページへ続く 2 列の表（下の罫線が無い）は、見出しの行の原本の高さを持つ。
    #[test]
    fn a_table_continued_on_the_next_page_keeps_its_row_heights() {
        let graphics = vec![
            rule(100., 400., 100., 500.),
            rule(250., 400., 250., 500.),
            rule(400., 400., 400., 500.),
            rule(100., 500., 400., 500.),
            rule(100., 482., 400., 482.),
        ];
        let parsed = ParsedDocument {
            quality: QualityReport::default(),
            path: std::path::PathBuf::new(),
            byte_len: 0,
            header: "%PDF-1.4".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 4 },
            page_count: 1,
            pages: vec![ParsedPage {
                page_number: 0,
                width: 595.0,
                height: 842.0,
                rotation: 0,
            }],
            graphics,
            fills: Vec::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            text_elements: vec![
                text("改正後", 160., 495.),
                text("改正前", 310., 495.),
                text("一　削除", 110., 470.),
                text("一　同左", 260., 470.),
            ],
            source_diagonals: Vec::new(),
        };
        let tables = infer_positioned_tables_from_pdf_graphics(&parsed);
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].source_row_heights_twips, Some(vec![360., 1640.]));
    }
}
