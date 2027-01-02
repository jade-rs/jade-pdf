//! 字の間を均等に空けて描いた一つの文字片を、原本の字間で組む。
//!
//! 官報の決算公告の科目「流 動 資 産」や「貸 借 対 照 表 の 要 旨」は、欄の幅に合わせて全角の字を
//! 一様な字間（`Tc`）で描く。Pdfium はその空きに空白を足さないので、文字片の文字列だけでは空きが
//! 分からず、字が左に詰まっていた（官報 1158）。空きは文字片の範囲と字数から求める。
//! 空白が抽出できた見出しは [`super::native_table_text::distributed_label`] が割り付ける。
use super::{
    ParsedTextElement, SourceCharacterSpacing, StructuredTextRun, half_em_digits,
    normalized_bounds, pdf_points_to_indent_twips,
};

/// 均等に空けたとみなす字間（字の大きさとの比）の下限。字面の余りと送りの丸めを含む誤差より広い。
const MIN_GAP_EMS: f32 = 0.15;
/// 均等に空けたとみなす字間（字の大きさとの比）の上限。
const MAX_GAP_EMS: f32 = 4.0;
/// 一様な字間とみなす、字ごとの送りの差（字の大きさとの比）。
const PITCH_TOLERANCE_EMS: f32 = 0.1;

/// 数字と全角の字の間に、Word と LibreOffice が自動で空ける幅（字の大きさとの比）。
const AUTO_DIGIT_GAP_EMS: f32 = 0.2;

/// 文字片 `text` の全角の字の間に、原本が一様に空けた字間（twips）。続く半角の数字は一字と数える
/// （「第 75 期 決 算 公 告」）。
///
/// 字の原点が分かる文字片は、どの字の間も同じ空きのときだけ返す。
pub(super) fn spacing(text: &ParsedTextElement, source: &SourceCharacterSpacing) -> Option<i32> {
    let body = text.text.trim();
    let size = text.font_size;
    if size <= 0.
        // 前の全角の空白は文字片の範囲に入るので、範囲から字間を求められない。
        || text.text.starts_with('\u{3000}')
        || !body.chars().all(|ch| is_full_width(ch) || ch.is_ascii_digit())
        // Pdfium の範囲は末尾の空白を含まない。WASM の解析器の範囲は含むことがある。
        || (cfg!(target_arch = "wasm32") && body.len() != text.text.len())
    {
        return None;
    }
    if char_gaps(text, source)
        .is_some_and(|gaps| !is_even(&text.text, &gaps) || !has_solid_numbers(&text.text, &gaps))
    {
        return None;
    }
    let digits = body.bytes().filter(u8::is_ascii_digit).count();
    let units = unit_starts(body).count();
    if units < 2 || digits == body.len() {
        return None;
    }
    let bounds = normalized_bounds(text.bounds);
    let solid = (body.chars().count() - digits) as f32 + 0.5 * digits as f32;
    let gap = (bounds.x1 - bounds.x0 - solid * size) / (units - 1) as f32;
    (MIN_GAP_EMS * size..=MAX_GAP_EMS * size)
        .contains(&gap)
        .then(|| pdf_points_to_indent_twips(gap))
        .flatten()
}

/// 字の原点を字の左端とみてよい空きの下限（字の大きさとの比）。寝かせて描いた字（官報 0818 の数字の横の「の項」）の
/// 原点は字の右端にあり、次の数字と一字分以上重なって見える。
const MIN_LEFT_EDGE_GAP_EMS: f32 = -0.75;

