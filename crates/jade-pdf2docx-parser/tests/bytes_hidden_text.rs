//! Pdfiumを使わないbytes入力で、後から塗られて見えない文字を本文に残さないことを確認する。
#[path = "support/page_attribute_pdf.rs"]
#[allow(dead_code)]
mod page_attribute_pdf;

use jade_pdf2docx_parser::parse_pdf_bytes;
use page_attribute_pdf::{pages, pdf, stream};

/// 基線(100, 50)の「Visible」と(100, 150)の「Secret」。1文字の幅は7.2pt。
const TEXT: &str = "BT /F 12 Tf 100 50 Td (Visible) Tj 0 100 Td (Secret) Tj ET";

/// 命令列だけを変えた1ページ目の文字をつないで返す。
fn text_of(content: &str) -> String {
    let mut objects = pages(
        "/MediaBox [0 0 300 300] /Resources << /Font << /F 8 0 R >> \
         /XObject << /Im 7 0 R /Mask 9 0 R >> \
         /ExtGState << /Plain << /ca 1 /BM /Normal >> /Half << /ca 0.5 >> \
         /Multiply << /BM /Multiply >> >> >>",
    );
    objects[4] = stream(content);
    objects[5] = stream("");
    let image = |extra: &str| {
        format!(
            "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray {extra} /Length 1 >>\nstream\n@\nendstream"
        )
    };
    objects[6] = image("");
    objects[7] = format!(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths [{}] >>",
        "600 ".repeat(95)
    );
    objects[8] = image("/SMask 7 0 R");
    parse_pdf_bytes("memory.pdf", &pdf(&objects))
        .unwrap()
        .text_elements
        .iter()
        .map(|element| element.text.as_str())
        .collect()
}

/// 不透明と分かる矩形や画像に隠れた文字だけが消える。
#[test]
fn covered_text_is_removed() {
    for (cover, expected) in [
        ("0 g 95 145 60 20 re f", "Visible"),
        (
            "q /Plain gs 1 0 0 1 95 145 cm 1 0 0 rg 0 0 60 20 re f Q",
            "Visible",
        ),
        ("q 90 140 100 40 re W n 0 g 0 0 300 300 re f Q", "Visible"),
        ("q 60 0 0 20 95 145 cm /Im Do Q", "Visible"),
        // 後ろの3文字だけが隠れる。
        ("0 g 121 145 60 20 re f", "VisibleSec"),
    ] {
        assert_eq!(text_of(&format!("{TEXT} {cover}")), expected, "{cover}");
    }
}

/// 見えている文字と、隠れていると言い切れない文字は残る。
#[test]
fn text_that_may_show_is_kept() {
    for cover in [
        // 透明・合成・透明な画素のある画像・表示を切り替えられる内容。
        "/Half gs 0 g 95 145 60 20 re f",
        "/Multiply gs 1 1 0 rg 95 145 60 20 re f",
        "/Unknown gs 0 g 95 145 60 20 re f",
        "q 60 0 0 20 95 145 cm /Mask Do Q",
        "/OC /Layer BDC 0 g 95 145 60 20 re f EMC",
        "/Pattern cs /P scn 95 145 60 20 re f",
        // 切り抜き・穴・枠線・取消線・傾き・下半分だけの塗り。
        "q 0 0 50 50 re W n 0 g 95 145 60 20 re f Q",
        "q 0 0 m 50 0 l 0 50 l h W n 0 g 95 145 60 20 re f Q",
        "0 g 80 130 100 50 re 95 145 60 20 re f*",
        "0 g 80 130 100 50 re 155 145 -60 20 re f",
        "95 145 60 20 re S",
        "0 g 95 153 60 1 re f",
        "q .9 .1 -.1 .9 95 145 cm 0 g 0 0 60 20 re f Q",
        "0 g 95 145 60 9 re f",
        // スキャンしたページの画像の下の、認識した文字。
        "q 300 0 0 300 0 0 cm /Im Do Q",
    ] {
        let text = text_of(&format!("{TEXT} {cover}"));
        assert_eq!(text, "VisibleSecret", "{cover}");
    }
    // 文字より先に塗った背景。
    assert_eq!(
        text_of(&format!("1 1 0 rg 95 145 60 20 re f 0 g {TEXT}")),
        "VisibleSecret"
    );
}
