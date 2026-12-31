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

#[path = "mark_spaces.rs"]
mod mark_spaces;

/// 始め括弧。
const OPENING: [char; 9] = ['（', '「', '『', '〔', '［', '【', '〈', '《', '｛'];
/// 終わり括弧と句読点。
const CLOSING: [char; 13] = [
    '）', '」', '』', '〕', '］', '】', '〉', '》', '｝', '、', '。', '，', '．',
];

/// 始め括弧か。
pub(crate) fn is_opening(ch: char) -> bool {
    OPENING.contains(&ch)
}

/// 終わり括弧か句読点か。
pub(crate) fn is_closing(ch: char) -> bool {
    CLOSING.contains(&ch)
}

/// 半角に詰められる約物（始め括弧・終わりの約物）を含むか。
pub(crate) fn has_mark(text: &str) -> bool {
    text.chars().any(|ch| is_opening(ch) || is_closing(ch))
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

/// 縦中横の印の付いた文字列か。
pub(crate) fn has_tate_chu_yoko(text: &str) -> bool {
    text.contains(TATE_CHU_YOKO_OPEN)
}

/// 縦中横に組む英数字の字数の上限。
const MAX_TATE_CHU_YOKO_CHARS: usize = 4;

/// 縦の行の中に横組みで置かれた文字列を縦中横に組むか（「MHz」「1135」のような短い英数字と、
/// 括弧付きのローマ数字の番号）。
pub(crate) fn is_tate_chu_yoko(text: &str) -> bool {
    let text = text.trim();
    if is_parenthesized_roman(text) {
        return true;
    }
    let count = text.chars().count();
    (2..=MAX_TATE_CHU_YOKO_CHARS).contains(&count)
        && text
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | ',' | ':' | '%' | '/' | '-'))
        && text.chars().any(|ch| ch.is_ascii_alphanumeric())
}

/// 括弧付きの小文字のローマ数字の番号（「(xviii)」）か。原本は 1 字の行送りの中に横組みで置き、
/// 行の両側へはみ出させる。縦に並べると 1 つの番号が 5 字分ほどになる（官報 0775）。
fn is_parenthesized_roman(text: &str) -> bool {
    text.strip_prefix(['(', '（'])
        .and_then(|text| text.strip_suffix([')', '）']))
        .is_some_and(is_roman)
}

/// 小文字のローマ数字（39 まで）の字だけの文字列か。
pub(crate) fn is_roman(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && text.chars().all(|ch| matches!(ch, 'i' | 'v' | 'x'))
}

/// 縦中横に組む文字列の始まりか終わりの印か。
pub(crate) fn is_tate_mark(ch: char) -> bool {
    matches!(ch, TATE_CHU_YOKO_OPEN | TATE_CHU_YOKO_CLOSE)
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
    separate_adjacent_groups(&out)
}

/// 続けて置かれた縦中横の run の間に、幅の無い空白（U+200B）の run を置く。
///
/// LibreOffice は `w:eastAsianLayout` の ID が違っても、隣り合う縦中横を 1 字の枠に一つに組み、
/// 枠を外れた字を欠く（官報 0775 の「(40)(xix)」が「10(xi」になる）。幅の無い空白は Word でも
/// 字の位置を変えない。
fn separate_adjacent_groups(paragraph: &str) -> String {
    let mut out = String::with_capacity(paragraph.len() + 128);
    let mut from = 0;
    let mut after_group = false;
    while let Some(offset) = find_element(&paragraph[from..], "w:r") {
        let start = from + offset;
        let Some(length) = paragraph[start..].find("</w:r>") else {
            break;
        };
        let end = start + length + "</w:r>".len();
        let run = &paragraph[start..end];
        let layout = run.find("<w:eastAsianLayout ").and_then(|at| {
            let close = at + run[at..].find("/>")? + "/>".len();
            run[at..close]
                .contains(" w:vert=\"1\"")
                .then_some((at, close))
        });
        if let Some((at, close)) = layout
            && after_group
            && offset == 0
            && let Some(text) = run.find("<w:t")
        {
            out.push_str(&run[..at]);
            out.push_str(&run[close..text]);
            out.push_str("<w:t xml:space=\"preserve\">\u{200B}</w:t></w:r>");
        }
        out.push_str(&paragraph[from..end]);
        after_group = layout.is_some();
        from = end;
    }
    out.push_str(&paragraph[from..]);
    out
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
        out.push_str(&piece(&tate_head(id), &text));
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
        let paragraph = solid_lines(&compressed_paragraph(&tate_chu_yoko_runs(
            &rest[start..end],
            next_tate_id,
        )));
        out.push_str(&crate::tate_chu_yoko_extent::fit_paragraph(
            &allow_hanging_period(paragraph),
        ));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out.replace([TATE_CHU_YOKO_OPEN, TATE_CHU_YOKO_CLOSE], "")
}

