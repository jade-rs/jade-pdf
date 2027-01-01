//! 横長のページの左の余白に下から上へ組んだ柱を、原本の位置のテキストボックスへ移す。
//!
//! 柱は、本文のどの段・表よりも前の行として用紙の上端から組む
//! （[`crate::vertical_pages::place_landscape_running_heads`]）。用紙の上端の行は字の上が切れるうえ、
//! 原本の柱は左の余白にある。そこで梱包した本文 XML で、柱の段落の字を用紙に固定した
//! `vert="vert270"` のテキストボックスへ移し、元の段落は同じ高さの空の段落として残す（本文の位置は
//! 変わらない）。字は本文 XML に残るので、検索・抽出・読み順も変わらない。

use crate::page_frame_rule_package::{SectionSpan, page_sections, paragraph_content_start};
use crate::source_chart_package::CHART_DRAWING_ID_START;
use crate::{ConvertError, ParsedTextElement, normalized_bounds, pdf_points_to_emu};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// 柱のテキストボックスの DrawingML ID の始まり（グラフ・ページの罫線の範囲と重ならない値）。
pub(crate) const HEAD_ID_START: u32 = CHART_DRAWING_ID_START + 200_000_000;
/// 柱の行の高さ（最大の字の大きさとの比）。
const LINE_EMS: f32 = 1.5;
/// 固定の行の高さのうち、baseline より上の割合（Word と LibreOffice に共通）。
const BASELINE_RATIO: f32 = 0.8;
/// 柱の終わりの後に残す、字の幅の違いを受ける余裕（字の大きさとの比）。
const TAIL_EMS: f32 = 4.0;
/// 詰める字間の上限（字の大きさとの比）。
const MAX_TIGHTENING_EMS: f32 = 0.15;

/// 数字と和字の間に挟む、幅のほとんど無い（1pt の字の）空白。
///
/// LibreOffice は和欧文の間に 0.2em の空きを入れ、`w:autoSpaceDE`・`w:autoSpaceDN` を無視するので、
/// 10 か所ほどある柱では終わりが約 20pt ずれる。空白を挟めば入れない。
const THIN_SPACE_RUN: &str = r#"<w:r><w:rPr><w:sz w:val="2"/><w:szCs w:val="2"/></w:rPr><w:t xml:space="preserve"> </w:t></w:r>"#;

/// 原本の柱の、数字と和字の境の空き（字の大きさとの比）。
const QUARTER_EM: f32 = 0.25;
/// [`THIN_SPACE_RUN`] の空白の送りの見積もり（pt）。
const THIN_SPACE_PT: f32 = 0.33;

/// 柱の一つの字片（表示の座標、pt、y は上向き）。
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    /// 空白を除いた字。
    text: String,
    /// 読み始め（下端）の y。
    start: f32,
    /// 読み終わり（上端）の y。
    end: f32,
    /// baseline の x。
    baseline: f32,
    /// 字の大きさ（pt）。
    size: f32,
}

/// 1 ページの柱。
#[derive(Debug, Clone, PartialEq)]
struct Head {
    /// 表示のページの高さ（pt）。
    page_height: f32,
    /// 読む順の字片。
    pieces: Vec<Piece>,
}

/// 横長のページの、原本の位置を記録した柱（ページ番号ごと）。
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RunningHeads {
    /// ページ番号ごとの柱。
    pages: BTreeMap<usize, Head>,
}

impl RunningHeads {
    /// ページ `page` の柱の字片 `texts` の、上端の行へ移す前の位置を記録する。
    pub(crate) fn record(&mut self, page: usize, page_height: f32, texts: &[&ParsedTextElement]) {
        let mut pieces = texts
            .iter()
            .map(|text| {
                let bounds = normalized_bounds(text.bounds);
                Piece {
                    text: text.text.chars().filter(|c| !c.is_whitespace()).collect(),
                    start: bounds.y0,
                    end: bounds.y1,
                    baseline: bounds.x1,
                    size: text.font_size,
                }
            })
            .filter(|piece| !piece.text.is_empty())
            .collect::<Vec<_>>();
        pieces.sort_by(|a, b| a.start.total_cmp(&b.start));
        if !pieces.is_empty() {
            self.pages.insert(
                page,
                Head {
                    page_height,
                    pieces,
                },
            );
        }
    }
}

