//! 生成したWordprocessingMLの書式要素をスキーマの順序で梱包する。
use crate::ConvertError;
use docx_rs::XMLDocx;
use quick_xml::{
    Reader, Writer,
    events::{BytesStart, Event},
    name::QName,
};
use std::ops::Range;

// Open XML SDKのWordprocessingMLスキーマと同じ順序。
const RUN: &[&[u8]] = &[
    b"ins",
    b"del",
    b"moveFrom",
    b"moveTo",
    b"rStyle",
    b"rFonts",
    b"b",
    b"bCs",
    b"i",
    b"iCs",
    b"caps",
    b"smallCaps",
    b"strike",
    b"dstrike",
    b"outline",
    b"shadow",
    b"emboss",
    b"imprint",
    b"noProof",
    b"snapToGrid",
    b"vanish",
    b"webHidden",
    b"color",
    b"spacing",
    b"w",
    b"kern",
    b"position",
    b"sz",
    b"szCs",
    b"highlight",
    b"u",
    b"effect",
    b"bdr",
    b"shd",
    b"fitText",
    b"vertAlign",
    b"rtl",
    b"cs",
    b"em",
    b"lang",
    b"eastAsianLayout",
    b"specVanish",
    b"oMath",
    b"rPrChange",
];
const PARAGRAPH: &[&[u8]] = &[
    b"pStyle",
    b"keepNext",
    b"keepLines",
    b"pageBreakBefore",
    b"framePr",
    b"widowControl",
    b"numPr",
    b"suppressLineNumbers",
    b"pBdr",
    b"shd",
    b"tabs",
    b"suppressAutoHyphens",
    b"kinsoku",
    b"wordWrap",
    b"overflowPunct",
    b"topLinePunct",
    b"autoSpaceDE",
    b"autoSpaceDN",
    b"bidi",
    b"adjustRightInd",
    b"snapToGrid",
    b"spacing",
    b"ind",
    b"contextualSpacing",
    b"mirrorIndents",
    b"suppressOverlap",
    b"jc",
    b"textDirection",
    b"textAlignment",
    b"textboxTightWrap",
    b"outlineLvl",
    b"divId",
    b"cnfStyle",
    b"rPr",
    b"sectPr",
    b"pPrChange",
];
const SECTION: &[&[u8]] = &[
    b"headerReference",
    b"footerReference",
    b"footnotePr",
    b"endnotePr",
    b"type",
    b"pgSz",
    b"pgMar",
    b"paperSrc",
    b"pgBorders",
    b"lnNumType",
    b"pgNumType",
    b"cols",
    b"formProt",
    b"vAlign",
    b"noEndnote",
    b"titlePg",
    b"textDirection",
    b"bidi",
    b"rtlGutter",
    b"docGrid",
    b"printerSettings",
    b"sectPrChange",
];
const STYLE: &[&[u8]] = &[
    b"name",
    b"aliases",
    b"basedOn",
    b"next",
    b"link",
    b"autoRedefine",
    b"hidden",
    b"uiPriority",
    b"semiHidden",
    b"unhideWhenUsed",
    b"qFormat",
    b"locked",
    b"personal",
    b"personalCompose",
    b"personalReply",
    b"rsid",
    b"pPr",
    b"rPr",
    b"tblPr",
    b"trPr",
    b"tcPr",
    b"tblStylePr",
];

const TABLE: &[&[u8]] = &[
    b"tblStyle",
    b"tblpPr",
    b"tblOverlap",
    b"bidiVisual",
    b"tblW",
    b"jc",
    b"tblCellSpacing",
    b"tblInd",
    b"tblBorders",
    b"shd",
    b"tblLayout",
    b"tblCellMar",
    b"tblLook",
    b"tblCaption",
    b"tblDescription",
    b"tblPrChange",
];
const CELL: &[&[u8]] = &[
    b"cnfStyle",
    b"tcW",
    b"gridSpan",
    b"hMerge",
    b"vMerge",
    b"tcBorders",
    b"shd",
    b"noWrap",
    b"tcMar",
    b"textDirection",
    b"tcFitText",
    b"vAlign",
    b"hideMark",
    b"cellIns",
    b"cellDel",
    b"cellMerge",
    b"tcPrChange",
];

/// 生成XMLの書式を整え、各partにまたがる図の識別子を一意にする。
pub(super) fn apply(
    package: &mut XMLDocx,
    visit_section: impl FnMut(&[u8]) -> Result<(), ConvertError>,
) -> Result<(), ConvertError> {
    let mut picture_id = 0;
    rewrite_with_sections(&mut package.document, Some(&mut picture_id), visit_section)?;
    for part in [
        &mut package.settings,
        &mut package.numberings,
        &mut package.footnotes,
        &mut package.comments,
    ]
    .into_iter()
    .chain(package.headers.iter_mut())
    .chain(package.footers.iter_mut())
    {
        rewrite_with_sections(part, Some(&mut picture_id), |_| Ok(()))?;
    }
    Ok(())
}

