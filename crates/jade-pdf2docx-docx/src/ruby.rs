//! ルビ（ふりがな）を見つけ、DOCX のルビ（`w:ruby`）として出す。
//!
//! PDF のルビは、親文字の上に小さな仮名を置いただけの別の文字片になる。そのままでは親文字の
//! 行の上に仮名だけの行ができ、本文の読み順が乱れる。lawrenceanum の kanpo-parser と同じく、
//! 親文字の上に接して置かれた小さな仮名を親文字のルビとみなす。
//!
//! 親文字とルビは Unicode の行間注記の記号（U+FFF9 親文字の開始・U+FFFA ルビの開始・
//! U+FFFB 終わり）で本文に埋め込み、DOCX の梱包時に [`apply_to_document_xml`] で
//! `w:ruby` に書き換える。

use super::*;
use std::collections::HashMap;

/// 親文字の開始。
pub(crate) const ANCHOR: char = '\u{FFF9}';
/// ルビの開始。
pub(crate) const SEPARATOR: char = '\u{FFFA}';
/// 注記の終わり。
pub(crate) const TERMINATOR: char = '\u{FFFB}';

/// 親文字に対するルビの大きさの上限の比。
const MAX_SIZE_RATIO: f32 = 0.7;
/// 親文字に対するルビの大きさの下限の比。ルビは親文字の半分か三分の一で組むので、
/// 大きな透かしの字の上にある本文はこれより小さい。
const MIN_SIZE_RATIO: f32 = 0.2;
/// 親文字のサイズ指定が無い旧注記に使う半ポイントの既定値（10.5pt）。
const DEFAULT_BASE_HALF_POINTS: usize = 21;

/// ルビの字（仮名・長音記号）だけの文字列か。
fn is_ruby_text(text: &str) -> bool {
    let body = text.trim();
    !body.is_empty()
        && body
            .chars()
            .all(|ch| ('\u{3041}'..='\u{30FF}').contains(&ch) && ch != '・')
}

/// 漢字を含むか。
fn has_kanji(text: &str) -> bool {
    text.chars().any(|ch| {
        ('\u{4E00}'..='\u{9FFF}').contains(&ch)
            || ('\u{3400}'..='\u{4DBF}').contains(&ch)
            || ch == '々'
    })
}

/// 文字片の大きさ（font size が無ければ矩形の高さ）。
fn size_of(text: &ParsedTextElement) -> f32 {
    let bounds = normalized_bounds(text.bounds);
    if text.font_size > 0.0 {
        text.font_size
    } else {
        bounds.y1 - bounds.y0
    }
}

/// 親文字の字の範囲に振ったルビ（最初の字, 最後の字, ルビ, ルビの左端, ルビの右端, ルビの大きさ）。
type RubySpan = (usize, usize, String, f32, f32, f32);

/// ルビの候補の文字片か（仮名だけで、すぐ下に大きな漢字の文字片がある）。
fn is_ruby_over(ruby: &ParsedTextElement, base: &ParsedTextElement) -> bool {
    let (ruby_bounds, bounds) = (
        normalized_bounds(ruby.bounds),
        normalized_bounds(base.bounds),
    );
    let base_size = size_of(base);
    ruby.page == base.page
        && (MIN_SIZE_RATIO * base_size..=MAX_SIZE_RATIO * base_size).contains(&size_of(ruby))
        && has_kanji(&base.text)
        && ruby_bounds.y0 >= bounds.y1 - 0.3 * base_size
        && ruby_bounds.y0 <= bounds.y1 + 0.5 * base_size
        && ruby_bounds.x1 >= bounds.x0 - 0.5 * base_size
        && ruby_bounds.x0 <= bounds.x1 + 0.5 * base_size
}

