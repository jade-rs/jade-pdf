//! glyphの字面とbaselineを混同せず、既存の自作・pure IRへは互換の行座標を返す。
use jade_pdf2docx_parser::ParsedTextElement;

/// 実SDKの有限baselineを優先し、未確認・不正な値だけを従来の矩形下端へ戻す。
pub(super) fn line_y(text: &ParsedTextElement) -> f32 {
    text.baseline_y
        .filter(|y| y.is_finite())
        .unwrap_or(text.bounds.y0)
}

/// 行にまとめるときの文字片の高さ。ルビを埋め込んだ親文字は、行の幅がルビの側へルビの分
/// （親文字の半分の大きさ）だけ広がるので、親文字とルビを合わせた幅の中ほど、つまり親文字の
/// 大きさの四分の一だけルビの側で測る（官報 0632）。
pub(super) fn row_y(text: &ParsedTextElement) -> f32 {
    let ruby = if text.text.contains(super::ruby::ANCHOR) && text.font_size.is_finite() {
        0.25 * text.font_size
    } else {
        0.0
    };
    line_y(text) + ruby
}

#[cfg(test)]
mod tests {
    use super::*;
    use jade_pdf2docx_parser::ParsedBounds;

    /// 下端 `y0` の 8pt の文字片。
    fn text(body: String, y0: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: Some(y0),
            page: 0,
            bounds: ParsedBounds {
                x0: 0.0,
                y0,
                x1: 8.0,
                y1: y0 + 8.0,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body,
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 官報 0632 の下の段の表の最後の行は、日付の欄の 2 行目「四日」と、ルビ（ごう）を振った
    /// 政党名の欄の 2 行目「合」が同じ行に並ぶ。ルビの欄は行送りにルビの幅が入るので、親文字は
    /// 「四日」より 4.5pt ずれ、親文字だけの位置で比べると行の許容差を越えて別の行になる（段の
    /// 行が 1 行増えて「合」が次のページへ出る）。親文字とルビを合わせた幅で比べると同じ行になる。
    #[test]
    fn ruby_base_is_measured_across_its_ruby() {
        use super::super::ruby::{ANCHOR, SEPARATOR, TERMINATOR};
        let date = text("四日".into(), 51.0);
        let base = text(format!("{ANCHOR}合{SEPARATOR}ごう{TERMINATOR}"), 46.5);
        assert!((row_y(&date) - row_y(&base)).abs() <= super::super::TEXT_ROW_Y_TOLERANCE_PT);
        assert_eq!(row_y(&date), line_y(&date));
    }
}
