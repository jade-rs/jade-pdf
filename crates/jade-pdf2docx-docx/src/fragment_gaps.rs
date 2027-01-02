//! 行の文字片の間の、原本が全角の空白で空けた所を、同じ幅の全角の空白で組む。
//!
//! 官報の署名は「代表取締役」「石山」「裕子」のように、一字分ずつ空けた別々の文字片で描く。
//! 行の組み立ては文字片の間に半角空白を一つ足すので（`synthetic_separator`）、そのまま組むと後ろの字が
//! 空きごとに 0.5em ほど前にずれる。行の幅の見積もりとタブの判定は足した半角空白の形に頼るので、
//! 文字列はそのままにし、DOCX の run を作るときに全角の空白に置き換える。
use super::*;
use source_line::OFFICE_DIGIT_GAP_EMS;
use std::borrow::Cow;
use vertical_punctuation::{is_closing, is_opening};

/// 全角の空白の数を決めるときの、空きの誤差（字の大きさに対する比）。字面の余りを含む。
const GAP_SLACK_EMS: f32 = 0.25;
/// 行の端の括弧の、字の箱の端から字面まで（字の大きさに対する比）。
const MARK_BLANK_EMS: f32 = 0.6;
/// 括弧の余りだけでできる空きの上限（字の大きさに対する比）。一字分の空きには足りない。
const MARK_GAP_EMS: f32 = 0.85;

/// 全角の字か（空白を除く）。
fn is_full_width(ch: char) -> bool {
    ch != '\u{3000}'
        && half_em_digits::hiragino_advance(ch).is_some_and(|(advance, _)| advance == 1.)
}

/// 続く二つの文字片の間の空き `gap`（pt、範囲の間）に当たる、全角の空白の数。空きが一字の倍数で
/// ない所と、全角の字に挟まれていない所は 0（半角空白のまま）。
pub(super) fn full_width_spaces(
    previous: &ParsedTextElement,
    next: &ParsedTextElement,
    gap: f32,
    source: &SourceCharacterSpacing,
) -> usize {
    let size = next.font_size;
    let (Some(last), Some(first)) = (
        previous.text.trim_end_matches(' ').chars().last(),
        next.text.chars().next(),
    ) else {
        return 0;
    };
    if !is_full_width(last)
        || !is_full_width(first)
        || size <= 0.
        || (previous.font_size - size).abs() > 0.01
    {
        return 0;
    }
    whole_ems(clear_gap(previous, next, gap, source) / size)
}

/// 範囲の間の空き `gap`（pt）から、約物の字面の余りを除いた空き。
///
/// 文字片の範囲は字面の範囲なので、続けて描いた「区域」と「（以下」（官報 0274）の間も半 em ほど
/// 空いて見える。字の原点が分かれば原点で測り、分からなければ約物の余りを見積もる。
pub(super) fn clear_gap(
    previous: &ParsedTextElement,
    next: &ParsedTextElement,
    gap: f32,
    source: &SourceCharacterSpacing,
) -> f32 {
    let closes = previous.text.trim_end().ends_with(is_closing);
    let opens = next.text.trim_start().starts_with(is_opening);
    if !closes && !opens {
        return gap;
    }
    let from = source.glyph_origins(previous).and_then(<[_]>::last);
    let to = source.glyph_origins(next).and_then(<[_]>::first);
    let advance = previous
        .text
        .trim_end()
        .chars()
        .last()
        .and_then(half_em_digits::hiragino_advance);
    if let (Some((_, from)), Some((_, to)), Some((advance, explained))) = (from, to, advance) {
        let drawn = to.x0 - from.x0 - (advance - explained) * previous.font_size;
        // 別の行の原点を拾った文字片（官報 1276）は、範囲の間の空きと大きく食い違う。
        if (drawn - gap).abs() <= 1.5 * previous.font_size {
            return drawn;
        }
    }
    // 下線の始まりで切った「（」（官報 1307）のように、字面の範囲か分からない文字片もある。
    if gap < MARK_GAP_EMS * next.font_size {
        return 0.;
    }
    let blank = |text: &ParsedTextElement, is_blank: bool| {
        let set = text
            .text
            .trim()
            .chars()
            .map(|ch| half_em_digits::hiragino_advance(ch).map(|own| own.0 - own.1))
            .sum::<Option<f32>>();
        let is_ink = set.is_some_and(|set| {
            set * text.font_size - (text.bounds.x1 - text.bounds.x0)
                > GAP_SLACK_EMS * text.font_size
        });
        if is_blank && is_ink {
            MARK_BLANK_EMS * text.font_size
        } else {
            0.
        }
    };
    gap - blank(previous, closes) - blank(next, opens)
}

