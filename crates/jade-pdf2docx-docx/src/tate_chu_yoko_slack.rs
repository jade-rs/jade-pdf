//! 縦中横を含む縦書きの本文の行に、行末の余裕を付ける。
//!
//! 原本の 1 行を 1 段落にした行で、縦中横（1 字の枠の「(ア)」など）は原本でも 1 字の長さに
//! 組まれている。LibreOffice は縦中横の run の前後に空きを入れて 1 字より長く組むので、段の
//! 長さちょうどの行は最後の字が次の行へ折り返し、段があふれる（官報 0527 の防衛省告示）。
//! 原本で段に収まる行には、縦中横 1 つにつき半字の余裕を行末（`w:ind` の `w:right`）に
//! 与える。Word は縦中横を 1 字に組むので、余裕は使われずに残る。原本で 1 字の字形だった
//! 括弧付きの字だけを扱い、英数字の縦中横を含む行は変えない。

use crate::vertical_punctuation::{find_element, half_points, run_text};

/// 縦中横 1 つあたりの行末の余裕（字の大きさに対する割合）。
const SLACK_PER_TATE_EM: f32 = 0.5;

/// 段の長さ `width`（twips）に収まる縦中横の行の段落に、行末の余裕を付けた段落を返す。
/// 縦中横の無い段落、段に収まらない段落、行末をそろえる段落は `None`。
pub(crate) fn with_tate_chu_yoko_slack(paragraph: &str, width: i64) -> Option<String> {
    if find_element(paragraph, "w:eastAsianLayout").is_none()
        || [
            "w:tab",
            "w:br",
            "w:ruby",
            "w:drawing",
            "w:pict",
            "w:fldChar",
            "w:jc",
        ]
        .iter()
        .any(|tag| find_element(paragraph, tag).is_some())
    {
        return None;
    }
    let (properties, mut runs) = paragraph.split_once("</w:pPr>")?;
    let indent_start = find_element(properties, "w:ind")?;
    let indent_end = indent_start + properties[indent_start..].find('>')?;
    let indent = &properties[indent_start..indent_end];
    let left = attribute(indent, "w:left").unwrap_or(0);
    if attribute(indent, "w:right").is_some_and(|right| right != 0) {
        return None;
    }
    let mut measured = 0.0_f32;
    let mut tates = 0;
    let mut font_em = None;
    while let Some(start) = find_element(runs, "w:r") {
        let end = start + runs[start..].find("</w:r>")? + "</w:r>".len();
        let run = &runs[start..end];
        let text = run_text(run);
        if !text.is_empty() {
            let em = half_points(run)? as f32 * 10.0;
            if font_em.is_some_and(|current| current != em) {
                return None;
            }
            font_em = Some(em);
            let spacing = find_element(run, "w:spacing")
                .and_then(|at| attribute(&run[at..at + run[at..].find('>')?], "w:val"))
                .unwrap_or(0) as f32;
            if find_element(run, "w:eastAsianLayout").is_some() {
                if !is_one_em_glyph(&text) {
                    return None;
                }
                tates += 1;
                measured += em;
            } else {
                measured += text
                    .chars()
                    .map(|ch| if u32::from(ch) >= 0x2E80 { em } else { em / 2.0 } + spacing)
                    .sum::<f32>();
            }
        }
        runs = &runs[end..];
    }
    let em = font_em?;
    if tates == 0 || measured > (width - left) as f32 {
        return None;
    }
    let slack = (SLACK_PER_TATE_EM * em * tates as f32).round() as i64;
    let rewritten = match attribute(indent, "w:right") {
        Some(_) => indent.replacen(r#" w:right="0""#, &format!(r#" w:right="-{slack}""#), 1),
        None => {
            let closing = if indent.ends_with('/') { " /" } else { "" };
            let open_end = indent.trim_end_matches('/').trim_end();
            format!(r#"{open_end} w:right="-{slack}"{closing}"#)
        }
    };
    Some(format!(
        "{}{rewritten}{}",
        &paragraph[..indent_start],
        &paragraph[indent_end..]
    ))
}

/// 原本で 1 字の字形だった括弧付きの字（「(ア)」「(注)」）か。
///
/// 「MHz」のような英数字の縦中横は LibreOffice で半字より長く延び、余裕を付けると行が段の
/// 終わりを越えて下の段の字に重なる（官報 0047）。折り返すままにする。
fn is_one_em_glyph(text: &str) -> bool {
    let mut chars = text.chars();
    matches!(
        (chars.next(), chars.next(), chars.next(), chars.next()),
        (Some('('), Some(inner), Some(')'), None) if !inner.is_ascii()
    )
}

/// 要素の開始タグ（`>` の前まで）にある整数の属性の値。
fn attribute(tag: &str, name: &str) -> Option<i64> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[start..start + tag[start..].find('"')?].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 字の大きさ 8pt の本文の run。
    fn run(text: &str) -> String {
        format!(
            r#"<w:r><w:rPr><w:sz w:val="16" /><w:szCs w:val="16" /></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#
        )
    }

    /// 1 字の枠に組む縦中横の run。
    fn tate(text: &str, id: u32) -> String {
        format!(
            r#"<w:r><w:rPr><w:w w:val="50" /><w:sz w:val="16" /><w:szCs w:val="16" /><w:eastAsianLayout w:id="{id}" w:vert="1" w:vertCompress="1" /></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#
        )
    }

    /// 字下げ `left` の段落。
    fn paragraph(properties: &str, runs: &[String]) -> String {
        format!(
            r#"<w:p><w:pPr><w:spacing w:before="57" w:after="0" w:line="160" w:lineRule="exact" />{properties}</w:pPr>{}</w:p>"#,
            runs.concat()
        )
    }

    /// 官報 0527：「を順次結んだ線並びに(ア)及び(キ)の二地点」は原本で 18 字の段ちょうどの行。
    /// 縦中横 2 つ分（1 字）の余裕を行末に付ける。
    #[test]
    fn a_full_line_with_tate_chu_yoko_gets_end_slack() {
        let line = paragraph(
            r#"<w:ind w:left="160" w:right="0" />"#,
            &[
                run("を順次結んだ線並びに"),
                tate("(ア)", 1),
                run("及び"),
                tate("(キ)", 2),
                run("の二地点"),
            ],
        );
        let fitted = with_tate_chu_yoko_slack(&line, 18 * 160 + 160).expect("slack");
        assert_eq!(fitted, line.replace(r#"w:right="0""#, r#"w:right="-160""#));
        // 字下げに右の値の無い段落にも付ける。
        let bare = line.replace(r#" w:right="0""#, "");
        let fitted = with_tate_chu_yoko_slack(&bare, 18 * 160 + 160).expect("slack");
        assert!(
            fitted.contains(r#"<w:ind w:left="160" w:right="-160" />"#),
            "{fitted}"
        );
    }

    /// 段より長い段落（2 行以上に組む段落）、縦中横の無い段落、下寄せの段落は変えない。
    #[test]
    fn lines_longer_than_the_column_or_without_tate_chu_yoko_stay() {
        let runs = [run("を順次結んだ線並びに"), tate("(ア)", 1), run("及び")];
        let ind = r#"<w:ind w:left="0" w:right="0" />"#;
        assert_eq!(
            with_tate_chu_yoko_slack(&paragraph(ind, &runs), 12 * 160),
            None
        );
        assert_eq!(
            with_tate_chu_yoko_slack(&paragraph(ind, &[run("を順次結んだ線")]), 18 * 160),
            None
        );
        let right = format!(r#"<w:jc w:val="right" />{ind}"#);
        assert_eq!(
            with_tate_chu_yoko_slack(&paragraph(&right, &runs), 18 * 160),
            None
        );
    }

    /// 官報 0047：英数字の縦中横（「MHz」）を含む行は、段に収まっても余裕を付けない。
    #[test]
    fn lines_with_alphanumeric_tate_chu_yoko_stay() {
        let runs = [run("三一二"), tate("MHz", 1), run("を超え")];
        let line = paragraph(r#"<w:ind w:left="0" w:right="0" />"#, &runs);
        assert_eq!(with_tate_chu_yoko_slack(&line, 18 * 160), None);
    }
}