/// 文字片の各字の中心の x 座標（字の幅を等しいとみなす）。
fn char_centers(text: &ParsedTextElement) -> Vec<(char, f32)> {
    let bounds = normalized_bounds(text.bounds);
    // 字の枠は前後の空白（全角の空白を含む）の分も含むので、空白も数えて字送りを求める
    // （官報 0632 の「中道改革連　　」）。官報は括弧・読点を半角に詰めて組むので、それらと
    // 半角の字は半分の字送りとする（官報 1188 の「「高額療養費按分率」を」）。
    let all = text.text.chars().collect::<Vec<_>>();
    let weight = |ch: char| {
        if ch.is_ascii()
            || matches!(
                ch,
                '「' | '」' | '（' | '）' | '、' | '。' | '『' | '』' | '・'
            )
        {
            0.5
        } else {
            1.0
        }
    };
    let total = all.iter().map(|&ch| weight(ch)).sum::<f32>().max(0.5);
    let unit = (bounds.x1 - bounds.x0) / total;
    let lead = all.iter().take_while(|ch| ch.is_whitespace()).count();
    let trail = all[lead..]
        .iter()
        .rev()
        .take_while(|ch| ch.is_whitespace())
        .count();
    let mut x = bounds.x0 + all[..lead].iter().map(|&ch| weight(ch)).sum::<f32>() * unit;
    let mut centers = Vec::new();
    for &ch in &all[lead..all.len() - trail] {
        let advance = weight(ch) * unit;
        centers.push((ch, x + advance / 2.0));
        x += advance;
    }
    centers
}

/// ページ `page` の文字片のうち、ほかの文字片の上に振ったルビの番号。
pub(crate) fn ruby_indices(parsed: &ParsedDocument, page: usize) -> BTreeSet<usize> {
    (0..parsed.text_elements.len())
        .filter(|&index| {
            let ruby = &parsed.text_elements[index];
            ruby.page == page
                && is_ruby_text(&ruby.text)
                && parsed
                    .text_elements
                    .iter()
                    .any(|base| is_ruby_over(ruby, base))
        })
        .collect()
}

