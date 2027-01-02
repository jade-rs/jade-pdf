//! 壊れた構造・未対応の画像を、ファイル経路で補えるか確認する。
use jade_pdf2docx_parser::{
    ParseLimits, ParsedDocument, QualityIssue, parse_pdf, render_pdf_page_png,
};
use std::path::{Path, PathBuf};
#[path = "support/page_attribute_pdf.rs"]
mod page_attribute_pdf;
use page_attribute_pdf::{pages, pdf, stream};

/// 終了時に必ず消える一時PDF。
struct Temporary(PathBuf);

impl Temporary {
    /// 名前とprocess番号で重ならないファイルを作る。
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path =
            std::env::temp_dir().join(format!("jade-pdf2docx-{name}-{}.pdf", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        Self(path)
    }

    /// 保存したPDFの場所を返す。
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Temporary {
    /// 失敗したテストでも一時PDFを残さない。
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// 本文と、2画素の画像を置いた文書を作る。
fn document(image_attributes: &str, samples: &str, state: &str) -> Vec<u8> {
    let mut objects = pages(&format!(
        "/MediaBox [0 0 100 100] /Resources << /Font << /F 8 0 R >> /XObject << /Im 7 0 R >> /ExtGState << /G << {state} >> >> >>"
    ));
    objects[4] =
        stream("BT /F 12 Tf 10 70 Td (Recovered) Tj ET q /G gs 20 0 0 10 30 40 cm /Im Do Q");
    objects[5] = stream("");
    objects[6] = format!(
        "<< /Type /XObject /Subtype /Image /Width 2 /Height 1 /BitsPerComponent 8 {image_attributes} /Length {} >>\nstream\n{samples}\nendstream",
        samples.len()
    );
    objects[7] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into();
    pdf(&objects)
}

/// 警告の有無を種類だけで調べる。
fn has(parsed: &ParsedDocument, matches: impl Fn(&QualityIssue) -> bool) -> bool {
    parsed.quality.issues.iter().any(matches)
}

/// 単純なRGB画像の属性と画素。
const RGB: (&str, &str) = (
    "/ColorSpace /DeviceRGB /Filter /ASCIIHexDecode",
    "FF000000FF00>",
);

/// 参照表の位置が壊れていても、本文と画像を復元して警告を残す。
#[test]
fn damaged_cross_reference_is_repaired_with_a_warning() {
    let intact = document(RGB.0, RGB.1, "/ca 1");
    let start = intact
        .windows(9)
        .rposition(|window| window == b"startxref")
        .unwrap();
    let mut damaged = intact[..start].to_vec();
    damaged.extend_from_slice(b"startxref\n999999\n%%EOF\n");
    let file = Temporary::new("repair", &damaged);
    let parsed = parse_pdf(file.path()).unwrap();
    assert!(parsed.text_preview.contains("Recovered"));
    assert_eq!(parsed.image_elements.len(), 1);
    assert!(
        has(&parsed, |issue| matches!(
            issue,
            QualityIssue::StructureRepaired
        )),
        "{:?}",
        parsed.quality
    );
}

/// 未対応の合成モードでは、効果だけを省いて画素を残す。
#[test]
fn unsupported_blend_mode_keeps_the_image_pixels() {
    let file = Temporary::new("blend", &document(RGB.0, RGB.1, "/BM /Multiply"));
    let parsed = parse_pdf(file.path()).unwrap();
    assert_eq!(parsed.image_elements.len(), 1);
    assert!(
        has(&parsed, |issue| matches!(
            issue,
            QualityIssue::ImageEffectIgnored { .. }
        )),
        "{:?}",
        parsed.quality
    );
    let plain = Temporary::new("plain", &document(RGB.0, RGB.1, "/ca 1"));
    let plain = parse_pdf(plain.path()).unwrap();
    assert_eq!(
        parsed.image_elements[0].png_bytes,
        plain.image_elements[0].png_bytes
    );
}

/// ページ画像は指定した画素数になり、範囲外のページは失敗する。
#[test]
fn page_png_has_the_requested_size() {
    let file = Temporary::new("page-png", &document(RGB.0, RGB.1, "/ca 1"));
    let limits = ParseLimits::default();
    let png = render_pdf_page_png(file.path(), 0, 200, 100, &limits).unwrap();
    let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    assert_eq!((size(16), size(20)), (200, 100));
    assert!(render_pdf_page_png(file.path(), 9, 200, 100, &limits).is_err());
    let small = ParseLimits {
        max_image_pixels: 100,
        ..limits
    };
    assert!(render_pdf_page_png(file.path(), 0, 200, 100, &small).is_err());
}

/// 図形だけのページは描画結果の画像で残し、白紙と本文のあるページには画像を足さない。
#[test]
fn a_page_with_only_shapes_becomes_an_image() {
    let read = |name: &str, content: &str| {
        let mut objects = pages("/MediaBox [0 0 100 100] /Resources << /Font << /F 8 0 R >> >>");
        objects[4] = stream(content);
        objects[5] = stream("");
        objects[7] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into();
        let file = Temporary::new(name, &pdf(&objects));
        jade_pdf2docx_parser::parse_pdf_for_word_with_spacing(file.path(), &Default::default())
            .unwrap()
            .0
    };
    let shape = "1 0 0 rg 20 30 m 60 30 l 40 70 l f";
    let drawn = read("shape", shape);
    let [image] = drawn.image_elements.as_slice() else {
        panic!("one image expected: {}", drawn.image_elements.len());
    };
    let bounds = image.bounds;
    for (actual, expected) in [
        (bounds.x0, 20.0),
        (bounds.y0, 30.0),
        (bounds.x1, 60.0),
        (bounds.y1, 70.0),
    ] {
        assert!((actual - expected).abs() < 1.0, "{bounds:?}");
    }
    assert!(
        drawn
            .quality
            .issues
            .contains(&QualityIssue::PageRenderedAsImage { page: 0 })
    );
    assert!(read("blank", "").image_elements.is_empty());
    let text = format!("{shape} BT /F 12 Tf 10 80 Td (Body) Tj ET");
    assert!(read("text", &text).image_elements.is_empty());
}

/// 本文に重なる大きな字が本文と同じ字でも、描画順によらず両方を残す。
#[test]
fn large_letters_over_the_same_body_letters_are_kept() {
    let body =
        "BT /F 10 Tf 12 TL 10 52 Td (SSSSSSSSSSSS) Tj T* (SSSSSSSSSSSS) Tj T* (SSSSSSSSSSSS) Tj ET";
    let large = "BT /F 60 Tf 25 25 Td (S) Tj ET";
    for (name, content) in [
        ("over", format!("{body} {large}")),
        ("under", format!("{large} {body}")),
    ] {
        let mut objects = pages("/MediaBox [0 0 100 100] /Resources << /Font << /F 8 0 R >> >>");
        objects[4] = stream(&content);
        objects[5] = stream("");
        objects[7] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into();
        let file = Temporary::new(name, &pdf(&objects));
        let parsed = parse_pdf(file.path()).unwrap();
        let count = |large: bool| {
            parsed
                .text_elements
                .iter()
                .filter(|element| (element.font_size > 30.0) == large)
                .map(|element| element.text.matches('S').count())
                .sum::<usize>()
        };
        assert_eq!((count(true), count(false)), (1, 36), "{name}");
    }
}

/// 描画の画素が1本文の展開上限を超える画像でも、文書全体を失敗させない。
#[test]
fn a_large_undecodable_image_does_not_fail_the_document() {
    let source = document("/ColorSpace /DeviceRGB /Filter /Unknown", "xx", "")
        .iter()
        .map(|byte| *byte as char)
        .collect::<String>()
        .replace("/Width 2 /Height 1", "/Width 60 /Height 60");
    let file = Temporary::new("large-undecodable", source.as_bytes());
    let limits = ParseLimits {
        max_decoded_stream_bytes: 10_000,
        ..Default::default()
    };
    let parsed = jade_pdf2docx_parser::parse_pdf_with_limits(file.path(), &limits).unwrap();
    assert!(parsed.text_preview.contains("Recovered"));
    assert!(has(&parsed, |issue| matches!(
        issue,
        QualityIssue::ImageReplaced { .. }
    )));
}

/// 文字の後に枠線だけを引いた矩形の塗り色を、枠線のpathの色で置き換えない。
#[test]
fn a_border_drawn_after_text_does_not_recolor_the_fill() {
    let mut objects = pages("/MediaBox [0 0 300 300] /Resources << /Font << /F 8 0 R >> >>");
    objects[4] = stream(
        "1 1 0 rg 100 100 100 40 re f 0 g BT /F 12 Tf 110 115 Td (Hello) Tj ET 1 w 0 G 100 100 100 40 re S",
    );
    objects[5] = stream("");
    objects.truncate(6);
    objects.push("null".into());
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    let file = Temporary::new("bordered", &pdf(&objects));
    let parsed = parse_pdf(file.path()).unwrap();
    assert_eq!(parsed.fills.len(), 1);
    assert_eq!(parsed.fills[0].color, "FFFF00");
    assert!(!parsed.fills[0].over_text);
}

/// 1ページの本文を変換し、取り出した文字列を返す。
fn text_of(name: &str, content: &str, form: &str) -> String {
    let mut objects = pages(
        "/MediaBox [0 0 300 300] /Resources << /Font << /F 8 0 R >> /XObject << /X 7 0 R >> /ExtGState << /M << /BM /Multiply >> >> >>",
    );
    objects[4] = stream(content);
    objects[5] = stream("");
    objects[6] = format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 300 300] /Resources << /Font << /F 8 0 R >> >> /Length {} >>\nstream\n{form}\nendstream",
        form.len()
    );
    objects[7] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into();
    let file = Temporary::new(name, &pdf(&objects));
    let parsed = parse_pdf(file.path()).unwrap();
    let elements = parsed
        .text_elements
        .iter()
        .map(|element| element.text.as_str())
        .collect::<String>();
    for word in ["Secret", "Visible"] {
        assert_eq!(
            elements.contains(word),
            parsed.text_preview.contains(word),
            "{name}: {} / {elements}",
            parsed.text_preview
        );
    }
    elements
}

/// 後から塗られた図形に完全に隠れた文字を、色・Form・文字の単位によらず取り除く。
#[test]
fn text_under_an_opaque_shape_is_removed() {
    const SECRET: &str = "BT /F 12 Tf 100 150 Td (Secret) Tj ET";
    const SHOWN: &str = "BT /F 12 Tf 100 50 Td (Visible) Tj ET";
    for (name, content, form) in [
        (
            "black",
            format!("{SHOWN} {SECRET} 0 g 95 145 60 20 re f"),
            "",
        ),
        (
            "white",
            format!("{SHOWN} {SECRET} 1 g 95 145 60 20 re f"),
            "",
        ),
        (
            "label",
            format!(
                "{SECRET} 0 g 95 145 90 20 re f 1 g {}",
                SHOWN.replace("100 50", "100 150")
            ),
            "",
        ),
        (
            "form-text",
            format!("{SHOWN} /X Do 0 g 95 145 60 20 re f"),
            SECRET,
        ),
        (
            "form-fill",
            format!("{SHOWN} {SECRET} /X Do"),
            "0 g 95 145 60 20 re f",
        ),
        (
            "part",
            "BT /F 12 Tf 100 150 Td (Visible ) Tj (Secret) Tj ET 0 g 138 145 60 20 re f".into(),
            "",
        ),
        (
            "part-of-one",
            "BT /F 12 Tf 100 150 Td (Visible Secret) Tj ET 0 g 138 145 60 20 re f".into(),
            "",
        ),
    ] {
        let text = text_of(name, &content, form);
        assert!(text.contains("Visible"), "{name}: {text}");
        assert!(
            !text.contains("Secret") && !text.contains("ecre"),
            "{name}: {text}"
        );
    }
    assert_eq!(
        text_of("only", &format!("{SECRET} 0 g 95 145 60 20 re f"), ""),
        ""
    );
}

/// 蛍光ペン・切り抜き・先に塗った背景・取消線の下の、見える文字を残す。
#[test]
fn text_that_still_shows_is_kept() {
    const TEXT: &str = "0 g BT /F 12 Tf 100 150 Td (Visible) Tj ET";
    for (name, content) in [
        (
            "multiply",
            format!("{TEXT} /M gs 1 1 0 rg 95 145 60 20 re f"),
        ),
        (
            "clip",
            format!("{TEXT} 0 0 20 20 re W n 0 g 95 145 60 20 re f"),
        ),
        ("background", format!("0 1 0 rg 95 145 60 20 re f {TEXT}")),
        ("ring", format!("{TEXT} 90 140 80 30 re 95 145 60 20 re f*")),
        ("strike", format!("{TEXT} 95 153 60 2 re f")),
        ("below", format!("{TEXT} 95 120 60 33 re f")),
    ] {
        let text = text_of(name, &content, "");
        assert!(text.contains("Visible"), "{name}: {text}");
    }
}

/// 画像と注釈に隠れた文字を除き、スキャンした画像の下の認識結果と、印だけの注釈の下の文字は残す。
#[test]
fn text_under_images_and_annotations_is_removed() {
    let parse = |name: &str, content: &str, annotation: &str| {
        let mut objects = pages(
            "/MediaBox [0 0 300 300] /Resources << /Font << /F 8 0 R >> /XObject << /Im 7 0 R /Scan 10 0 R >> /ExtGState << /M << /BM /Multiply >> >> >>",
        );
        objects[2] =
            format!("<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [{annotation}] >>");
        objects[4] = stream(content);
        objects[5] = stream("");
        objects[6] = "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /ASCIIHexDecode /Length 3 >>\nstream\n40>\nendstream".into();
        objects[7] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into();
        objects[8] = "<< /Type /XObject /Subtype /Form /BBox [95 145 155 165] /Length 28 >>\nstream\n1 1 0 rg 95 145 60 20 re f  \nendstream".into();
        objects.push("<< /Type /XObject /Subtype /Image /Width 2 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /ASCIIHexDecode /Length 5 >>\nstream\n40C0>\nendstream".into());
        let file = Temporary::new(name, &pdf(&objects));
        let parsed = parse_pdf(file.path()).unwrap();
        let text: String = parsed
            .text_elements
            .iter()
            .map(|element| element.text.as_str())
            .collect();
        (text, parsed.fills)
    };
    let text = "BT /F 12 Tf 100 50 Td (Visible) Tj 0 100 Td (Secret) Tj ET";
    let image = format!("{text} q 60 0 0 20 95 145 cm /Im Do Q");
    assert_eq!(parse("image", &image, "").0, "Visible");
    // ページを覆う画像でも、何も写っていない場所の文字は認識結果ではない。
    let cover = format!("{text} q 300 0 0 300 0 0 cm /Im Do Q");
    assert_eq!(parse("cover", &cover, "").0, "");
    // 左右で色の違う画像の境目を、認識した字に見立てる。
    let scan = format!("{text} q 300 0 0 300 -40 0 cm /Scan Do Q");
    let shown = parse("scan", &scan, "").0;
    assert!(
        shown.contains("Visible") && shown.contains("Secret"),
        "{shown}"
    );
    // 先に描いた背景は、文字を隠す画像の判定に影響しない。
    let background = format!("q 300 0 0 300 0 0 cm /Im Do Q {image}");
    assert_eq!(parse("background", &background, "").0, "Visible");

    let annotation = |kind: &str| {
        format!(
            "<< /Type /Annot /Subtype /{kind} /F 4 /Rect [95 145 155 165] /C [0 0 0] /IC [0 0 0] /QuadPoints [95 165 155 165 95 145 155 145] >>"
        )
    };
    let (shown, fills) = parse("square", text, &annotation("Square"));
    assert_eq!(shown, "Visible");
    assert_eq!(fills.len(), 1);
    assert_eq!(fills[0].color, "000000");
    assert!(fills[0].over_text);
    let (shown, fills) = parse("highlight", text, &annotation("Highlight"));
    assert!(shown.contains("Secret"));
    assert!(fills.is_empty());
    // 蛍光ペンとして重ねた半透明の画像があっても、付箋の下の文字は消さない。
    let marked = format!("{text} /M gs q 60 0 0 20 95 145 cm /Im Do Q");
    let (shown, _) = parse("note", &marked, &annotation("Text /AP << /N 9 0 R >>"));
    assert!(shown.contains("Secret"));
}

/// 下の文字を焼き込んだ画像の下では、文字が絵として見えているので残す。違う模様の画像の下の文字は除く。
#[test]
fn text_pictured_by_the_image_over_it_is_kept() {
    let text_under = |name: &str, samples: &str| {
        let mut objects = pages(
            "/MediaBox [0 0 300 300] /Resources << /Font << /F 8 0 R >> /XObject << /Im 7 0 R >> >>",
        );
        // 40ptの「I」の縦棒は、送り幅の中央のほぼ3分の1を占める。
        objects[4] =
            stream("BT /F 40 Tf 100 150 Td (I) Tj ET q 11.12 0 0 28.9 100 149.9 cm /Im Do Q");
        objects[5] = stream("");
        objects[6] = format!(
            "<< /Type /XObject /Subtype /Image /Width 3 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /ASCIIHexDecode /Length 7 >>\nstream\n{samples}>\nendstream"
        );
        objects[7] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into();
        let file = Temporary::new(name, &pdf(&objects));
        let parsed = parse_pdf(file.path()).unwrap();
        parsed
            .text_elements
            .iter()
            .map(|element| element.text.as_str())
            .collect::<String>()
    };
    assert_eq!(text_under("pictured", "FF00FF"), "I");
    assert_eq!(text_under("other", "00FFFF"), "");
    assert_eq!(text_under("plain", "808080"), "");
}

/// 一部だけが隠れた文字列があっても、同じページのほかの文字列の区切りは変わらない。
#[test]
fn partly_hidden_text_keeps_the_other_lines_whole() {
    let elements = |name: &str, cover: &str| {
        let mut objects = pages("/MediaBox [0 0 300 300] /Resources << /Font << /F 8 0 R >> >>");
        objects[4] = stream(&format!(
            "BT /F 12 Tf 20 250 Td (Other words, 2021) Tj 0 -100 Td [(OpenSecret)] TJ ET {cover}"
        ));
        objects[5] = stream("");
        objects[7] = "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".into();
        let file = Temporary::new(name, &pdf(&objects));
        parse_pdf(file.path())
            .unwrap()
            .text_elements
            .into_iter()
            .map(|element| (element.text, element.bounds.y0 > 200.))
            .collect::<Vec<_>>()
    };
    let line = |elements: &[(String, bool)], upper: bool| {
        elements
            .iter()
            .filter(|element| element.1 == upper)
            .map(|element| element.0.clone())
            .collect::<Vec<_>>()
    };
    let plain = elements("lines", "");
    let covered = elements("lines-covered", "0 g 48.5 145 60 20 re f");
    assert_eq!(line(&covered, true), line(&plain, true));
    assert_eq!(line(&covered, false).concat(), "Open");
}
