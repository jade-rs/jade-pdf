//! 縦書きの section の本文 XML を、原本の組版と同じ長さに組む（約物の連なりの詰め、
//! 縦中横、行送りの無い段落のベタ組み）。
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
    // 縦中横に組む括弧付きの字は 1 字の字として数える（中の括弧は詰めない）。
    let chars = without_tate_chu_yoko(text).chars().collect::<Vec<_>>();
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

/// 縦中横に組む文字列の始まりと終わりの印（Unicode の非文字。本文 XML に残さない）。
const TATE_CHU_YOKO_OPEN: char = '\u{FDD0}';
const TATE_CHU_YOKO_CLOSE: char = '\u{FDD1}';
/// 縦中横に組む英数字の字数の上限。
const MAX_TATE_CHU_YOKO_CHARS: usize = 4;

/// 縦の行の中に横組みで置かれた文字列を縦中横に組むか（「MHz」「1135」のような短い英数字）。
pub(crate) fn is_tate_chu_yoko(text: &str) -> bool {
    let text = text.trim();
    let count = text.chars().count();
    (2..=MAX_TATE_CHU_YOKO_CHARS).contains(&count)
        && text
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | ',' | ':' | '%' | '/' | '-'))
        && text.chars().any(|ch| ch.is_ascii_alphanumeric())
}

/// 縦中横に組む印を付けた文字列。
pub(crate) fn mark_tate_chu_yoko(text: &str) -> String {
    format!("{TATE_CHU_YOKO_OPEN}{text}{TATE_CHU_YOKO_CLOSE}")
}

/// 縦中横に組む印を外す（縦書きでないページの字、XML に残った印）。
pub(crate) fn unmark(text: &mut String) {
    if text.contains([TATE_CHU_YOKO_OPEN, TATE_CHU_YOKO_CLOSE]) {
        *text = text.replace([TATE_CHU_YOKO_OPEN, TATE_CHU_YOKO_CLOSE], "");
    }
}

/// 縦中横に組む範囲を、1 字の漢字に置き換えた文字列（約物の詰めを数えるため）。
fn without_tate_chu_yoko(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for ch in text.chars() {
        match ch {
            TATE_CHU_YOKO_OPEN => {
                inside = true;
                out.push('字');
            }
            TATE_CHU_YOKO_CLOSE => inside = false,
            _ if inside => {}
            _ => out.push(ch),
        }
    }
    out
}

/// DOCX の部品の XML に残った縦中横の印を外す。
pub(crate) fn strip_markers(part: &mut Vec<u8>) {
    let Ok(text) = std::str::from_utf8(part) else {
        return;
    };
    if text.contains([TATE_CHU_YOKO_OPEN, TATE_CHU_YOKO_CLOSE]) {
        *part = text
            .replace([TATE_CHU_YOKO_OPEN, TATE_CHU_YOKO_CLOSE], "")
            .into_bytes();
    }
}

/// 縦書きで組んだときの長さ（全角の字の数。縦中横は 1 字、ほかの全角の字は 1 字、
/// それ以外の字は半角）。
pub(crate) fn set_ems(text: &str) -> f32 {
    let mut ems = 0.0;
    let mut inside = false;
    for ch in text.chars() {
        match ch {
            TATE_CHU_YOKO_OPEN => {
                inside = true;
                ems += 1.0;
            }
            TATE_CHU_YOKO_CLOSE => inside = false,
            _ if inside => {}
            _ if u32::from(ch) >= 0x2E80 => ems += 1.0,
            _ => ems += 0.5,
        }
    }
    ems
}

/// 段落の run の中の縦中横の印の範囲を、`w:eastAsianLayout` の縦中横の run に分ける。
fn tate_chu_yoko_runs(paragraph: &str, next_tate_id: &mut u32) -> String {
    if !paragraph.contains(TATE_CHU_YOKO_OPEN) {
        return paragraph.to_string();
    }
    let mut out = String::with_capacity(paragraph.len() + 128);
    let mut from = 0;
    while let Some(offset) = find_element(&paragraph[from..], "w:r") {
        let start = from + offset;
        let Some(length) = paragraph[start..].find("</w:r>") else {
            break;
        };
        let end = start + length + "</w:r>".len();
        out.push_str(&paragraph[from..start]);
        out.push_str(&split_tate_chu_yoko(&paragraph[start..end], next_tate_id));
        from = end;
    }
    out.push_str(&paragraph[from..]);
    out
}

