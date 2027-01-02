//! DOCXの梱包とPDF subset font埋め込みを担当する。
use crate::ConvertError;
use crate::prepared_docx::PreparedDocx;
use jade_pdf2docx_parser::ParsedEmbeddedFont;
use std::io::{Cursor, Read, Seek, Write};
#[path = "font_usage.rs"]
mod font_usage;
#[path = "source_font_names.rs"]
mod source_font_names;

/// bytesとファイルで同じXML処理を通し、位置指定をfont幅補正の後・ページ縮小の前に確定する。
fn prepare_package(prepared: PreparedDocx) -> Result<docx_rs::XMLDocx, ConvertError> {
    let PreparedDocx {
        chart_drawings,
        docx,
        column_frames,
        vertical_tiers,
        mut physical_table_sections,
        header_media,
        compress_punctuation,
        page_frame_rules,
        source_page_count,
        running_heads,
        overlay_texts,
        filled_boxes,
    } = prepared;
    let mut package = crate::section_chrome_package::build(docx)?;
    add_header_media(&mut package, header_media);
    crate::column_frame::apply(&mut package.document, &column_frames)?;
    crate::vertical_pages::apply_columns(
        &mut package.document,
        &vertical_tiers,
        &mut physical_table_sections,
    );
    for header in &mut package.headers {
        crate::vertical_pages::place_header_background_behind_text(header);
    }
    crate::adjacent_tables::separate(&mut package.document);
    for part in std::iter::once(&mut package.document)
        .chain(package.headers.iter_mut())
        .chain(package.footers.iter_mut())
        .chain(std::iter::once(&mut package.footnotes))
    {
        crate::image_anchor::restore_signed_offsets(part);
        crate::vertical_punctuation::strip_markers(part);
    }
    crate::layout_space::preserve_advance(&mut package)?;
    crate::inline_baseline::apply(&mut package)?;
    crate::normal_weight_package::apply(&mut package)?;
    crate::ruby_package::apply(&mut package)?;
    crate::source_chart_package::apply(&mut package.document, chart_drawings)?;
    crate::page_frame_rule_package::apply(&mut package, &page_frame_rules, source_page_count)?;
    crate::landscape_head_boxes::apply(&mut package.document, &running_heads, source_page_count)?;
    crate::filled_boxes::apply(&mut package.document, &filled_boxes)?;
    crate::overlays::apply(&mut package.document, &overlay_texts)?;
    crate::word_page_fit::fit(&mut package)?;
    crate::ruby::apply_to_document_xml(&mut package.document);
    // ルビを組んだ後に詰める（ルビの小さな字の run が段落の字の大きさに混ざらないように）。
    if compress_punctuation {
        crate::vertical_punctuation::compress_horizontal_sections(&mut package.document);
    }
    crate::vertical_comparison_table::apply_section_directions(
        &mut package.document,
        &physical_table_sections,
    );
    crate::at_least_row_margins::apply(&mut package.document)?;
    preserve_source_script_spacing(&mut package.styles)?;
    drop_numbering_mark_properties(&mut package.numberings);
    Ok(package)
}

/// 番号の段落書式から、docx-rsが書く空の段落記号の書式を除く。番号の定義では仕様にない要素になる。
fn drop_numbering_mark_properties(numberings: &mut Vec<u8>) {
    if let Ok(xml) = std::str::from_utf8(numberings) {
        *numberings = xml.replace("<w:rPr /></w:pPr>", "</w:pPr>").into_bytes();
    }
}