/// 親文字の上のルビを見つけ、親文字の文字片にルビを埋め込む。
///
/// ルビの字ごとに、真下の親文字の字を求める（ルビは親文字の上に字間を空けて振り分けて
/// 組むことがあるので、ルビの文字片の区切りには頼らない）。続く親文字に振られたルビの字を
/// 1 つのルビにする。
pub(super) fn attach(parsed: &mut ParsedDocument) {
    let is_ruby = |text: &ParsedTextElement| is_ruby_text(&text.text);
    let ruby_indices = (0..parsed.text_elements.len())
        .filter(|&index| is_ruby(&parsed.text_elements[index]))
        .filter(|&index| {
            parsed
                .text_elements
                .iter()
                .any(|base| is_ruby_over(&parsed.text_elements[index], base))
        })
        .collect::<BTreeSet<_>>();
    if ruby_indices.is_empty() {
        return;
    }
    // ルビの下の親文字の文字片で、同じ行に字間を空けずに続くものを 1 つにまとめる。
    let mut targets = (0..parsed.text_elements.len())
        .filter(|&index| {
            !ruby_indices.contains(&index)
                && ruby_indices.iter().any(|&ruby| {
                    is_ruby_over(&parsed.text_elements[ruby], &parsed.text_elements[index])
                })
        })
        .collect::<Vec<_>>();
    targets.sort_by(|&a, &b| {
        let (a, b) = (&parsed.text_elements[a], &parsed.text_elements[b]);
        a.page.cmp(&b.page).then(
            normalized_bounds(a.bounds)
                .x0
                .total_cmp(&normalized_bounds(b.bounds).x0),
        )
    });
    let mut remove = BTreeSet::new();
    let mut merged_targets: Vec<usize> = Vec::new();
    // まとめる前の文字片ごとの字の位置（まとめた範囲に字を等分すると、文字片の間の空きで位置が
    // ずれ、読みが隣の字に付く。官報 0632 の「二十」と「中道改革連合」）。
    let mut centers = HashMap::<usize, Vec<(char, f32)>>::new();
    for index in targets {
        let next = &parsed.text_elements[index];
        let b = normalized_bounds(next.bounds);
        // 同じ行で、字間を空けずに左に続く親文字の文字片を探す。
        let previous = merged_targets.iter().copied().find(|&last| {
            let previous = &parsed.text_elements[last];
            let a = normalized_bounds(previous.bounds);
            let size = size_of(previous);
            previous.page == next.page
                && (a.y0 - b.y0).abs() <= 0.2 * size
                && b.x0 >= a.x0
                && b.x0 - a.x1 <= 0.8 * size
        });
        if let Some(last) = previous {
            let next_centers = char_centers(next);
            centers
                .entry(last)
                .or_insert_with(|| char_centers(&parsed.text_elements[last]))
                .extend(next_centers);
            let text = next.text.trim().to_string();
            let a = normalized_bounds(parsed.text_elements[last].bounds);
            let element = &mut parsed.text_elements[last];
            element.text = format!("{}{text}", element.text.trim_end());
            element.bounds = ParsedBounds {
                x0: a.x0,
                y0: a.y0.min(b.y0),
                x1: b.x1.max(a.x1),
                y1: a.y1.max(b.y1),
            };
            remove.insert(index);
            continue;
        }
        merged_targets.push(index);
    }
    // 続くルビの文字片（同じ大きさ・同じ高さ）を 1 つのルビにまとめる。
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut ordered = ruby_indices.iter().copied().collect::<Vec<_>>();
    ordered.sort_by(|&a, &b| {
        let (a, b) = (&parsed.text_elements[a], &parsed.text_elements[b]);
        a.page
            .cmp(&b.page)
            .then(
                normalized_bounds(b.bounds)
                    .y0
                    .total_cmp(&normalized_bounds(a.bounds).y0),
            )
            .then(
                normalized_bounds(a.bounds)
                    .x0
                    .total_cmp(&normalized_bounds(b.bounds).x0),
            )
    });
    for index in ordered {
        let joins = groups.last().is_some_and(|group| {
            let (previous, next) = (
                &parsed.text_elements[group[group.len() - 1]],
                &parsed.text_elements[index],
            );
            let (a, b) = (
                normalized_bounds(previous.bounds),
                normalized_bounds(next.bounds),
            );
            let size = size_of(next);
            previous.page == next.page
                && (size_of(previous) - size).abs() <= 0.5
                && (a.y0 - b.y0).abs() <= 0.5
                && b.x0 >= a.x0
                && b.x0 - a.x1 <= 1.5 * size
        });
        if joins {
            groups.last_mut().expect("group").push(index);
        } else {
            groups.push(vec![index]);
        }
    }
    // ルビのまとまりごとに、真下の親文字の字の範囲を求める。
    // 親文字の文字片 → (最初の字, 最後の字, ルビ, ルビの左端, ルビの右端, ルビの大きさ)
    let mut assignments: BTreeMap<usize, Vec<RubySpan>> = BTreeMap::new();
    for group in groups {
        let mut base_of_group = None;
        let mut positions = Vec::new();
        for &ruby in &group {
            let ruby_element = &parsed.text_elements[ruby];
            for (_, center) in char_centers(ruby_element) {
                let parent = merged_targets.iter().copied().find_map(|base| {
                    let element = &parsed.text_elements[base];
                    if !is_ruby_over(ruby_element, element) {
                        return None;
                    }
                    let centers = centers
                        .get(&base)
                        .cloned()
                        .unwrap_or_else(|| char_centers(element));
                    let advance = centers
                        .get(1)
                        .map_or(size_of(element), |next| next.1 - centers[0].1);
                    centers
                        .iter()
                        .enumerate()
                        .min_by(|a, b| (a.1.1 - center).abs().total_cmp(&(b.1.1 - center).abs()))
                        .filter(|(_, (_, x))| (x - center).abs() <= advance.abs().max(1.0))
                        .map(|(position, _)| (base, position))
                });
                match parent {
                    Some((base, position)) if base_of_group.is_none_or(|other| other == base) => {
                        base_of_group = Some(base);
                        positions.push(position);
                    }
                    _ => {
                        positions.clear();
                        break;
                    }
                }
            }
            if positions.is_empty() {
                break;
            }
        }
        let Some(base) = base_of_group else {
            continue;
        };
        if positions.is_empty() {
            continue;
        }
        let size = size_of(&parsed.text_elements[group[0]]);
        let kana = group
            .iter()
            .flat_map(|&index| char_centers(&parsed.text_elements[index]))
            .zip(positions.iter().copied())
            .collect::<Vec<_>>();
        // 読みの字が離れた親文字に付くところで分ける（同じ語が二度出る行で、二つの読みが一つに
        // まとまり、間の字まで親文字にしない。官報 1188 の「按分」）。
        let mut clusters: Vec<Vec<((char, f32), usize)>> = Vec::new();
        for item in kana {
            match clusters.last_mut() {
                Some(cluster)
                    if cluster
                        .last()
                        .is_some_and(|(_, previous)| item.1.abs_diff(*previous) <= 1) =>
                {
                    cluster.push(item);
                }
                _ => clusters.push(vec![item]),
            }
        }
        for cluster in clusters {
            let (Some(first), Some(last)) = (
                cluster.iter().map(|(_, position)| *position).min(),
                cluster.iter().map(|(_, position)| *position).max(),
            ) else {
                continue;
            };
            let reading = cluster.iter().map(|((ch, _), _)| *ch).collect::<String>();
            let left = cluster[0].0.1 - size / 2.0;
            let right = cluster[cluster.len() - 1].0.1 + size / 2.0;
            assignments
                .entry(base)
                .or_default()
                .push((first, last, reading, left, right, size));
        }
        remove.extend(group);
    }
    // 親文字の文字片ごとに、隣り合う字のルビで字間の狭いものを 1 つにまとめて埋め込む。
    for (base, mut marks) in assignments {
        marks.sort_by(|a, b| a.3.total_cmp(&b.3));
        let chars = parsed.text_elements[base]
            .text
            .trim()
            .chars()
            .collect::<Vec<_>>();
        let mut spans: Vec<RubySpan> = Vec::new();
        for mark in marks {
            match spans.last_mut() {
                Some(span)
                    if mark.0 <= span.1 + 1
                        && mark.0 >= span.0
                        && mark.3 - span.4 <= 3.0 * mark.5 =>
                {
                    span.1 = span.1.max(mark.1);
                    span.2.push_str(&mark.2);
                    span.4 = mark.4;
                }
                _ => spans.push(mark),
            }
        }
        let mut text = String::new();
        let mut next = 0;
        for (mut first, mut last, reading, ..) in spans {
            if first < next || last >= chars.len() {
                continue;
            }
            // 親文字の範囲の端の数字・記号（ルビの幅で隣の字までかかったもの）は親文字に含めない。
            while last > first && !has_kanji(&chars[last].to_string()) {
                last -= 1;
            }
            while first < last && !has_kanji(&chars[first].to_string()) {
                first += 1;
            }
            text.extend(&chars[next..first]);
            text.push(ANCHOR);
            text.extend(&chars[first..=last]);
            text.push(SEPARATOR);
            text.push_str(&reading);
            text.push(TERMINATOR);
            next = last + 1;
        }
        text.extend(&chars[next.min(chars.len())..]);
        let trailing = if parsed.text_elements[base]
            .text
            .ends_with(char::is_whitespace)
        {
            " "
        } else {
            ""
        };
        parsed.text_elements[base].text = format!("{text}{trailing}");
    }
    let mut index = 0;
    parsed.text_elements.retain(|_| {
        let keep = !remove.contains(&index);
        index += 1;
        keep
    });
}