/// 縦中横の run の rPr に、英数字が 1 字の枠に収まる字幅（`w:w`）を加える。
///
/// 3 字以上の英数字は 1 字の枠より広く、LibreOffice は行の高さを固定した行で枠の外を
/// 切り落とす（「1086」が「08」に見える）。
fn squeezed(head: &str, text: &str) -> String {
    // 半角の字は 1、全角の字は 2 と数え、2（1 字の枠）に収める。
    let units = text
        .chars()
        .map(|ch| if ch.is_ascii() { 1 } else { 2 })
        .sum::<usize>()
        .max(1);
    if units <= 2 {
        return head.to_string();
    }
    let scale = 200 / units;
    let Some(properties) = head.find("<w:rPr>") else {
        return head.to_string();
    };
    let at = [
        "<w:kern ",
        "<w:position ",
        "<w:sz ",
        "<w:szCs ",
        "<w:eastAsianLayout ",
    ]
    .iter()
    .filter_map(|tag| head[properties..].find(tag).map(|at| properties + at))
    .min()
    .unwrap_or(properties + "<w:rPr>".len());
    format!("{}<w:w w:val=\"{scale}\" />{}", &head[..at], &head[at..])
}

/// 1 つの run を、縦中横の印の前・中・後の run に分ける（中の run に縦中横を付ける）。
fn split_tate_chu_yoko(run: &str, next_tate_id: &mut u32) -> String {
    let (Some(text_start), Some(text_end)) = (run.find("<w:t"), run.rfind("</w:t>")) else {
        return run.to_string();
    };
    let Some(open_end) = run[text_start..].find('>').map(|at| text_start + at + 1) else {
        return run.to_string();
    };
    let body = &run[open_end..text_end];
    if !body.contains(TATE_CHU_YOKO_OPEN) || run[open_end..text_end].contains("<w:") {
        return run.to_string();
    }
    let head = &run[..text_start];
    let tail = &run[text_end + "</w:t>".len()..];
    let tate_head = |id: u32| match head.find("</w:rPr>") {
        Some(at) => format!(
            "{}<w:eastAsianLayout w:id=\"{id}\" w:vert=\"1\" w:vertCompress=\"1\" />{}",
            &head[..at],
            &head[at..]
        ),
        None => format!(
            "{head}<w:rPr><w:eastAsianLayout w:id=\"{id}\" w:vert=\"1\" w:vertCompress=\"1\" /></w:rPr>"
        ),
    };
    let piece =
        |head: &str, text: &str| format!("{head}<w:t xml:space=\"preserve\">{text}</w:t>{tail}");
    let mut out = String::new();
    let mut rest = body;
    while let Some(open) = rest.find(TATE_CHU_YOKO_OPEN) {
        let after = &rest[open + TATE_CHU_YOKO_OPEN.len_utf8()..];
        let Some(close) = after.find(TATE_CHU_YOKO_CLOSE) else {
            break;
        };
        if open > 0 {
            out.push_str(&piece(head, &rest[..open]));
        }
        // 連続する同じ ID の run は一つに組まれるため、文書内の run ごとに番号を割り当てる。
        let id = *next_tate_id;
        *next_tate_id += 1;
        // 縦中横の中の括弧は半角にする（全角の括弧で 1 字の枠に収めると字が細くなりすぎる）。
        let text = after[..close].replace('（', "(").replace('）', ")");
        out.push_str(&piece(&squeezed(&tate_head(id), &text), &text));
        rest = &after[close + TATE_CHU_YOKO_CLOSE.len_utf8()..];
    }
    if !rest.is_empty() {
        out.push_str(&piece(head, rest));
    }
    out
}

/// 行送りの決まっていない段落（表のセルの中で折り返す段落）を、字の大きさの行送り
/// （ベタ組み）にする。
///
/// 官報の縦組みの表はベタ組みで、既定の行送り（ヒラギノでは字の大きさの 1.5 倍ほど）の
/// ままだと、折り返したセルの行の分だけ表の行が広がり、段からあふれる。字の大きさの
/// 違う run やルビのある段落は変えない。
fn solid_lines(paragraph: &str) -> String {
    const UNSET: &str = "<w:spacing w:before=\"0\" w:after=\"0\" />";
    if !paragraph.contains(UNSET) || paragraph.contains("<w:ruby>") {
        return paragraph.to_string();
    }
    let mut sizes = paragraph
        .match_indices("<w:sz w:val=\"")
        .filter_map(|(at, tag)| {
            let value = &paragraph[at + tag.len()..];
            value[..value.find('"')?].parse::<usize>().ok()
        });
    let Some(size) = sizes.next() else {
        return paragraph.to_string();
    };
    if sizes.any(|other| other != size) {
        return paragraph.to_string();
    }
    paragraph.replacen(
        UNSET,
        &format!(
            "<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{}\" w:lineRule=\"exact\" />",
            size * 10
        ),
        1,
    )
}