/// PDFの字位置から復元した行に、Wordの和文と欧文・数字の自動字間を加えない。
fn preserve_source_script_spacing(styles: &mut Vec<u8>) -> Result<(), ConvertError> {
    // docx-rsの段落既定値には自動字間の設定APIがない。生成した書式へ補う。
    const DEFAULT_PROPERTIES: &[u8] = b"<w:pPrDefault><w:pPr>";
    const DISABLE_SPACING: &[u8] = br#"<w:autoSpaceDE w:val="0" /><w:autoSpaceDN w:val="0" />"#;
    let at = styles
        .windows(DEFAULT_PROPERTIES.len())
        .position(|bytes| bytes == DEFAULT_PROPERTIES)
        .ok_or_else(|| ConvertError::Pack("missing generated paragraph defaults".into()))?
        + DEFAULT_PROPERTIES.len();
    styles.splice(at..at, DISABLE_SPACING.iter().copied());
    crate::word_property_order::rewrite(styles)
}

/// 途中の section の header に置いた図の中身を media に足し、その図を参照する header の
/// 関係の部品を作る（header の部品と関係の部品は同じ順に並ぶ）。
fn add_header_media(package: &mut docx_rs::XMLDocx, header_media: Vec<(String, Vec<u8>)>) {
    use docx_rs::BuildXML;
    if header_media.is_empty() {
        return;
    }
    let ids = header_media
        .iter()
        .map(|(id, _)| id.clone())
        .collect::<Vec<_>>();
    for (index, header) in package.headers.iter().enumerate() {
        let xml = String::from_utf8_lossy(header);
        let used = ids
            .iter()
            .filter(|id| xml.contains(&format!("r:embed=\"{id}\"")))
            .collect::<Vec<_>>();
        if used.is_empty() {
            continue;
        }
        if package.header_rels.len() <= index {
            package
                .header_rels
                .resize(index + 1, docx_rs::HeaderRels::new().build());
        }
        package.header_rels[index] = used
            .into_iter()
            .fold(docx_rs::HeaderRels::new(), |rels, id| {
                rels.add_image(id.clone(), format!("media/{id}.png"))
            })
            .build();
    }
    package.media.extend(header_media);
}

/// Docx オブジェクトをPDF埋め込みfontとともにバイト列へ保存する。
pub(super) fn pack_docx_to_bytes(
    docx: impl Into<PreparedDocx>,
    embedded_fonts: &[ParsedEmbeddedFont],
) -> Result<Vec<u8>, ConvertError> {
    let package = prepare_package(docx.into())?;
    // Stored ZIPの主要payloadを先に予約し、巨大画像でのVec倍増時の同時保持を避ける。
    // その他のXMLやZIP header用に余裕を持たせ、必要なら通常どおり拡張する。
    let capacity = package
        .media
        .iter()
        .try_fold(package.document.len(), |size, (_, bytes)| {
            size.checked_add(bytes.len())
        })
        .and_then(|size| size.checked_add(1024 * 1024))
        .ok_or_else(|| ConvertError::Pack("DOCX package size overflow".into()))?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(capacity)
        .map_err(|error| ConvertError::Pack(error.to_string()))?;
    let mut cursor = Cursor::new(bytes);
    package
        .pack(&mut cursor)
        .map_err(|err| ConvertError::Pack(err.to_string()))?;
    embed_fonts_in_docx_package(cursor.into_inner(), embedded_fonts)
}

/// DOCX packageへ本文で参照したPDF subset fontをOOXML埋め込みfontとして追加する。
fn embed_fonts_in_docx_package(
    docx_bytes: Vec<u8>,
    embedded_fonts: &[ParsedEmbeddedFont],
) -> Result<Vec<u8>, ConvertError> {
    if embedded_fonts.is_empty() {
        return Ok(docx_bytes);
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(docx_bytes))
        .map_err(|err| ConvertError::Pack(err.to_string()))?;
    let mut output = Cursor::new(Vec::new());
    if embed_fonts_in_archive(&mut archive, embedded_fonts, &mut output)? {
        Ok(output.into_inner())
    } else {
        Ok(archive.into_inner().into_inner())
    }
}