/// 字の大きさに対する空き `ems` が一字の倍数に当たれば、その数。
fn whole_ems(ems: f32) -> usize {
    let count = ems.round();
    if count >= 1. && (ems - count).abs() <= GAP_SLACK_EMS {
        count as usize
    } else {
        0
    }
}

/// 文字片の中と末尾の半角空白のうち、原本が全角で空けた所を全角の空白にする。
///
/// 文字抽出は、一つの文字片の中の空き（官報 1265 の「代表取締役 渡邊 信治」）と、次の文字片との間の
/// 空き（官報 0270 の「代表取締役 」と「星野竜緒 」）に半角空白を一つ置く。幅は、文字片の範囲から
/// 全角の字の分を除いた残りか、次の文字片までの空きから求める。広げると行の長さを越える行は変えない。
pub(super) fn widen_extracted_spaces(
    row: &[&ParsedTextElement],
    runs: &mut [StructuredTextRun],
    source: &SourceCharacterSpacing,
) {
    if row.len() != runs.len()
        || runs
            .iter()
            .any(|run| run.style.ruby.is_some() || run.style.placement.is_some())
    {
        return;
    }
    let mut widened = runs.to_vec();
    for (index, run) in widened.iter_mut().enumerate() {
        let style = &run.style;
        if !style.spacing_pieces.is_empty() || style.source_stretch.is_some() {
            continue;
        }
        if let Some(text) = widened_inside(row[index], &run.text) {
            run.text = text;
        }
        if let Some(next) = row.get(index + 1)
            && let Some(body) = run.text.strip_suffix(' ')
            && run.style.underline.is_none()
            && !body.ends_with(char::is_whitespace)
        {
            let count = full_width_spaces(
                row[index],
                next,
                next.bounds.x0 - row[index].bounds.x1,
                source,
            );
            if count > 0 {
                run.text = body.to_owned() + &"\u{3000}".repeat(count);
            }
        }
    }
    if fits(&widened, extent(row)) {
        for (run, widened) in runs.iter_mut().zip(widened) {
            run.text = widened.text;
        }
    }
}

/// 全角の字と半角空白だけの文字片の空白を、範囲に残る幅の全角の空白にした文字列。
fn widened_inside(source: &ParsedTextElement, text: &str) -> Option<String> {
    let body = text.trim_matches(' ');
    let spaces = body.matches(' ').count();
    if spaces == 0 || !body.chars().all(|ch| ch == ' ' || is_full_width(ch)) {
        return None;
    }
    let letters = body.chars().count() - spaces;
    let width = (source.bounds.x1 - source.bounds.x0) / source.font_size;
    match whole_ems((width - letters as f32) / spaces as f32) {
        0 => None,
        count => {
            let offset = text.find(body)?;
            let (before, rest) = text.split_at(offset);
            let after = &rest[body.len()..];
            let body = body.replace(' ', &"\u{3000}".repeat(count));
            Some(format!("{before}{body}{after}"))
        }
    }
}

/// 空きを全角で組むと原本の行の長さを越える行では、足した空白を半角空白に戻す。
///
/// 数字や約物を詰めて組んだ表の行（官報 0077 0518）は、空きまで原本の幅にするとセルの中で折り返す。
pub(super) fn keep_if_line_fits(row: &[&ParsedTextElement], runs: &mut [StructuredTextRun]) {
    // `half_em_digits::fit` が原本の長さに詰めた行は、空きも数えてある。一つの文字片だけを詰めた行
    // （官報 0077）は数えていない。
    let fitted = runs
        .iter()
        .all(|run| run.style.half_em_digit_spacing.is_some());
    if !fitted && runs.iter().any(|run| run.style.separator_ems > 0) && !fits(runs, extent(row)) {
        for run in runs {
            run.style.separator_ems = 0;
        }
    }
}

/// 原本の行の長さ（pt）。
fn extent(row: &[&ParsedTextElement]) -> f32 {
    let start = row
        .iter()
        .map(|text| text.bounds.x0)
        .fold(f32::MAX, f32::min);
    let end = row
        .iter()
        .map(|text| text.bounds.x1)
        .fold(f32::MIN, f32::max);
    end - start
}

/// LibreOffice が続く二字の間を空けるか（数字と、数字でも空白でもない字の間）。
fn is_office_digit_gap(previous: char, next: char) -> bool {
    !next.is_whitespace()
        && !previous.is_whitespace()
        && previous.is_ascii_digit() != next.is_ascii_digit()
}

/// run を並べた行の中の、LibreOffice が空ける所の数。
pub(super) fn office_digit_gaps(runs: &[StructuredTextRun]) -> usize {
    let text = runs.iter().map(laid_text).collect::<String>();
    text.chars()
        .zip(text.chars().skip(1))
        .filter(|&(previous, next)| is_office_digit_gap(previous, next))
        .count()
}

