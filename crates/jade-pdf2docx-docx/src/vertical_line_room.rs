//! 縦書きの section の本文の行が、描画側の字幅や和欧文間の空きのわずかな差で折り返さないように、行の
//! 終わりの字下げを負にする。
//!
//! 縦書きの本文は原本の 1 行を 1 段落に組む。段いっぱいの行に数字があると、LibreOffice は
//! `w:autoSpaceDN="0"` を無視して数字と和文の境目に約 0.2em の空きを入れるので、行が段より数 pt 長く
//! なり、最後の 1、2 字だけの行ができる。固定の行送りの分だけ後の行がずれ、見出しや次の行に重なる
//! （官報 0645 の「諸事項」、0779、0109）。
//!
//! 左揃えの行の終わりの字下げを 1 字分だけ負にすると、はみ出した字は段の間の空きに残り、後の行は
//! 原本の位置のままになる。段に収まる行の字は動かないので、空きを入れない Word の組版は変わらない。
//! 表のセルの行は [`native_table_text::with_line_end_slack`](super::native_table_text) が同じように扱う。
use super::vertical_punctuation::{self, find_element, table_end};

/// 原本の 2 行以上を続けて組んだ段落とみなす、段の長さからの超過の下限（字の大きさ比）。
const JOINED_LINES_EMS: f32 = 2.0;

/// 行末で段の終わりの外へぶら下げる約物。
const HANGING: [char; 4] = ['、', '。', '，', '．'];

/// 途中で折り返せない欧文の連なり（URL など）とみなす、字の数の下限。
const LONG_WORD_CHARS: usize = 8;