/// 使用fontがある場合だけpackageを書き換え、画像等は固定bufferで転送する。
fn embed_fonts_in_archive<R: Read + Seek, W: Write + Seek>(
    archive: &mut zip::ZipArchive<R>,
    embedded_fonts: &[ParsedEmbeddedFont],
    output: W,
) -> Result<bool, ConvertError> {
    let usage = font_usage::read(archive, embedded_fonts)?;
    let space_font = usage.space_family.map(|space_name| ParsedEmbeddedFont {
        bytes: crate::layout_space::font(&space_name),
        font_name: space_name,
    });
    let used_fonts = embedded_fonts
        .iter()
        .zip(usage.source_fonts)
        .filter_map(|(font, used)| used.then_some(font))
        .chain(space_font.iter())
        .collect::<Vec<_>>();
    if used_fonts.is_empty() {
        return Ok(false);
    }
    {
        let mut writer = zip::ZipWriter::new(output);
        let options = zip::write::FileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o644);
        for index in 0..archive.len() {
            let mut entry = archive
                .by_index(index)
                .map_err(|err| ConvertError::Pack(err.to_string()))?;
            let name = entry.name().to_string();
            if name == "word/_rels/fontTable.xml.rels" || name.starts_with("word/fonts/") {
                continue;
            }
            if entry.is_dir() {
                writer
                    .add_directory(name, options)
                    .map_err(|err| ConvertError::Pack(err.to_string()))?;
                continue;
            }
            let modified_xml = if name == "word/fontTable.xml"
                || name == "[Content_Types].xml"
                || usage.aliases.applies_to(index)
            {
                let mut bytes = Vec::new();
                entry
                    .read_to_end(&mut bytes)
                    .map_err(|err| ConvertError::Pack(err.to_string()))?;
                Some(match name.as_str() {
                    "word/fontTable.xml" => {
                        add_embedded_fonts_to_font_table(&bytes, &used_fonts, &usage.aliases)?
                    }
                    "[Content_Types].xml" => add_embedded_font_content_type(&bytes)?,
                    _ => usage.aliases.rewrite(index, &bytes)?,
                })
            } else {
                None
            };
            writer
                .start_file(name, options)
                .map_err(|err| ConvertError::Pack(err.to_string()))?;
            if let Some(bytes) = modified_xml {
                writer
                    .write_all(&bytes)
                    .map_err(|err| ConvertError::Pack(err.to_string()))?;
            } else {
                std::io::copy(&mut entry, &mut writer)
                    .map_err(|err| ConvertError::Pack(err.to_string()))?;
            }
        }

        writer
            .add_directory("word/fonts/", options)
            .map_err(|err| ConvertError::Pack(err.to_string()))?;
        writer
            .start_file("word/_rels/fontTable.xml.rels", options)
            .map_err(|err| ConvertError::Pack(err.to_string()))?;
        writer
            .write_all(embedded_font_relationships_xml(used_fonts.len()).as_bytes())
            .map_err(|err| ConvertError::Pack(err.to_string()))?;
        for (index, font) in used_fonts.iter().enumerate() {
            let key = embedded_font_key(font, index);
            let font_bytes = obfuscate_embedded_font(&font.bytes, &key);
            writer
                .start_file(format!("word/fonts/font{}.odttf", index + 1), options)
                .map_err(|err| ConvertError::Pack(err.to_string()))?;
            writer
                .write_all(&font_bytes)
                .map_err(|err| ConvertError::Pack(err.to_string()))?;
        }
        writer
            .finish()
            .map_err(|err| ConvertError::Pack(err.to_string()))?;
    }
    Ok(true)
}