/// 書式グループごとの定義順を選ぶ。対象は生成時のWord名前空間付き要素だけ。
#[derive(Clone, Copy)]
enum Group {
    Run,
    Paragraph,
    StyleParagraph,
    Section,
    Table,
    Cell,
    Style,
    Settings,
}

impl Group {
    /// 親によって型が違う段落書式では、既定・style用の型を区別する。
    fn from_name(name: &[u8], parent: &[u8]) -> Option<Self> {
        match name {
            b"w:rPr" => Some(Self::Run),
            b"w:pPr" if matches!(parent, b"w:pPrDefault" | b"w:style") => {
                Some(Self::StyleParagraph)
            }
            b"w:pPr" => Some(Self::Paragraph),
            b"w:sectPr" => Some(Self::Section),
            b"w:tblPr" => Some(Self::Table),
            b"w:tcPr" => Some(Self::Cell),
            b"w:style" => Some(Self::Style),
            b"w:settings" => Some(Self::Settings),
            _ => None,
        }
    }

    /// 知らない要素は元の順序で保持し、既知の並べ替えが拡張要素をまたがないようにする。
    fn rank(self, name: &[u8]) -> Option<usize> {
        if matches!(self, Self::Settings) {
            return Some(match name {
                b"w:writeProtection" => 0,
                b"w:view" => 1,
                b"w:zoom" => 2,
                _ => 3,
            });
        }
        let local = name.strip_prefix(b"w:")?;
        let order = match self {
            Self::Run => RUN,
            Self::Paragraph | Self::StyleParagraph => PARAGRAPH,
            Self::Section => SECTION,
            Self::Table => TABLE,
            Self::Cell => CELL,
            Self::Style => STYLE,
            Self::Settings => unreachable!(),
        };
        // 同じ選択肢に属するheader/footer参照は、タグを混在させた原順も有効。
        if matches!(self, Self::Section) && local == b"footerReference" {
            return Some(0);
        }
        order.iter().position(|&property| property == local)
    }
}

/// 一つの書式子要素の元範囲と、内部の書式を補正した場合の一時範囲。
struct Child {
    /// 入力XML内の範囲。
    input: Range<usize>,
    /// 一時バッファに作った置換範囲。空範囲は無意味な空要素の省略を表す。
    replacement: Option<Range<usize>>,
    /// 未知の子要素を区別する定義順。
    rank: Option<usize>,
}

/// 元範囲を借りながら、書式の子要素だけを局所的に並べ替える。
struct Rewriter<'a, F> {
    /// 元の部品XML。
    input: &'a [u8],
    /// 元の部品を一度だけ読む走査器。
    reader: Reader<&'a [u8]>,
    /// 同時に開いている書式グループで共有する子要素の作業領域。
    children: Vec<Child>,
    /// 変更された書式の出力。外側の書式ごとに容量を再利用する。
    staged: Vec<u8>,
    /// 本文の節書式を、同じ走査の間に用紙寸法の計画へ伝える。
    visit_section: F,
}

impl<F: FnMut(&[u8]) -> Result<(), ConvertError>> Rewriter<'_, F> {
    /// 開始タグの後から閉じタグまで読み、必要な場合だけ置換部分を作る。
    fn group(
        &mut self,
        name: QName<'_>,
        kind: Group,
        opening: usize,
    ) -> Result<Option<Range<usize>>, ConvertError> {
        let first_child = self.children.len();
        let content_start = self.reader.buffer_position() as usize;
        let closing_start = loop {
            let start = self.reader.buffer_position() as usize;
            let (rank, replacement) = match self.reader.read_event().map_err(error)? {
                Event::End(_) => break start,
                Event::Empty(tag) => {
                    let key = tag.name();
                    let empty_style_run = matches!(kind, Group::StyleParagraph)
                        && key.as_ref() == b"w:rPr"
                        && tag.attributes().next().is_none();
                    (kind.rank(key.as_ref()), empty_style_run.then_some(0..0))
                }
                Event::Start(tag) => {
                    let key = tag.name();
                    let rank = kind.rank(key.as_ref());
                    let replacement = if rank.is_some()
                        && !matches!(kind, Group::Settings)
                        && let Some(nested) = Group::from_name(key.as_ref(), name.as_ref())
                    {
                        self.group(key, nested, start)?
                    } else {
                        self.reader.read_to_end(key).map_err(error)?;
                        None
                    };
                    (rank, replacement)
                }
                Event::Eof => return Err(error("missing end of generated property group")),
                _ => (None, None),
            };
            self.children.push(Child {
                input: start..self.reader.buffer_position() as usize,
                replacement,
                rank,
            });
        };

        let end = self.reader.buffer_position() as usize;
        if matches!(kind, Group::Section) {
            (self.visit_section)(&self.input[opening..end])?;
        }
        let children = &mut self.children[first_child..];
        let reorder = children.iter().all(|child| child.rank.is_some())
            && children.windows(2).any(|pair| pair[0].rank > pair[1].rank);
        let modified = reorder || children.iter().any(|child| child.replacement.is_some());
        let replacement = if modified {
            if reorder {
                // 同一順位の子要素の原順をキーで保持し、sort用の追加確保を避ける。
                children.sort_unstable_by_key(|child| (child.rank, child.input.start));
            }
            let beginning = self.staged.len();
            self.staged
                .extend_from_slice(&self.input[opening..content_start]);
            for child in children {
                if let Some(range) = &child.replacement {
                    self.staged.extend_from_within(range.clone());
                } else {
                    self.staged
                        .extend_from_slice(&self.input[child.input.clone()]);
                }
            }
            self.staged
                .extend_from_slice(&self.input[closing_start..end]);
            Some(beginning..self.staged.len())
        } else {
            None
        };
        self.children.truncate(first_child);
        Ok(replacement)
    }
}