/// run を並べた幅が、原本の行の長さ `extent`（pt）に収まるか。
fn fits(runs: &[StructuredTextRun], extent: f32) -> bool {
    let mut width = 0.;
    let mut size = 0f32;
    let mut previous = None;
    for run in runs {
        let style = &run.style;
        let spacing = style.source_spacing.or(style.half_em_digit_spacing);
        let pieces = style
            .spacing_pieces
            .iter()
            .map(|&(count, spacing)| count as i32 * spacing)
            .sum::<i32>();
        width += pieces as f32 / 20. + spread_labels::added_width(run).unwrap_or(0.);
        size = size.max(style.font_size);
        for ch in laid_text(run).chars() {
            // 見積もれない欧文の字は全角とみる。
            let advance = half_em_digits::hiragino_advance(ch).map_or(1., |own| own.0);
            let gap = previous.is_some_and(|previous| is_office_digit_gap(previous, ch));
            width += (advance + if gap { OFFICE_DIGIT_GAP_EMS } else { 0. }) * style.font_size
                + spacing.filter(|_| pieces == 0).unwrap_or(0) as f32 / 20.;
            previous = Some(ch);
        }
    }
    let trailing = runs.last().map_or(0, |run| {
        run.text.len() - run.text.trim_end_matches(' ').len()
    });
    width - trailing as f32 * size / 3. <= extent + GAP_SLACK_EMS * size
}

/// DOCX の run に書く文字列。先頭に足した半角空白が全角の空白に当たる run は、置き換えて返す。
pub(super) fn run_text(run: &StructuredTextRun) -> Cow<'_, str> {
    // 下線のある run では、空白を広げると原本に無い下線が延びる（`spaced_separator` が先に分ける）。
    if run.style.underline.is_some() {
        return Cow::Borrowed(&run.text);
    }
    laid_text(run)
}