/// fontTable.xmlへsubset font定義と埋め込みrelationship参照を追加する。
fn add_embedded_fonts_to_font_table(
    font_table_xml: &[u8],
    fonts: &[&ParsedEmbeddedFont],
    aliases: &source_font_names::Aliases<'_>,
) -> Result<Vec<u8>, ConvertError> {
    let mut xml = String::from_utf8(font_table_xml.to_vec())
        .map_err(|err| ConvertError::Pack(err.to_string()))?;
    let mut definitions = String::new();
    for (index, font) in fonts.iter().enumerate() {
        let key = embedded_font_key(font, index);
        let face = crate::embedded_face::Face::read(&font.bytes).unwrap_or_default();
        let family = aliases.get(&font.font_name).unwrap_or(&font.font_name);
        definitions.push_str(&format!(
            r#"<w:font w:name="{}"><w:{} r:id="rIdEmbeddedFont{}" w:fontKey="{}" w:subsetted="{}" /></w:font>"#,
            escape_xml_attribute(family),
            face.slot(),
            index + 1,
            embedded_font_key_guid(&key),
            !face.no_subsetting,
        ));
    }
    let Some(close_pos) = xml.rfind("</w:fonts>") else {
        return Err(ConvertError::Pack(
            "word/fontTable.xml is missing </w:fonts>".to_string(),
        ));
    };
    xml.insert_str(close_pos, definitions.as_str());
    Ok(xml.into_bytes())
}

/// `[Content_Types].xml`へodttfのMIME型を追加する。
fn add_embedded_font_content_type(content_types_xml: &[u8]) -> Result<Vec<u8>, ConvertError> {
    let mut xml = String::from_utf8(content_types_xml.to_vec())
        .map_err(|err| ConvertError::Pack(err.to_string()))?;
    if xml.contains(r#"Extension="odttf""#) {
        return Ok(xml.into_bytes());
    }
    let Some(close_pos) = xml.rfind("</Types>") else {
        return Err(ConvertError::Pack(
            "[Content_Types].xml is missing </Types>".to_string(),
        ));
    };
    xml.insert_str(
        close_pos,
        r#"<Default Extension="odttf" ContentType="application/vnd.openxmlformats-officedocument.obfuscatedFont" />"#,
    );
    Ok(xml.into_bytes())
}

/// fontTable.xml.relsの埋め込みfont relationship群を生成する。
fn embedded_font_relationships_xml(font_count: usize) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    for index in 0..font_count {
        xml.push_str(&format!(
            r#"<Relationship Id="rIdEmbeddedFont{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/font" Target="fonts/font{}.odttf" />"#,
            index + 1,
            index + 1,
        ));
    }
    xml.push_str("</Relationships>");
    xml
}

/// font内容と連番から再現可能な16byteのfont keyを生成する。
fn embedded_font_key(font: &ParsedEmbeddedFont, index: usize) -> [u8; 16] {
    let mut key: [u8; 16] = [
        0x6d, 0x8f, 0x2a, 0x41, 0x73, 0xc5, 0x4e, 0x90, 0xa7, 0x19, 0x5b, 0xe3, 0x0c, 0xd4, 0x86,
        0xf2,
    ];
    for (offset, byte) in font
        .font_name
        .bytes()
        .chain(font.bytes.iter().copied())
        .enumerate()
    {
        let slot = offset % key.len();
        key[slot] = key[slot]
            .rotate_left(((offset + index) % 7 + 1) as u32)
            .wrapping_add(byte)
            ^ (offset as u8).wrapping_mul(31);
    }
    key[6] = (key[6] & 0x0f) | 0x40;
    key[8] = (key[8] & 0x3f) | 0x80;
    key
}

/// 16byte font keyをOOXMLのGUID文字列表現へ変換する。
fn embedded_font_key_guid(key: &[u8; 16]) -> String {
    format!(
        "{{{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        key[0],
        key[1],
        key[2],
        key[3],
        key[4],
        key[5],
        key[6],
        key[7],
        key[8],
        key[9],
        key[10],
        key[11],
        key[12],
        key[13],
        key[14],
        key[15],
    )
}

/// OOXML仕様に従いfont先頭32byteをfont keyの逆順byteでXORする。
fn obfuscate_embedded_font(font_bytes: &[u8], key: &[u8; 16]) -> Vec<u8> {
    let mut bytes = font_bytes.to_vec();
    for index in 0..bytes.len().min(32) {
        bytes[index] ^= key[15 - index % key.len()];
    }
    bytes
}