/// XML 本文の文字を escape する。
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// 注記の記号を、親文字（ルビ）の括弧書きに置き換える（`w:ruby` にできない場合）。
fn plain(text: &str) -> String {
    text.replace(ANCHOR, "")
        .replace(SEPARATOR, "（")
        .replace(TERMINATOR, "）")
}

/// 1 つの run の本文を、注記ごとの（親文字, ルビ）と通常の本文の並びに分ける。
fn split_annotations(text: &str) -> Option<Vec<(String, Option<String>)>> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(ANCHOR) {
        if start > 0 {
            parts.push((rest[..start].to_string(), None));
        }
        let after = &rest[start + ANCHOR.len_utf8()..];
        let separator = after.find(SEPARATOR)?;
        let terminator = after.find(TERMINATOR)?;
        if terminator < separator {
            return None;
        }
        parts.push((
            after[..separator].to_string(),
            Some(after[separator + SEPARATOR.len_utf8()..terminator].to_string()),
        ));
        rest = &after[terminator + TERMINATOR.len_utf8()..];
    }
    if !rest.is_empty() {
        parts.push((rest.to_string(), None));
    }
    Some(parts)
}

/// 親文字の半ポイント指定から、旧注記を変換するときの読みの大きさを決める。
fn guide_size_half_points(base: usize) -> usize {
    (base / 2).max(2)
}

