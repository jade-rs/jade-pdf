//! ページのExtGStateから罫線の破線を正式なPDFで検証する。
#[allow(dead_code)]
#[path = "support/page_attribute_pdf.rs"]
mod fixture;

use jade_pdf2docx_parser::{ParseOptions, parse_pdf_bytes_with_options};

/// 継承した間接dashは、同名の別ページResourceやq/Qから独立する。
#[test]
fn page_resources_keep_dash_scoped_to_the_painted_rule() {
    let pdf = fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 2 /Kids [3 0 R 4 0 R] /MediaBox [0 0 200 200] /Resources 7 0 R >>"
            .into(),
        "<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 6 0 R /Resources 8 0 R >>".into(),
        fixture::stream(
            "/Rule gs 10 10 m 60 10 l S q /Clear gs 10 20 m 60 20 l S Q
             /Neutral gs 10 30 m 60 30 l S /Missing gs 10 40 m 60 40 l S",
        ),
        fixture::stream("/Rule gs 10 10 m 60 10 l S"),
        "<< /ExtGState 9 0 R >>".into(),
        "<< /ExtGState << /Rule 11 0 R >> >>".into(),
        "<< /R#75le 10 0 R /Clear << /D [[] 0] >> /Neutral << /ca 1 >> >>".into(),
        "<< /#44 12 0 R >>".into(),
        "<< /D [[] 0] >>".into(),
        "[13 0 R 14 0 R]".into(),
        "[2 15 0 R]".into(),
        "0".into(),
        "2".into(),
    ]);
    let parsed = parse_pdf_bytes_with_options("dash.pdf", &pdf, &ParseOptions::default()).unwrap();
    assert_eq!(parsed.graphics.len(), 5);
    for (page, y, dashed) in [
        (0, 10., true),
        (0, 20., false),
        (0, 30., true),
        (0, 40., false),
        (1, 10., false),
    ] {
        let rule = parsed
            .graphics
            .iter()
            .find(|rule| rule.page == page && rule.bounds.y0 == y)
            .unwrap();
        assert_eq!(rule.dashed, dashed, "{rule:?}");
    }
}
