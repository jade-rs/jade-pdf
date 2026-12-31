//! モリサワの欧文フォント（MFRoman・MFRomanBold・MFItalic）を Times New Roman に対応させ、字間で原本の
//! 長さに合わせる。
//!
//! このフォントは埋め込まれず、名前のまま書き出すと描画側が別の書体で組む。LibreOffice は丸ゴシックを
//! 選び、原本より 1 割ほど長い行が段の境の罫線を越える（官報 0640 の団体名、0182 の英文の公告）。原本は
//! セリフのローマン体で、数字の送りは Times と同じ 0.5em、欧文の字の送りは Times より 1 割ほど広い。
use super::*;

/// 空白から `~` までの ASCII の字の、Times New Roman の送り（em の 1/1000）。
type AsciiAdvances = [u16; 95];

/// 標準。
const REGULAR: AsciiAdvances = [
    250, 333, 408, 500, 500, 833, 778, 180, 333, 333, 500, 564, 250, 333, 250, 278, 500, 500, 500,
    500, 500, 500, 500, 500, 500, 500, 278, 278, 564, 564, 564, 444, 921, 722, 667, 667, 722, 611,
    556, 722, 722, 333, 389, 722, 611, 889, 722, 722, 556, 722, 667, 556, 611, 722, 722, 944, 722,
    722, 611, 333, 278, 333, 469, 500, 333, 444, 500, 444, 500, 444, 333, 500, 500, 278, 278, 500,
    278, 778, 500, 500, 500, 500, 333, 389, 278, 500, 500, 722, 500, 500, 444, 480, 200, 480, 541,
];
/// 太字。
const BOLD: AsciiAdvances = [
    250, 333, 555, 500, 500, 1000, 833, 278, 333, 333, 500, 570, 250, 333, 250, 278, 500, 500, 500,
    500, 500, 500, 500, 500, 500, 500, 333, 333, 570, 570, 570, 500, 930, 722, 667, 722, 722, 667,
    611, 778, 778, 389, 500, 778, 667, 944, 722, 778, 611, 778, 722, 556, 667, 722, 722, 1000, 722,
    722, 667, 333, 278, 333, 581, 500, 333, 500, 556, 444, 556, 444, 333, 500, 556, 278, 333, 556,
    278, 833, 556, 500, 556, 556, 444, 389, 333, 556, 500, 722, 500, 500, 444, 394, 220, 394, 520,
];
/// 斜体。
const ITALIC: AsciiAdvances = [
    250, 333, 420, 500, 500, 833, 778, 214, 333, 333, 500, 675, 250, 333, 250, 278, 500, 500, 500,
    500, 500, 500, 500, 500, 500, 500, 333, 333, 675, 675, 675, 500, 920, 611, 611, 667, 722, 611,
    611, 722, 722, 333, 444, 667, 556, 833, 667, 722, 611, 722, 611, 500, 556, 722, 611, 833, 611,
    556, 556, 389, 278, 389, 422, 500, 333, 500, 500, 444, 500, 444, 278, 500, 500, 278, 278, 444,
    278, 722, 500, 500, 500, 500, 389, 389, 278, 500, 444, 667, 444, 444, 389, 400, 275, 400, 541,
];
/// 原本と Times の長さの比の範囲。外れる文字片は、縦に組んだ字か、行の読み違い。
const EXTENT_RATIO: std::ops::RangeInclusive<f32> = 0.85..=1.5;

/// 長さを合わせる字の数の下限。「MHz」「kHz」のような単位は原本との差が 0.25em 以下で、LibreOffice が
/// 数字や和文との境に空ける幅がそれより広い。広げると行の最後の字がセルからはみ出す（官報 0100）。
const MIN_CHARS: usize = 4;

/// 和文の約物を詰めた行とみなす、行の短さの下限（字の大きさに対する比）。詰めた約物一つは半 em。
const SQUEEZED_EMS: f32 = 0.4;

/// 太字か斜体か。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Face {
    /// 太字。
    pub(super) bold: bool,
    /// 斜体。
    pub(super) italic: bool,
}

/// サブセットの接頭辞と CMap 名を除いた PDF のフォント名の書体。
pub(super) fn face(name: &str) -> Option<Face> {
    let family = ["-Identity-H", "-Identity-V"]
        .iter()
        .find_map(|cmap| name.strip_suffix(cmap))
        .unwrap_or(name);
    let (bold, italic) = match family {
        "MFRoman" => (false, false),
        "MFRomanBold" => (true, false),
        "MFItalic" => (false, true),
        _ => return None,
    };
    Some(Face { bold, italic })
}

