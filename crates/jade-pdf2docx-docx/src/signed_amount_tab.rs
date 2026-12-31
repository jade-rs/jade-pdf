//! 欄の左端に減の印、右端に金額を離して描いた表のセルの行（官報 0324 の「△　　839,236,580」）を、
//! 原本と同じく印を左に、金額を右揃えのタブで右端に組む。
use super::*;
use docx_rs::TabValueType;

/// 減の印と金額の間を、離して描いたとみる空きの下限（字の大きさに対する割合）。
const MIN_GAP_EM: f32 = 0.5;

/// 印と金額の二つの run だけの行で、印が欄の左端に、金額が欄の右端に離れて描かれていれば、
/// 印の後ろに金額の右端の位置の右揃えのタブを置いた段落を返す。
pub(super) fn paragraph(line: &StructuredTextLine, left: f32, right: f32) -> Option<Paragraph> {
    let [sign, amount] = line.runs.as_slice() else {
        return None;
    };
    let mut marks = sign.text.trim().chars();
    let em = sign.style.font_size;
    let (Some(mark), None) = (marks.next(), marks.next()) else {
        return None;
    };
    let value = amount.text.trim();
    let (Some(at), Some(to)) = (sign.style.source_rect, amount.style.source_rect) else {
        return None;
    };
    if !is_minus_sign(mark)
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b',')
        // 三桁までの金額（官報 0712 の「△　　37」）も、印と離れて右端に描かれていれば金額とみなす。
        || !(single_amount(value) || (1..=3).contains(&value.len()) && !value.contains(','))
        || !em.is_finite()
        || em <= 0.
        || amount.style.font_size != em
        || at.x1 <= left
        || at.x0 > left + em
        || to.x1 > right + 0.05
        || right - to.x1 >= em
        || to.x0 - at.x1 < MIN_GAP_EM * em
    {
        return None;
    }
    let position = pdf_points_to_twips(to.x1 - left)?;
    let mut trimmed = amount.clone();
    trimmed.text = value.to_string();
    let paragraph = Paragraph::new().add_run(native_table_text::cell_run(sign));
    Some(
        source_cell_tab_stops::add_tab(paragraph, position, TabValueType::Right)
            .add_run(native_table_text::cell_run(&trimmed)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 原本の字片から、表のセルの一行を作る。
    fn line(pieces: &[(&str, f32, f32)]) -> StructuredTextLine {
        let texts = pieces
            .iter()
            .map(|&(text, x0, x1)| ParsedTextElement {
                horizontal_scale: None,
                underline: None,
                source_background: None,
                fill_stroke_width: None,
                font_weight: None,
                baseline_y: Some(408.664),
                page: 0,
                bounds: ParsedBounds {
                    x0,
                    x1,
                    y0: 408.664,
                    y1: 416.664,
                },
                font_size: 8.,
                font_name: Some("Ryumin-Light".into()),
                fill_color: None,
                text: text.into(),
            })
            .collect::<Vec<_>>();
        let row = texts.iter().collect::<Vec<_>>();
        let runs = structured_text_runs_from_row(&row, &[]);
        StructuredTextLine {
            top_y: 416.664,
            left_x: pieces[0].1,
            right_x: pieces[pieces.len() - 1].2,
            alignment: ParagraphAlignment::Left,
            text: runs.iter().map(|run| run.text.as_str()).collect(),
            runs,
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
        }
    }

    /// 段落の XML。
    fn xml(paragraph: Paragraph) -> String {
        String::from_utf8(docx_rs::BuildXML::build(&paragraph)).unwrap()
    }

    /// 官報 0324：欄（282.5–339.5）の左の罫線の手前から描く △ と、右端の 839,236,580 は、
    /// △ の後ろに金額の右端（欄の左から 56.5pt = 1130 twips）の右揃えのタブを置いて組む。
    #[test]
    fn a_sign_at_the_left_and_an_amount_at_the_right_keep_apart() {
        let line = line(&[("△", 281., 289.), ("839,236,580", 299., 339.)]);
        let xml = xml(paragraph(&line, 282.5, 339.5).unwrap());
        assert!(
            xml.contains(r#"<w:tab w:val="right" w:pos="1130" />"#),
            "{xml}"
        );
        let sign = xml.find("△").unwrap();
        let tab = xml.find("<w:tab />").unwrap();
        let amount = xml.find("839,236,580").unwrap();
        assert!(sign < tab && tab < amount, "{xml}");
    }

    /// 官報 0712：三桁までの金額も、印と離して右端に組む。区切りだけの字は金額ではない。
    #[test]
    fn an_amount_below_a_thousand_keeps_its_right_edge() {
        let amount = line(&[("△", 332., 340.), ("37", 350., 358.)]);
        let xml = xml(paragraph(&amount, 325., 361.).unwrap());
        assert!(
            xml.contains(r#"<w:tab w:val="right" w:pos="660" />"#),
            "{xml}"
        );
        let separators = line(&[("△", 332., 340.), (",,", 350., 358.)]);
        assert!(paragraph(&separators, 325., 361.).is_none());
    }

    /// 印が金額のすぐ前にある行、印の無い行、金額が欄の右端から離れた行は扱わない。
    #[test]
    fn adjacent_signs_and_loose_amounts_keep_the_usual_layout() {
        let adjacent = line(&[("△", 291., 299.), ("839,236,580", 299., 339.)]);
        assert!(paragraph(&adjacent, 282.5, 339.5).is_none());
        let label = line(&[("注", 283., 291.), ("839,236,580", 299., 339.)]);
        assert!(paragraph(&label, 282.5, 339.5).is_none());
        let short = line(&[("△", 283., 291.), ("839,236,580", 299., 320.)]);
        assert!(paragraph(&short, 282.5, 339.5).is_none());
    }
}