/// 原本の段落前余白に読み一行分の空きがあるなら、Wordが読みのために広げる行へその余白を移す。
pub(super) fn reuse_source_space_before(before: u32, runs: &[StructuredTextRun]) -> u32 {
    if before == 0 {
        return before;
    }
    let guide_height = guide_height_twips(runs);
    before.checked_sub(guide_height).unwrap_or(before)
}

/// 縦書きの行の前の空き `before`（twip）から、読みの行の分を除く。
///
/// 縦書きの原本の読みは行の右の空きに置かれ、前の行の字の枠にかかることもある（官報 0632 の
/// 表の政党名の読み）。Word・LibreOffice は読みの分だけ行を広げるので、空きは読みの行が
/// 受け持ち、読みより狭い空きはすべて読みの行に移す。
pub(super) fn absorb_space_before(before: u32, runs: &[StructuredTextRun]) -> u32 {
    before.saturating_sub(guide_height_twips(runs))
}

/// 行の中の読みのうち最も大きいものの高さ（twip）。読みが無ければ 0。
fn guide_height_twips(runs: &[StructuredTextRun]) -> u32 {
    runs.iter()
        .filter(|run| run.text.contains(ANCHOR) && split_annotations(&run.text).is_some())
        .filter_map(|run| {
            let base = pdf_font_size_to_half_points(run.style.font_size)
                .unwrap_or(DEFAULT_BASE_HALF_POINTS);
            u32::try_from(guide_size_half_points(base))
                .ok()?
                .checked_mul(10)
        })
        .max()
        .unwrap_or(0)
}

/// document.xml の注記の記号を `w:ruby` に書き換える。
pub(crate) fn apply_to_document_xml(document: &mut Vec<u8>) {
    let Ok(xml) = std::str::from_utf8(document) else {
        return;
    };
    if !xml.contains(ANCHOR) {
        return;
    }
    let mut out = String::with_capacity(xml.len() + 1024);
    let mut rest = xml;
    while let Some(start) = rest.find("<w:r>") {
        let Some(length) = rest[start..].find("</w:r>") else {
            break;
        };
        let end = start + length + "</w:r>".len();
        out.push_str(&rest[..start]);
        out.push_str(&rewrite_run(&rest[start..end]));
        rest = &rest[end..];
    }
    out.push_str(rest);
    // 書き換えられなかった記号は括弧書きにする。
    let mut out = plain(&out).into_bytes();
    loosen_ruby_lines(&mut out);
    *document = out;
}

/// ルビを含む段落の行の高さと表の行の高さを、ルビの分だけ伸ばせるようにする。原本の位置に
/// 置いた枠の行は、上へ広げる（[`crate::ruby_frames`]）。
pub(crate) fn loosen_ruby_lines(document: &mut Vec<u8>) {
    let Ok(xml) = std::str::from_utf8(document) else {
        return;
    };
    let out = map_ruby_elements(xml, "<w:p ", "</w:p>", |paragraph| {
        crate::ruby_frames::expand_upward(paragraph)
            .unwrap_or_else(|| paragraph.replace("w:lineRule=\"exact\"", "w:lineRule=\"atLeast\""))
    });
    let out = map_ruby_elements(&out, "<w:tr>", "</w:tr>", |row| {
        row.replace("w:hRule=\"exact\"", "w:hRule=\"atLeast\"")
    });
    *document = out.into_bytes();
}

