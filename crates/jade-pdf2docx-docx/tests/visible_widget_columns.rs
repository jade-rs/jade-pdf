//! 欄ごとの右端を、通常の本文フローにある編集可能なタブで保持する。
use std::io::{Cursor, Read};

/// 同じ基線にラベルと金額欄を並べ、本文の原点は別の文字で指定する。
fn source(shift: i32) -> Vec<u8> {
    let contents = "BT /F1 12 Tf 42 710 Td (Source body intact) Tj ET";
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 6 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R /Annots [7 0 R 8 0 R 9 0 R 10 0 R] >>".into(),
        format!("<< /Length {} >>\nstream\n{contents}\nendstream", contents.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Fields [] /NeedAppearances true /DA (/F1 10 Tf 0 g) /DR << /Font << /F1 5 0 R >> >> >>".into(),
    ];
    for (left, right, alignment, value) in [
        (72, 162, 0, "Sample company"),
        (205 + shift, 254 + shift, 2, "11.50 "),
        (254 + shift, 304 + shift, 2, "22.60 "),
        (304 + shift, 354 + shift, 2, "33.70 "),
    ] {
        objects.push(format!(
            "<< /Subtype /Widget /FT /Tx /F 4 /Ff 1 /P 3 0 R /Rect [{left} 623 {right} 643] /Q {alignment} /V ({value}) >>",
        ));
    }
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Root 1 0 R /Size {} >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

/// 幅の小さい間隔も大きい間隔も、Wordへ渡したとき同じ段落の右揃えになる。
#[test]
fn visible_fields_keep_their_own_right_edges() {
    for shift in [0, 180] {
        let docx = jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes(
            "widget-columns.pdf",
            &source(shift),
        )
        .unwrap();
        let mut package = zip::ZipArchive::new(Cursor::new(docx)).unwrap();
        let mut xml = String::new();
        package
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        let row = xml
            .split("</w:p>")
            .find(|p| p.contains("Sample company"))
            .unwrap();
        assert_eq!(row.matches("<w:tab w:val=\"right\"").count(), 3);
        // 欄の右端からinset 2pt、末尾のHelvetica 0.278emの空白と本文原点42ptを引く。
        for (position, value) in [(4144, "11.50"), (5144, "22.60"), (6144, "33.70")] {
            assert!(row.contains(&format!("w:pos=\"{}\"", position + shift * 20)));
            assert!(row.contains(&format!(">{value}</w:t>")));
        }
        assert!(xml.contains("Source body intact</w:t>"));
    }
}
