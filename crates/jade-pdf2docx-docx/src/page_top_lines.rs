//! ページの上端より上に置いた行（横長のページの柱）を、Word が組む位置から測る。
use super::*;

/// 本文の流れは最初の段落を本文の上端から組むので、上端より上に置いた行もそこから始まる。
/// 次の行との空きはその位置から測る（上端より上のまま測ると、上に出た分だけ次の行から
/// ページの全体が下がる。官報 0688 の柱は 3pt 上に出ていた）。
pub(super) fn from_page_top(mut line: StructuredTextLine, page_height: f32) -> StructuredTextLine {
    line.top_y = line.top_y.min(page_height);
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read};

    /// 字を 1 つの要素にする（回したページの表示座標）。
    fn text(body: &str, size: f32, x0: f32, x1: f32, y1: f32) -> ParsedTextElement {
        ParsedTextElement {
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
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 横長に回した 1 ページの解析結果（表示の高さは 595pt）。
    fn landscape(text_elements: Vec<ParsedTextElement>) -> ParsedDocument {
        ParsedDocument {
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
            text_elements,
            source_diagonals: Vec::new(),
        }
    }

    /// 本文の行の段落前の空き（twips）。
    fn before_of(parsed: &mut ParsedDocument, body: &str) -> u32 {
        let docx = build_structured_docx_from_owned_images(parsed, &None, &[], &Default::default())
            .unwrap();
        let bytes = pack_docx_to_bytes(docx, &[]).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        zip.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        let paragraph = xml
            .split("<w:p ")
            .find(|paragraph| paragraph.contains(body))
            .unwrap();
        let value = paragraph.split("w:before=\"").nth(1).unwrap();
        value[..value.find('"').unwrap()].parse().unwrap()
    }

    /// 柱の行は上端の上に出ていても Word ではページの上端から組むので、本文の最初の行の前の
    /// 空きは、ページの上端から柱の 1 行（12pt）を引いた残りになる。本文は原本の位置に来る。
    #[test]
    fn a_line_above_the_page_top_is_measured_from_the_page_top() {
        let mut parsed = landscape(vec![
            text("令和８年10月９日金曜日", 12.0, 90.0, 222.0, 598.2),
            text(
                "九平成二十一年総務省告示第二百七十三号",
                8.0,
                61.4,
                213.4,
                548.0,
            ),
        ]);
        // 595 - 12 - 548 = 35pt。
        assert_eq!(before_of(&mut parsed, "九平成"), 700);
    }
}