/// 原本の 1 行を 1 段落にした縦書きの本文の行を、段の長さに収める。
///
/// 原本は行末の追い込みで、連なりの無い約物（「」を「」の括弧や単独の読点）も半角に詰める。
/// 約物の連なりだけから均した字間では行が段より長くなり、最後の数字が次の行へ折り返して段が
/// あふれる（官報 0005）。約物をすべて半角に詰めれば収まる行は、足りない分を字間に足す。
/// 表の中の段落はセルの幅で組むので扱わない。
pub(super) fn fit_column_widths(body: String, widths: &[i64]) -> String {
    const COLUMN_BREAK: &str = r#"<w:br w:type="column" />"#;
    if body.matches(COLUMN_BREAK).count() + 1 != widths.len() || widths.is_empty() {
        return body;
    }
    let mut out = String::with_capacity(body.len());
    let mut rest = body.as_str();
    let mut width_index = 0;
    loop {
        let paragraph = find_element(rest, "w:p");
        let table = find_element(rest, "w:tbl");
        match (paragraph, table) {
            (_, Some(table)) if paragraph.is_none_or(|paragraph| table < paragraph) => {
                let Some(end) = table_end(&rest[table..]) else {
                    break;
                };
                out.push_str(&rest[..table + end]);
                rest = &rest[table + end..];
            }
            (Some(start), _) => {
                let Some(length) = rest[start..].find("</w:p>") else {
                    break;
                };
                let end = start + length + "</w:p>".len();
                let paragraph = &rest[start..end];
                out.push_str(&rest[..start]);
                if paragraph.contains(COLUMN_BREAK) {
                    width_index += 1;
                    out.push_str(paragraph);
                } else if let Some(fitted) = fit_spaced_line(paragraph, widths[width_index]) {
                    out.push_str(&fitted);
                } else {
                    out.push_str(paragraph);
                }
                rest = &rest[end..];
            }
            _ => break,
        }
    }
    out.push_str(rest);
    out
}

/// 入れ子の表も含めて、先頭の `w:tbl` の終わりの位置を返す。
pub(super) fn table_end(xml: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut at = 0;
    loop {
        let open = find_element(&xml[at..], "w:tbl").map(|offset| at + offset);
        let close = xml[at..].find("</w:tbl>").map(|offset| at + offset)?;
        match open {
            Some(open) if open < close => {
                depth += 1;
                at = open + "<w:tbl".len();
            }
            _ => {
                depth = depth.checked_sub(1)?;
                at = close + "</w:tbl>".len();
                if depth == 0 {
                    return Some(at);
                }
            }
        }
    }
}

/// 一字あたりに詰める字間の上限（字の大きさに対する割合）。
const FIT_MAX_EM: f32 = 0.3;

