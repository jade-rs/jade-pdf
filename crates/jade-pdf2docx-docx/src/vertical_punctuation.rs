//! 縦書きの section の約物の連なりを、原本の組版と同じ長さに詰める。
//!
//! 官報などの縦組みでは、続けて並ぶ約物（「。）」「、「」など）を半角に詰めて組む。Word や
//! LibreOffice は約物をどれも全角で組むので、行が字の枠の分だけ長くなり、段やセルの終わりで
//! 最後の 1、2 字が次の行へ折り返す（その分、段があふれる）。
//!
//! 詰めた幅を段落の字に均して、負の字間（`w:spacing`）として付ける。約物 1 字にだけ大きな
//! 負の字間を付けると LibreOffice は縦組みで一部しか詰めないが、段落の字に均した小さな字間は
//! そのまま詰める。

/// 始め括弧。
const OPENING: [char; 9] = ['（', '「', '『', '〔', '［', '【', '〈', '《', '｛'];
/// 終わり括弧と句読点。
const CLOSING: [char; 13] = [
    '）', '」', '』', '〕', '］', '】', '〉', '》', '｝', '、', '。', '，', '．',
];

fn is_opening(ch: char) -> bool {
    OPENING.contains(&ch)
}

fn is_closing(ch: char) -> bool {
    CLOSING.contains(&ch)
}

/// 段落の文字列の中で、半角に詰める約物の数。
///
/// 約物が続くとき、次に約物が続く終わりの約物と、始め括弧が続く始め括弧を詰める。終わりの
/// 約物で始まる 2 字の連なり（「。）」「、「」）は、後ろの字も詰める（官報の組版で 2 字で
/// 全角 1 字分）。始め括弧の後の終わりの約物（「「、」）は詰めない。
pub(crate) fn halves(text: &str) -> usize {
    let chars = text.chars().collect::<Vec<_>>();
    let mut count = 0;
    let mut start = 0;
    while start < chars.len() {
        let is_mark = |ch: char| is_opening(ch) || is_closing(ch);
        if !is_mark(chars[start]) {
            start += 1;
            continue;
        }
        let end = chars[start..]
            .iter()
            .position(|ch| !is_mark(*ch))
            .map_or(chars.len(), |offset| start + offset);
        let run = &chars[start..end];
        count += run
            .windows(2)
            .filter(|pair| is_closing(pair[0]) || (is_opening(pair[0]) && is_opening(pair[1])))
            .count();
        if run.len() == 2 && is_closing(run[0]) {
            count += 1;
        }
        start = end;
    }
    count
}

