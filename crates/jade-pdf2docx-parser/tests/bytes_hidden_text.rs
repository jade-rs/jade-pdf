//! Pdfiumを使わないbytes入力で、後から塗られて見えない文字を本文に残さないことを確認する。
#[path = "support/page_attribute_pdf.rs"]
#[allow(dead_code)]
mod page_attribute_pdf;

use jade_pdf2docx_parser::{ParsedFillElement, parse_pdf_bytes};
use page_attribute_pdf::{pages, pdf, stream};

/// 基線(100, 50)の「Visible」と(100, 150)の「Secret」。1文字の幅は7.2pt。
const TEXT: &str = "BT /F 12 Tf 100 50 Td (Visible) Tj 0 100 Td (Secret) Tj ET";

/// 命令列だけを変えた1ページ目の文字をつないで返す。
fn text_of(content: &str) -> String {
    parse(content, "", "").0
}

/// 1ページ目の命令列、部品`Fm`の命令列、注釈を指定して、文字と塗りを返す。
fn parse(content: &str, part: &str, annotation: &str) -> (String, Vec<ParsedFillElement>) {
    parse_from("", content, part, annotation)
}

/// 作成ソフトの名前も指定して、文字と塗りを返す。
fn parse_from(
    producer: &str,
    content: &str,
    part: &str,
    annotation: &str,
) -> (String, Vec<ParsedFillElement>) {
    let mut objects = pages(
        "/MediaBox [0 0 300 300] /Resources << /Font << /F 8 0 R >> \
         /XObject << /Im 7 0 R /Mask 9 0 R /Fm 10 0 R /Loop 11 0 R >> \
         /ExtGState << /Plain << /ca 1 /BM /Normal >> /Half << /ca 0.5 >> \
         /Multiply << /BM /Multiply >> >> >>",
    );
    objects[2] = format!("<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [{annotation}] >>");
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
    let form = |content: &str| {
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 200 200] /Length {} >>\nstream\n{content}\nendstream",
            content.len() + 1
        )
    };
    objects.push(form(part));
    objects.push(form("/Loop Do"));
    objects.push(format!("<< /Producer ({producer}) >>"));
    let parsed = parse_pdf_bytes("memory.pdf", &pdf(&objects)).unwrap();
    let text = parsed
        .text_elements
        .iter()
        .map(|element| element.text.as_str())
        .collect();
    (text, parsed.fills)
}

/// 半透明の図を下の文字ごと画像に焼き込むソフトのPDFでは、画像の下の文字を残し、塗りの下の文字は消す。
#[test]
fn text_baked_into_images_is_kept() {
    const PRINTER: &str = "Microsoft: Print To PDF";
    let image = format!("{TEXT} q 60 0 0 20 95 145 cm /Im Do Q");
    assert_eq!(parse_from(PRINTER, &image, "", "").0, "VisibleSecret");
    assert_eq!(parse_from("Other", &image, "", "").0, "Visible");
    let fill = format!("{TEXT} 0 g 95 145 60 20 re f");
    assert_eq!(parse_from(PRINTER, &fill, "", "").0, "Visible");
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
        // 曲線・斜めの辺・傾いた画像・穴のない偶奇規則・曲線の切り抜き。
        (
            "0 g 60 155 m 60 220 190 220 190 155 c 190 90 60 90 60 155 c f",
            "Visible",
        ),
        ("0 g 50 120 m 250 120 l 125 280 l f", "Visible"),
        ("q 100 20 -20 60 90 115 cm /Im Do Q", "Visible"),
        ("0 g 95 145 60 20 re 200 145 20 20 re f*", "Visible"),
        (
            "q 60 155 m 60 220 190 220 190 155 c 190 90 60 90 60 155 c W n 0 g 0 0 300 300 re f Q",
            "Visible",
        ),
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
        "q .7 .7 -.7 .7 125 145 cm 0 g 0 0 10 10 re f Q",
        "0 g 50 120 m 250 120 l 125 280 l 60 110 200 180 re f*",
        "q 125 155 m 125 156 126 156 126 155 c W n 0 g 0 0 300 300 re f Q",
        // 中で呼び出しが循環する部品。
        "/Loop Do",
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

/// 部品の中の塗りと文字も、描画の順に調べる。
#[test]
fn text_and_covers_inside_forms_are_ordered() {
    let secret = "BT /F 12 Tf 100 150 Td (Secret) Tj ET";
    let cover = "0 g 95 145 60 20 re f";
    for (page, part, expected) in [
        // 部品の塗りが、ページの文字を隠す。
        (format!("{TEXT} /Fm Do"), cover.to_string(), "Visible"),
        // ページの塗りが、部品の文字を隠す。
        (format!("/Fm Do {cover}"), secret.to_string(), ""),
        // 部品の中で隠れる。
        ("/Fm Do".into(), format!("{secret} {cover}"), ""),
        // 塗りの後に描いた文字、位置の違う部品、半透明の部品では隠れない。
        ("/Fm Do".into(), format!("{cover} {secret}"), "Secret"),
        (format!("{cover} /Fm Do"), secret.to_string(), "Secret"),
        (
            format!("{secret} q 1 0 0 1 0 -90 cm /Fm Do Q"),
            cover.to_string(),
            "Secret",
        ),
        (
            format!("{secret} /Half gs /Fm Do"),
            cover.to_string(),
            "Secret",
        ),
        // 部品の範囲（BBox）の外は塗られない。
        (
            format!("{secret} q 1 0 0 1 -100 0 cm /Fm Do Q"),
            "0 g 0 0 300 300 re f".into(),
            "Secret",
        ),
    ] {
        assert_eq!(parse(&page, &part, "").0, expected, "{page} / {part}");
    }
}

/// 注釈に隠れた文字を除いて同じ位置の図形を置き、印を付けるだけの注釈や表示しない注釈では残す。
#[test]
fn annotations_hide_text() {
    let annotation = |kind: &str, extra: &str| {
        format!(
            "<< /Type /Annot /Subtype /{kind} /Rect [95 145 155 165] /AP << /N 10 0 R >> {extra} >>"
        )
    };
    let paint = "1 0 0 rg 0 0 200 200 re f";
    let (text, fills) = parse(TEXT, paint, &annotation("Square", "/F 4"));
    assert_eq!(text, "Visible");
    assert_eq!(fills.len(), 1);
    assert_eq!(fills[0].color, "FF0000");
    assert!(fills[0].over_text);
    for (kind, extra) in [
        ("Highlight", ""),
        ("Text", ""),
        ("Square", "/F 2"),
        ("Square", "/F 32"),
        ("Square", "/CA 0.5"),
    ] {
        let (text, fills) = parse(TEXT, paint, &annotation(kind, extra));
        assert_eq!(text, "VisibleSecret", "{kind} {extra}");
        assert!(fills.is_empty());
    }
}
