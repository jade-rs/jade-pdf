//! 文書属性の読み取りを確認する。
use super::*;

/// 属性形式と要素形式のXMPを同じ値として読む。
#[test]
fn xmp_values_are_read_from_attributes_and_elements() {
    let element = "<pdfaid:part> 2 </pdfaid:part><pdfaid:conformance>B</pdfaid:conformance>";
    assert_eq!(xmp_value(element, "pdfaid:part").as_deref(), Some("2"));
    let attribute = "<rdf:Description pdfaid:part='3' pdfaid:conformance = \"U\"/>";
    assert_eq!(xmp_value(attribute, "pdfaid:part").as_deref(), Some("3"));
    assert_eq!(
        xmp_value(attribute, "pdfaid:conformance").as_deref(),
        Some("U")
    );
    assert_eq!(
        xmp_value("<pdfaid:part></pdfaid:part>", "pdfaid:part"),
        None
    );
}

/// 言語は1 byte文字とUTF-16BEのどちらでも読む。
#[test]
fn pdf_text_strings_are_decoded() {
    assert_eq!(text(b"(ja-JP)").as_deref(), Some("ja-JP"));
    assert_eq!(text(b"<FEFF006A0061>").as_deref(), Some("ja"));
    assert_eq!(text(b"()"), None);
}

/// 実ファイルのcatalog・XMP・識別子をまとめて読む。
#[test]
fn file_properties_are_collected() {
    let xmp = "<x pdfaid:part=\"2\" pdfaid:conformance=\"B\" pdfuaid:part=\"1\"/>";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /Lang (ja-JP) /MarkInfo << /Marked true >> /Metadata 4 0 R /Extensions << /ADBE << /BaseVersion /1.7 /ExtensionLevel 3 >> >> >>".to_string(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>".to_string(),
        format!("<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{xmp}\nendstream", xmp.len()),
    ];
    let mut pdf = "%PDF-1.7\n".to_string();
    let mut table = String::from("0000000000 65535 f \n");
    for (index, body) in objects.iter().enumerate() {
        table.push_str(&format!("{:010} 00000 n \n", pdf.len()));
        pdf.push_str(&format!("{} 0 obj\n{body}\nendobj\n", index + 1));
    }
    let start = pdf.len();
    pdf.push_str(&format!(
        "xref\n0 5\n{table}trailer\n<< /Size 5 /Root 1 0 R /ID [<0A0B> <0C0D>] >>\nstartxref\n{start}\n%%EOF\n"
    ));
    let path = std::env::temp_dir().join(format!(
        "jade-pdf2docx-properties-{}.pdf",
        std::process::id()
    ));
    std::fs::write(&path, pdf).unwrap();
    let properties = read_pdf_properties(&path, &ParseOptions::default());
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        properties.unwrap(),
        PdfProperties {
            tagged: true,
            language: Some("ja-JP".into()),
            pdf_a: Some("2B".into()),
            pdf_ua: Some("1".into()),
            adobe_extension: Some("1.7-3".into()),
            permanent_id: Some("0A0B".into()),
            instance_id: Some("0C0D".into()),
            ..Default::default()
        }
    );
}