/// 本文 XML の、柱の段落の字をテキストボックスへ移す。
///
/// ページの最初の字のある段落の字が、記録した柱の字と同じ並びのときだけ移す。section の数が原本の
/// `page_count` ページと合わない文書は、柱を上端の行のまま残す。
pub(crate) fn apply(
    document: &mut Vec<u8>,
    heads: &RunningHeads,
    page_count: usize,
) -> Result<(), ConvertError> {
    if heads.pages.is_empty() {
        return Ok(());
    }
    let xml = std::str::from_utf8(document)
        .map_err(|error| ConvertError::Pack(format!("landscape running heads: {error}")))?;
    let sections = crate::page_frame_rule_package::sections(xml);
    let firsts = page_sections(&sections);
    if firsts.len() != page_count && page_count != 1 {
        return Ok(());
    }
    let mut edits = Vec::new();
    for (&page, head) in &heads.pages {
        let Some(section) = firsts.get(page).map(|&first| sections[first]) else {
            continue;
        };
        edits.extend(edit(xml, section, head, HEAD_ID_START + page as u32).unwrap_or_default());
    }
    if edits.is_empty() {
        return Ok(());
    }
    edits.sort_by_key(|edit| edit.0.start);
    let mut out = String::with_capacity(xml.len() + 4096 * edits.len());
    let mut copied = 0;
    for (range, replacement) in edits {
        out.push_str(&xml[copied..range.start]);
        out.push_str(&replacement);
        copied = range.end;
    }
    out.push_str(&xml[copied..]);
    *document = out.into_bytes();
    Ok(())
}

/// 本文 XML の範囲と、その置き換え。
type Edit = (std::ops::Range<usize>, String);

/// 1 字と、その run の書式（`w:rPr` の中身）。
type StyledChar<'a> = (char, &'a str);

/// 1 ページの柱を移す置き換え。柱の段落が見つからなければ `None`。
fn edit(xml: &str, section: SectionSpan<'_>, head: &Head, id: u32) -> Option<Vec<Edit>> {
    let (start, end) = first_text_paragraph(xml, section.start, section.end)?;
    let (chars, kept) = runs(&xml[start..end])?;
    let expected = head.pieces.iter().flat_map(|piece| piece.text.chars());
    if !chars.iter().map(|(c, _)| *c).eq(expected) {
        return None;
    }
    let drawing = text_box(head, &chars, id)?;
    // 表の中に置いた図形は Word ではセルを基準に置かれるので、表の外の段落に置く。
    if depth(&xml[section.start..start], "tbl") == 0 {
        return Some(vec![(start..end, drawing + &kept)]);
    }
    let anchor = paragraph_outside_tables(xml, section)?;
    Some(vec![(anchor..anchor, drawing), (start..end, kept)])
}

/// `[start, end)` にある、字のある最初の段落の、段落の書式の後から段落の終わりまで。段落に置いた
/// ほかのテキストボックスの中の字は数えない（柱の段落に様式の表題の箱が付く官報 0529・1080）。
fn first_text_paragraph(xml: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let mut cursor = start;
    loop {
        let content = paragraph_content_start(xml, cursor, end)?;
        let close = content + closing_tag(&xml[content..end], "p")?;
        if runs(&xml[content..close]).is_none_or(|(chars, _)| !chars.is_empty()) {
            return Some((content, close));
        }
        cursor = close;
    }
}

/// 開いた要素 `w:name` の中身 `xml` から、入れ子の同じ要素を除いて対になる終了タグの位置。
fn closing_tag(xml: &str, name: &str) -> Option<usize> {
    let (open, close) = (format!("<w:{name}"), format!("</w:{name}>"));
    let mut nested = 0usize;
    for (at, _) in xml.match_indices('<') {
        let tag = &xml[at..];
        if tag.starts_with(&close) {
            if nested == 0 {
                return Some(at);
            }
            nested -= 1;
        } else if tag
            .strip_prefix(&open)
            .is_some_and(|rest| rest.starts_with(['>', ' ']))
            && !tag.split('>').next().is_some_and(|tag| tag.ends_with('/'))
        {
            nested += 1;
        }
    }
    None
}

/// `xml` の終わりで開いたままの要素 `w:name` の数。
fn depth(xml: &str, name: &str) -> usize {
    let opened = xml.matches(&format!("<w:{name}>")).count();
    opened.saturating_sub(xml.matches(&format!("</w:{name}>")).count())
}

/// section の中の、表の外にある最初の段落の中身の始まり。
pub(crate) fn paragraph_outside_tables(xml: &str, section: SectionSpan<'_>) -> Option<usize> {
    let mut cursor = section.start;
    loop {
        let content = paragraph_content_start(xml, cursor, section.end)?;
        let before = &xml[section.start..content];
        if depth(before, "tbl") == 0 && depth(before, "txbxContent") == 0 {
            return Some(content);
        }
        cursor = content;
    }
}

