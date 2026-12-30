//! 横倒しに表示した縦書きの行（/Rotate の付いた横長のページ）の中に横倒しで組まれた英数字
//! （縦中横の「MHz」「GHz」）を、行の字と同じ帯の横組みの文字片にする。
//!
//! 縦書きの行を横倒しに表示すると、行は横の行に見え、行の中で横組みにした英数字は縦に長い
//! 文字片になる（官報 0048 の「四三三・七九五MHzを超え」の「MHz」は幅 6pt・高さ 18pt）。高さが
//! 行の帯からはみ出すので、行の組み立てで行に入らず、行の上の浮いた段落（`w:framePr`）や別の
//! 段落になって、行には空きが残る。縦書きのページを回す [`vertical_pages`] が回した座標で
//! 縦中横を 1 字の枠に収める（`collapse_horizontal_runs`）のと同じく、行の字の帯に収め、
//! 横の位置は原本のままにする。lawrenceanum の kanpo-parser も横倒しのページを回した座標で読み、
//! この英数字を縦の行の中の横組みとして扱う。
//! 横組みに戻した英数字は原本の約 3 倍の長さになるので、[`stretch`] の横倍率（`w:w`）で原本の
//! 行の中の長さに縮める。

use super::*;

/// 縦長の文字片とみなす縦横比。
const ASPECT: f32 = 1.5;
/// 行の隣の字と続くとみなす間の上限（字の大きさ比）。
const ADJACENT_EM: f32 = 0.75;

/// 横倒しの英数字の高さの、行の字の高さに対する比の下限（どちらも字の大きさ比）。横倒しの高さは
/// 英数字の横組みの長さで、「kHz」は 2.0 倍、「km」でも 1.35 倍ある。正立の「ill」や「1.1」は字幅が
/// 狭くても高さが行の字と同じになる。
const MIN_OVERSHOOT: f32 = 1.3;

/// 横倒しに表示した（/Rotate が 90・270 の）縦書きでないページで、横倒しの英数字の文字片の高さを、
/// 続く行の字の帯にそろえる。
///
/// 英数字は縦中横に組む字数のもの（[`vertical_punctuation::is_tate_chu_yoko`]）で、幅が字の
/// 大きさ以下の縦長の文字片のうち、行の字の [`MIN_OVERSHOOT`] 倍以上の高さのものとする。行の字は、その文字片の高さの中央を帯に含み、左右どちらかに
/// 字の大きさの [`ADJACENT_EM`] 未満の間で接する、縦長でない文字片とする（左の字を先に見る）。
pub(super) fn lay_flat(parsed: &mut ParsedDocument) {
    let sideways = parsed
        .pages
        .iter()
        .filter(|page| {
            !vertical_pages::is_vertical(page) && matches!(page.rotation.rem_euclid(360), 90 | 270)
        })
        .map(|page| page.page_number)
        .collect::<BTreeSet<_>>();
    let flattened = (0..parsed.text_elements.len())
        .filter_map(|index| {
            let unit = &parsed.text_elements[index];
            if !sideways.contains(&unit.page) || !is_sideways_unit(unit) {
                return None;
            }
            let bounds = normalized_bounds(unit.bounds);
            let size = unit.font_size.max(1.0);
            let center = (bounds.y0 + bounds.y1) / 2.0;
            let height_em = (bounds.y1 - bounds.y0) / size;
            let in_line = |text: &&ParsedTextElement| {
                let other = normalized_bounds(text.bounds);
                let line_height_em = (other.y1 - other.y0) / text.font_size.max(1.0);
                text.page == unit.page
                    && !text.text.trim().is_empty()
                    && other.y1 - other.y0 < ASPECT * (other.x1 - other.x0).max(size)
                    && height_em >= MIN_OVERSHOOT * line_height_em
                    && center >= other.y0 - 0.1 * size
                    && center <= other.y1 + 0.1 * size
            };
            let gap_ok = |gap: f32| (-0.25 * size..ADJACENT_EM * size).contains(&gap);
            let line = parsed
                .text_elements
                .iter()
                .filter(in_line)
                .find(|text| gap_ok(bounds.x0 - normalized_bounds(text.bounds).x1))
                .or_else(|| {
                    parsed
                        .text_elements
                        .iter()
                        .filter(in_line)
                        .find(|text| gap_ok(normalized_bounds(text.bounds).x0 - bounds.x1))
                })?;
            let band = normalized_bounds(line.bounds);
            Some((
                index,
                ParsedBounds {
                    y0: band.y0,
                    y1: band.y1,
                    ..bounds
                },
                line.baseline_y,
            ))
        })
        .collect::<Vec<_>>();
    for (index, bounds, baseline) in flattened {
        let unit = &mut parsed.text_elements[index];
        unit.bounds = bounds;
        unit.baseline_y = baseline;
        unit.horizontal_scale = stretch(unit);
    }
}