/// `open`〜`close` の要素のうちルビを含むものだけを書き換える。
fn map_ruby_elements(
    xml: &str,
    open: &str,
    close: &str,
    rewrite: impl Fn(&str) -> String,
) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find(open) {
        let Some(length) = rest[start..].find(close) else {
            break;
        };
        let end = start + length + close.len();
        out.push_str(&rest[..start]);
        let element = &rest[start..end];
        if element.contains("<w:ruby>") {
            out.push_str(&rewrite(element));
        } else {
            out.push_str(element);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// 和文の字か（ルビの前後の空白を除くかの判定に使う）。
fn is_japanese(ch: char) -> bool {
    matches!(ch as u32, 0x3000..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xFF00..=0xFFEF)
}

/// 字の大きさを持たない run の書式に、Word が読む要素順でルビのサイズを入れる。
fn insert_ruby_size(properties: &str, half_points: usize) -> String {
    /// `w:rPr` の中で `w:sz` の後に来る要素。
    const SIZE_FOLLOWERS: &[&str] = &[
        "w:szCs",
        "w:highlight",
        "w:u",
        "w:effect",
        "w:bdr",
        "w:shd",
        "w:fitText",
        "w:vertAlign",
        "w:rtl",
        "w:cs",
        "w:em",
        "w:lang",
        "w:eastAsianLayout",
        "w:specVanish",
        "w:oMath",
        "w:rPrChange",
    ];
    let end = properties.len() - "</w:rPr>".len();
    let at = properties[..end]
        .match_indices('<')
        .find_map(|(at, _)| {
            let name = properties[at + 1..]
                .split(|ch: char| ch.is_ascii_whitespace() || matches!(ch, '/' | '>'))
                .next()?;
            (SIZE_FOLLOWERS.contains(&name) || name.starts_with("w14:")).then_some(at)
        })
        .unwrap_or(end);
    format!(
        "{}<w:sz w:val=\"{half_points}\" />{}",
        &properties[..at],
        &properties[at..]
    )
}

/// 注記を含む 1 つの run を、通常の run とルビの run に書き換える。
fn rewrite_run(run: &str) -> String {
    if !run.contains(ANCHOR) || run.matches("<w:t").count() != 1 {
        return run.to_string();
    }
    let properties = run
        .find("<w:rPr>")
        .and_then(|start| {
            run[start..]
                .find("</w:rPr>")
                .map(|end| &run[start..start + end + "</w:rPr>".len()])
        })
        .unwrap_or("");
    let Some(text_start) = run.find("<w:t") else {
        return run.to_string();
    };
    let Some(open_end) = run[text_start..].find('>') else {
        return run.to_string();
    };
    let body_start = text_start + open_end + 1;
    let Some(body_length) = run[body_start..].find("</w:t>") else {
        return run.to_string();
    };
    let body = &run[body_start..body_start + body_length];
    let Some(parts) = split_annotations(body) else {
        return run.to_string();
    };
    // 親文字の大きさ（half-point）。指定が無ければ Word の既定の 10.5pt。
    let base_half_points = properties
        .find("<w:sz w:val=\"")
        .and_then(|start| {
            let value = &properties[start + "<w:sz w:val=\"".len()..];
            value[..value.find('"')?].parse::<usize>().ok()
        })
        .unwrap_or(DEFAULT_BASE_HALF_POINTS);
    let ruby_half_points = guide_size_half_points(base_half_points);
    let ruby_properties = if properties.contains("<w:sz ") {
        properties
            .replace(
                &format!("<w:sz w:val=\"{base_half_points}\""),
                &format!("<w:sz w:val=\"{ruby_half_points}\""),
            )
            .replace(
                &format!("<w:szCs w:val=\"{base_half_points}\""),
                &format!("<w:szCs w:val=\"{ruby_half_points}\""),
            )
    } else if properties.is_empty() {
        format!("<w:rPr><w:sz w:val=\"{ruby_half_points}\" /></w:rPr>")
    } else {
        insert_ruby_size(properties, ruby_half_points)
    };
    // ルビの付いた親文字と隣の和文の間の空白（ルビの幅で空いた字間）は除く。
    let mut parts = parts;
    for index in 0..parts.len() {
        if parts[index].1.is_some() {
            continue;
        }
        let before_ruby = parts.get(index + 1).is_some_and(|part| part.1.is_some());
        let after_ruby = index > 0 && parts[index - 1].1.is_some();
        let text = &mut parts[index].0;
        if before_ruby
            && text.ends_with(' ')
            && text.trim_end().chars().last().is_some_and(is_japanese)
        {
            text.truncate(text.trim_end().len());
        }
        if after_ruby
            && text.starts_with(' ')
            && text.trim_start().chars().next().is_some_and(is_japanese)
        {
            *text = text.trim_start().to_string();
        }
    }
    let mut out = String::new();
    for (text, reading) in parts {
        if text.is_empty() {
            continue;
        }
        let text = text.replace([ANCHOR, SEPARATOR, TERMINATOR], "");
        match reading {
            None => out.push_str(&format!(
                "<w:r>{properties}<w:t xml:space=\"preserve\">{text}</w:t></w:r>"
            )),
            Some(reading) => out.push_str(&format!(
                "<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val=\"center\" /><w:hps w:val=\"{ruby_half_points}\" /><w:hpsRaise w:val=\"{base_half_points}\" /><w:hpsBaseText w:val=\"{base_half_points}\" /><w:lid w:val=\"ja-JP\" /></w:rubyPr><w:rt><w:r>{ruby_properties}<w:t xml:space=\"preserve\">{}</w:t></w:r></w:rt><w:rubyBase><w:r>{properties}<w:t xml:space=\"preserve\">{text}</w:t></w:r></w:rubyBase></w:ruby></w:r>",
                escape(&reading.replace([ANCHOR, SEPARATOR, TERMINATOR], ""))
            )),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 注記を含む run は、通常の run とルビの run に分かれる。
    #[test]
    fn rewrites_annotations_as_ruby_runs() {
        let mut xml = format!(
            "<w:p><w:r><w:rPr><w:sz w:val=\"24\" /></w:rPr><w:t xml:space=\"preserve\">本日は{ANCHOR}東京{SEPARATOR}とうきょう{TERMINATOR}の</w:t></w:r></w:p>"
        )
        .into_bytes();
        apply_to_document_xml(&mut xml);
        let xml = String::from_utf8(xml).unwrap();
        assert!(xml.contains("<w:ruby>"), "{xml}");
        assert!(xml.contains("<w:rt><w:r><w:rPr><w:sz w:val=\"12\" /></w:rPr><w:t xml:space=\"preserve\">とうきょう</w:t>"), "{xml}");
        assert!(xml.contains("<w:rubyBase><w:r><w:rPr><w:sz w:val=\"24\" /></w:rPr><w:t xml:space=\"preserve\">東京</w:t>"), "{xml}");
        assert!(
            xml.contains(">本日は</w:t>") && xml.contains(">の</w:t>"),
            "{xml}"
        );
        assert!(!xml.contains(ANCHOR));
    }

    /// 縦書きの行の前の空きが読みより狭いとき（官報 0632 の表の政党名の行、空き 2.7pt に 4pt の
    /// 読み）は、空きをすべて読みの行に移す。読みの無い行の空きはそのまま。
    #[test]
    fn vertical_space_narrower_than_the_reading_goes_to_the_reading() {
        let run = |text: String| StructuredTextRun {
            text,
            style: StructuredTextStyle {
                font_size: 8.0,
                ..StructuredTextStyle::default()
            },
        };
        let ruby = [run(format!(
            "{ANCHOR}日本保守党{SEPARATOR}につぽんほしゆとう{TERMINATOR}"
        ))];
        assert_eq!(absorb_space_before(54, &ruby), 0);
        assert_eq!(absorb_space_before(100, &ruby), 20);
        assert_eq!(absorb_space_before(54, &[run("令和八年".into())]), 54);
    }

    /// サイズ指定が無い下線付きの run から作るルビでも、字の大きさは下線より前に置く。
    #[test]
    fn ruby_default_size_precedes_underline() {
        let props = r#"<w:rPr><w:color w:val="000000" /><w:u w:val="single" /></w:rPr>"#;
        let source =
            format!("<w:r>{props}<w:t>{ANCHOR}東京{SEPARATOR}とうきょう{TERMINATOR}</w:t></w:r>");
        let xml = rewrite_run(&source);
        assert!(xml.contains(
            r#"<w:rt><w:r><w:rPr><w:color w:val="000000" /><w:sz w:val="10" /><w:u w:val="single" /></w:rPr>"#
        ), "{xml}");
        assert!(xml.contains(&format!("<w:rubyBase><w:r>{props}")));
    }

    /// 大きな透かしの字の上端に重なる本文の仮名を、ルビにして本文から取り除かない。
    #[test]
    fn body_kana_over_a_large_watermark_glyph_is_not_ruby() {
        let watermark = text("透", 177.0, 295.0, 317.0, 144.0);
        let body = text("さ", 270.0, 421.0, 281.0, 11.0);
        assert!(!is_ruby_over(&body, &watermark));
        let reading = text("とう", 180.0, 435.0, 276.0, 48.0);
        assert!(is_ruby_over(&reading, &watermark));
    }

    /// テスト用の文字片。
    fn text(body: &str, x0: f32, y0: f32, x1: f32, size: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0,
                x1,
                y1: y0 + size,
            },
            font_size: size,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 字ごとに分かれた親文字と、字間を空けて振り分けたルビを 1 つのルビにまとめる。
    #[test]
    fn attaches_spread_ruby_to_its_base_characters() {
        let mut parsed = ParsedDocument {
            quality: QualityReport::default(),
            path: std::path::PathBuf::new(),
            byte_len: 0,
            header: "%PDF-1.4".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 4 },
            page_count: 1,
            pages: Vec::new(),
            graphics: Vec::new(),
            fills: Vec::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            text_elements: vec![
                text("大", 568.9, 159.8, 576.0, 8.0),
                text("分", 576.9, 159.7, 584.2, 8.0),
                text("林", 584.9, 159.8, 592.1, 8.0),
                text("研", 592.6, 159.7, 600.3, 8.0),
                text("おお", 568.8, 167.7, 576.1, 4.0),
                text("いた", 577.0, 167.7, 584.2, 4.0),
                text("りん", 585.4, 167.7, 592.2, 4.0),
                text("けん", 593.0, 167.7, 600.2, 4.0),
                text("号", 620.0, 159.7, 628.0, 8.0),
            ],
            source_diagonals: Vec::new(),
        };
        attach(&mut parsed);
        let texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            vec![
                format!("{ANCHOR}大分林研{SEPARATOR}おおいたりんけん{TERMINATOR}").as_str(),
                "号"
            ]
        );
    }

    /// 字送りの違う文字片をまとめた親文字（官報 0632 の日付の「二十」と政党名）でも、ルビは
    /// 文字片ごとの字の位置で親文字に付け、隣の文字片の字に付けない。
    #[test]
    fn ruby_follows_the_character_positions_of_each_merged_fragment() {
        let mut parsed = ParsedDocument {
            quality: QualityReport::default(),
            path: std::path::PathBuf::new(),
            byte_len: 0,
            header: "%PDF-1.4".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 4 },
            page_count: 1,
            pages: Vec::new(),
            graphics: Vec::new(),
            fills: Vec::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            text_elements: vec![
                text("二十", 400.0, 160.0, 408.0, 8.0),
                text("中道", 412.0, 160.0, 428.0, 8.0),
                text("ちゆうどう", 412.0, 168.0, 428.0, 4.0),
            ],
            source_diagonals: Vec::new(),
        };
        attach(&mut parsed);
        assert_eq!(
            parsed.text_elements[0].text,
            format!("二十{ANCHOR}中道{SEPARATOR}ちゆうどう{TERMINATOR}")
        );
    }

    /// 同じ行に離れて付いた二つの読み（官報 1317 の「顆」と「灌」）は、それぞれの親文字に付け、
    /// 間の字を親文字にしない。親文字の字の位置は前後の全角の空白も数えて求める。
    #[test]
    fn separate_readings_on_one_line_stay_on_their_own_characters() {
        let mut parsed = ParsedDocument {
            quality: QualityReport::default(),
            path: std::path::PathBuf::new(),
            byte_len: 0,
            header: "%PDF-1.4".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 4 },
            page_count: 1,
            pages: Vec::new(),
            graphics: Vec::new(),
            fills: Vec::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            text_elements: vec![
                text(
                    "顆粒球製剤、灌流用\u{3000}\u{3000}",
                    400.0,
                    160.0,
                    488.0,
                    8.0,
                ),
                text("か", 400.0, 168.0, 408.0, 4.0),
                text("かん", 448.0, 168.0, 456.0, 4.0),
            ],
            source_diagonals: Vec::new(),
        };
        attach(&mut parsed);
        assert_eq!(
            parsed.text_elements[0].text.trim_end(),
            format!(
                "{ANCHOR}顆{SEPARATOR}か{TERMINATOR}粒球製剤、{ANCHOR}灌{SEPARATOR}かん{TERMINATOR}流用"
            )
        );
    }

    /// 書き換えられない記号は括弧書きになる。
    #[test]
    fn leftover_annotations_become_parentheses() {
        let mut xml =
            format!("<w:t>{ANCHOR}東京{SEPARATOR}とうきょう{TERMINATOR}</w:t>").into_bytes();
        apply_to_document_xml(&mut xml);
        assert_eq!(
            String::from_utf8(xml).unwrap(),
            "<w:t>東京（とうきょう）</w:t>"
        );
    }
}
