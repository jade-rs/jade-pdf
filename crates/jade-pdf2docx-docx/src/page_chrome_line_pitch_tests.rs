//! 小さい原本footerがWordの既定行高で本文の末尾を押し出さない回帰。
use super::*;
use proptest::prelude::*;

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

/// 同じ字列・書式でも行高の証拠が異なるfooterを、同じsectionへ統合しない。
#[test]
fn identical_footer_text_does_not_share_an_unverified_line_height() {
    let mut parsed = source_with_footer_size(8.);
    for text in &mut parsed.text_elements {
        if text.page == 1 && text.text == "RUNNING FOOTER" {
            text.baseline_y = None;
        }
    }
    let parts = parts(parsed);
    let sections = parts["word/document.xml"]
        .split("<w:sectPr")
        .skip(1)
        .map(|s| s.split("</w:sectPr>").next().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        sections.len(),
        2,
        "different verified heights need separate sections"
    );
    let known = chrome_part(&parts, sections[0], b"footerReference").unwrap();
    let unknown = chrome_part(&parts, sections[1], b"footerReference").unwrap();
    assert!(known.contains("RUNNING FOOTER") && unknown.contains("RUNNING FOOTER"));
    assert_eq!(
        attribute(known, b"spacing", b"w:line").as_deref(),
        Some("160")
    );
    assert!(attribute(unknown, b"spacing", b"w:line").is_none());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 原本の字高と上下位置が変わっても、footerの文字・位置を保ち、その行高だけを明示する。
    #[test]
    fn footer_line_pitch_preserves_source_ownership_under_vertical_transforms(
        half_points in 8u16..=32,
        shift in 0u8..=16,
    ) {
        let size = f32::from(half_points) / 2.;
        let mut parsed = source_with_footer_size(size);
        for text in &mut parsed.text_elements {
            if text.text == "RUNNING FOOTER" {
                text.bounds.y0 += f32::from(shift);
                text.bounds.y1 += f32::from(shift);
                text.baseline_y = text.baseline_y.map(|y| y + f32::from(shift));
            }
        }
        let parts = parts(parsed);
        let section = parts["word/document.xml"].split("<w:sectPr").nth(1).unwrap().split("</w:sectPr>").next().unwrap();
        let footer = chrome_part(&parts, section, b"footerReference").unwrap();
        prop_assert!(footer.contains("RUNNING FOOTER"));
        prop_assert!(!parts["word/document.xml"].contains("RUNNING FOOTER"));
        prop_assert_eq!(number(footer, b"spacing", b"w:line"), f64::from(half_points * 10));
        prop_assert_eq!(number(section, b"pgMar", b"w:footer"), f64::from(31 + u16::from(shift)) * 20.);
        prop_assert!((word_anchor(footer, section) / 20. - 270.).abs() <= 0.025);
    }
}
