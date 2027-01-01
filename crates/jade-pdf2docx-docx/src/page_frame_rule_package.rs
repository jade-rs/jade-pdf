//! 原本のページの縁と段の境の罫線の描画（[`crate::page_frame_rules`]）を、梱包した DOCX の
//! そのページの段落へ置く。
//!
//! 縦書きの section では、本文に置いた用紙基準の図形を LibreOffice が約 20pt 左上へずらすので、
//! その section の header の最初の段落に置く（header は用紙の向きのまま組まれ、ずれない）。
//! 横長の横書きの section では、そのページの本文の最初の段落に置く。縦長の横書きの section は、
//! 上余白で本文を原本の上端から組むときは横長と同じく本文に置き、上余白が無く柱を本文の先頭の行
//! として用紙の上端から組むときは原本の位置の罫線が字を横切るので置かない。どれも折り返さない
//! 図形なので、字の位置は変わらない。

use crate::ConvertError;
use crate::page_frame_rules::TitleDrawing;
use crate::source_chart_package::Drawings;

/// 本文 XML の 1 つの section（`w:sectPr` で終わる範囲）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SectionSpan<'a> {
    /// section の中身が始まる本文 XML の位置。
    pub(crate) start: usize,
    /// section の中身が終わる位置（`w:sectPr` の始まり）。
    pub(crate) end: usize,
    /// `w:sectPr` 要素の XML。
    pub(crate) properties: &'a str,
}

/// 段組みの境界線を引く `w:cols` の属性（[`crate::vertical_pages`] が書く形）。
const SEPARATOR: &str = r#" w:sep="1""#;

/// 描画を置く場所。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Target {
    /// 本文 XML のこの位置へ挿入する。
    Body(usize),
    /// この番号（0 始まり）の header 部品の最初の段落へ挿入する。
    Header(usize),
}

/// 描画の挿入先と XML。
type Placement = (Target, String);

/// 梱包した DOCX へ置く罫線の描画。
#[derive(Debug, Clone, Default)]
pub(crate) struct RuleDrawings {
    /// ページごとの、用紙に固定した描画。
    pub(crate) pages: Drawings,
    /// `pages` に段の境の罫線を含むページ。
    pub(crate) tier_pages: std::collections::BTreeSet<usize>,
    /// 見出しの段落に付ける描画。
    pub(crate) titles: Vec<TitleDrawing>,
}