/// 横に並ぶ文字片の、隣り合う字の間の空き（後ろの字の位置と、字の大きさとの比）。原本の字ごとの原点か、
/// 描画（TJ の文字列）ごとの矩形から測る。描画の中の字は等間隔とみる。どちらも無い文字片と、
/// 原点が字の左端でない文字片は `None`。
pub(super) fn char_gaps(
    text: &ParsedTextElement,
    source: &SourceCharacterSpacing,
) -> Option<Vec<(u32, f32)>> {
    let size = text.font_size;
    let bounds = normalized_bounds(text.bounds);
    if size <= 0. || bounds.y1 - bounds.y0 > 1.5 * size {
        return None;
    }
    let chars = text.text.chars().collect::<Vec<_>>();
    let advance = |ch: char| if ch.is_ascii() { 0.5 } else { 1. };
    if let Some(origins) = source.glyph_origins(text) {
        // 最後の字の字面が原点より左にあれば、原点は寝かせて描いた字の右端。
        if origins.last()?.1.x0 >= bounds.x1 - 0.05 * size {
            return None;
        }
        let gaps = origins
            .windows(2)
            .filter(|pair| pair[0].0 + 1 == pair[1].0)
            .map(|pair| {
                let left = chars.get(pair[0].0 as usize)?;
                let pitch = (pair[1].1.x0 - pair[0].1.x0) / size;
                Some((pair[1].0, pitch - advance(*left)))
            })
            .collect::<Option<Vec<_>>>()?;
        return gaps
            .iter()
            .all(|(_, gap)| *gap > MIN_LEFT_EDGE_GAP_EMS)
            .then_some(gaps);
    }
    let starts = source.draw_starts(text)?;
    let boxes = source
        .draw_boxes(text)
        .filter(|boxes| boxes.len() == starts.len())?;
    let mut gaps = Vec::with_capacity(chars.len());
    for (draw, (start, _)) in starts.iter().enumerate() {
        let end = starts
            .get(draw + 1)
            .map_or(chars.len(), |next| next.0 as usize);
        let body = chars.get(*start as usize..end)?;
        let whole = normalized_bounds(boxes[draw]);
        if draw > 0 {
            let previous = normalized_bounds(boxes[draw - 1]);
            gaps.push((*start, (whole.x0 - previous.x1) / size));
        }
        if body.len() > 1 {
            let solid = body.iter().map(|ch| advance(*ch)).sum::<f32>();
            let gap = ((whole.x1 - whole.x0) / size - solid) / (body.len() - 1) as f32;
            gaps.extend((*start + 1..end as u32).map(|at| (at, gap)));
        }
    }
    Some(gaps)
}

/// 本文 `text` の空き `gaps`（[`char_gaps`]）が、続く数字の中を除いてどこも同じか。
pub(super) fn is_even(text: &str, gaps: &[(u32, f32)]) -> bool {
    let chars = text.chars().collect::<Vec<_>>();
    let is_digit = |at: u32| chars.get(at as usize).is_some_and(|ch| ch.is_ascii_digit());
    let (low, high) = gaps
        .iter()
        .filter(|(at, _)| *at == 0 || !is_digit(*at) || !is_digit(at - 1))
        .fold((f32::INFINITY, f32::NEG_INFINITY), |range, (_, gap)| {
            (range.0.min(*gap), range.1.max(*gap))
        });
    high - low <= PITCH_TOLERANCE_EMS
}

/// 本文 `text` の続く数字の間が、半 em の送りで詰まっているか。
fn has_solid_numbers(text: &str, gaps: &[(u32, f32)]) -> bool {
    let chars = text.chars().collect::<Vec<_>>();
    let is_digit = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
    gaps.iter().all(|&(at, gap)| {
        let at = at as usize;
        at == 0 || !is_digit(at) || !is_digit(at - 1) || gap <= PITCH_TOLERANCE_EMS
    })
}

/// `body` の、続く数字の途中でない字のバイト位置。
fn unit_starts(body: &str) -> impl Iterator<Item = usize> + '_ {
    let mut previous = None;
    body.char_indices().filter_map(move |(at, ch)| {
        let continues = ch.is_ascii_digit() && previous.is_some_and(|ch: char| ch.is_ascii_digit());
        previous = Some(ch);
        (!continues).then_some(at)
    })
}

/// ほかの字間や倍率を持たず、全角の字と数字だけの run か。
fn is_splittable(run: &StructuredTextRun) -> bool {
    let style = &run.style;
    style.source_spacing.is_none()
        && style.half_em_digit_spacing.is_none()
        && style.placement.is_none()
        && style.source_stretch.is_none()
        && style.ruby.is_none()
        && label(run)
            .chars()
            .all(|ch| is_full_width(ch) || ch.is_ascii_digit())
}

/// run の見出しの字（前に足した空白と、後ろの空白を除く）。
fn label(run: &StructuredTextRun) -> &str {
    run.text.trim()
}

/// 均等に空けた見出しの run なら、[`split`] が字の間に足す空きの合計（pt）。
pub(super) fn added_width(run: &StructuredTextRun) -> Option<f32> {
    let spread = run.style.spread_spacing.filter(|_| is_splittable(run))?;
    let gaps = unit_starts(label(run)).count().checked_sub(1)?;
    Some(gaps as f32 * spread as f32 / 20.)
}

