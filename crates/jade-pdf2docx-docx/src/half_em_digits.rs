//! 明朝の原本で半em送りの数字を、数字の広いヒラギノ明朝で組んでも原本の長さに収める。
//!
//! ヒラギノ明朝 ProN W3 の数字は 0.588em で、原本の明朝の半em（0.5em）より広い。数字の多い行
//! （官報 0315 の「0140102の項、0140103の項、」）は原本より長くなり、セルの中で折り返して
//! 行の高さを固定した表から字がはみ出す。字形は変えずに、run の字間だけで原本の長さにそろえる。
use super::*;

/// ヒラギノ明朝 ProN W3 の数字の送り（em）。
const HIRAGINO_DIGIT_EM: f32 = 0.588;
/// 字間を詰める run に要る、数字の最小の数。
const MIN_DIGITS: usize = 3;
/// 字間で詰める、はみ出しの下限（字の大きさに対する比）と上限（run の長さに対する比）。
/// 行の長さを合わせる [`fit_to_source_extent`] と同じ範囲。数字の送りの差（一字 0.088em）で
/// 説明できる分は、上限に数えない。
const MIN_EXCESS_EMS: f32 = 0.4;
const MAX_EXCESS_RATIO: f32 = 0.15;

/// 数字を含む明朝の run が、ヒラギノ明朝で原本の字の枠より長くなる分を字間で詰める（twips、負）。
/// 数字以外の字は一emで見積もる（官報は行末の読点を半角に詰めて組むので、原本はさらに短い）。
pub(super) fn spacing(text: &ParsedTextElement) -> Option<i32> {
    let size = text.font_size;
    let name = text.font_name.as_deref()?;
    if !size.is_finite()
        || size <= 0.
        || text.font_weight.is_some_and(|weight| weight > 500)
        || docx_font_name_from_pdf_font_name(name) != "Hiragino Mincho ProN"
    {
        return None;
    }
    let mut digits = 0usize;
    let mut wide = 0usize;
    for ch in text.text.chars() {
        if ch.is_ascii_digit() {
            digits += 1;
        } else if u32::from(ch) >= 0x3000 {
            wide += 1;
        } else {
            return None;
        }
    }
    let bounds = normalized_bounds(text.bounds);
    let extent = bounds.x1 - bounds.x0;
    let estimate = size * (wide as f32 + HIRAGINO_DIGIT_EM * digits as f32);
    let excess = estimate - extent;
    if digits < MIN_DIGITS
        || !extent.is_finite()
        || excess < MIN_EXCESS_EMS * size
        || excess - (HIRAGINO_DIGIT_EM - 0.5) * size * digits as f32 > MAX_EXCESS_RATIO * estimate
    {
        return None;
    }
    Some(-((excess * 20. / (digits + wide) as f32).ceil() as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(body: &str, width: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            page: 0,
            text: body.into(),
            font_name: Some("DFHSMinchoRPro6N-W3".into()),
            font_size: 8.,
            font_weight: None,
            fill_color: None,
            baseline_y: None,
            bounds: ParsedBounds {
                x0: 100.,
                y0: 300.,
                x1: 100. + width,
                y1: 308.,
            },
        }
    }

    /// 14 字の半em数字と 6 字の全角（8pt）は原本で 104pt。ヒラギノでは 9.9pt 長くなるので、
    /// 20 字に分けて一字 0.5pt（10 twips）詰める。
    #[test]
    fn half_em_digits_in_a_mincho_run_are_tightened_to_the_source_length() {
        assert_eq!(
            spacing(&text("0140102の項、0140103の項、", 104.)),
            Some(-10)
        );
    }

    /// ほとんどが数字の行は、数字の送りの差だけで run の長さの 15% に届く。28 字の半em数字と
    /// 12 字の全角は、読点を詰めた原本で 190pt、ヒラギノでは 227.7pt。
    #[test]
    fn runs_made_mostly_of_digits_are_tightened_too() {
        let body = "1086から1090まで、1093から1095まで、1098、1099、1101";
        assert_eq!(spacing(&text(body, 190.)), Some(-19));
    }

    #[test]
    fn runs_whose_source_digits_are_not_half_em_keep_their_spacing() {
        assert_eq!(spacing(&text("0140102の項、0140103の項、", 118.)), None);
        assert_eq!(spacing(&text("令和八年", 32.)), None);
        assert_eq!(spacing(&text("12の項", 20.)), None);
    }
}
