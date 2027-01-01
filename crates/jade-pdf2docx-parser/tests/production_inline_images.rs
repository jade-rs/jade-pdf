//! 本文に直接書かれた画像と、その後ろの内容をファイル経路で復元する。
use jade_pdf2docx_parser::{ParsedDocument, QualityIssue, parse_pdf};
#[path = "support/page_attribute_pdf.rs"]
mod page_attribute_pdf;
use page_attribute_pdf::{pages, pdf, stream};

/// 画像の後ろにも本文と罫線があるページ本文。
const CONTENT: &str = "q 20 0 0 10 30 40 cm BI /W 2 /H 1 /BPC 8 /CS /RGB /F /AHx ID FF000000FF00> EI Q BT /F 12 Tf 10 70 Td (After image) Tj ET 1 w 10 20 m 90 20 l S";

/// 一時ファイルを通し、終了時に必ず削除する。
fn parse(name: &str, bytes: &[u8]) -> ParsedDocument {
    let path =
        std::env::temp_dir().join(format!("jade-pdf2docx-{name}-{}.pdf", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    let parsed = parse_pdf(&path);
    std::fs::remove_file(&path).unwrap();
    parsed.unwrap()
}

/// 本文を持つ二ページ文書を作る。FormはページのFontと独立した資源を持つ。
fn document(page: &str, form: &str) -> Vec<u8> {
    let mut objects = pages(
        "/MediaBox [0 0 100 100] /Resources << /Font << /F 8 0 R >> /XObject << /Fm 7 0 R >> >>",
    );
    objects[4] = stream(page);
    objects[5] = stream("");
    objects[6] = format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 100 100] /Resources << /Font << /F 8 0 R >> >> /Length {} >>\nstream\n{form}\nendstream",
        form.len()
    );
    objects[7] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into();
    pdf(&objects)
}

/// 画像と後続の本文がそろい、未対応の警告を残さない。
fn assert_complete(parsed: &ParsedDocument) {
    assert!(parsed.text_preview.contains("After image"));
    assert_eq!(parsed.image_elements.len(), 1, "{:?}", parsed.quality);
    let image = &parsed.image_elements[0];
    assert_eq!((image.bounds.x0, image.bounds.x1), (30.0, 50.0));
    assert!(
        !parsed
            .quality
            .issues
            .iter()
            .any(|issue| matches!(issue, QualityIssue::UnsupportedInlineImage { .. })),
        "{:?}",
        parsed.quality
    );
}

/// ページ本文の画像を取り出し、後続の描画も続けて読む。
#[test]
fn page_inline_image_and_following_content_are_kept() {
    let parsed = parse("inline-page", &document(CONTENT, ""));
    assert_complete(&parsed);
    assert!(!parsed.graphics.is_empty());
}

/// Form本文の画像も同じように取り出す。
#[test]
fn form_inline_image_and_following_content_are_kept() {
    assert_complete(&parse("inline-form", &document("/Fm Do", CONTENT)));
}

/// 境界を確定できない画像は、元の文書のまま警告を残す。
#[test]
fn unterminated_inline_image_keeps_its_warning() {
    let parsed = parse("inline-broken", &document("BI /W 2 /H 1 ID abc", ""));
    assert!(
        parsed
            .quality
            .issues
            .contains(&QualityIssue::UnsupportedInlineImage { page: 0 })
    );
}

/// 本文の長さと画像の数の積では展開量を数えず、画像の多いページも変換する。
#[test]
fn many_inline_images_are_not_charged_for_the_whole_page() {
    let image = "q 2 0 0 2 30 40 cm BI /W 1 /H 1 /BPC 8 /CS /G /F /AHx ID 00> EI Q\n";
    let padding = "0 0 m 1 1 l S\n".repeat(1_500);
    let content = format!("{padding}{}", image.repeat(40));
    let path = std::env::temp_dir().join(format!("jade-pdf2docx-many-{}.pdf", std::process::id()));
    std::fs::write(&path, document(&content, "")).unwrap();
    let limits = jade_pdf2docx_parser::ParseLimits {
        max_total_decoded_bytes: 20 * content.len() as u64,
        ..Default::default()
    };
    let parsed = jade_pdf2docx_parser::parse_pdf_with_limits(&path, &limits);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(parsed.unwrap().image_elements.len(), 40);
}
