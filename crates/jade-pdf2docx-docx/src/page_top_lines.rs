//! ページの上端より上に置いた行（横長のページの柱）の、本文の流れの中の上端。
use super::*;

/// 本文の流れで `line` が始まる位置。
///
/// 横長のページの柱は、本文の上に 1 行分の空きがあればページの上端の少し上（字の並びのずれの分まで）に、
/// 無ければ 1 行分上に置かれる（[`vertical_pages::place_landscape_running_heads`]）。Word は最初の段落を
/// ページの上端から組むので、1 行分上のまま次の行までの空きを測ると、本文が 1 行分下がる
/// （官報 0809）。字の大きさの半分を超えて上にある行はページの上端から測る。少し上の行はその位置のまま
/// 測る（上端から測ると、本文が原本より高くなる文書が増える）。
pub(super) fn flow_top(line: &StructuredTextLine, page_top: f32) -> f32 {
    if line.top_y > page_top + structured_line_max_font_size(line) / 2.0 {
        page_top
    } else {
        line.top_y
    }
}

/// 文字の箱の下端がbaselineにあるとき、最初の行を下げる幅（pt）。
///
/// 固定の行の高さでは、行の上端から字の大きさの8割の位置にbaselineが来る。箱の下端がbaselineの
/// 字は、箱の上端を行の上端にすると残りの2割だけ高く組まれる。表や画像のあるページでは、
/// それらの位置を動かさないよう補わない。
pub(super) fn baseline_box_adjustment(
    parsed: &ParsedDocument,
    page: &ParsedPage,
    tables: &[PositionedTable],
    top_y: f32,
) -> f32 {
    if page.rotation.rem_euclid(360) != 0
        || tables.iter().any(|table| table.page == page.page_number)
        || parsed
            .image_elements
            .iter()
            .any(|image| image.page == page.page_number && !image.floating)
    {
        return 0.0;
    }
    parsed
        .text_elements
        .iter()
        .find(|element| {
            element.page == page.page_number
                && !element.text.trim().is_empty()
                && (element.bounds.y1 - top_y).abs() <= 0.05
        })
        .filter(|element| {
            let (bounds, size) = (element.bounds, element.font_size);
            element
                .baseline_y
                .is_some_and(|baseline| (baseline - bounds.y0).abs() <= 0.01 * size)
                && (bounds.y1 - bounds.y0 - size).abs() <= 0.01 * size
        })
        .map_or(0.0, |element| 0.2 * element.font_size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read};

    /// 595pt の高さの横長のページに、上端が `head_top` の 12pt の柱と、上端が 548pt の本文を置いて
    /// 変換し、本文の段落前の空き（twips）を返す。
    fn gap_below_head(head_top: f32) -> u32 {
        let text = |body: &str, size: f32, x0: f32, x1: f32, y1: f32| ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0: y1 - size,
                x1,
                y1,
            },
            font_size: size,
            font_name: None,
            fill_color: None,
            text: body.into(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        let mut parsed = ParsedDocument {
            quality: QualityReport::default(),
            path: std::path::PathBuf::new(),
            byte_len: 0,
            header: "%PDF-1.4".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 4 },
            page_count: 1,
            pages: vec![ParsedPage {
                page_number: 0,
                width: 595.0,
                height: 842.0,
                rotation: 270,
            }],
            graphics: Vec::new(),
            fills: Vec::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            text_elements: vec![
                text("令和８年10月９日金曜日", 12.0, 90.0, 222.0, head_top),
                text(
                    "九平成二十一年総務省告示第二百七十三号",
                    8.0,
                    61.4,
                    213.4,
                    548.0,
                ),
            ],
            source_diagonals: Vec::new(),
        };
        let docx =
            build_structured_docx_from_owned_images(&mut parsed, &None, &[], &Default::default())
                .unwrap();
        let bytes = pack_docx_to_bytes(docx, &[]).unwrap();
        let mut xml = String::new();
        zip::ZipArchive::new(Cursor::new(bytes))
            .unwrap()
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        let paragraph = xml
            .split("<w:p ")
            .find(|paragraph| paragraph.contains("九平成"))
            .unwrap();
        let value = paragraph.split("w:before=\"").nth(1).unwrap();
        value[..value.find('"').unwrap()].parse().unwrap()
    }

    /// 丸ごとページの上に置いた柱（官報 0809）は、Word ではページの上端から組まれる。本文の前の
    /// 空きは、ページの上端から柱の 1 行を引いた残り（595 - 12 - 548 = 35pt）で、1 行分広げない。
    #[test]
    fn a_head_wholly_above_the_page_is_measured_from_the_page_top() {
        assert_eq!(gap_below_head(607.0), 700);
    }

    /// 上端の少し上に置いた柱は、置いた位置から測る（598.2 - 12 - 548 = 38.2pt）。
    #[test]
    fn a_head_slightly_above_the_page_keeps_its_own_position() {
        assert_eq!(gap_below_head(598.2), 764);
    }
}
