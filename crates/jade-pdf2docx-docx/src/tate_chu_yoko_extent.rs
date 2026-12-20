//! 縦中横の run を、縦の行の中で 1 字の長さに組む字の大きさと字幅にする。
//!
//! 原本の縦中横（官報 0077 の「1204」、0050 の「MHz」）は行の中で 1 字の長さを占める。
//! LibreOffice は縦中横の一組に、組の字の大きさに比例する長さ（ヒラギノで字の大きさの約 1.27 倍）
//! を与え、和文の字に続く英数字始まりの組には、その前に和欧文間の空き（字の大きさの 0.2 倍）を
//! 入れる。8pt の「三一二MHz」の組は 11.75pt、「、1204」や「(ア)」は 10.15pt になり、行が原本より
//! 長くなって折り返す。字間（`w:spacing`）、字幅（`w:w`）、`w:vertCompress`、段落の行送り、
//! `w:autoSpaceDE`/`w:autoSpaceDN` はこの長さを変えず、変わるのは run の字の大きさだけ。そこで
//! 縦中横の run の字を、LibreOffice で 1 字の長さになる大きさまで小さくし、字幅は元の 1 字の幅に
//! 収まる分だけ縮める。

use crate::vertical_punctuation::{find_element, half_points, run_text};

/// LibreOffice が縦中横の一組に与える長さの、組の字の大きさに対する比（ヒラギノ明朝で実測。
/// 8pt で 10.15pt、6pt で 7.6pt）。
const LIBREOFFICE_EXTENT_PER_SIZE: f32 = 1.27;

/// LibreOffice が和文の字に続く英数字始まりの縦中横の前に入れる和欧文間の空き（行の字の大きさ
/// に対する比。8pt で 1.6pt）。
const AUTOSPACE_PER_EM: f32 = 0.2;

/// 段落の縦中横の run の字の大きさと字幅を、1 字の長さに組むものにした段落を返す。
pub(crate) fn fit_paragraph(paragraph: &str) -> String {
    if !paragraph.contains(r#" w:vert="1""#) {
        return paragraph.to_string();
    }
    let mut out = String::with_capacity(paragraph.len() + 64);
    let mut from = 0;
    let mut previous = None;
    while let Some(offset) = find_element(&paragraph[from..], "w:r") {
        let start = from + offset;
        let Some(length) = paragraph[start..].find("</w:r>") else {
            break;
        };
        let end = start + length + "</w:r>".len();
        let run = &paragraph[start..end];
        out.push_str(&paragraph[from..start]);
        out.push_str(&fitted_run(run, previous).unwrap_or_else(|| run.to_string()));
        previous = run_text(run).chars().last().or(previous);
        from = end;
    }
    out.push_str(&paragraph[from..]);
    out
}

/// LibreOffice が `previous` の字と `text` の縦中横の間に和欧文間の空きを入れるか。直前が和文の
/// 字（漢字・仮名・全角英数字。約物や空白でない）で、組が英数字で始まるときに入る（実測）。
fn autospaced(previous: Option<char>, text: &str) -> bool {
    previous.is_some_and(|ch| !ch.is_ascii() && ch.is_alphanumeric())
        && text
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric())
}