/// サブセットの接頭辞の付いた PDF のフォント名の書体。
pub(super) fn face_of(name: &str) -> Option<Face> {
    face(name.split_once('+').map_or(name, |(_, name)| name).trim())
}

/// 本文の行の中の、同じ書体と大きさで続く欧文の文字片を、Times New Roman で原本の長さに組む字間に
/// する。表のセルの行は、セルの組み方が行の長さを別に合わせるので扱わない（官報 0350）。
pub(super) fn fit(row: &[&ParsedTextElement], runs: &mut [StructuredTextRun]) {
    if row.len() != runs.len() || is_squeezed(row) {
        return;
    }
    let key = |text: &ParsedTextElement| {
        let face = face_of(text.font_name.as_deref()?)?;
        Some((face, text.font_size))
    };
    let mut at = 0;
    while at < row.len() {
        let own = key(row[at]);
        let count = row[at..]
            .iter()
            .take_while(|text| key(text) == own)
            .count()
            .max(1);
        let range = at..at + count;
        at = range.end;
        let Some((face, size)) = own else {
            continue;
        };
        let texts = range.clone().map(|index| runs[index].text.as_str());
        let start = row[range.start].bounds.x0;
        let end = row[range.end - 1].bounds.x1;
        let Some(spacing) = spacing(&texts.collect::<String>(), face, size, end - start) else {
            continue;
        };
        for run in &mut runs[range] {
            run.style.half_em_digit_spacing = Some(spacing);
        }
    }
}

/// 原本が行に収めるために和文の約物を詰めた、和欧の混ざった行か（官報 0179 の「…MaaS協議会が
/// 連携し、「産業」）。段落の約物の詰めは字間の無い段落だけを詰めるので、欧文に字間を付けると
/// 外れて、行が原本より長くなる。
fn is_squeezed(row: &[&ParsedTextElement]) -> bool {
    let (Some(first), Some(last)) = (row.first(), row.last()) else {
        return false;
    };
    let set = row
        .iter()
        .map(|text| {
            if text.font_name.as_deref().and_then(face_of).is_some() {
                return text.bounds.x1 - text.bounds.x0;
            }
            let ems = text
                .text
                .trim()
                .chars()
                .map(|ch| {
                    half_em_digits::hiragino_advance(ch)
                        .map_or(0.5, |(advance, explained)| advance - explained)
                })
                .sum::<f32>();
            ems * text.font_size
        })
        .sum::<f32>();
    set - (last.bounds.x1 - first.bounds.x0) > SQUEEZED_EMS * first.font_size
}