/// 原本のページ `drawings` の描画を、`page_count` ページの文書の DOCX 部品へ挿入する。
///
/// 段の境の罫線を header に置けたページは、段組みの境界線（`w:cols w:sep`）を外し、同じ罫線を
/// 二重に引かない。見出しの帯は、同じ字だけの段落に付け、段落が無ければ（「公」と「告」が
/// 別の段落の見出しなど）用紙の原本の位置に置く。
/// ページは改ページで始まる section の並びで数える。原本のページ数と合わない文書（1 ページの
/// 文書を除く）や、置く段落・header の無いページは描画を出さない。
pub(crate) fn apply(
    package: &mut docx_rs::XMLDocx,
    drawings: &RuleDrawings,
    page_count: usize,
) -> Result<(), ConvertError> {
    let RuleDrawings {
        pages: drawings,
        tier_pages,
        titles,
    } = drawings;
    if drawings.is_empty() && titles.is_empty() {
        return Ok(());
    }
    let document = std::str::from_utf8(&package.document)
        .map_err(|error| ConvertError::Pack(format!("page frame rules: {error}")))?;
    let rels = String::from_utf8_lossy(&package.document_rels).into_owned();
    let sections = sections(document);
    let pages = page_sections(&sections);
    let page_of = |page: usize| match (pages.len(), page_count) {
        (_, 1) => (page == 0).then_some(0),
        (found, expected) if found == expected => Some(page),
        _ => None,
    };
    let headers = inherited_headers(&sections, &rels);
    // header を共有するページが複数あれば、どのページの罫線も置かない。
    let mut header_users = std::collections::BTreeMap::<usize, usize>::new();
    for &first in &pages {
        if let Some(header) = headers[first] {
            *header_users.entry(header).or_default() += 1;
        }
    }
    let mut placements: Vec<Placement> = Vec::new();
    // 段組みの境界線を外す `w:sectPr` の範囲。
    let mut without_separators: Vec<std::ops::Range<usize>> = Vec::new();
    // 同じ長さで書き換える範囲と、書き換えた後の XML。
    let mut blanked: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    for (&page, xml) in drawings {
        let Some(index) = page_of(page) else {
            continue;
        };
        let Some(&first) = pages.get(index) else {
            continue;
        };
        let section = sections[first];
        let target = if section
            .properties
            .contains(r#"<w:textDirection w:val="tbRl""#)
        {
            headers[first]
                .filter(|header| header_users.get(header) == Some(&1))
                .map(Target::Header)
        } else if landscape(section.properties) || set_at_source_top(section.properties) {
            paragraph_content_start(document, section.start, section.end).map(Target::Body)
        } else {
            // 上余白の無い縦長の横書きの section は柱を用紙の上端から組み、原本の位置に置かない。
            None
        };
        if let Some(target) = target {
            placements.push((target, xml.clone()));
            if matches!(target, Target::Header(_)) && tier_pages.contains(&page) {
                let next = pages.get(index + 1).copied().unwrap_or(sections.len());
                without_separators.extend(
                    sections[first..next]
                        .iter()
                        .map(|section| section.end..section.end + section.properties.len()),
                );
            }
        }
    }
    let mut used = std::collections::BTreeSet::new();
    for title in titles {
        let Some((index, &first)) =
            page_of(title.page).and_then(|index| Some((index, pages.get(index)?)))
        else {
            continue;
        };
        let last = pages.get(index + 1).map_or(sections.len(), |&next| next) - 1;
        let range = sections[first].start..sections[last].end;
        let Some(at) = titled_paragraph(document, range, title, &used) else {
            let section = sections[first];
            if let Some(at) = paragraph_content_start(document, section.start, section.end) {
                placements.push((Target::Body(at), title.xml.clone()));
            }
            continue;
        };
        used.insert(at);
        let properties = paragraph_properties(document, at);
        if properties.contains("<w:framePr") {
            // 用紙の原本の位置に固定した段落の見出し。
            placements.push((Target::Body(at), title.xml.clone()));
            continue;
        }
        placements.push((
            Target::Body(at),
            from_paragraph(&title.xml, left_indent(properties), title.offset),
        ));
        // 段落の前の空きは、段落の上端の数え方が Word と LibreOffice で違いうるので、同じ高さの
        // 空の段落に分ける。
        if let Some((start, spacing, before)) = space_before(document, at) {
            placements.push((
                Target::Body(start),
                format!(
                    r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="{before}" w:lineRule="exact" /></w:pPr></w:p>"#
                ),
            ));
            let zero = format!("{:<width$}", r#"w:before="0""#, width = spacing.len());
            blanked.push((spacing, zero));
        }
    }
    placements.sort_by(|a, b| b.0.cmp(&a.0));
    let mut document = document.to_owned();
    // 本文への挿入の位置がずれないように、空白で同じ長さにする（属性の間の空白は意味を持たない）。
    for range in without_separators {
        let blank = document[range.clone()].replace(SEPARATOR, &" ".repeat(SEPARATOR.len()));
        document.replace_range(range, &blank);
    }
    for (range, xml) in blanked {
        document.replace_range(range, &xml);
    }
    for (target, xml) in placements {
        match target {
            Target::Body(at) => document.insert_str(at, &xml),
            Target::Header(index) => {
                let Some(part) = package.headers.get_mut(index) else {
                    continue;
                };
                let header = String::from_utf8_lossy(part).into_owned();
                if let Some(at) = paragraph_content_start(&header, 0, header.len()) {
                    let mut header = header;
                    header.insert_str(at, &xml);
                    *part = header.into_bytes();
                }
            }
        }
    }
    package.document = document.into_bytes();
    Ok(())
}

/// 見出しの段落の字の大きさと原本の字の大きさの差の上限（pt）。
const TITLE_SIZE_TOLERANCE_PT: f32 = 1.0;

/// `range` にある、字と字の大きさが見出し `title` と同じ（`used` に無い）最初の段落の、段落の書式の直後の位置。
fn titled_paragraph(
    document: &str,
    range: std::ops::Range<usize>,
    title: &TitleDrawing,
    used: &std::collections::BTreeSet<usize>,
) -> Option<usize> {
    let mut cursor = range.start;
    while let Some(at) = paragraph_content_start(document, cursor, range.end) {
        let end = at + document[at..].find("</w:p>")?;
        let text: String = document[at..end]
            .split("<w:t")
            .skip(1)
            .filter(|run| run.starts_with('>') || run.starts_with(' '))
            .filter_map(|run| Some(run.split_once('>')?.1.split_once('<')?.0))
            .flat_map(str::chars)
            .filter(|ch| !ch.is_whitespace())
            .collect();
        // `w:sz` は半ポイント単位。
        let same_size = document[at..end]
            .split("<w:sz")
            .nth(1)
            .and_then(|rest| {
                attribute(rest.split('>').next()?, "w:val")?
                    .parse::<f32>()
                    .ok()
            })
            .is_some_and(|size| (size / 2.0 - title.size).abs() <= TITLE_SIZE_TOLERANCE_PT);
        if text == title.title && same_size && !used.contains(&at) {
            return Some(at);
        }
        cursor = end;
    }
    None
}

/// 書式が `content` で終わる段落の、段落の始まりから書式の終わりまで。
fn paragraph_properties(document: &str, content: usize) -> &str {
    let start = document[..content]
        .rfind("<w:p ")
        .max(document[..content].rfind("<w:p>"))
        .unwrap_or(content);
    &document[start..content]
}

/// 段落の書式 `properties` の字下げ（`w:ind w:left`、pt）。左寄せでない段落は字の左端が字下げから
/// 決まらないので `None`。
fn left_indent(properties: &str) -> Option<f32> {
    (!properties.contains("<w:jc ")).then(|| {
        properties
            .split("<w:ind")
            .nth(1)
            .and_then(|rest| rest.split('>').next())
            .and_then(|tag| attribute(tag, "w:left")?.parse::<f32>().ok())
            .map_or(0.0, |twips| twips / 20.0)
    })
}

/// 用紙基準の描画 `xml` を、段落の字の左上から `offset`（pt）の位置に変える。
///
/// 縦の位置は段落の上端から測る。横の位置は、左寄せの段落（字下げ `indent`）では段（表のセルの中
/// ではセル）の左端から測り、ほかの段落では用紙の原本の位置のままにする。
fn from_paragraph(xml: &str, indent: Option<f32>, offset: [f32; 2]) -> String {
    let emu = |points: f32| (f64::from(points) * 12_700.0).round() as i64;
    let mut xml = xml.to_owned();
    let mut positions = vec![("V", "paragraph", emu(offset[1]))];
    if let Some(indent) = indent {
        xml = xml.replacen(r#"layoutInCell="0""#, r#"layoutInCell="1""#, 1);
        positions.push(("H", "column", emu(indent + offset[0])));
    }
    for (name, from, value) in positions {
        let open = format!(r#"<wp:position{name} relativeFrom="page"><wp:posOffset>"#);
        let Some(at) = xml.find(&open) else {
            continue;
        };
        let digits = at + open.len();
        let Some(length) = xml[digits..].find('<') else {
            continue;
        };
        xml.replace_range(
            at..digits + length,
            &format!(r#"<wp:position{name} relativeFrom="{from}"><wp:posOffset>{value}"#),
        );
    }
    xml
}

/// 書式が `content` で終わる段落の始まりと、段落の前の空き（`w:before`）の属性の範囲と値（twips）。
/// 空きが 0 か、無ければ `None`。
fn space_before(document: &str, content: usize) -> Option<(usize, std::ops::Range<usize>, u32)> {
    const NAME: &str = r#"w:before=""#;
    let start = content - paragraph_properties(document, content).len();
    let at = start + document[start..content].find(NAME)?;
    let digits = &document[at + NAME.len()..content];
    let digits = &digits[..digits.find('"')?];
    let before = digits.parse().ok().filter(|&before| before > 0)?;
    Some((start, at..at + NAME.len() + digits.len() + 1, before))
}

/// 本文 XML の section の並び。
pub(crate) fn sections(document: &str) -> Vec<SectionSpan<'_>> {
    let mut sections = Vec::new();
    let mut start = document
        .find("<w:body>")
        .map_or(0, |at| at + "<w:body>".len());
    let mut cursor = start;
    while let Some(offset) = document[cursor..].find("<w:sectPr") {
        let at = cursor + offset;
        let Some(close) = document[at..].find("</w:sectPr>") else {
            break;
        };
        let end = at + close + "</w:sectPr>".len();
        sections.push(SectionSpan {
            start,
            end: at,
            properties: &document[at..end],
        });
        start = end;
        cursor = end;
    }
    sections
}

/// `w:sectPr` の用紙が横長か。
fn landscape(properties: &str) -> bool {
    let Some(tag) = properties
        .split("<w:pgSz")
        .nth(1)
        .and_then(|rest| rest.split('>').next())
    else {
        return false;
    };
    let size = |name| attribute(tag, name).and_then(|value| value.parse::<u32>().ok());
    matches!((size("w:w"), size("w:h")), (Some(width), Some(height)) if width > height)
}

/// 縦長の横書きの `w:sectPr` が、上余白で本文を原本の上端（柱の位置）から組むか。上余白の無い
/// section は柱を本文の先頭の行として用紙の上端から組むので、原本の位置の罫線が字を横切る。
fn set_at_source_top(properties: &str) -> bool {
    properties
        .split("<w:pgMar")
        .nth(1)
        .and_then(|rest| rest.split('>').next())
        .and_then(|tag| attribute(tag, "w:top"))
        .and_then(|value| value.parse::<i32>().ok())
        .is_some_and(|top| top > 0)
}

/// ページの始まりの section の番号（改ページで始まる section。最初の section を含む）。
pub(crate) fn page_sections(sections: &[SectionSpan<'_>]) -> Vec<usize> {
    sections
        .iter()
        .enumerate()
        .filter(|(index, section)| {
            *index == 0 || !section.properties.contains(r#"<w:type w:val="continuous""#)
        })
        .map(|(index, _)| index)
        .collect()
}

/// section ごとに使われる既定の header 部品の番号（0 始まり）。header を指定しない section は
/// 前の section の header を引き継ぐ。
fn inherited_headers(sections: &[SectionSpan<'_>], rels: &str) -> Vec<Option<usize>> {
    let mut current = None;
    sections
        .iter()
        .map(|section| {
            if let Some(id) = default_header_id(section.properties) {
                current = header_part_index(rels, id);
            }
            current
        })
        .collect()
}

/// `w:sectPr` の既定の header の関係 ID。
fn default_header_id(properties: &str) -> Option<&str> {
    properties
        .split("<w:headerReference")
        .skip(1)
        .find_map(|tag| {
            let tag = &tag[..tag.find('>')?];
            tag.contains(r#"w:type="default""#)
                .then(|| attribute(tag, "r:id"))
                .flatten()
        })
}

/// 関係 ID `id` が指す `headerN.xml` の N - 1。
fn header_part_index(rels: &str, id: &str) -> Option<usize> {
    let tag = rels
        .split("<Relationship")
        .skip(1)
        .find(|tag| attribute(tag, "Id") == Some(id))?;
    let target = attribute(tag, "Target")?;
    let number: usize = target
        .strip_prefix("header")?
        .strip_suffix(".xml")?
        .parse()
        .ok()?;
    number.checked_sub(1)
}

/// XML の開始タグの中身 `tag` から属性 `name` の値を読む。
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let at = tag.find(&key)? + key.len();
    Some(&tag[at..at + tag[at..].find('"')?])
}

/// `xml` の `[start, end)` にある最初の（空でない）段落の、段落の書式の直後の位置。
pub(crate) fn paragraph_content_start(xml: &str, start: usize, end: usize) -> Option<usize> {
    let mut cursor = start;
    while cursor < end {
        let at = cursor + xml[cursor..end].find("<w:p")?;
        let rest = &xml[at + "<w:p".len()..end];
        let open_end = at + "<w:p".len() + rest.find('>')?;
        cursor = open_end + 1;
        if !(rest.starts_with('>') || rest.starts_with(' ')) || xml[..open_end].ends_with('/') {
            continue;
        }
        let body = &xml[cursor..end];
        if !(body.starts_with("<w:pPr>") || body.starts_with("<w:pPr ")) {
            return Some(cursor);
        }
        let tag_end = body.find('>')?;
        return Some(if body[..tag_end].ends_with('/') {
            cursor + tag_end + 1
        } else {
            cursor + body.find("</w:pPr>")? + "</w:pPr>".len()
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 本文と header から XMLDocx を作る。
    fn package(document: &str, headers: &[&str], rels: &str) -> docx_rs::XMLDocx {
        let mut package = docx_rs::Docx::new().build();
        package.document = document.as_bytes().to_vec();
        package.headers = headers.iter().map(|xml| xml.as_bytes().to_vec()).collect();
        package.document_rels = rels.as_bytes().to_vec();
        package
    }

    /// 1 ページの描画。
    fn drawing(page: usize, xml: &str) -> RuleDrawings {
        RuleDrawings {
            pages: Drawings::from([(page, xml.to_owned())]),
            ..Default::default()
        }
    }

    /// 段の境の罫線を含む最初のページの描画。
    fn with_tiers(drawings: RuleDrawings) -> RuleDrawings {
        RuleDrawings {
            tier_pages: std::collections::BTreeSet::from([0]),
            ..drawings
        }
    }

    const RELS: &str = r#"<Relationships><Relationship Id="rIdHeader1" Type="h" Target="header1.xml" /><Relationship Id="rIdHeader2" Type="h" Target="header2.xml" /></Relationships>"#;

    /// 横長の横書きの section は、本文の最初の段落の書式の後に置く（字の run の前）。
    #[test]
    fn landscape_page_gets_rules_in_its_first_paragraph() {
        let document = concat!(
            "<w:document><w:body><w:p/><w:p w14:paraId=\"1\"><w:pPr><w:spacing /></w:pPr>",
            "<w:r><w:t>字</w:t></w:r></w:p><w:sectPr><w:pgSz w:w=\"16840\" w:h=\"11900\" ",
            "w:orient=\"landscape\" /></w:sectPr></w:body></w:document>"
        );
        let mut package = package(document, &[], RELS);
        apply(&mut package, &drawing(0, "<RULES/>"), 1).unwrap();
        assert_eq!(
            String::from_utf8(package.document).unwrap(),
            document.replace("</w:pPr><w:r>", "</w:pPr><RULES/><w:r>")
        );
    }

    /// 上余白の無い縦長の横書きの section は、柱を本文の先頭の行として用紙の上端から組み原本の
    /// 位置に置かないので、原本の位置の罫線は字を横切る。置かない。
    #[test]
    fn portrait_horizontal_page_flowing_from_the_top_gets_no_rules() {
        let document = concat!(
            "<w:body><w:p><w:r><w:t>柱</w:t></w:r></w:p>",
            "<w:sectPr><w:pgSz w:w=\"11900\" w:h=\"16840\" />",
            "<w:pgMar w:top=\"0\" w:left=\"0\" /></w:sectPr></w:body>"
        );
        let mut package = package(document, &[], RELS);
        apply(&mut package, &drawing(0, "<RULES/>"), 1).unwrap();
        assert_eq!(String::from_utf8(package.document).unwrap(), document);
    }

    /// 上余白で本文を原本の上端（柱の位置）から組む縦長の横書きの section（官報 1106 の決算公告の
    /// ページ）は、横長と同じく本文の最初の段落に置く。
    #[test]
    fn portrait_horizontal_page_set_at_its_source_top_gets_rules() {
        let document = concat!(
            "<w:body><w:p><w:r><w:t>柱</w:t></w:r></w:p>",
            "<w:sectPr><w:pgSz w:w=\"11900\" w:h=\"16840\" />",
            "<w:pgMar w:top=\"826\" w:left=\"760\" /></w:sectPr></w:body>"
        );
        let mut package = package(document, &[], RELS);
        apply(&mut package, &drawing(0, "<RULES/>"), 1).unwrap();
        assert_eq!(
            String::from_utf8(package.document).unwrap(),
            document.replace("<w:p><w:r>", "<w:p><RULES/><w:r>")
        );
    }

    /// 縦書きの section は、そのページの header の最初の段落に置き、本文は変えない。
    #[test]
    fn vertical_pages_get_rules_in_their_own_headers() {
        let document = concat!(
            "<w:body><w:p><w:pPr><w:sectPr><w:headerReference w:type=\"default\" r:id=\"rIdHeader2\" />",
            "<w:textDirection w:val=\"tbRl\" /></w:sectPr></w:pPr></w:p>",
            "<w:p><w:r><w:t>字</w:t></w:r></w:p>",
            "<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rIdHeader1\" />",
            "<w:textDirection w:val=\"tbRl\" /></w:sectPr></w:body>"
        );
        let headers = ["<w:hdr><w:p><w:r/></w:p></w:hdr>"; 2];
        let mut package = package(document, &headers, RELS);
        let drawings = RuleDrawings {
            pages: Drawings::from([(0, "<A/>".to_owned()), (1, "<B/>".to_owned())]),
            ..Default::default()
        };
        apply(&mut package, &drawings, 2).unwrap();
        assert_eq!(String::from_utf8(package.document).unwrap(), document);
        assert_eq!(package.headers[0], b"<w:hdr><w:p><B/><w:r/></w:p></w:hdr>");
        assert_eq!(package.headers[1], b"<w:hdr><w:p><A/><w:r/></w:p></w:hdr>");
    }

    /// 複数のページが共有する header や、ページ数の合わない文書には置かない。
    #[test]
    fn shared_header_or_unmatched_pages_get_no_rules() {
        let document = concat!(
            "<w:body><w:p><w:pPr><w:sectPr><w:headerReference w:type=\"default\" r:id=\"rIdHeader1\" />",
            "<w:textDirection w:val=\"tbRl\" /></w:sectPr></w:pPr></w:p>",
            "<w:p><w:r><w:t>字</w:t></w:r></w:p>",
            "<w:sectPr><w:textDirection w:val=\"tbRl\" /></w:sectPr></w:body>"
        );
        let headers = ["<w:hdr><w:p><w:r/></w:p></w:hdr>"];
        let mut shared = package(document, &headers, RELS);
        apply(&mut shared, &drawing(0, "<A/>"), 2).unwrap();
        assert_eq!(shared.headers[0], headers[0].as_bytes());
        let mut unmatched = package(document, &headers, RELS);
        apply(&mut unmatched, &drawing(0, "<A/>"), 3).unwrap();
        assert_eq!(unmatched.headers[0], headers[0].as_bytes());
    }

    /// 段の境の罫線を header に置いたページは、段組みの境界線を外す。置けないページは残す。
    #[test]
    fn tier_rules_replace_the_column_separators() {
        let document = concat!(
            "<w:body><w:p><w:r><w:t>字</w:t></w:r></w:p>",
            "<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rIdHeader1\" />",
            "<w:cols w:sep=\"1\" w:num=\"2\" /><w:textDirection w:val=\"tbRl\" /></w:sectPr></w:body>"
        );
        let header = "<w:hdr><w:p><w:r/></w:p></w:hdr>";
        let mut placed = package(document, &[header], RELS);
        apply(&mut placed, &with_tiers(drawing(0, "<A/>")), 1).unwrap();
        assert!(
            !String::from_utf8(placed.document)
                .unwrap()
                .contains("w:sep")
        );
        let mut unmatched = package(document, &[header], RELS);
        apply(&mut unmatched, &with_tiers(drawing(0, "<A/>")), 3).unwrap();
        assert_eq!(String::from_utf8(unmatched.document).unwrap(), document);
        let mut edges = package(document, &[header], RELS);
        apply(&mut edges, &drawing(0, "<A/>"), 1).unwrap();
        assert_eq!(String::from_utf8(edges.document).unwrap(), document);
    }

    /// 見出しの帯は、同じ字だけの段落の書式の後に付ける。同じ見出しが 2 つあれば順に付け、段落の無い
    /// 帯はページの最初の段落に置く。
    #[test]
    fn heading_bands_follow_their_title_paragraphs() {
        let document = concat!(
            "<w:body><w:p><w:r><w:t>公告する。</w:t></w:r></w:p>",
            "<w:p><w:pPr><w:jc /></w:pPr><w:r><w:rPr><w:sz w:val=\"28\" /></w:rPr><w:t xml:space=\"preserve\">公　</w:t></w:r><w:r><w:t>告</w:t></w:r></w:p>",
            "<w:p><w:pPr><w:spacing w:before=\"329\" /></w:pPr><w:r><w:rPr><w:sz w:val=\"28\" /></w:rPr><w:t>公告</w:t></w:r></w:p>",
            // 字の大きさの違う、本文の中の同じ字。
            "<w:p><w:r><w:rPr><w:sz w:val=\"16\" /></w:rPr><w:t>公告</w:t></w:r></w:p>",
            "<w:sectPr><w:pgSz w:w=\"16840\" w:h=\"11900\" /></w:sectPr></w:body>"
        );
        let title = |xml: &str| TitleDrawing {
            page: 0,
            title: "公告".into(),
            size: 14.0,
            offset: [0.0, 0.0],
            xml: xml.into(),
        };
        let drawings = RuleDrawings {
            titles: vec![title("<A/>"), title("<B/>"), title("<C/>")],
            ..Default::default()
        };
        let mut package = package(document, &[], RELS);
        apply(&mut package, &drawings, 1).unwrap();
        assert_eq!(
            String::from_utf8(package.document).unwrap(),
            document
                .replace("<w:p><w:r><w:t>公告する", "<w:p><C/><w:r><w:t>公告する")
                .replace("<w:jc /></w:pPr>", "<w:jc /></w:pPr><A/>")
                .replace(
                    "<w:p><w:pPr><w:spacing w:before=\"329\" /></w:pPr>",
                    concat!(
                        "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"329\" ",
                        "w:lineRule=\"exact\" /></w:pPr></w:p>",
                        "<w:p><w:pPr><w:spacing w:before=\"0\"   /></w:pPr><B/>"
                    )
                )
        );
    }

    /// 帯は、段（セル）の左端と段落の上端から、字下げを足した位置に置く。
    #[test]
    fn heading_band_position_follows_the_paragraph() {
        let document = "<w:p><w:pPr><w:ind w:left=\"2000\" w:right=\"0\" /></w:pPr><w:r/></w:p>";
        let properties = |document: &str| {
            left_indent(paragraph_properties(
                document,
                document.find("<w:r/>").unwrap(),
            ))
        };
        assert_eq!(properties(document), Some(100.0));
        let centred = document.replace("<w:ind", "<w:jc w:val=\"center\" /><w:ind");
        assert_eq!(properties(&centred), None);
        let xml = concat!(
            "<wp:anchor layoutInCell=\"0\">",
            "<wp:positionH relativeFrom=\"page\"><wp:posOffset>5</wp:posOffset></wp:positionH>",
            "<wp:positionV relativeFrom=\"page\"><wp:posOffset>7</wp:posOffset></wp:positionV>",
        );
        assert_eq!(
            from_paragraph(xml, Some(100.0), [-50.0, -4.0]),
            concat!(
                "<wp:anchor layoutInCell=\"1\">",
                "<wp:positionH relativeFrom=\"column\"><wp:posOffset>635000</wp:posOffset></wp:positionH>",
                "<wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>-50800</wp:posOffset></wp:positionV>",
            )
        );
    }
}