/// 縦書きの section の本文 XML の各段落に、約物を詰めた分の負の字間を付ける。
pub(crate) fn compress(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = find_element(rest, "w:p") {
        let Some(length) = rest[start..].find("</w:p>") else {
            break;
        };
        let end = start + length + "</w:p>".len();
        out.push_str(&rest[..start]);
        out.push_str(&compressed_paragraph(&rest[start..end]));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// `<tag>` か `<tag ...>` の開始位置（`<w:pPr>` など名前の続く要素は除く）。
fn find_element(xml: &str, tag: &str) -> Option<usize> {
    let open = format!("<{tag}");
    let mut from = 0;
    while let Some(offset) = xml[from..].find(&open) {
        let at = from + offset;
        if matches!(
            xml.as_bytes().get(at + open.len()),
            Some(b'>' | b' ' | b'/')
        ) {
            return Some(at);
        }
        from = at + open.len();
    }
    None
}

/// 段落の run（範囲と、字間を付けられる run か）。
struct RunSpan {
    start: usize,
    end: usize,
    chars: usize,
    size: Option<usize>,
    spaced: bool,
}

fn compressed_paragraph(paragraph: &str) -> String {
    let mut runs = Vec::new();
    let mut text = String::new();
    let mut from = 0;
    while let Some(offset) = find_element(&paragraph[from..], "w:r") {
        let start = from + offset;
        let Some(length) = paragraph[start..].find("</w:r>") else {
            break;
        };
        let end = start + length + "</w:r>".len();
        let run = &paragraph[start..end];
        let run_text = run_text(run);
        text.push_str(&run_text);
        runs.push(RunSpan {
            start,
            end,
            chars: run_text.chars().count(),
            size: half_points(run),
            spaced: run.contains("<w:spacing "),
        });
        from = end;
    }
    let count = halves(&text);
    // A run with explicit spacing may already account for its punctuation.
    // Redistributing that adjustment would squeeze the other runs again.
    if count == 0 || runs.iter().any(|run| run.chars > 0 && run.spaced) {
        return paragraph.to_string();
    }
    let eligible = runs
        .iter()
        .filter(|run| run.chars > 0 && run.size.is_some())
        .collect::<Vec<_>>();
    let chars = eligible.iter().map(|run| run.chars).sum::<usize>();
    // 字の大きさの違う run が混ざる段落は、詰める幅を決めない。
    let Some(size) = eligible.first().and_then(|run| run.size) else {
        return paragraph.to_string();
    };
    if chars == 0 || eligible.iter().any(|run| run.size != Some(size)) {
        return paragraph.to_string();
    }
    // 半角は字の大きさ（半ポイント）の 5 倍の twips。行が長くならないよう切り上げる。
    let spacing = (count * size * 5).div_ceil(chars);
    let mut out = String::with_capacity(paragraph.len() + runs.len() * 32);
    let mut copied = 0;
    for run in runs
        .iter()
        .filter(|run| run.chars > 0 && run.size.is_some())
    {
        out.push_str(&paragraph[copied..run.start]);
        out.push_str(&with_spacing(&paragraph[run.start..run.end], spacing));
        copied = run.end;
    }
    out.push_str(&paragraph[copied..]);
    out
}

/// run の `w:t` の文字列（実体参照は 1 字に戻す）。
fn run_text(run: &str) -> String {
    let mut text = String::new();
    let mut from = 0;
    while let Some(offset) = find_element(&run[from..], "w:t") {
        let start = from + offset;
        let Some(close) = run[start..].find('>') else {
            break;
        };
        if run.as_bytes()[start + close - 1] == b'/' {
            from = start + close + 1;
            continue;
        }
        let body_start = start + close + 1;
        let Some(length) = run[body_start..].find("</w:t>") else {
            break;
        };
        text.push_str(
            &run[body_start..body_start + length]
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&apos;", "'")
                .replace("&amp;", "&"),
        );
        from = body_start + length;
    }
    text
}

/// run の字の大きさ（半ポイント）。
fn half_points(run: &str) -> Option<usize> {
    let start = run.find("<w:sz w:val=\"")? + "<w:sz w:val=\"".len();
    run[start..start + run[start..].find('"')?].parse().ok()
}

/// rPr の要素の順で `w:spacing` より後に来る要素。
const AFTER_SPACING: [&str; 8] = [
    "<w:w ",
    "<w:kern ",
    "<w:position ",
    "<w:sz ",
    "<w:szCs ",
    "<w:highlight ",
    "<w:u ",
    "<w:vertAlign ",
];

/// run の rPr に負の字間を加える。
fn with_spacing(run: &str, spacing: usize) -> String {
    let element = format!("<w:spacing w:val=\"-{spacing}\" />");
    let Some(properties) = run.find("<w:rPr>") else {
        return run.to_string();
    };
    let Some(end) = run[properties..]
        .find("</w:rPr>")
        .map(|end| properties + end)
    else {
        return run.to_string();
    };
    let at = AFTER_SPACING
        .iter()
        .filter_map(|tag| run[properties..end].find(tag).map(|at| properties + at))
        .min()
        .unwrap_or(end);
    format!("{}{element}{}", &run[..at], &run[at..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> String {
        format!(
            "<w:r><w:rPr><w:color w:val=\"000000\" /><w:sz w:val=\"16\" /></w:rPr><w:t xml:space=\"preserve\">{text}</w:t></w:r>"
        )
    }

    /// 官報の組版で測った約物の連なりの長さ（全角の字の数）に合う数を詰める。
    #[test]
    fn mark_runs_are_compressed_as_the_gazette_sets_them() {
        // 「。）」「、「」は 2 字で全角 1 字、「「（」は 1.5 字、「「、」は 2 字、「。）」」は 2 字。
        assert_eq!(halves("という。）の記録"), 2);
        assert_eq!(halves("八〇〇」に、「九"), 2);
        assert_eq!(halves("「（第"), 1);
        assert_eq!(halves("「、」"), 1);
        assert_eq!(halves("等。）」と"), 2);
        // 1 字だけの約物は詰めない。
        assert_eq!(halves("（第七項において「打合せ等」という"), 0);
    }

    /// 詰めた幅を段落の字に均した負の字間にする（約物の無い段落はそのまま）。
    #[test]
    fn the_compressed_width_is_spread_over_the_paragraph() {
        let xml = format!(
            "<w:p><w:pPr><w:rPr /></w:pPr>{}{}</w:p><w:p>{}</w:p>",
            run("打合せ等」という。"),
            run("）の記録が、"),
            run("記録")
        );
        let compressed = compress(&xml);
        // 2 つ詰める（半角 80 twips ずつ）幅 160 twips を 15 字に均して 11 twips ずつ。
        assert_eq!(compressed.matches("<w:spacing w:val=\"-11\" />").count(), 2);
        assert!(
            compressed.contains("<w:color w:val=\"000000\" /><w:spacing w:val=\"-11\" /><w:sz")
        );
        assert!(compressed.ends_with(&format!("<w:p>{}</w:p>", run("記録"))));
    }

    /// 字間を持つ run、字の大きさの違う run の混ざる段落は変えない。
    #[test]
    fn paragraphs_with_their_own_spacing_or_mixed_sizes_stay() {
        let spaced = "<w:p><w:r><w:rPr><w:spacing w:val=\"20\" /><w:sz w:val=\"16\" /></w:rPr><w:t>。）</w:t></w:r></w:p>";
        assert_eq!(compress(spaced), spaced);
        let partly_spaced = format!(
            "<w:p><w:r><w:rPr><w:spacing w:val=\"-30\" /><w:sz w:val=\"16\" /></w:rPr><w:t>。）</w:t></w:r>{}</w:p>",
            run("本文")
        );
        assert_eq!(compress(&partly_spaced), partly_spaced);
        let mixed = format!(
            "<w:p>{}{}</w:p>",
            run("。）"),
            run("の").replace("\"16\"", "\"20\"")
        );
        assert_eq!(compress(&mixed), mixed);
    }
}
