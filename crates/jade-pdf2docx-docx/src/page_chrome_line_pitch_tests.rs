//! 小さい原本footerがWordの既定行高で本文の末尾を押し出さない回帰。
use super::*;

/// 同じ実測em矩形と既知baselineを持つfooterだけ、指定した原本字高へ変える。
fn source_with_footer_size(size: f32) -> ParsedDocument {
    let mut parsed = source_with_chrome(190., 350.);
    for text in &mut parsed.text_elements {
        if text.text == "RUNNING FOOTER" {
            text.font_size = size;
            text.bounds.y1 = text.bounds.y0 + size;
        }
    }
    parsed
}

/// 原本で確認済みのfooter行高を明示し、本文の余白やheader行高は変えない。
#[test]
fn verified_native_footer_uses_its_source_em_line_height() {
    for (size, twips) in [(8., "160"), (9.5, "190"), (12., "240")] {
        let parts = parts(source_with_footer_size(size));
        let section = parts["word/document.xml"]
            .split("<w:sectPr")
            .nth(1)
            .unwrap()
            .split("</w:sectPr>")
            .next()
            .unwrap();
        let footer = chrome_part(&parts, section, b"footerReference").unwrap();
        assert_eq!(
            attribute(footer, b"spacing", b"w:line").as_deref(),
            Some(twips)
        );
        assert_eq!(
            attribute(footer, b"spacing", b"w:lineRule").as_deref(),
            Some("exact")
        );
        assert_eq!(
            attribute(footer, b"spacing", b"w:before").as_deref(),
            Some("0")
        );
        assert_eq!(
            attribute(footer, b"spacing", b"w:after").as_deref(),
            Some("0")
        );
        assert_eq!(number(section, b"pgMar", b"w:left"), 1920.);
        let header = chrome_part(&parts, section, b"headerReference").unwrap();
        assert!(attribute(header, b"spacing", b"w:line").is_none());
    }
}

/// baselineが不明か矩形が切れているfooterを、原本のem高であると扱わない。
#[test]
fn footer_without_a_verified_em_box_keeps_natural_line_height() {
    for clipped in [false, true] {
        let mut parsed = source_with_footer_size(8.);
        for text in &mut parsed.text_elements {
            if text.text == "RUNNING FOOTER" {
                if clipped {
                    text.bounds.y1 -= 0.25;
                } else {
                    text.baseline_y = None;
                }
            }
        }
        let parts = parts(parsed);
        let footers = parts
            .iter()
            .filter(|(name, xml)| name.starts_with("word/footer") && xml.contains("RUNNING FOOTER"))
            .collect::<Vec<_>>();
        assert!(!footers.is_empty());
        for (_, footer) in footers {
            assert!(attribute(footer, b"spacing", b"w:line").is_none());
        }
    }
}