/// 詰めた行の終わりと段の終わりの間に残す余り（twips）。段にちょうど収まる字間では LibreOffice が
/// 最後の字を次の行へ折り返す（官報 1321 の 7 ページの「…同条第二十項の表」は余り 1 twip、
/// 「…「、法第三」は 3 twips で折り返し、官報 0005 の 49 字の行は 7 twips で収まる）。
const FIT_SLACK_TWIPS: i64 = 5;

/// 一つの段落（原本の 1 行）の字間を、段の長さ `width`（twips）に収まるまで詰める。丸めによる 1 字
/// までの超過か、約物をすべて半角に詰めれば収まる超過でなければ None。
fn fit_spaced_line(paragraph: &str, width: i64) -> Option<String> {
    if [
        "w:tab",
        "w:br",
        "w:ruby",
        "w:drawing",
        "w:pict",
        "w:fldChar",
        "w:eastAsianLayout",
        "w:vertAlign",
        "w:fitText",
        "w:w",
    ]
    .iter()
    .any(|tag| find_element(paragraph, tag).is_some())
    {
        return None;
    }
    let (properties, mut runs) = paragraph.split_once("</w:pPr>")?;
    let indent_start = find_element(properties, "w:ind")?;
    let indent = &properties[indent_start..];
    let indent = &indent[..indent.find('>')?];
    let value = |tag: &str, attr: &str| {
        let tail = tag.split_once(attr)?.1;
        tail.split_once('"')?.0.parse::<i64>().ok()
    };
    let available = width
        - value(indent, r#" w:left=""#).unwrap_or_default()
        - value(indent, r#" w:right=""#).unwrap_or_default();
    if available <= 0 {
        return None;
    }
    let mut measured = 0;
    let mut count = 0;
    let mut marks = 0;
    let mut font_em = None;
    // run の範囲と、今の字間（無ければ 0）。
    let mut adjustments = Vec::new();
    while let Some(start) = find_element(runs, "w:r") {
        let end = start + runs[start..].find("</w:r>")? + "</w:r>".len();
        let run = &runs[start..end];
        let text = run_text(run);
        if !text.is_empty() {
            if !text
                .chars()
                .all(|ch| matches!(ch, '\u{3000}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}'))
            {
                return None;
            }
            let em = i64::try_from(half_points(run)?).ok()? * 10;
            if em <= 0 || font_em.is_some_and(|current| current != em) {
                return None;
            }
            font_em = Some(em);
            let previous = match find_element(run, "w:spacing") {
                Some(spacing) => {
                    let tag = &run[spacing..spacing + run[spacing..].find('>')?];
                    let value_start = tag.find(r#" w:val=""#)? + r#" w:val=""#.len();
                    let end_value = value_start + tag[value_start..].find('"')?;
                    tag[value_start..end_value].parse::<i64>().ok()?
                }
                None => 0,
            };
            if previous > 0 || previous <= -em {
                return None;
            }
            let chars = text.chars().count() as i64;
            count += chars;
            marks += text
                .chars()
                .filter(|ch| is_opening(*ch) || is_closing(*ch) || *ch == '・')
                .count() as i64;
            measured += chars * (em + previous);
            let offset = paragraph.len() - runs.len();
            adjustments.push((offset + start..offset + end, previous));
        }
        runs = &runs[end..];
    }
    let em = font_em?;
    let excess = measured - available;
    // 字間の丸めによる 1 字までの超過か、約物をすべて半角に詰めれば収まる超過だけを詰める。
    let squeezable = marks * em / 2 + em / 2;
    if excess <= 0 || (excess > em && count * em - available > squeezable) {
        return None;
    }
    let per_char = (excess + FIT_SLACK_TWIPS + count - 1) / count;
    let mut fitted = paragraph.to_owned();
    for (range, previous) in adjustments.into_iter().rev() {
        let spacing = per_char - previous;
        if spacing as f32 > FIT_MAX_EM * em as f32 {
            return None;
        }
        let run = &paragraph[range.clone()];
        let bare = match find_element(run, "w:spacing") {
            Some(start) => {
                let end = start + run[start..].find('>')? + 1;
                format!("{}{}", &run[..start], &run[end..])
            }
            None => run.to_owned(),
        };
        fitted.replace_range(range, &with_spacing(&bare, usize::try_from(spacing).ok()?));
    }
    Some(fitted)
}

/// 原本の下端にそろえた縦書き段落では、末尾の句点のぶら下げを明示する。
fn allow_hanging_period(mut paragraph: String) -> String {
    let Some((properties, runs)) = paragraph.split_once("</w:pPr>") else {
        return paragraph;
    };
    if let Some(start) = properties.find("<w:pPr>")
        && properties.contains("<w:spacing ")
        && properties.contains("<w:jc w:val=\"right\"")
        && properties.contains("<w:ind ")
        && !properties.contains("<w:overflowPunct")
        && runs
            .rsplit_once("</w:t>")
            .is_some_and(|(text, _)| text.trim_end().ends_with('。'))
    {
        paragraph.insert_str(start + "<w:pPr>".len(), "<w:overflowPunct w:val=\"true\"/>");
    }
    paragraph
}

/// 横書きの section の本文の段落の、約物の連なりを詰める（[`compress`] の字間と同じ）。縦書きの
/// section は [`compress`] が詰める。
pub(crate) fn compress_horizontal_sections(document: &mut Vec<u8>) {
    let Ok(text) = std::str::from_utf8(document) else {
        return;
    };
    let vertical = "w:textDirection w:val=\"tbRl\"";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<w:sectPr") {
        let Some(length) = rest[start..].find("</w:sectPr>") else {
            break;
        };
        let end = start + length + "</w:sectPr>".len();
        let section = &rest[start..end];
        if section.contains(vertical) {
            out.push_str(&rest[..start]);
        } else {
            out.push_str(&compressed_paragraphs(&rest[..start]));
        }
        out.push_str(section);
        rest = &rest[end..];
    }
    out.push_str(rest);
    *document = out.into_bytes();
}

/// 段落ごとに約物の連なりを詰める。図形の中の段落を持つ段落はそのまま。
fn compressed_paragraphs(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = find_element(rest, "w:p") {
        let Some(length) = rest[start..].find("</w:p>") else {
            break;
        };
        let end = start + length + "</w:p>".len();
        out.push_str(&rest[..start]);
        let paragraph = &rest[start..end];
        if paragraph.contains("<w:txbxContent") || paragraph.contains("<w:drawing") {
            out.push_str(paragraph);
        } else {
            out.push_str(&compressed_paragraph(paragraph));
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// 横書きの文字片の (行の中央の高さ, 左端, 字の大きさ, 字)。
type Piece = (f32, f32, f32, Vec<char>);

/// 原本が横書きの字の連なりの約物を半角に詰めて組んでいるか（官報など）。
///
/// 約物の連なりを含む全角の字だけの文字片の幅と、約物で終わる文字片から約物で始まる次の
/// 文字片までの送りを、全角で組んだ長さと詰めた長さのどちらに近いかで数え、詰めた長さに
/// 近いものが多ければ詰めて組んでいるとみなす。
pub(crate) fn source_compresses(parsed: &jade_pdf2docx_parser::ParsedDocument) -> bool {
    // 字の座標は表示の向き（回したページも横書きの行が x の向きに並ぶ）。
    let horizontal_pages = parsed
        .pages
        .iter()
        .filter(|page| !crate::vertical_pages::is_vertical(page))
        .map(|page| page.page_number)
        .collect::<std::collections::BTreeSet<_>>();
    let (mut compressed, mut full) = (0usize, 0usize);
    let mut vote = |length: f32, set_full: f32, set_compressed: f32| {
        if (length - set_compressed).abs() < (length - set_full).abs() {
            compressed += 1;
        } else {
            full += 1;
        }
    };
    let mut pieces = std::collections::BTreeMap::<usize, Vec<Piece>>::new();
    for text in &parsed.text_elements {
        let body = text.text.trim();
        let size = text.font_size;
        // 全角の字だけの文字片（欧文の字の幅は字の大きさから決まらない）。
        if !horizontal_pages.contains(&text.page)
            || body.is_empty()
            || size <= 0.0
            || !body.chars().all(|ch| ch as u32 >= 0x2E80)
        {
            continue;
        }
        let b = text.bounds;
        let (left, right) = (b.x0.min(b.x1), b.x0.max(b.x1));
        let chars = body.chars().collect::<Vec<_>>();
        let count = halves(body) as f32;
        if count > 0.0 {
            let n = chars.len() as f32;
            vote(right - left, n * size, (n - 0.5 * count) * size);
        }
        pieces
            .entry(text.page)
            .or_default()
            .push(((b.y0 + b.y1) / 2.0, left, size, chars));
    }
    for mut page in pieces.into_values() {
        // 行（中央の高さが字の大きさの 3 割以内に並ぶ文字片）ごとに、左から順に並べる。
        page.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut lines: Vec<Vec<Piece>> = Vec::new();
        for piece in page {
            match lines.last_mut() {
                Some(line) if (piece.0 - line[0].0).abs() <= 0.3 * piece.2 => line.push(piece),
                _ => lines.push(vec![piece]),
            }
        }
        for line in &mut lines {
            line.sort_by(|a, b| a.1.total_cmp(&b.1));
        }
        for pair in lines.iter().flat_map(|line| line.windows(2)) {
            let (a, b) = (&pair[0], &pair[1]);
            let size = a.2;
            let (Some(&last), Some(&first)) = (a.3.last(), b.3.first()) else {
                continue;
            };
            if (a.0 - b.0).abs() > 0.3 * size
                || !(is_opening(last) || is_closing(last))
                || !(is_opening(first) || is_closing(first))
                || !(is_closing(last) || is_opening(first))
            {
                continue;
            }
            let body = a.3.iter().collect::<String>();
            let n = a.3.len() as f32;
            let inner = halves(&body) as f32;
            let set_full = (n - 0.5 * inner) * size;
            let set_compressed = set_full - 0.5 * size;
            let advance = b.1 - a.1;
            if advance > set_compressed - 0.5 * size && advance < set_full + 0.5 * size {
                vote(advance, set_full, set_compressed);
            }
        }
    }
    compressed > full
}

/// `<tag>` か `<tag ...>` の開始位置（`<w:pPr>` など名前の続く要素は除く）。
pub(crate) fn find_element(xml: &str, tag: &str) -> Option<usize> {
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
    let trimmed = mark_spaces::without_spaces_at_marks(paragraph);
    let paragraph = trimmed.as_deref().unwrap_or(paragraph);
    let mut runs = Vec::new();
    let mut text = String::new();
    let mut from = 0;
    while let Some(offset) = find_element(&paragraph[from..], "w:r") {
        let start = from + offset;
        let Some(length) = paragraph[start..].find("</w:r>") else {
            break;
        };
        let mut end = start + length + "</w:r>".len();
        // ルビの run は rt と rubyBase の中に run を持つ。ルビの run 全体を 1 つにまとめ、字間を
        // 付けず、字数にも数えない（ルビの小さな字で字の大きさが混ざって見えないように）。
        if paragraph[start..end].contains("<w:ruby>") {
            let Some(close) = paragraph[start..].find("</w:ruby>") else {
                break;
            };
            let after = start + close + "</w:ruby>".len();
            let Some(length) = paragraph[after..].find("</w:r>") else {
                break;
            };
            end = after + length + "</w:r>".len();
            // ルビの前後の約物は親文字を挟んでいるので、連なりをここで切る。
            text.push('字');
            from = end;
            continue;
        }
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
    let spacing = half_width_spacing(count, size, chars);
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

/// 半角の約物による詰め量を一字あたりの twips に均し、行が長くならないよう切り上げる。
pub(super) fn half_width_spacing(halves: usize, size_half_points: usize, chars: usize) -> usize {
    (halves * size_half_points * 5).div_ceil(chars)
}

/// run の `w:t` の文字列（実体参照は 1 字に戻す）。
pub(crate) fn run_text(run: &str) -> String {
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
pub(crate) fn half_points(run: &str) -> Option<usize> {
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

    /// 段の長さ 6720 twips（42 字）に、字間の付いた 1 行の段落を組む。
    fn body_line(text: &str, spacing: Option<i64>) -> String {
        let spacing = spacing
            .map(|value| format!(r#"<w:spacing w:val="{value}" />"#))
            .unwrap_or_default();
        format!(
            r#"<w:p><w:pPr><w:ind w:left="0" w:right="0" /></w:pPr><w:r><w:rPr>{spacing}<w:sz w:val="16" /></w:rPr><w:t>{text}</w:t></w:r></w:p>"#
        )
    }

    /// 官報 0005：括弧と読点を 16 個含む 49 字の行は、約物をすべて半角に詰めれば 42 字の段に
    /// 収まる。約物の連なりから均した字間（-10）に、足りない分を足す。
    #[test]
    fn a_line_that_fits_with_every_mark_squeezed_is_fitted_to_the_column() {
        let text = "示を含む。）・主務省令」を「内閣府令（告示を含む。）・防災庁令（告示を含む。）・主務省令」に、「内";
        let fitted = fit_column_widths(body_line(text, Some(-10)), &[6720]);
        assert!(fitted.contains(r#"<w:spacing w:val="-23" />"#), "{fitted}");
        // 字間の無い行にも字間を足す。
        let fitted = fit_column_widths(body_line(text, None), &[6720]);
        assert!(
            fitted.contains(r#"<w:spacing w:val="-23" /><w:sz "#),
            "{fitted}"
        );
    }

    /// 官報 1321 の 7 ページの「十八条の二…同条第二十項の表」（46 字、段 7400 twips、字下げ 85 twips）。
    /// 段にちょうど収まる字間（-1、余り 1 twip）では LibreOffice が最後の「表」を次の行へ折り返すので、
    /// [`FIT_SLACK_TWIPS`] の余りを残して詰める。
    #[test]
    fn a_fitted_line_leaves_slack_at_the_column_end() {
        let text = "十八条の二第一項に規定する特定暗号資産に係る譲渡所得等の金額及び法」に改め、同条第二十項の表";
        let body = body_line(text, None).replace(r#"w:left="0""#, r#"w:left="85""#);
        let fitted = fit_column_widths(body, &[7400]);
        assert!(fitted.contains(r#"<w:spacing w:val="-2" />"#), "{fitted}");
    }

    /// 約物を詰めても段に収まらない行（2 行に組む段落）と、段に収まる行は変えない。
    #[test]
    fn lines_that_cannot_fit_by_squeezing_marks_stay() {
        let long = "字".repeat(48);
        let body = body_line(&long, Some(-10));
        assert_eq!(fit_column_widths(body.clone(), &[6720]), body);
        let short = body_line("、短い行、", None);
        assert_eq!(fit_column_widths(short.clone(), &[6720]), short);
    }

    /// 表の中の段落はセルの幅で組むので変えず、表の後ろの本文の行は詰める。
    #[test]
    fn table_paragraphs_are_skipped_and_body_lines_after_them_are_fitted() {
        let text = "示を含む。）・主務省令」を「内閣府令（告示を含む。）・防災庁令（告示を含む。）・主務省令」に、「内";
        let cell = body_line(text, Some(-10));
        let table = format!(
            "<w:tbl><w:tr><w:tc><w:tbl><w:tr><w:tc>{cell}</w:tc></w:tr></w:tbl>{cell}</w:tc></w:tr></w:tbl>"
        );
        let fitted = fit_column_widths(format!("{table}{cell}"), &[6720]);
        assert!(fitted.starts_with(&table), "{fitted}");
        assert!(fitted[table.len()..].contains(r#"w:val="-23""#), "{fitted}");
    }

    /// 下寄せの縦書き段落は、末尾の句点を版面ぎりぎりでも落とさない。
    #[test]
    fn right_aligned_vertical_period_can_hang_at_the_line_edge() {
        let xml = r#"<w:p><w:pPr><w:rPr/><w:jc w:val="right"/><w:ind w:right="920"/><w:spacing w:line="160" w:lineRule="exact"/></w:pPr><w:r><w:t>公示する。</w:t></w:r></w:p>"#;
        let mut result = compress(xml).into_bytes();
        crate::word_property_order::rewrite(&mut result).unwrap();
        let result = String::from_utf8(result).unwrap();
        assert!(result.contains(r#"<w:pPr><w:overflowPunct w:val="true"/><w:spacing "#));
        assert!(result.contains("公示する。"));
        assert_eq!(
            compress(&xml.replace("公示する。", "公示する")),
            xml.replace("公示する。", "公示する")
        );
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

    /// 隣り合う縦中横（官報 0775 の「(40)(xix)」）は、LibreOffice が 1 字の枠に一つに組んで字を欠く
    /// ので、間に幅の無い空白を置く。間に字のある縦中横の間には置かない。
    #[test]
    fn adjacent_tate_chu_yoko_groups_are_kept_apart() {
        let run = |text: &str| format!("<w:p><w:r><w:t>{text}</w:t></w:r></w:p>");
        let (number, roman) = (mark_tate_chu_yoko("(40)"), mark_tate_chu_yoko("(xix)"));
        let texts = |paragraph: String| {
            let mut id = 1;
            let xml = tate_chu_yoko_runs(&paragraph, &mut id);
            xml.match_indices("<w:r>")
                .map(|(at, _)| {
                    let run = &xml[at..at + xml[at..].find("</w:r>").unwrap()];
                    (run_text(run), run.contains("w:vert"))
                })
                .collect::<Vec<_>>()
        };
        let pieces = |expected: &[(&str, bool)]| {
            expected
                .iter()
                .map(|(text, tate)| (text.to_string(), *tate))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            texts(run(&format!("号{number}{roman}中"))),
            pieces(&[
                ("号", false),
                ("(40)", true),
                ("\u{200B}", false),
                ("(xix)", true),
                ("中", false),
            ])
        );
        assert_eq!(
            texts(run(&format!("{number}の{roman}"))),
            pieces(&[("(40)", true), ("の", false), ("(xix)", true)])
        );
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
        // 括弧付きのローマ数字の番号は、字数によらず 1 字の枠に組む（官報 0775 の「(xviii)」）。
        assert!(is_tate_chu_yoko("(xviii)"));
        assert!(is_tate_chu_yoko("（xi）"));
        assert!(!is_tate_chu_yoko("(xviii"));
        assert!(!is_tate_chu_yoko("(sin)"));
        assert!(!is_tate_chu_yoko("()"));
        let line = format!("六{}を超え", mark_tate_chu_yoko("MHz"));
        assert_eq!(set_ems(&line), 5.0);
    }

    /// 縦中横の印の範囲を縦中横の run に分け、1 字の長さに組む字の大きさにし（行頭の「1086」は
    /// 6pt、和文に続く「90」は 5pt）、4 字の数字は 1 字の枠に収まる字幅にする。印は本文に残さない。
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
        assert!(
            out.contains("<w:w w:val=\"66\" /><w:sz w:val=\"12\" />"),
            "{out}"
        );
        assert_eq!(out.matches("<w:sz w:val=\"10\" />").count(), 1, "{out}");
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
        assert!(
            out.contains("<w:w w:val=\"66\" /><w:sz w:val=\"12\" />"),
            "{out}"
        );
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

    fn element(text: &str, x0: f32, x1: f32) -> jade_pdf2docx_parser::ParsedTextElement {
        jade_pdf2docx_parser::ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: jade_pdf2docx_parser::ParsedBounds {
                x0,
                y0: 83.6,
                x1,
                y1: 92.0,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: text.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    fn document(
        text_elements: Vec<jade_pdf2docx_parser::ParsedTextElement>,
    ) -> jade_pdf2docx_parser::ParsedDocument {
        jade_pdf2docx_parser::ParsedDocument {
            quality: Default::default(),
            path: "horizontal.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![jade_pdf2docx_parser::ParsedPage {
                page_number: 0,
                width: 842.0,
                height: 595.0,
                rotation: 0,
            }],
            graphics: Vec::new(),
            fills: Vec::new(),
            text_elements,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        }
    }

    /// 約物で終わる文字片から約物で始まる次の文字片までの送りが半角分短ければ、詰めて組んだ
    /// 原本。全角の送りなら詰めていない（官報 0416 の「という．」と「）」）。
    #[test]
    fn half_width_advances_between_marks_mean_the_source_compresses() {
        let compressed = document(vec![
            element("Ｏ細胞」という．", 83.25, 147.25),
            element("）", 143.25, 151.25),
        ]);
        assert!(source_compresses(&compressed));
        let full = document(vec![
            element("Ｏ細胞」という．", 83.25, 147.25),
            element("）", 147.25, 155.25),
        ]);
        assert!(!source_compresses(&full));
    }

    /// 横書きの section の段落の約物の連なりを詰め、縦書きの section の段落はそのまま
    /// （縦書きは [`compress`] が詰める）。ルビの run は詰める字に数えない。
    #[test]
    fn horizontal_sections_get_their_punctuation_compressed() {
        let ruby = "<w:r><w:ruby><w:rubyPr /><w:rt><w:r><w:rPr><w:sz w:val=\"8\" /></w:rPr><w:t>ほうしん</w:t></w:r></w:rt><w:rubyBase><w:r><w:rPr><w:sz w:val=\"16\" /></w:rPr><w:t>疱疹</w:t></w:r></w:rubyBase></w:ruby></w:r>";
        let separated = format!("<w:p>{}{}{}</w:p>", run("という．"), ruby, run("）により"));
        assert_eq!(compressed_paragraph(&separated), separated);
        let paragraph = format!("<w:p>{}{}{}</w:p>", ruby, run("という．"), run("）により"));
        let horizontal = "<w:sectPr><w:pgSz w:w=\"16840\" w:h=\"11900\" /></w:sectPr>";
        let vertical = "<w:sectPr><w:textDirection w:val=\"tbRl\" /></w:sectPr>";
        let mut document = format!("{paragraph}{horizontal}{paragraph}{vertical}").into_bytes();
        compress_horizontal_sections(&mut document);
        let document = String::from_utf8(document).unwrap();
        let (first, second) = document.split_once(horizontal).unwrap();
        assert_eq!(first.matches("<w:spacing w:val=\"-").count(), 2, "{first}");
        assert!(!first.contains("<w:sz w:val=\"8\" /><w:spacing"), "{first}");
        assert!(!second.contains("<w:spacing"), "{second}");
    }

    /// 原本が重ねて組んだ「。）（」の間に文字抽出が生成した半角空白（官報 0516）は除いて、
    /// 約物の連なりとして詰める。
    #[test]
    fn generated_spaces_inside_punctuation_runs_do_not_block_compression() {
        let paragraph = format!(
            "<w:p>{}{}{}</w:p>",
            run("野菜作農業"),
            run("（きのこ類の栽培を含む。 "),
            run("） （製造加工設")
        );
        let compressed = compressed_paragraph(&paragraph);
        assert!(!compressed.contains("。 "), "{compressed}");
        assert!(!compressed.contains("） （"), "{compressed}");
        assert_eq!(
            compressed.matches("<w:spacing w:val=\"-").count(),
            3,
            "{compressed}"
        );
    }
}