/// XML属性値として危険な文字をentityへ変換する。
fn escape_xml_attribute(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// ファイル変換では梱包済みZIP全体をVecへ保持せず、削除保証付き一時ファイルへ保存する。
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn pack_docx_to_file(
    docx: impl Into<PreparedDocx>,
    embedded_fonts: &[ParsedEmbeddedFont],
) -> Result<std::fs::File, ConvertError> {
    use std::io::{BufReader, BufWriter};
    let mut output = BufWriter::new(tempfile::tempfile()?);
    let package = prepare_package(docx.into())?;
    package
        .pack(&mut output)
        .map_err(|err| ConvertError::Pack(err.to_string()))?;
    let file = output
        .into_inner()
        .map_err(|err| ConvertError::Io(err.into_error()))?;
    let mut file = if embedded_fonts.is_empty() {
        file
    } else {
        let mut archive = zip::ZipArchive::new(BufReader::new(file))
            .map_err(|err| ConvertError::Pack(err.to_string()))?;
        let mut output = BufWriter::new(tempfile::tempfile()?);
        if embed_fonts_in_archive(&mut archive, embedded_fonts, &mut output)? {
            output
                .into_inner()
                .map_err(|err| ConvertError::Io(err.into_error()))?
        } else {
            archive.into_inner().into_inner()
        }
    };
    file.rewind()?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::{Docx, Header, Paragraph, Pic, Run, Section};

    /// ヘッダーに置いた背景画像だけを本文の背面へ回す。
    #[test]
    fn marked_header_picture_goes_behind_the_body() {
        let background = Pic::new_with_dimensions(vec![1, 2, 3], 1, 1)
            .floating()
            .relative_height(crate::vertical_pages::HEADER_BACKGROUND_MARK)
            .overlapping();
        let foreground = Pic::new_with_dimensions(vec![4, 5, 6], 1, 1)
            .floating()
            .relative_height(crate::vertical_pages::FLOATING_PICTURE_MARK)
            .overlapping();
        let docx = Docx::new().header(
            Header::new().add_paragraph(
                Paragraph::new()
                    .add_run(Run::new().add_image(background))
                    .add_run(Run::new().add_image(foreground)),
            ),
        );
        let package = prepare_package(docx.into()).unwrap();
        let header = std::str::from_utf8(&package.headers[0]).unwrap();
        let anchors: Vec<_> = header
            .split("<wp:anchor ")
            .skip(1)
            .map(|anchor| anchor.split_once('>').unwrap().0)
            .collect();
        assert_eq!(anchors.len(), 2);
        assert!(anchors[0].contains(r#"allowOverlap="1" behindDoc="1""#));
        assert!(anchors[0].contains(r#"relativeHeight="190517""#));
        assert!(anchors[1].contains(r#"allowOverlap="0" behindDoc="0""#));
    }

    /// 途中の section の header の図は、その header の関係の部品と media に登録する。
    #[test]
    fn intermediate_section_header_pictures_get_relationships_and_media() {
        let mut picture = Pic::new_with_dimensions(vec![1, 2, 3], 1, 1);
        picture.id = "rIdSectionHeaderImage1".into();
        picture.image.clear();
        let header =
            Header::new().add_paragraph(Paragraph::new().add_run(Run::new().add_image(picture)));
        let docx = Docx::new()
            .add_section(
                Section::new()
                    .header(header)
                    .add_paragraph(Paragraph::new()),
            )
            .add_paragraph(Paragraph::new());
        let mut package = docx.build();
        add_header_media(
            &mut package,
            vec![("rIdSectionHeaderImage1".into(), vec![1, 2, 3])],
        );
        let rels = String::from_utf8(package.header_rels[0].clone()).unwrap();
        assert!(rels.contains(
            r#"Id="rIdSectionHeaderImage1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/rIdSectionHeaderImage1.png""#
        ));
        assert!(
            package
                .media
                .iter()
                .any(|(id, bytes)| id == "rIdSectionHeaderImage1" && bytes == &[1, 2, 3])
        );
    }
}
