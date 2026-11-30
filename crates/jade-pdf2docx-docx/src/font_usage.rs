//! 本文・header・footer・脚注のfont使用を一partずつ調べ、本文だけにない埋め込みを落とさない。
use super::source_font_names::{self, Aliases, Scan};
use crate::ConvertError;
use jade_pdf2docx_parser::ParsedEmbeddedFont;
use std::io::{Read, Seek};

/// source fontの使用flagと、生成runが選んだ内部space名。
pub(super) struct Usage<'a> {
    /// 入力と同じ順序のsource font使用有無。
    pub(super) source_fonts: Vec<bool>,
    /// bodyやpage chromeが選ぶ一意の内部space family。
    pub(super) space_family: Option<String>,
    /// Wordで使える長さへ変換する元familyと対象part。
    pub(super) aliases: Aliases<'a>,
}

/// 大きい本文を複製せず、ZIPの表示用XMLを逐次読んで必要fontを記録する。
pub(super) fn read<'a, R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    fonts: &'a [ParsedEmbeddedFont],
) -> Result<Usage<'a>, ConvertError> {
    let mut source_fonts = vec![false; fonts.len()];
    let mut space_family = None;
    let mut scan = Scan::new(fonts);
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| ConvertError::Pack(e.to_string()))?;
        let name = entry.name();
        let story = matches!(name, "word/document.xml" | "word/footnotes.xml")
            || (name.ends_with(".xml")
                && (name.starts_with("word/header") || name.starts_with("word/footer")));
        let extra = scan.is_some()
            && matches!(
                name,
                "word/styles.xml"
                    | "word/numbering.xml"
                    | "word/comments.xml"
                    | "word/fontTable.xml"
            );
        if !story && !extra {
            continue;
        }
        let mut xml = String::new();
        entry
            .read_to_string(&mut xml)
            .map_err(|e| ConvertError::Pack(e.to_string()))?;
        if let Some(scan) = scan.as_mut() {
            scan.record(index, xml.as_bytes())?;
        }
        if !story {
            continue;
        }
        for (used, font) in source_fonts.iter_mut().zip(fonts) {
            if !*used && !source_font_names::overlong(&font.font_name) {
                *used = xml.contains(font.font_name.as_str());
            }
        }
        if let Some(family) = crate::layout_space::selected_family(xml.as_bytes())? {
            if space_family.as_ref().is_some_and(|old| old != &family) {
                return Err(ConvertError::Pack(
                    "inconsistent owned layout-space families".into(),
                ));
            }
            space_family = Some(family);
        }
    }
    let aliases = scan
        .map(|scan| scan.finish(&mut source_fonts))
        .transpose()?
        .unwrap_or_default();
    Ok(Usage {
        source_fonts,
        space_family,
        aliases,
    })
}