/// 横倒しに組んだ縦中横の英数字の文字片か（幅が字の大きさ以下の縦長の文字片）。
fn is_sideways_unit(text: &ParsedTextElement) -> bool {
    let bounds = normalized_bounds(text.bounds);
    let (width, height) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
    vertical_punctuation::is_tate_chu_yoko(&text.text)
        && width <= text.font_size
        && height >= ASPECT * width
}

/// 横倒しの英数字の 1 字あたりの横組みの送り（字の大きさ比）。原本の「MHz」の横組みの長さ
/// （8pt で 18.1pt、0048 の回す前の文字片の高さ）を 3 字で割った値。
const NATURAL_EM_PER_CHAR: f32 = 0.75;
/// 行の中の長さを原本にそろえる、横倒しの英数字の長さの上限（字の大きさ比）。横組みの
/// 3 字以上の英数字は 1em を超える（「1.1」でも 1.25em）ので、これ以下は横倒しの字に限る。
const MAX_SIDEWAYS_EM: f32 = 0.8;

/// 行に収めた横倒しの英数字（3 字以上で、長さが字の大きさの [`MAX_SIDEWAYS_EM`] 以下）を
/// 横組みに戻したときの文字の横倍率（`w:w`、百分率）。[`lay_flat`] が行に収めた文字片にだけ
/// `horizontal_scale` として付ける（字幅の狭い欧字の語「ill」も同じ長さになるので、長さだけでは
/// 横倒しの字と分からない）。
///
/// 原本は英数字を字の高さ（約 0.75em）の長さで行に置く。横組みにすると約 2.2em になり、
/// 行が原本より長くなって枠の行が折り返し、狭いセルの字が隠れる（0048・0231）。倍率で
/// 原本の長さに縮め、字の大きさは変えない（6.5pt 未満の字は添字とみなされ、行も低くなる）。
fn stretch(text: &ParsedTextElement) -> Option<u16> {
    let body = text.text.trim();
    let chars = body.chars().count();
    let bounds = normalized_bounds(text.bounds);
    let length = bounds.x1 - bounds.x0;
    if chars < 3
        || !vertical_punctuation::is_tate_chu_yoko(body)
        || !(length > 0.0 && length <= MAX_SIDEWAYS_EM * text.font_size)
    {
        return None;
    }
    let natural = NATURAL_EM_PER_CHAR * text.font_size * chars as f32;
    Some((100.0 * length / natural).round().clamp(1.0, 100.0) as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用の 8pt の文字片。
    fn text(body: &str, x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// /Rotate 270 の横長のページ 1 枚に字の並びだけを置いた文書。
    fn document(text_elements: Vec<ParsedTextElement>) -> ParsedDocument {
        ParsedDocument {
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
                rotation: 270,
            }],
            graphics: Vec::new(),
            fills: Vec::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            text_elements,
            source_diagonals: Vec::new(),
        }
    }

    /// 横倒しの行の中の「MHz」（官報 0048 の座標）は、行の字の帯に収まり、横の位置は変えない。
    /// 行の終わりの「MHz」（右に字の無いもの）も左の字の帯に収める。
    #[test]
    fn a_sideways_unit_takes_the_band_of_its_line() {
        let mut parsed = document(vec![
            text("七九五", 495.4, 531.2, 517.8, 538.8),
            text("MHz ", 519.8, 526.2, 525.7, 544.3),
            text("を超え四三四", 527.3, 531.2, 573.8, 538.8),
            text("二", 593.8, 407.5, 599.5, 415.2),
            text("GHz", 601.3, 403.3, 607.6, 419.7),
        ]);
        lay_flat(&mut parsed);
        let bounds = |index: usize| normalized_bounds(parsed.text_elements[index].bounds);
        assert_eq!(
            (bounds(1).x0, bounds(1).y0, bounds(1).x1, bounds(1).y1),
            (519.8, 531.2, 525.7, 538.8)
        );
        assert_eq!((bounds(4).y0, bounds(4).y1), (407.5, 415.2));
    }

    /// 行に接していない縦長の英数字（縦の添え書きなど）と、縦書きの字の列は動かさない。
    #[test]
    fn a_sideways_unit_away_from_any_line_stays() {
        let mut parsed = document(vec![
            text("七九五", 495.4, 531.2, 517.8, 538.8),
            text("MHz", 540.0, 526.2, 545.9, 544.3),
            text("縦の列", 300.0, 400.0, 308.0, 424.0),
            text("AB", 310.0, 404.0, 316.0, 420.0),
        ]);
        let before = parsed.text_elements.clone();
        lay_flat(&mut parsed);
        assert_eq!(parsed.text_elements, before);
    }

    /// 行に収めた「MHz」（幅 5.9pt・8pt）は、横組みの自然な幅（約 18pt）を原本の長さまで縮める
    /// 横倍率を持つ。行に収めない字は持たない。
    #[test]
    fn a_flattened_unit_keeps_the_source_length() {
        let mut parsed = document(vec![
            text("七九五", 495.4, 531.2, 517.8, 538.8),
            text("MHz ", 519.8, 526.2, 525.7, 544.3),
            text("を超え四三四", 527.3, 531.2, 573.8, 538.8),
            text("二", 593.8, 407.5, 599.5, 415.2),
            text("GHz", 601.3, 403.3, 607.6, 419.7),
        ]);
        lay_flat(&mut parsed);
        let scales = parsed
            .text_elements
            .iter()
            .map(|text| text.horizontal_scale)
            .collect::<Vec<_>>();
        assert_eq!(scales, [None, Some(33), None, None, Some(35)]);
    }

    /// 行の字と並べた「MHz 」の run は、原本の長さの横倍率を持ち、後ろの空白を持たない
    /// （本文とセルが共有する run の組み立て）。
    #[test]
    fn a_flattened_unit_run_is_scaled_to_the_source_length() {
        let mut parsed = document(vec![
            text("七九五", 495.4, 531.2, 517.8, 538.8),
            text("MHz ", 519.8, 526.2, 525.7, 544.3),
            text("を超え", 527.3, 531.2, 549.8, 538.8),
        ]);
        lay_flat(&mut parsed);
        let row = parsed.text_elements.iter().collect::<Vec<_>>();
        let runs = structured_text_runs_from_row(&row, &[]);
        let xml = runs
            .iter()
            .map(|run| {
                String::from_utf8(docx_rs::BuildXML::build(&docx_run_from_structured_run(run)))
                    .unwrap()
            })
            .collect::<Vec<_>>();
        assert!(xml[1].contains("<w:w w:val=\"33\""), "{}", xml[1]);
        // 原本の単位の後ろの空きは、描画側が欧文と和文の間に入れる空きと重なるので run に残さない。
        assert_eq!(runs[1].text, "MHz");
        assert!(!xml[0].contains("<w:w ") && !xml[2].contains("<w:w "));
    }

    /// 正立で組んだ字幅の狭い語「ill」（Arial 12pt の幅 8pt）は、行の字と同じ高さなので、縦に長い
    /// 文字片でも動かさず縮めない。横長に見せるために /Rotate を付けた横書きのページや、隣の字より
    /// 大きな字でも変わらない。
    #[test]
    fn an_upright_narrow_word_in_a_line_keeps_its_width() {
        for rotation in [0, 90, 270] {
            let mut large = text("ill", 131.0, 698.0, 147.0, 722.0);
            large.font_size = 24.0;
            let mut parsed = document(vec![
                text("He was", 60.0, 700.0, 100.0, 712.0),
                text("ill", 102.0, 700.0, 110.0, 712.0),
                text("today", 113.0, 700.0, 129.0, 712.0),
                large,
            ]);
            for text in [0, 1, 2] {
                parsed.text_elements[text].font_size = 12.0;
            }
            parsed.pages[0].rotation = rotation;
            let before = parsed.text_elements.clone();
            lay_flat(&mut parsed);
            assert_eq!(parsed.text_elements, before, "{rotation}");
        }
    }

    /// 横倒しの 2 字の単位「km」（高さ 1.28em）も行の字の帯に収める。
    #[test]
    fn a_two_letter_sideways_unit_takes_the_band_of_its_line() {
        let mut parsed = document(vec![
            text("一〇", 495.4, 531.2, 511.4, 538.8),
            text("km", 512.0, 529.9, 517.9, 540.1),
        ]);
        lay_flat(&mut parsed);
        let unit = normalized_bounds(parsed.text_elements[1].bounds);
        assert_eq!((unit.y0, unit.y1), (531.2, 538.8));
    }

    /// 行に収めていない字幅の狭い英数字（Helvetica の「ill」0.67em、横倍率 50% で描いた「100」）は、
    /// 長さが字の大きさの 0.8 倍以下でも縮めない。
    #[test]
    fn a_narrow_word_left_in_place_keeps_its_width() {
        let mut ill = text("ill", 100.0, 531.2, 105.4, 538.8);
        ill.font_name = Some("Helvetica".into());
        let hundred = text("100", 120.0, 531.2, 126.0, 538.8);
        let mut parsed = document(vec![ill, hundred]);
        lay_flat(&mut parsed);
        let row = parsed.text_elements.iter().collect::<Vec<_>>();
        for run in structured_text_runs_from_row(&row, &[]) {
            let xml = String::from_utf8(docx_rs::BuildXML::build(&docx_run_from_structured_run(
                &run,
            )))
            .unwrap();
            assert!(!xml.contains("<w:w "), "{xml}");
        }
    }
}
