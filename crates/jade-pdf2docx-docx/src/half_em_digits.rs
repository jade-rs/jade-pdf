//! 明朝の原本で半em送りの数字を、数字の広いヒラギノ明朝で組んでも原本の長さに収める。
//!
//! ヒラギノ明朝 ProN W3 の数字は 0.588em で、原本の明朝の半em（0.5em）より広い。数字のある行
//! （官報 0315 の「0140102の項、0140103の項、」、0978 の「法第14条」）は原本より長くなり、
//! セルの中で折り返したり、横倒しのページで段の境の罫線にかかったりする。字形は変えずに、
//! 行の字間だけで原本の長さにそろえる。
use super::*;

/// ヒラギノ明朝 ProN W3 の数字の送り（em）。
const HIRAGINO_DIGIT_EM: f32 = 0.588;
/// 字間で詰める、はみ出しの上限（行の長さに対する比）。行の長さを合わせる
/// [`fit_to_source_extent`] と同じ。数字の送りの差（一字 0.088em）で説明できる分は数えない。
const MAX_EXCESS_RATIO: f32 = 0.15;
/// 行で合わせるときの、一字あたりのはみ出しの下限（twips）。これより小さいと、1 twip に
/// 切り上げた字間で詰めた分がはみ出しより大きくなる。
const MIN_EXCESS_TWIPS_PER_CHAR: f32 = 0.5;
/// 文字片を一つずつ合わせるときの、数字の最小の数と、はみ出しの下限（字の大きさに対する比）。
/// 段落の約物の詰めは run に字間のある段落を詰めないので、はみ出しの大きい文字片だけにする。
const FRAGMENT_MIN_DIGITS: usize = 3;
const FRAGMENT_MIN_EXCESS_EMS: f32 = 0.4;

/// 数字を含む明朝の行が、ヒラギノ明朝で原本の行の両端より長くなる分を、行のすべての run に
/// 同じ字間で詰める。文字片ごとではなく行で合わせるのは、原本が継ぎ目の約物を半角に詰めて
/// 次の文字片を前から描くから（0818）。行で合わせられないとき（欧文や字の大きさの違う文字片の
/// ある行）は、[`fragment_spacing`] の字間が残る。本文の行だけに使う。表のセルは文字片ごとに
/// 組み、段落の約物の詰め（`compress_horizontal_sections`）は字間の無い段落だけを詰めるので、
/// セルの一つの文字片に字間を付けると、同じセルの他の文字片が詰まらなくなる。
pub(super) fn fit(row: &[&ParsedTextElement], runs: &mut [StructuredTextRun]) {
    if runs.iter().any(|run| {
        run.style.source_spacing.is_some()
            || run.style.placement.is_some()
            || run.style.ruby.is_some()
            || run.style.source_stretch.is_some()
            || run.style.synthetic_separator
    }) || runs
        .iter()
        .map(|run| run.text.as_str())
        .ne(row.iter().map(|text| text.text.as_str()))
    {
        return;
    }
    let Some(spacing) = spacing(row, 1, 0.) else {
        return;
    };
    for run in runs {
        run.style.half_em_digit_spacing = Some(spacing);
    }
}

/// 一つの文字片を、その文字片の両端に合わせる字間（はみ出しの大きいものだけ）。
pub(super) fn fragment_spacing(text: &ParsedTextElement) -> Option<i32> {
    spacing(&[text], FRAGMENT_MIN_DIGITS, FRAGMENT_MIN_EXCESS_EMS)
}