/// 本文の用紙寸法を使わない部品でも同じ書式順を適用する。
pub(super) fn rewrite(part: &mut Vec<u8>) -> Result<(), ConvertError> {
    rewrite_with_sections(part, None, |_| Ok(()))
}

/// 変更が必要な部分だけ差し替え、エラー時には部品を触らない。
fn rewrite_with_sections(
    part: &mut Vec<u8>,
    mut picture_id: Option<&mut u32>,
    visit_section: impl FnMut(&[u8]) -> Result<(), ConvertError>,
) -> Result<(), ConvertError> {
    let mut work = Rewriter {
        input: part,
        reader: Reader::from_reader(part),
        children: Vec::new(),
        staged: Vec::new(),
        visit_section,
    };
    let mut parents: Vec<&[u8]> = Vec::new();
    let mut output = Vec::new();
    let mut copied = 0;
    loop {
        let start = work.reader.buffer_position() as usize;
        match work.reader.read_event().map_err(error)? {
            Event::Start(tag) => {
                let name = tag.name();
                if let Some(kind) =
                    Group::from_name(name.as_ref(), parents.last().copied().unwrap_or_default())
                {
                    if let Some(replacement) = work.group(name, kind, start)? {
                        append_unchanged(&mut output, work.input, copied..start);
                        output.extend_from_slice(&work.staged[replacement]);
                        copied = work.reader.buffer_position() as usize;
                    }
                    work.staged.clear();
                } else {
                    let tag_len = name.as_ref().len();
                    parents.push(&work.input[start + 1..start + 1 + tag_len]);
                }
            }
            Event::Empty(ref tag)
                if tag.name().as_ref() == b"wp:docPr"
                    && matches!(parents.last().copied(), Some(b"wp:inline" | b"wp:anchor")) =>
            {
                if let Some(id) = picture_id.as_deref_mut()
                    && let Some(replacement) = picture_properties(tag, id)?
                {
                    append_unchanged(&mut output, work.input, copied..start);
                    Writer::new(&mut output)
                        .write_event(Event::Empty(replacement))
                        .map_err(error)?;
                    copied = work.reader.buffer_position() as usize;
                }
            }
            Event::Empty(tag)
                if tag.name().as_ref() == b"w:gridCol"
                    && parents.last().copied() == Some(b"w:tblGrid")
                    && tag
                        .try_get_attribute(b"w:type")
                        .map_err(error)?
                        .is_some_and(|attr| attr.value.as_ref() == b"dxa") =>
            {
                // gridColの幅は元からtwip。セル幅で使うtype属性はここでは許可されない。
                append_unchanged(&mut output, work.input, copied..start);
                let attributes = tag
                    .attributes()
                    .filter(|a| !matches!(a, Ok(attr) if attr.key.as_ref() == b"w:type"));
                let mut replacement = tag.borrow();
                replacement.clear_attributes();
                for attr in attributes {
                    replacement.push_attribute(attr.map_err(error)?);
                }
                Writer::new(&mut output)
                    .write_event(Event::Empty(replacement))
                    .map_err(error)?;
                copied = work.reader.buffer_position() as usize;
            }
            Event::End(_) => {
                parents.pop();
            }
            Event::Eof if parents.is_empty() => break,
            Event::Eof => return Err(error("missing end of generated XML part")),
            _ => {}
        }
    }
    if copied != 0 {
        output.extend_from_slice(&part[copied..]);
        *part = output;
    }
    Ok(())
}