/// 縦書きの section の本文 XML の各段落に、約物を詰めた分の負の字間を付ける。
/// 縦中横の ID は同じ文書の前の section から引き継いで割り当てる。
pub(crate) fn compress(xml: &str, next_tate_id: &mut u32) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = find_element(rest, "w:p") {
        let Some(length) = rest[start..].find("</w:p>") else {
            break;
        };
        let end = start + length + "</w:p>".len();
        out.push_str(&rest[..start]);
        out.push_str(&solid_lines(&compressed_paragraph(&tate_chu_yoko_runs(
            &rest[start..end],
            next_tate_id,
        ))));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out.replace([TATE_CHU_YOKO_OPEN, TATE_CHU_YOKO_CLOSE], "")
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
    /// 縦中横の run（字間を付けない）。
    tate: bool,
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
            tate: run.contains("<w:eastAsianLayout "),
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
        .filter(|run| run.chars > 0 && run.size.is_some() && !run.tate)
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
        .filter(|run| run.chars > 0 && run.size.is_some() && !run.tate)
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

    /// 新しい文書の最初の section として段落を組む。
    fn compress(xml: &str) -> String {
        super::compress(xml, &mut 1)
    }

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

    /// 縦の行の中の短い英数字だけを縦中横にし、縦中横は 1 字の長さに数える。
    #[test]
    fn short_alphanumerics_become_tate_chu_yoko() {
        assert!(is_tate_chu_yoko("MHz"));
        assert!(is_tate_chu_yoko(" 1135 "));
        assert!(!is_tate_chu_yoko("2"));
        assert!(!is_tate_chu_yoko("12345"));
        assert!(!is_tate_chu_yoko("発行"));
        assert!(!is_tate_chu_yoko("..."));
        let line = format!("六{}を超え", mark_tate_chu_yoko("MHz"));
        assert_eq!(set_ems(&line), 5.0);
    }

    /// 縦中横の印の範囲を縦中横の run に分け、3 字以上は 1 字の枠に収まる字幅にする。印は
    /// 本文に残さない。
    #[test]
    fn marked_runs_are_set_as_tate_chu_yoko() {
        let xml = format!(
            "<w:p>{}</w:p>",
            run(&format!(
                "{}から{}まで",
                mark_tate_chu_yoko("1086"),
                mark_tate_chu_yoko("90")
            ))
        );
        let out = compress(&xml);
        assert!(!out.contains(TATE_CHU_YOKO_OPEN) && !out.contains(TATE_CHU_YOKO_CLOSE));
        assert_eq!(out.matches("w:vert=\"1\"").count(), 2, "{out}");
        assert_eq!(out.matches("<w:w w:val=\"50\" />").count(), 1, "{out}");
        assert!(
            out.contains(">1086</w:t>") && out.contains(">から</w:t>") && out.contains(">90</w:t>")
        );
    }

    /// 行送りの無い段落は字の大きさの行送りにし、行送りのある段落は変えない。
    #[test]
    fn paragraphs_without_line_pitch_are_set_solid() {
        let unset = format!(
            "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" /></w:pPr>{}</w:p>",
            run("自由民主党")
        );
        assert!(compress(&unset).contains("w:line=\"160\" w:lineRule=\"exact\""));
        let set = format!(
            "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"280\" w:lineRule=\"exact\" /></w:pPr>{}</w:p>",
            run("その他告示")
        );
        assert_eq!(compress(&set), set);
    }

    /// 縦中横の括弧付きの字は半角の括弧で 1 字の枠に収め、約物の詰めには数えない。
    #[test]
    fn marked_parenthesized_letters_fit_one_em() {
        let line = format!("次の{}から", mark_tate_chu_yoko("（ア）"));
        assert_eq!(halves(&line), 0);
        assert_eq!(set_ems(&line), 5.0);
        let out = compress(&format!("<w:p>{}</w:p>", run(&line)));
        assert!(out.contains("<w:w w:val=\"50\" />"), "{out}");
        assert!(out.contains(">(ア)</w:t>"), "{out}");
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