/// Times New Roman で組んだ欧文 `text` を、長さ `extent`（pt）にそろえる字間（twips）。短い単位の
/// 記号と、欧文の字の無いものと、送りの分からない字のあるものは `None`。
fn spacing(text: &str, face: Face, size: f32, extent: f32) -> Option<i32> {
    let (advances, quote) = match face {
        Face { bold: true, .. } => (&BOLD, 0.5),
        Face { italic: true, .. } => (&ITALIC, 0.556),
        _ => (&REGULAR, 0.444),
    };
    let body = text.trim();
    let count = body.chars().count();
    if count < MIN_CHARS || !body.contains(|ch: char| ch.is_ascii_alphabetic()) {
        return None;
    }
    let ems = body
        .chars()
        .map(|ch| match ch {
            ' '..='~' => Some(f32::from(advances[ch as usize - ' ' as usize]) / 1000.),
            // 行末のハイフンは U+2011 で届く。
            '\u{2011}' | '’' => Some(0.333),
            '“' | '”' => Some(quote),
            _ => None,
        })
        .sum::<Option<f32>>()?;
    let set = ems * size;
    if !(set > 0. && EXTENT_RATIO.contains(&(extent / set))) {
        return None;
    }
    // 切り捨てて、行が原本より長くならないようにする。
    let spacing = ((extent - set) * 20. / count as f32).floor() as i32;
    (spacing != 0).then_some(spacing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    fn element(font: &str, body: &str, width: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            page: 0,
            text: body.into(),
            font_name: Some(font.into()),
            font_size: 8.,
            font_weight: None,
            fill_color: None,
            baseline_y: None,
            bounds: ParsedBounds {
                x0: 77.,
                y0: 300.,
                x1: 77. + width,
                y1: 308.,
            },
        }
    }

    /// 文字片一つの行を DOCX の run にした XML。
    fn run_xml(text: &ParsedTextElement) -> String {
        let segment = TextRowSegment {
            texts: vec![text],
            split_from_row: false,
        };
        let line = structured_text_line_from_segment(&segment, &[], 600.).unwrap();
        String::from_utf8(docx_run_from_structured_run(&line.runs[0]).build()).unwrap()
    }

    /// 官報 0182：段の幅 160pt の英文の行を Times New Roman で組み、広がる分を字間で足す。
    /// Times の 140.4pt に 41 字で 9 twips ずつ足すと 158.8pt で、原本の 159.8pt を越えない。
    #[test]
    fn roman_lines_are_set_in_times_at_the_source_length() {
        let xml = run_xml(&element(
            "MFRoman-Identity-H",
            "of the Aerodrome Control Training System,",
            159.8,
        ));
        assert!(xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
        assert!(xml.contains(r#"<w:spacing w:val="9" />"#), "{xml}");
    }

    /// 太字と斜体は書体の名前から決まり、送りもその書体で見積もる。
    #[test]
    fn bold_and_italic_faces_keep_their_style() {
        let bold = run_xml(&element("ABCDEF+MFRomanBold", "Child Care", 45.));
        assert!(bold.contains(r#"w:ascii="Times New Roman""#), "{bold}");
        assert!(bold.contains("<w:b />"), "{bold}");
        let italic = run_xml(&element("MFItalic", "Lepomis", 28.));
        assert!(italic.contains("<w:i />"), "{italic}");
        assert!(!italic.contains("<w:b />"), "{italic}");
    }

    /// 官報 1159：一字ずつの文字片に分かれた商号も、続く文字片の両端で長さを合わせる。
    #[test]
    fn letters_split_into_fragments_share_one_spacing() {
        let letters = "Development".chars().enumerate().map(|(index, ch)| {
            let mut own = element("MFRomanBold", &ch.to_string(), 4.5);
            own.bounds.x0 += index as f32 * 5.;
            own.bounds.x1 += index as f32 * 5.;
            own
        });
        let letters = letters.collect::<Vec<_>>();
        let segment = TextRowSegment {
            texts: letters.iter().collect(),
            split_from_row: false,
        };
        let line = structured_text_line_from_segment(&segment, &[], 600.).unwrap();
        // Times の太字で 5.610em = 44.9pt、原本は 54.5pt。11 字で 17 twips ずつ。
        assert!(
            line.runs
                .iter()
                .all(|run| run.style.half_em_digit_spacing == Some(17)),
            "{:?}",
            line.runs
        );
    }

    /// 官報 0179：和文の約物を詰めた行の欧文には字間を付けず、段落の約物の詰めに任せる。約物を全角で
    /// 送る行では原本の長さに合わせる。
    #[test]
    fn squeezed_mixed_lines_are_left_to_the_punctuation_fit() {
        for (tail, spacing) in [(143. - 77., true), (139. - 77., false)] {
            let mut head = element("DFHSMinchoRPro6N-W3", "連携し、", 32.);
            let mut roman = element("MFRoman", "MaaS", 21.);
            let mut rest = element("DFHSMinchoRPro6N-W3", "「産", 16.);
            let shift = |text: &mut ParsedTextElement, by: f32| {
                text.bounds.x0 += by;
                text.bounds.x1 += by;
            };
            shift(&mut roman, 32.);
            shift(&mut rest, tail - 13.);
            head.bounds.x1 = 109.;
            let segment = TextRowSegment {
                texts: vec![&head, &roman, &rest],
                split_from_row: false,
            };
            let line = structured_text_line_from_segment(&segment, &[], 600.).unwrap();
            assert_eq!(
                line.runs[1].style.half_em_digit_spacing.is_some(),
                spacing,
                "{:?}",
                line.runs[1]
            );
        }
    }

    /// 縦に組んで外接の幅が字一つ分しかない行、数字だけの行、短い単位には字間を付けない。
    #[test]
    fn vertical_fragments_digits_and_units_get_no_spacing() {
        for (body, width) in [("Building", 8.), ("249100", 26.), ("MHz", 18.2)] {
            let xml = run_xml(&element("MFRoman", body, width));
            assert!(!xml.contains("<w:spacing"), "{xml}");
        }
    }
}