/// 均等に空けた run を、字間ごとの run に分ける。字間は字の後ろに付くので、最後の字に付けると行が
/// 欄の幅を越える。数字の並びの中は詰め、数字と全角の字の間は自動の空きを引く。ほかの字間や
/// 倍率を持つ run は `None`。
pub(super) fn split(run: &StructuredTextRun) -> Option<Vec<StructuredTextRun>> {
    let spread = run
        .style
        .spread_spacing
        .filter(|_| !run.style.synthetic_separator && is_splittable(run))?;
    let body = label(run);
    let lead = run.text.len() - run.text.trim_start().len();
    let auto = pdf_points_to_indent_twips(AUTO_DIGIT_GAP_EMS * run.style.font_size)?;
    let chars = body.chars().collect::<Vec<_>>();
    let mut style = run.style.clone();
    style.spread_spacing = None;
    let mut pieces: Vec<StructuredTextRun> = Vec::new();
    if lead > 0 {
        // 見出しの前に足した空白には字間を付けない。
        pieces.push(StructuredTextRun {
            text: run.text[..lead].to_string(),
            style: style.clone(),
        });
    }
    for (index, ch) in chars.iter().enumerate() {
        let spacing = match chars.get(index + 1) {
            None => None,
            Some(next) => match (ch.is_ascii_digit(), next.is_ascii_digit()) {
                (true, true) => None,
                (false, false) => Some(spread),
                _ => Some((spread - auto).max(0)),
            },
        };
        match pieces.last_mut() {
            Some(piece)
                if index > 0
                    && piece.style.source_spacing == spacing
                    && index + 1 < chars.len() =>
            {
                piece.text.push(*ch)
            }
            _ => {
                let mut piece = StructuredTextRun {
                    text: ch.to_string(),
                    style: style.clone(),
                };
                piece.style.source_spacing = spacing;
                pieces.push(piece);
            }
        }
    }
    pieces
        .last_mut()?
        .text
        .push_str(&run.text[lead + body.len()..]);
    Some(pieces)
}

/// 同じ行に続く、別々に描いた全角の文字片 `left` と `right` の間の空き（twips）。
pub(super) fn between(left: &ParsedTextElement, right: &ParsedTextElement) -> Option<i32> {
    let size = right.font_size;
    let (from, to) = (
        normalized_bounds(left.bounds),
        normalized_bounds(right.bounds),
    );
    let gap = to.x0 - from.x1;
    (left
        .text
        .trim()
        .chars()
        .next_back()
        .is_some_and(is_full_width)
        && right.text.trim().chars().next().is_some_and(is_full_width)
        && left.font_size == size
        && (from.y0 - to.y0).abs() <= 0.25 * size
        && (MIN_GAP_EMS * size..=MAX_GAP_EMS * size).contains(&gap))
    .then(|| pdf_points_to_indent_twips(gap))
    .flatten()
}

/// 最後の run の最後の字だけに、後ろの字までの字間 `spacing` を付ける。
pub(super) fn space_last_character(runs: &mut Vec<StructuredTextRun>, spacing: i32) {
    let Some(run) = runs.last_mut() else {
        return;
    };
    run.text.truncate(run.text.trim_end().len());
    let Some((at, _)) = run.text.char_indices().last() else {
        return;
    };
    let last = run.text.split_off(at);
    let mut spaced = run.clone();
    spaced.text = last;
    spaced.style.source_spacing = Some(spacing);
    spaced.style.spread_spacing = None;
    if run.text.is_empty() {
        runs.pop();
    }
    runs.push(spaced);
}