/// 縦中横の run を 1 字の長さに組む字の大きさと字幅にした run。`previous` は段落の中で直前の字。
/// 縦中横でない run、字の大きさの無い run は `None`。
fn fitted_run(run: &str, previous: Option<char>) -> Option<String> {
    let layout = find_element(run, "w:eastAsianLayout")?;
    if !run[layout..layout + run[layout..].find('>')?].contains(r#" w:vert="1""#) {
        return None;
    }
    let em = half_points(run)?;
    let text = run_text(run);
    let length = if autospaced(previous, &text) {
        1.0 - AUTOSPACE_PER_EM
    } else {
        1.0
    };
    let size = ((em as f32 * length / LIBREOFFICE_EXTENT_PER_SIZE) as usize).max(1);
    // 半角の字は 1、全角の字は 2 と数え、小さくした字が元の 1 字の幅（2）を超える分だけ縮める。
    // 3 字以上の英数字は 1 字の枠より広く、LibreOffice は行の高さを固定した行で枠の外を
    // 切り落とす（「1086」が「08」に見える）。
    let units = text
        .chars()
        .map(|ch| if ch.is_ascii() { 1 } else { 2 })
        .sum::<usize>()
        .max(1);
    let scale = (200 * em / (units * size)).max(1);
    let sized = run
        .replacen(
            &format!(r#"<w:sz w:val="{em}" />"#),
            &format!(r#"<w:sz w:val="{size}" />"#),
            1,
        )
        .replacen(
            &format!(r#"<w:szCs w:val="{em}" />"#),
            &format!(r#"<w:szCs w:val="{size}" />"#),
            1,
        );
    if scale >= 100 {
        return Some(sized);
    }
    let at = sized.find("<w:sz ")?;
    Some(format!(
        r#"{}<w:w w:val="{scale}" />{}"#,
        &sized[..at],
        &sized[at..]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 字の大きさ 8pt の縦中横の run。
    fn tate(text: &str) -> String {
        format!(
            r#"<w:r><w:rPr><w:color w:val="000000" /><w:sz w:val="16" /><w:szCs w:val="16" /><w:eastAsianLayout w:id="1" w:vert="1" w:vertCompress="1" /></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#
        )
    }

    /// 字の大きさ 8pt の本文の run。
    fn run(text: &str) -> String {
        format!(
            r#"<w:r><w:rPr><w:color w:val="000000" /><w:sz w:val="16" /><w:szCs w:val="16" /></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#
        )
    }

    fn paragraph(runs: &[String]) -> String {
        format!("<w:p>{}</w:p>", runs.concat())
    }

    /// 官報 0050 の「三一二MHz」。LibreOffice は和文の字に続く英数字の縦中横の前に和欧文間の
    /// 空きを入れ、8pt で 11.75pt の送りになる。5pt にすると 7.95pt（1 字）になる。
    #[test]
    fn alphanumeric_groups_after_letters_are_set_at_the_size_that_spans_one_em() {
        let out = fit_paragraph(&paragraph(&[run("三一二"), tate("MHz")]));
        let group = &out[out.rfind("<w:r>").unwrap()..];
        assert!(
            group.contains(r#"<w:sz w:val="10" /><w:szCs w:val="10" />"#)
                && !group.contains("<w:w "),
            "{out}"
        );
    }

    /// 字幅の倍率は 1% を下回らない。長い英数字の縦中横でも `w:w` を 0 にしない（0 は無効な値）。
    #[test]
    fn very_long_groups_keep_a_valid_character_scale() {
        let out = fit_paragraph(&paragraph(&[run("、"), tate(&"1".repeat(300))]));
        assert!(out.contains(r#"<w:w w:val="1" />"#), "{out}");
    }

    /// 官報 0077 の「で、1204、1206」。約物の後の縦中横には和欧文間の空きが付かず、8pt で
    /// 10.15pt の送り。6pt で 7.6pt になる。4 字の数字は元の 1 字の幅に収まる字幅にする。
    #[test]
    fn groups_after_punctuation_are_set_at_the_size_that_spans_one_em() {
        let out = fit_paragraph(&paragraph(&[
            run("で、"),
            tate("1204"),
            run("、"),
            tate("1206"),
        ]));
        assert_eq!(
            out.matches(r#"<w:w w:val="66" /><w:sz w:val="12" /><w:szCs w:val="12" />"#)
                .count(),
            2,
            "{out}"
        );
        assert_eq!(out.matches(r#"<w:sz w:val="16" />"#).count(), 2, "{out}");
    }

    /// 括弧で始まる縦中横（官報 0527 の「(ア)」）は和文の字の後でも和欧文間の空きが付かず、
    /// 8pt で 10.15pt の送り。6pt で 7.6pt になる。
    #[test]
    fn parenthesized_groups_are_set_at_the_size_that_spans_one_em() {
        let out = fit_paragraph(&paragraph(&[run("線並びに"), tate("(ア)")]));
        assert!(
            out.contains(r#"<w:w w:val="66" /><w:sz w:val="12" /><w:szCs w:val="12" />"#),
            "{out}"
        );
    }

    /// 縦中横でない run と、字の大きさの無い縦中横の run は変えない。
    #[test]
    fn other_runs_stay() {
        let plain = paragraph(&[run("12")]);
        assert_eq!(fit_paragraph(&plain), plain);
        let no_size =
            paragraph(&[tate("12").replace(r#"<w:sz w:val="16" /><w:szCs w:val="16" />"#, "")]);
        assert_eq!(fit_paragraph(&no_size), no_size);
    }
}