/// 段落の中身から、空白でない字とその書式、字の無い（図のアンカーなどの）run を取り出す。
/// run のほかの要素（ルビ・ハイパーリンクなど）があれば `None`。
fn runs(content: &str) -> Option<(Vec<StyledChar<'_>>, String)> {
    let (mut chars, mut kept, mut rest) = (Vec::new(), String::new(), content);
    while !rest.trim_start().is_empty() {
        rest = rest.trim_start();
        if !rest.starts_with("<w:r>") && !rest.starts_with("<w:r ") {
            return None;
        }
        let body = rest.find('>')? + 1;
        let close = body + closing_tag(&rest[body..], "r")? + "</w:r>".len();
        let run = &rest[..close];
        rest = &rest[close..];
        if run.contains("<w:drawing") || run.contains("<mc:AlternateContent") {
            kept.push_str(run);
            continue;
        }
        let style = run
            .split_once("<w:rPr>")
            .and_then(|(_, rest)| rest.split_once("</w:rPr>"))
            .map_or("", |(style, _)| style);
        for text in run.split("<w:t").skip(1) {
            // `<w:tab/>` など `w:t` でない要素は字を持たない。
            if !text.starts_with('>') && !text.starts_with(' ') {
                continue;
            }
            let body = text.split_once('>')?.1.split_once("</w:t>")?.0;
            let body = quick_xml::escape::unescape(body).ok()?.into_owned();
            chars.extend(
                body.chars()
                    .filter(|c| !c.is_whitespace())
                    .map(|c| (c, style)),
            );
        }
    }
    Some((chars, kept))
}