/// 文字片の並びを詰める字間（twips、負）。`min_digits` 字以上の数字があり、はみ出しが字の
/// 大きさの `min_excess_ems` 倍以上の時だけ。数字以外の字は一emで見積もる（官報は行末や
/// 継ぎ目の読点を半角に詰めて組むので、原本はさらに短い）。
fn spacing(row: &[&ParsedTextElement], min_digits: usize, min_excess_ems: f32) -> Option<i32> {
    let size = row.first()?.font_size;
    if !size.is_finite()
        || size <= 0.
        || row.iter().any(|text| {
            (text.font_size - size).abs() > 0.01
                || text.font_weight.is_some_and(|weight| weight > 500)
                || text.font_name.as_deref().is_none_or(|name| {
                    docx_font_name_from_pdf_font_name(name) != "Hiragino Mincho ProN"
                })
        })
    {
        return None;
    }
    let mut digits = 0usize;
    let mut wide = 0usize;
    for ch in row.iter().flat_map(|text| text.text.chars()) {
        if ch.is_ascii_digit() {
            digits += 1;
        } else if u32::from(ch) >= 0x3000 {
            wide += 1;
        } else {
            return None;
        }
    }
    let (x0, x1) = row
        .iter()
        .map(|text| normalized_bounds(text.bounds))
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(x0, x1), bounds| {
            (x0.min(bounds.x0), x1.max(bounds.x1))
        });
    let extent = x1 - x0;
    let estimate = size * (wide as f32 + HIRAGINO_DIGIT_EM * digits as f32);
    let excess = estimate - extent;
    let per_char = excess * 20. / (digits + wide) as f32;
    if digits < min_digits
        || !extent.is_finite()
        || excess < min_excess_ems * size
        || per_char < MIN_EXCESS_TWIPS_PER_CHAR
        || excess - (HIRAGINO_DIGIT_EM - 0.5) * size * digits as f32 > MAX_EXCESS_RATIO * estimate
    {
        return None;
    }
    Some(-(per_char.ceil() as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(body: &str, x0: f32, width: f32) -> ParsedTextElement {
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
                x0,
                y0: 300.,
                x1: x0 + width,
                y1: 308.,
            },
        }
    }

    /// 本文の行として文字片を組み、各 run の字間を返す。
    fn row_spacing(row: &[ParsedTextElement]) -> Vec<Option<i32>> {
        let segment = TextRowSegment {
            texts: row.iter().collect(),
            split_from_row: false,
        };
        structured_text_line_from_segment(&segment, &[], 600.)
            .map(|line| line.runs)
            .unwrap_or_default()
            .iter()
            .map(|run| run.style.half_em_digit_spacing)
            .collect()
    }

    /// 14 字の半em数字と 6 字の全角（8pt）は原本で 104pt。ヒラギノでは 9.9pt 長くなるので、
    /// 20 字に分けて一字 0.5pt（10 twips）詰める。
    #[test]
    fn half_em_digits_in_a_mincho_run_are_tightened_to_the_source_length() {
        assert_eq!(
            row_spacing(&[text("0140102の項、0140103の項、", 100., 104.)]),
            [Some(-10)]
        );
    }

    /// ほとんどが数字の行は、数字の送りの差だけで run の長さの 15% に届く。28 字の半em数字と
    /// 12 字の全角は、読点を詰めた原本で 190pt、ヒラギノでは 227.7pt。
    #[test]
    fn runs_made_mostly_of_digits_are_tightened_too() {
        let body = "1086から1090まで、1093から1095まで、1098、1099、1101";
        assert_eq!(row_spacing(&[text(body, 100., 190.)]), [Some(-19)]);
    }

    /// 数字が 2 字だけの行も、ヒラギノの数字の分（2 × 0.088em = 1.4pt）だけ原本より長い。
    /// 横倒しのページで段の境の罫線にかかるので、21 字に分けて一字 2 twips 詰める（0978）。
    #[test]
    fn a_line_with_a_few_digits_is_tightened_to_the_source_length() {
        assert_eq!(
            row_spacing(&[text("きる者（法第14条第１号の規定により文部科", 77., 160.)]),
            [Some(-2)]
        );
    }

    /// 原本は文字片の継ぎ目の読点を半角に詰め、次の文字片を 3pt 前から描く（0818）。文字片ごとに
    /// 合わせると継ぎ目の分だけ行が長いので、行の両端の長さ（99pt）に合わせる。
    #[test]
    fn fragments_joined_after_a_half_width_mark_are_fitted_as_one_line() {
        assert_eq!(
            row_spacing(&[
                text("0140029の項、", 311.2, 51.),
                text("0140031の項、", 359.2, 51.),
            ]),
            [Some(-15), Some(-15)]
        );
    }

    /// 行で合わせられない行（字の大きさの違う文字片がある）でも、数字の文字片は自分の両端に合わせる。
    #[test]
    fn a_line_that_cannot_be_fitted_whole_keeps_the_fit_of_its_digit_fragment() {
        let mut heading = text("見出し", 70., 30.);
        heading.font_size = 10.;
        assert_eq!(
            row_spacing(&[heading, text("0140102の項、0140103の項、", 100., 104.)]),
            [None, Some(-10)]
        );
    }

    /// ヒラギノの数字の差が一字 0.5 twip に満たない長い行は、詰めると原本より短くなるので変えない。
    #[test]
    fn a_shortfall_below_half_a_twip_per_character_is_left_alone() {
        let body = "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほ1";
        assert_eq!(row_spacing(&[text(body, 100., 244.)]), [None]);
    }

    #[test]
    fn runs_whose_source_digits_are_not_half_em_keep_their_spacing() {
        assert_eq!(
            row_spacing(&[text("0140102の項、0140103の項、", 100., 118.)]),
            [None]
        );
        assert_eq!(row_spacing(&[text("令和八年", 100., 32.)]), [None]);
        assert_eq!(row_spacing(&[text("12の項", 100., 20.)]), [None]);
    }
}