/// 縦書きの section の本文 XML の、表の外の一行の段落の終わりの字下げを 1 字分だけ負にする。
///
/// `widths` は改段で区切った段ごとの長さ（twips）。段より長い段落は、原本の複数の行を続けて組み、
/// 描画側が折り返す段落なので変えない。終わりを開けると、折り返しの位置が原本からずれる（官報 0898）。
pub(super) fn open_line_ends(body: &str, widths: &[f32]) -> String {
    let mut column = 0;
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    loop {
        let paragraph = find_element(rest, "w:p");
        let table = find_element(rest, "w:tbl");
        let end = match (paragraph, table) {
            (_, Some(table)) if paragraph.is_none_or(|paragraph| table < paragraph) => {
                let Some(end) = table_end(&rest[table..]) else {
                    break;
                };
                out.push_str(&rest[..table + end]);
                table + end
            }
            (Some(start), _) => {
                let Some(length) = rest[start..].find("</w:p>") else {
                    break;
                };
                let end = start + length + "</w:p>".len();
                out.push_str(&rest[..start]);
                let paragraph = &rest[start..end];
                column += paragraph.matches(r#"<w:br w:type="column""#).count();
                let width = widths.get(column).or(widths.last()).copied();
                match open_line_end(paragraph, width.unwrap_or(f32::INFINITY)) {
                    Some(opened) => out.push_str(&opened),
                    None => out.push_str(paragraph),
                }
                end
            }
            _ => break,
        };
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// 一つの段落の終わりの字下げを 1 字分だけ負にする。行送りの固定した左揃えの段落で、終わりの字下げの
/// 無いものだけ。図形・枠・改段・section の終わりの段落と、長さ `width`（twips）の段に 1 行で組まない
/// 段落は変えない。
fn open_line_end(paragraph: &str, width: f32) -> Option<String> {
    if [
        "w:jc",
        "w:framePr",
        "w:sectPr",
        "w:drawing",
        "w:pict",
        "w:br",
    ]
    .iter()
    .any(|tag| find_element(paragraph, tag).is_some())
    {
        return None;
    }
    let properties = &paragraph[..paragraph.find("</w:pPr>")?];
    let spacing = element(properties, "w:spacing")?;
    if attribute(&properties[spacing.clone()], "w:lineRule")? != "exact" {
        return None;
    }
    let room = attribute(&properties[spacing.clone()], "w:line")?
        .parse::<i64>()
        .ok()
        .filter(|line| *line > 0)?;
    let indent = element(properties, "w:ind");
    let start = indent
        .clone()
        .and_then(|indent| {
            attribute(&properties[indent], "w:left")?
                .parse::<f32>()
                .ok()
        })
        .unwrap_or(0.0);
    let em = room as f32;
    // 行末の句読点は段の終わりの外へぶら下げて組める。終わりを開けると、開けた先のさらに外へ
    // ぶら下がり、LibreOffice が段の外を切るので字が描かれない（官報 1323 の 28 ページの「、」）。
    let text = vertical_punctuation::run_text(&paragraph[properties.len()..]);
    if text.trim_end().ends_with(HANGING) {
        return None;
    }
    // 欧文の長い語の行の長さは代わりのフォントの字幅で決まり、1 字分では収まらない。終わりを開けると、
    // 段の先で切られた字が描かれない（官報 0095 の URL の最後の「/」）。
    if has_long_word(&text) {
        return None;
    }
    if start + set_ems(&paragraph[properties.len()..]) * em > width + JOINED_LINES_EMS * em {
        return None;
    }
    let Some(indent) = indent else {
        let at = spacing.end;
        return Some(format!(
            r#"{}<w:ind w:left="0" w:right="-{room}" />{}"#,
            &paragraph[..at],
            &paragraph[at..]
        ));
    };
    let tag = &paragraph[indent.clone()];
    if attribute(tag, "w:right") != Some("0") {
        return None;
    }
    let opened = tag.replacen(r#" w:right="0""#, &format!(r#" w:right="-{room}""#), 1);
    Some(format!(
        "{}{opened}{}",
        &paragraph[..indent.start],
        &paragraph[indent.end..]
    ))
}

/// 段落の run の字を縦に組んだ長さ（全角の字の数。縦中横の run は 1 字の枠に組む）。
fn set_ems(mut runs: &str) -> f32 {
    let mut ems = 0.0;
    while let Some(start) = find_element(runs, "w:r") {
        let Some(length) = runs[start..].find("</w:r>") else {
            break;
        };
        let run = &runs[start..start + length];
        ems += match find_element(run, "w:eastAsianLayout") {
            Some(_) => 1.0,
            None => vertical_punctuation::set_ems(&vertical_punctuation::run_text(run)),
        };
        runs = &runs[start + length..];
    }
    ems
}

/// 空白を挟まない欧文の字が [`LONG_WORD_CHARS`] 以上続くか。
fn has_long_word(text: &str) -> bool {
    text.split(|ch: char| !ch.is_ascii_graphic())
        .any(|word| word.len() >= LONG_WORD_CHARS)
}

/// 空要素 `tag` の範囲。
fn element(xml: &str, tag: &str) -> Option<std::ops::Range<usize>> {
    let start = find_element(xml, tag)?;
    Some(start..start + xml[start..].find("/>")? + 2)
}

/// 要素 `tag` の属性 `name` の値。
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(r#" {name}=""#);
    let value = &tag[tag.find(&key)? + key.len()..];
    Some(&value[..value.find('"')?])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 本文の行は字下げの有無によらず終わりを開け、表の中・右揃え・固定でない行は変えない。
    #[test]
    fn only_fixed_left_aligned_body_lines_are_opened() {
        let line = |properties: &str| {
            format!(r#"<w:p><w:pPr>{properties}</w:pPr><w:r><w:t>行</w:t></w:r></w:p>"#)
        };
        let exact = r#"<w:spacing w:before="54" w:after="0" w:line="160" w:lineRule="exact" />"#;
        let ind = r#"<w:ind w:left="84" w:right="0" />"#;
        let plain = line(exact);
        let indented = line(&format!("{exact}{ind}"));
        let right = line(&format!(r#"{exact}<w:jc w:val="right" />{ind}"#));
        let loose = line(r#"<w:spacing w:before="54" w:line="160" w:lineRule="atLeast" />"#);
        let table = format!("<w:tbl><w:tr><w:tc>{indented}</w:tc></w:tr></w:tbl>");
        let opened = open_line_ends(
            &format!("{plain}{table}{indented}{right}{loose}"),
            &[7000.0],
        );
        let expected = [
            line(&format!(r#"{exact}<w:ind w:left="0" w:right="-160" />"#)),
            table,
            line(&format!(r#"{exact}<w:ind w:left="84" w:right="-160" />"#)),
            right,
            loose,
        ];
        assert_eq!(opened, expected.concat());
    }

    /// 段より長い段落（原本の行を続けて組み、折り返す段落。官報 0898）は、改段の後の段の長さで
    /// 見て変えない。
    #[test]
    fn a_paragraph_that_runs_over_lines_keeps_its_line_end() {
        let line = |body: &str| {
            format!(
                r#"<w:p><w:pPr><w:spacing w:line="160" w:lineRule="exact" /></w:pPr><w:r><w:t>{body}</w:t></w:r></w:p>"#
            )
        };
        let break_column = r#"<w:p><w:r><w:br w:type="column" /></w:r></w:p>"#;
        let long = line(&"字".repeat(20));
        let opened = open_line_ends(&format!("{long}{break_column}{long}"), &[3200.0, 1600.0]);
        assert_eq!(opened.matches(r#"w:right="-160""#).count(), 1);
        assert!(opened.ends_with(&long));
    }
}