/// 全角の送りの字か（空白を除く）。
pub(super) fn is_full_width(ch: char) -> bool {
    !ch.is_whitespace()
        && half_em_digits::hiragino_advance(ch).is_some_and(|(advance, _)| advance == 1.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jade_pdf2docx_parser::ParsedBounds;

    /// 官報 1158 の科目の文字片（8pt の明朝）。
    fn label(text: &str, x0: f32, x1: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            page: 0,
            text: text.into(),
            font_name: Some("DFHSMinchoRPro6N-W3".into()),
            font_size: 8.,
            font_weight: None,
            fill_color: None,
            baseline_y: None,
            bounds: ParsedBounds {
                x0,
                y0: 696.9,
                x1,
                y1: 704.3,
            },
        }
    }

    /// セルの行を組み、段落の XML にする。
    fn xml(text: &ParsedTextElement) -> String {
        use docx_rs::BuildXML;
        let segment = crate::TextRowSegment {
            texts: vec![text],
            split_from_row: false,
        };
        let line = crate::structured_text_line_from_segment(&segment, &[], 600.).unwrap();
        String::from_utf8(crate::structured_line_runs(&line).build()).unwrap()
    }

    /// 一字ずつ空けた科目は、最後の字を除く字に原本の字間を付ける。
    #[test]
    fn an_evenly_spread_label_keeps_its_source_gaps() {
        let xml = xml(&label("流動資産 ", 427.4, 482.6));
        assert!(xml.contains(r#"<w:spacing w:val="155" />"#), "{xml}");
        assert!(xml.contains(">流動資</w:t>"), "{xml}");
        assert!(xml.contains(">産</w:t>"), "{xml}");
    }

    /// 詰めて描いた語と、数字の混ざる文字片には字間を付けない。
    #[test]
    fn solid_words_and_mixed_text_are_unchanged() {
        for text in [
            label("流動資産", 427.4, 459.),
            label("(1)期", 427.4, 482.6),
            label("計", 427.4, 482.6),
        ] {
            assert!(!xml(&text).contains("<w:spacing"), "{}", text.text);
        }
    }

    /// 縦書きの行では、欄の下の頁の数字との空きなども均等の空きに見えるので使わない（官報 0198 の目次）。
    #[test]
    fn vertical_lines_are_not_spread() {
        use docx_rs::BuildXML;
        let text = label("国土交通省", 427.4, 480.2);
        let segment = crate::TextRowSegment {
            texts: vec![&text],
            split_from_row: false,
        };
        let line = crate::structured_text_line_from_segment(&segment, &[], 600.).unwrap();
        let xml = String::from_utf8(crate::vertical_line_runs(&line).build()).unwrap();
        assert!(xml.contains(">国土交通省</w:t>"), "{xml}");
        assert!(!xml.contains("w:spacing"), "{xml}");
    }

    /// 官報 0373 の題字。続く数字は詰めたまま、数字と字の間は自動の空きを引く。
    #[test]
    fn digits_in_a_spread_title_stay_together() {
        // 送り 5em と数字 2 つの 1em に、一字分の空きが 6 か所。
        let xml = xml(&label("第58期決算公告", 100., 204.));
        for piece in [
            ">第</w:t>",
            ">5</w:t>",
            ">8</w:t>",
            ">期決算公</w:t>",
            ">告</w:t>",
        ] {
            assert!(xml.contains(piece), "{piece} {xml}");
        }
        assert!(xml.contains(r#"<w:spacing w:val="128" />"#), "{xml}");
    }

    /// 一字ずつ別の run にした見出しは、前の字だけに空きを付ける。
    #[test]
    fn separately_drawn_characters_keep_their_gap() {
        let (left, right) = (label("合金", 319., 334.), label("額", 342., 350.));
        assert_eq!(between(&left, &right), Some(160));
        let mut runs = vec![StructuredTextRun {
            text: "合金".into(),
            style: Default::default(),
        }];
        space_last_character(&mut runs, 160);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].style.source_spacing, None);
        assert_eq!(
            (runs[1].text.as_str(), runs[1].style.source_spacing),
            ("金", Some(160))
        );
    }

    /// 字の原点から、空きの不揃いな文字片（姓と名の間だけの空き）は均等割りとみない。
    #[test]
    fn uneven_origins_are_not_a_spread_label() {
        let text = label("石山裕子", 100., 140.);
        let at = |x| ParsedBounds {
            x0: x,
            y0: 700.,
            x1: x,
            y1: 700.,
        };
        let origins = |xs: [f32; 4]| {
            let origins = xs.into_iter().enumerate().map(|(k, x)| (k as u32, at(x)));
            SourceCharacterSpacing::from_glyph_origins([(&text, origins.collect())])
        };
        assert_eq!(spacing(&text, &origins([100., 108., 124., 132.])), None);
        assert_eq!(
            spacing(&text, &origins([100., 110.5, 121., 131.5])),
            Some(53)
        );
    }

    /// 数字の間も空けた文字片（「第1234567890期」に一様な字間 2pt）は、数字を詰めて両脇に空きを寄せると
    /// 字がずれるので、均等割りとみない。数字を詰めた「第75期」は均等割りとみる。
    #[test]
    fn tracking_inside_a_number_is_not_a_spread_label() {
        let origins = |body: &str, xs: &[f32]| {
            let text = label(body, 100., xs.last().unwrap() + 8.);
            let at = |x| ParsedBounds {
                x0: x,
                y0: 700.,
                x1: x,
                y1: 700.,
            };
            let origins = xs.iter().enumerate().map(|(k, x)| (k as u32, at(*x)));
            let source = SourceCharacterSpacing::from_glyph_origins([(&text, origins.collect())]);
            spacing(&text, &source)
        };
        assert_eq!(
            origins("第1234期", &[100., 110., 116., 122., 128., 134.]),
            None
        );
        assert_eq!(origins("第75期", &[100., 116., 120., 132.]), Some(160));
    }

    /// 字間が一字ごとに変わる長い文字片でも、分けた run に元の文字列を写さない（写すと字数の 2 乗の
    /// 時間がかかる）。
    #[test]
    fn a_long_label_is_split_in_linear_time() {
        let run = StructuredTextRun {
            text: "甲乙12".repeat(50_000),
            style: crate::StructuredTextStyle {
                font_size: 8.,
                spread_spacing: Some(100),
                ..Default::default()
            },
        };
        let started = std::time::Instant::now();
        assert!(split(&run).unwrap().len() > 100_000);
        assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    }
}
