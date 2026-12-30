//! pure Rust 抽出と文字数が合わず Pdfium の文字片を使うページでも、一つの文字片へつないだ描画の
//! 始まり（表の行を一つの TJ に組み、欄ごとに少し空けた字の位置）が分かることを確認する。
#![cfg(not(target_arch = "wasm32"))]

use jade_pdf2docx_parser::{ParseOptions, parse_pdf_for_word_with_spacing};

mod support;
use support::paths::temp_file_path;

/// 正確な xref を持つ、1 ページの PDF を作る。
fn page_pdf(rotation: i32, content: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Rotate {rotation} /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    let mut source = "%PDF-1.4\n".to_owned();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(source.len());
        source.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let xref = source.len();
    source.push_str("xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets {
        source.push_str(&format!("{offset:010} 00000 n \n"));
    }
    source.push_str(&format!(
        "trailer << /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    ));
    source.into_bytes()
}

/// 一つの TJ の中で 3pt 空けて続く「NN」「EE」の描画（欄の間の空き）。NUL 文字は pure Rust 抽出と
/// Pdfium で文字数を食い違わせ、ページを Pdfium の文字片で組む経路にする。
/// `/Rotate 270` では、表示座標で左から右へ読む横書きになるように用紙へ回して描く。
fn content(rotation: i32) -> &'static str {
    if rotation == 270 {
        "BT /F1 10 Tf 0 -1 1 0 150 250 Tm [(NN) -300 (EE)] TJ ET BT /F1 10 Tf 50 50 Td (\\000) Tj ET"
    } else {
        "BT /F1 10 Tf 50 150 Td [(NN) -300 (EE)] TJ ET BT /F1 10 Tf 50 50 Td (\\000) Tj ET"
    }
}

/// Pdfium の文字片でも、空けて描いた描画の始まり（字の位置と左端の x）を記録する。
#[test]
fn native_fragments_keep_spaced_draw_starts() {
    for rotation in [0, 270] {
        let path = temp_file_path(&format!("native_draw_starts_{rotation}"));
        std::fs::write(&path, page_pdf(rotation, content(rotation))).unwrap();
        let (parsed, spacing) =
            parse_pdf_for_word_with_spacing(&path, &ParseOptions::default()).unwrap();
        let _ = std::fs::remove_file(&path);
        let element = parsed
            .text_elements
            .iter()
            .find(|element| element.text.contains("NN"))
            .unwrap_or_else(|| panic!("{rotation}: {:?}", parsed.text_elements));
        assert!(
            element.bounds.x1 - element.bounds.x0 > element.bounds.y1 - element.bounds.y0,
            "{rotation}: {element:?}"
        );
        let starts = spacing
            .draw_starts(element)
            .unwrap_or_else(|| panic!("{rotation}: no draw starts for {element:?}"));
        let chars = element.text.chars().collect::<Vec<_>>();
        let second = starts
            .iter()
            .find(|(offset, _)| *offset > 0)
            .unwrap_or_else(|| panic!("{rotation}: {starts:?}"));
        assert_eq!(starts[0], (0, element.bounds.x0), "{rotation}");
        assert_eq!(chars[second.0 as usize], 'E', "{rotation}: {starts:?}");
        // 「NN」の送り（Helvetica の N は 0.722em）と 3pt の空きの後ろ。
        let expected = element.bounds.x0 + 2.0 * 7.22 + 3.0;
        assert!(
            (second.1 - expected).abs() < 1.0,
            "{rotation}: {starts:?} {element:?}"
        );
        assert_eq!(starts.len(), 2, "{rotation}: {starts:?}");
    }
}

/// Pdfium の文字片の字ごとの原点を、字の位置と表示座標で記録する。原点の間隔は字の送りと同じ。
#[test]
fn native_fragments_keep_glyph_origins() {
    for rotation in [0, 270] {
        let path = temp_file_path(&format!("native_glyph_origins_{rotation}"));
        std::fs::write(&path, page_pdf(rotation, content(rotation))).unwrap();
        let (parsed, spacing) =
            parse_pdf_for_word_with_spacing(&path, &ParseOptions::default()).unwrap();
        let _ = std::fs::remove_file(&path);
        let element = parsed
            .text_elements
            .iter()
            .find(|element| element.text.contains("NN"))
            .unwrap();
        let origins = spacing.glyph_origins(element).unwrap();
        let offsets = origins.iter().map(|(offset, _)| *offset);
        let inked = (0u32..).zip(element.text.chars());
        let inked = inked.filter(|(_, ch)| !ch.is_whitespace());
        assert!(offsets.eq(inked.map(|(offset, _)| offset)), "{origins:?}");
        // 「NN」の送り（Helvetica の N は 0.722em）と、3pt の空き。
        let starts = origins.iter().map(|(_, at)| at.x0).collect::<Vec<_>>();
        for (index, expected) in [(1, 7.22), (2, 2. * 7.22 + 3.)] {
            let advance = starts[index] - starts[0];
            assert!((advance - expected).abs() < 0.1, "{rotation}: {starts:?}");
        }
        let mut moved = element.clone();
        moved.bounds.x0 += 1.;
        assert!(spacing.glyph_origins(&moved).is_none());
    }
}