/// 柱を原本の位置に置く、下から上へ読むテキストボックスの run。
fn text_box(head: &Head, chars: &[StyledChar<'_>], id: u32) -> Option<String> {
    let (first, last) = (head.pieces.first()?, head.pieces.last()?);
    let size = head
        .pieces
        .iter()
        .map(|piece| piece.size)
        .fold(0.0, f32::max);
    let baseline = head
        .pieces
        .iter()
        .max_by_key(|piece| piece.text.chars().count())?
        .baseline;
    let line = LINE_EMS * size;
    let end = (last.end + TAIL_EMS * size).min(head.page_height);
    let x = pdf_points_to_emu(baseline - BASELINE_RATIO * line)?;
    let y = pdf_points_to_emu(head.page_height - end)?;
    let width = pdf_points_to_emu(line)?;
    let height = pdf_points_to_emu(end - first.start)?;
    if x < 0 || y < 0 || width <= 0 || height <= 0 {
        return None;
    }
    let line = (line * 20.0).round() as i32;
    let content = paragraph(head, chars, line)?;
    Some(format!(
        concat!(
            r#"<w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing>"#,
            r#"<wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{id}" behindDoc="0" locked="0" layoutInCell="0" allowOverlap="1">"#,
            r#"<wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>{x}</wp:posOffset></wp:positionH>"#,
            r#"<wp:positionV relativeFrom="page"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent cx="{width}" cy="{height}"/>"#,
            r#"<wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{id}" name="PDF running head"/><wp:cNvGraphicFramePr/>"#,
            r#"<a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">"#,
            r#"<a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr>"#,
            r#"<a:xfrm><a:off x="0" y="0"/><a:ext cx="{width}" cy="{height}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln>"#,
            r#"</wps:spPr><wps:txbx><w:txbxContent>{content}</w:txbxContent></wps:txbx>"#,
            r#"<wps:bodyPr rot="0" vert="vert270" wrap="square" lIns="0" tIns="0" rIns="0" bIns="0" anchor="t"><a:noAutofit/></wps:bodyPr>"#,
            r#"</wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback/></mc:AlternateContent></w:r>"#,
        ),
        id = id,
        x = x,
        y = y,
        width = width,
        height = height,
        content = content,
    ))
}

/// テキストボックスの中の柱の段落。字片の始まりを、前の字片の字間で原本の位置に置く。
///
/// 離れた字片（「官　報」など）もタブではなく最後の字の字間で離すので、「官報」と続けて検索できる
/// （LibreOffice は縦に回したテキストボックスのタブを空きの無いタブにする）。
fn paragraph(head: &Head, chars: &[StyledChar<'_>], line: i32) -> Option<String> {
    let origin = head.pieces.first()?.start;
    let mut spacing = Vec::with_capacity(chars.len());
    // 組んだ字の終わりの見積もり。
    let mut cursor = 0.0f32;
    for (index, piece) in head.pieces.iter().enumerate() {
        let inner = inner_spacing(piece);
        cursor += natural_length(piece) + inner.iter().sum::<f32>();
        spacing.extend(inner);
        // 字片の終わりから次の字片までの空きは、最後の字の後に置く。
        if let Some(next) = head.pieces.get(index + 1) {
            let tail = (next.start - origin - cursor).max(-MAX_TIGHTENING_EMS * piece.size);
            *spacing.last_mut()? += tail;
            cursor += tail;
        }
    }
    // 数字と和字の境に空白を挟む字。
    let edge = |at: usize| {
        chars
            .get(at + 1)
            .is_some_and(|next| next.0.is_ascii_digit() != chars[at].0.is_ascii_digit())
    };
    let (mut body, mut text) = (String::new(), String::new());
    for (at, &(c, style)) in chars.iter().enumerate() {
        text.push(c);
        let space = if edge(at) { THIN_SPACE_PT } else { 0.0 };
        let twips = ((spacing.get(at)? - space) * 20.0).round() as i32;
        let same = |next: usize| {
            chars.get(next).is_some_and(|next| next.1 == style)
                && !edge(at)
                && !edge(next)
                && spacing
                    .get(next)
                    .is_some_and(|next| (next * 20.0).round() as i32 == twips)
        };
        if same(at + 1) {
            continue;
        }
        write!(
            body,
            r#"<w:r><w:rPr>{}</w:rPr><w:t>{}</w:t></w:r>"#,
            with_spacing(style, twips),
            quick_xml::escape::escape(&text),
        )
        .ok()?;
        text.clear();
        if edge(at) {
            body.push_str(THIN_SPACE_RUN);
        }
    }
    Some(format!(
        r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="{line}" w:lineRule="exact"/></w:pPr>{body}</w:p>"#
    ))
}

/// 字間の無いときの字片の長さの見積もり（pt）。
fn natural_length(piece: &Piece) -> f32 {
    piece.text.chars().map(char_ems).sum::<f32>() * piece.size
}

/// 字片を原本の長さにする、各字の後の字間（pt）。
///
/// 原本の柱の数字は全角の幅で、和字との境に四分の空きがある（「令和 ８ 年」）。残りの空きは、
/// 日付と曜日が一つの字片になった「２日　金曜日」なら曜日の前に置き、ほかは字の間に均す。
fn inner_spacing(piece: &Piece) -> Vec<f32> {
    let chars = piece.text.chars().collect::<Vec<_>>();
    let mut excess = piece.end - piece.start - natural_length(piece);
    let mut spacing = vec![0.0; chars.len()];
    let digits = chars.iter().filter(|c| c.is_ascii_digit()).count();
    let widening = (1.0 - char_ems('0')) * piece.size;
    if digits > 0 && excess >= (digits as f32 - 0.5) * widening {
        for (space, _) in spacing
            .iter_mut()
            .zip(&chars)
            .filter(|(_, c)| c.is_ascii_digit())
        {
            *space += widening;
            excess -= widening;
        }
    }
    let edges = (1..chars.len())
        .filter(|&at| chars[at - 1].is_ascii_digit() != chars[at].is_ascii_digit())
        .collect::<Vec<_>>();
    if !edges.is_empty() && excess > 0.0 {
        let each = (excess / edges.len() as f32).min(QUARTER_EM * piece.size);
        for &at in &edges {
            spacing[at - 1] += each;
            excess -= each;
        }
    }
    let weekday = chars.iter().position(|c| *c == '曜');
    if let Some(before) = weekday.and_then(|at| at.checked_sub(2))
        && excess > 0.0
    {
        spacing[before] += excess;
        return spacing;
    }
    let gaps = chars.len() - 1;
    let each = (excess / gaps.max(1) as f32).max(-MAX_TIGHTENING_EMS * piece.size);
    for space in &mut spacing[..gaps] {
        *space += each;
    }
    spacing
}

/// 字の送りの見積もり（字の大きさとの比）。ヒラギノ明朝の数字は 0.588em、半角の括弧は約 0.4em。
fn char_ems(c: char) -> f32 {
    match c {
        '(' | ')' => 0.4,
        c if c.is_ascii() => 0.588,
        _ => 1.0,
    }
}

/// `w:rPr` の中身の字間を `twips` にする。`w:spacing` は定義順で `w:w`・`w:kern`・`w:position`・
/// `w:sz` の前に置く。
fn with_spacing(style: &str, twips: i32) -> String {
    let mut style = style.to_owned();
    if let Some(at) = style.find("<w:spacing ")
        && let Some(length) = style[at..].find('>')
    {
        style.replace_range(at..=at + length, "");
    }
    if twips == 0 {
        return style;
    }
    let at = ["<w:w ", "<w:kern ", "<w:position ", "<w:sz "]
        .iter()
        .filter_map(|tag| style.find(tag))
        .min()
        .unwrap_or(style.len());
    style.insert_str(at, &format!(r#"<w:spacing w:val="{twips}"/>"#));
    style
}

#[cfg(test)]
#[path = "landscape_head_boxes_tests.rs"]
mod tests;