/// docx-rsの画像に出現順のIDを付け、グラフや他の属性には手を加えない。
fn picture_properties<'a>(
    tag: &'a BytesStart<'_>,
    picture_id: &mut u32,
) -> Result<Option<BytesStart<'a>>, ConvertError> {
    if !tag
        .try_get_attribute(b"name")
        .map_err(error)?
        .is_some_and(|attr| attr.value.as_ref() == b"Figure")
    {
        return Ok(None);
    }

    *picture_id += 1;
    if *picture_id >= crate::source_chart_package::CHART_DRAWING_ID_START {
        return Err(error("too many generated Word pictures"));
    }
    let id = picture_id.to_string();
    let current = tag
        .try_get_attribute(b"id")
        .map_err(error)?
        .ok_or_else(|| error("missing generated Word picture ID"))?;
    if current.value.as_ref() == id.as_bytes() {
        return Ok(None);
    }

    let mut replacement = tag.borrow();
    replacement.clear_attributes();
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(error)?;
        if attribute.key.as_ref() == b"id" {
            replacement.push_attribute(("id", id.as_str()));
        } else {
            replacement.push_attribute(attribute);
        }
    }
    Ok(Some(replacement))
}

/// 最初の変更時だけ出力領域を予約し、変更の間にあるXMLを元のバイトのまま転送する。
fn append_unchanged(output: &mut Vec<u8>, input: &[u8], range: Range<usize>) {
    if output.is_empty() {
        output.reserve(input.len());
    }
    output.extend_from_slice(&input[range]);
}

/// 生成したXMLが壊れている場合は梱包エラーにする。
fn error(cause: impl std::fmt::Display) -> ConvertError {
    ConvertError::Pack(format!("Word property order: {cause}"))
}

#[cfg(test)]
mod tests {
    use super::rewrite;

    /// 入れ子の節だけを定義順へ戻し、同順位のヘッダーとフッターの参照順を保つ。
    #[test]
    fn nested_sections_keep_reference_identity_and_order() {
        let mut xml = br#"<w:p><w:pPr><w:rPr/><w:sectPr><w:pgMar/><w:footerReference r:id="f"/><w:headerReference r:id="h"/><w:pgSz/></w:sectPr><w:keepNext/></w:pPr><w:r><w:t>&lt;w:sectPr&gt;</w:t></w:r></w:p>"#.to_vec();
        let expected = br#"<w:p><w:pPr><w:keepNext/><w:rPr/><w:sectPr><w:footerReference r:id="f"/><w:headerReference r:id="h"/><w:pgSz/><w:pgMar/></w:sectPr></w:pPr><w:r><w:t>&lt;w:sectPr&gt;</w:t></w:r></w:p>"#;
        rewrite(&mut xml).unwrap();
        assert_eq!(xml, expected);
        rewrite(&mut xml).unwrap();
        assert_eq!(xml, expected);
    }

    /// セル余白を縦位置より前に置き、グリッド幅の既定単位を保って余分な属性を除く。
    #[test]
    fn cell_properties_keep_margins_and_column_widths() {
        let mut xml = br#"<w:tbl><w:tblPr><w:tblLayout w:type="fixed"/><w:tblInd w:w="20" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="940" w:type="dxa"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="940" w:type="dxa"/><w:vAlign w:val="top"/><w:tcMar><w:left w:w="30" w:type="dxa"/></w:tcMar></w:tcPr></w:tc></w:tr></w:tbl>"#.to_vec();
        let expected = br#"<w:tbl><w:tblPr><w:tblInd w:w="20" w:type="dxa"/><w:tblLayout w:type="fixed"/></w:tblPr><w:tblGrid><w:gridCol w:w="940"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="940" w:type="dxa"/><w:tcMar><w:left w:w="30" w:type="dxa"/></w:tcMar><w:vAlign w:val="top"/></w:tcPr></w:tc></w:tr></w:tbl>"#;
        rewrite(&mut xml).unwrap();
        assert_eq!(xml, expected);
    }

    /// 対象外の拡張要素を含むグループ、別の名前空間、壊れた部品を改変しない。
    #[test]
    fn unknown_and_incomplete_properties_stay_untouched() {
        let untouched = b"<w:p><w:rPr><w:sz/><a:spacing/><w:rFonts/></w:rPr><a:rPr><w:sz/><w:rFonts/></a:rPr></w:p>";
        let mut xml = untouched.to_vec();
        rewrite(&mut xml).unwrap();
        assert_eq!(xml, untouched);
        let invalid = b"<w:p><w:rPr><w:sz/><w:rFonts/></w:rPr><w:pPr>";
        let mut xml = invalid.to_vec();
        assert!(rewrite(&mut xml).is_err());
        assert_eq!(xml, invalid);
    }
}