/// 行に並ぶ文字列。下線のある run の前の空きも、別の run に分けて書く全角の空白で数える。
pub(super) fn laid_text(run: &StructuredTextRun) -> Cow<'_, str> {
    let style = &run.style;
    if !style.synthetic_separator || style.separator_ems == 0 {
        return Cow::Borrowed(&run.text);
    }
    match run.text.strip_prefix(' ') {
        Some(body) => Cow::Owned("\u{3000}".repeat(style.separator_ems) + body),
        None => Cow::Borrowed(&run.text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 明朝 8pt の文字片。
    fn text(body: &str, x0: f32) -> ParsedTextElement {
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
                x1: x0 + body.chars().count() as f32 * 8.,
                y1: 308.,
            },
        }
    }

    /// 行を組み、DOCX の run に書く文字列をつなぐ。
    fn written(row: &[ParsedTextElement]) -> String {
        let segment = TextRowSegment {
            texts: row.iter().collect(),
            split_from_row: false,
        };
        structured_text_line_from_segment(&segment, &[], 600.)
            .unwrap()
            .runs
            .iter()
            .map(|run| run_text(run).into_owned())
            .collect()
    }

    /// 官報 1273 の署名は、肩書きと姓名の間を一字分ずつ空ける。
    #[test]
    fn a_signature_keeps_the_full_width_gaps_of_the_source() {
        assert_eq!(
            written(&[
                text("代表取締役", 100.),
                text("石山", 148.),
                text("裕子", 172.),
            ]),
            "代表取締役　石山　裕子"
        );
        // 二字分空けた所（官報 1103 の委員の並び）。
        assert_eq!(
            written(&[text("樽井康彦", 100.), text("角田亮", 148.)]),
            "樽井康彦　　角田亮"
        );
    }

    /// 数字を詰めた行のうち、字間を合わせられないゴシックの行の空きは広げない。広げると行がセルの幅を
    /// 越える。
    #[test]
    fn a_line_set_tighter_than_its_characters_keeps_the_ascii_space() {
        let mut number = text("生第67084号", 100.);
        number.bounds.x1 = 144.;
        let mut row = [number, text("化成肥料", 152.)];
        for text in &mut row {
            text.font_name = Some("DFHSGothicPro6N-W5".into());
        }
        assert_eq!(written(&row), "生第67084号 化成肥料");
    }

    /// 始め括弧の字面の余りは空きに数えない（官報 0162 の「２〜７　（略）」）。
    #[test]
    fn the_blank_of_a_bracket_is_not_part_of_the_gap() {
        let mut omitted = text("（略）", 136.8);
        omitted.bounds.x1 = 154.;
        assert_eq!(written(&[text("２〜７", 100.), omitted]), "２〜７　（略）");
    }

    /// 続けて描いた文字片の間は、始め括弧の字面の余りで空いて見えても空けない（官報 0274）。
    #[test]
    fn no_space_is_added_for_the_blank_of_a_bracket() {
        let mut next = text("（以下", 121.);
        next.bounds.x1 = 140.;
        let row = [text("区域", 100.), next];
        assert_eq!(written(&row), "区域（以下");
        // 下線の始まりで切った括弧は、字面の左端から一字分の幅の範囲を持つ（官報 1307）。
        let row = [
            text("雑則", 100.),
            text("（", 122.6),
            text("第七十条", 130.6),
        ];
        assert_eq!(written(&row), "雑則（第七十条");
    }

    /// 文字抽出が文字片の中と末尾に置いた空白も、原本の幅で組む（官報 1265 0270）。
    #[test]
    fn extracted_spaces_take_the_width_of_the_source() {
        let line = |row: &[ParsedTextElement]| {
            let segment = TextRowSegment {
                texts: row.iter().collect(),
                split_from_row: false,
            };
            structured_text_line_from_segment(&segment, &[], 600.)
                .unwrap()
                .text
        };
        let mut one = text("代表取締役 渡邊 信治", 100.);
        one.bounds.x1 = 187.6;
        assert_eq!(line(&[one.clone()]), "代表取締役　渡邊　信治");
        one.bounds.x1 = 177.;
        assert_eq!(line(&[one]), "代表取締役 渡邊 信治");
        let mut title = text("代表取締役 ", 100.);
        title.bounds.x1 = 140.;
        assert_eq!(
            line(&[title, text("星野竜緒", 148.)]),
            "代表取締役　星野竜緒"
        );
    }

    /// 数字の多い行（官報 0978）は、空きを残したまま、行を原本の長さに詰める。
    #[test]
    fn a_line_with_a_gap_is_still_fitted_to_the_source_length() {
        let mut body = text("平成10年法律第114号の規定により", 116.);
        body.bounds.x1 = 116. + 11. * 8. + 5. * 4.;
        let segment = [text("⑴", 100.), body];
        let line = structured_text_line_from_segment(
            &TextRowSegment {
                texts: segment.iter().collect(),
                split_from_row: false,
            },
            &[],
            600.,
        )
        .unwrap();
        assert_eq!(line.text, "⑴　平成10年法律第114号の規定により");
        assert!(
            line.runs
                .iter()
                .all(|run| run.style.half_em_digit_spacing.is_some_and(|own| own < 0))
        );
    }

    /// 下線のある行（官報 0297）も原本の長さに詰め、空きには下線を延ばさない。
    #[test]
    fn an_underlined_line_with_a_gap_is_fitted_too() {
        let mut body = text("平成10年法律第114号の規定により", 116.);
        body.bounds.x1 = 116. + 11. * 8. + 5. * 4.;
        let mut segment = [text("⑴", 100.), body];
        for text in &mut segment {
            text.underline = Some(jade_pdf2docx_parser::TextUnderline::Single);
        }
        let line = structured_text_line_from_segment(
            &TextRowSegment {
                texts: segment.iter().collect(),
                split_from_row: false,
            },
            &[],
            600.,
        )
        .unwrap();
        let last = line.runs.last().unwrap();
        assert!(last.style.half_em_digit_spacing.is_some_and(|own| own < 0));
        let (separator, body) = spaced_separator::split(last).unwrap();
        assert_eq!(run_text(&separator), "　");
        assert!(separator.style.underline.is_none());
        let pieces = &body.style.spacing_pieces;
        assert!(
            pieces.is_empty()
                || pieces.iter().map(|own| own.0).sum::<usize>() == body.text.chars().count()
        );
    }

    /// 項目の番号（官報 0213 の「⑲」）の後ろの一字分の空きも残す。
    #[test]
    fn the_gap_after_a_circled_number_is_kept() {
        assert_eq!(
            written(&[text("⑲", 100.), text("福祉サービス", 116.)]),
            "⑲　福祉サービス"
        );
    }

    /// 一字の倍数でない空きと数字の脇は半角空白のまま。
    #[test]
    fn other_gaps_keep_the_ascii_space() {
        assert_eq!(
            written(&[text("前文", 100.), text("本文", 128.)]),
            "前文 本文"
        );
        assert_eq!(written(&[text("第１", 100.), text("23", 124.)]), "第１ 23");
    }

    /// 続けて描いた文字片の間には何も足さない。
    #[test]
    fn adjoining_fragments_stay_joined() {
        assert_eq!(
            written(&[text("代表", 100.), text("取締役", 116.)]),
            "代表取締役"
        );
    }
}
