//! AcroForm treeから外れた表示欄を、本文と混同せずにWord用IRへ引き継ぐ。
use jade_pdf2docx_parser::{ParseOptions, ParsedDocument, parse_pdf_bytes_for_word};

/// appearanceなしの有効・非表示・保護・重複欄を持つ所有PDFを組み立てる。
fn source() -> Vec<u8> {
    let contents = "BT /F1 11 Tf 72 710 Td (Source body intact) Tj ET \
        BT /F1 11 Tf 390 616 Td (Visible widget value 493) Tj ET \
        BT /F1 11 Tf 74 539 Td (Already rendered) Tj ET";
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 6 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R /Annots [7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R 13 0 R 7 0 R] >>".into(),
        format!("<< /Length {} >>\nstream\n{contents}\nendstream", contents.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Fields [] /NeedAppearances true /DA (/F1 11 Tf 0 g) /DR << /Font << /F1 5 0 R >> >> >>".into(),
    ];
    for (y, annotation_flags, field_flags, value) in [
        (612, "4", 1, "Visible widget value 493"),
        (580, "6", 1, "Hidden widget value 882"),
        (554, "36", 1, "No-view widget value 771"),
        (533, "4", 1, "Already rendered"),
        (502, "4", 8193, "Password widget value 660"),
    ] {
        objects.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /F {annotation_flags} /Ff {field_flags} /P 3 0 R /Rect [72 {y} 310 {}] /V ({value}) >>", y + 20
        ));
    }
    objects.push("<< /Subtype /Widget /FT /Tx /F 4 /Ff 1 /P 3 0 R /Rect [72 468 112 488] /V (ABCDEF clipped tail) /DA (/Courier 10 Tf 0 g) >>".into());
    objects.push(r"<< /Subtype /Widget /FT /Tx /F 4 /Ff 1 /P 3 0 R /Rect [72 430 192 439.12] /V (Index Funds S&P 500\302\256 Equal Wei...) /DA (/Arial,Bold 7 Tf 0 0 0 rg) >>".into());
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

/// 表示欄と同文の別本文を残し、同位置の本文は二重出力しない。
fn assert_visible_fields(parsed: &ParsedDocument) {
    let values = parsed
        .text_elements
        .iter()
        .map(|element| element.text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        values
            .iter()
            .filter(|v| **v == "Source body intact")
            .count(),
        1
    );
    assert_eq!(
        values.iter().filter(|v| **v == "Already rendered").count(),
        1
    );
    assert!(!values.iter().any(|v| v.contains("widget value 882")
        || v.contains("widget value 771")
        || v.contains("widget value 660")));
    assert!(values.contains(&"ABCDEF"));
    assert!(values.contains(&"Index Funds S&P 500Â® Equal Wei..."));
    assert!(!values.iter().any(|v| v.contains("clipped tail")));
    let mut visible = parsed
        .text_elements
        .iter()
        .filter(|element| element.text == "Visible widget value 493")
        .collect::<Vec<_>>();
    visible.sort_unstable_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
    assert_eq!(
        visible.len(),
        2,
        "the separately drawn same value and the widget must stay independent"
    );
    assert_eq!(visible[0].page, 0);
    assert_eq!(visible[0].bounds.x0, 74.);
    assert!((612. ..632.).contains(&visible[0].baseline_y.unwrap()));
    assert_eq!(visible[0].font_size, 11.);
    assert_eq!(visible[0].font_name.as_deref(), Some("Helvetica"));
    assert!(visible[1].bounds.x0 > 350.);
}

/// byte経路で表示値を補い、一般本文抽出の入口では注釈を合流させない。
#[test]
fn pure_word_text_recovers_only_visible_widget_values() {
    let bytes = source();
    let options = ParseOptions::default();
    assert_visible_fields(&parse_pdf_bytes_for_word("owned-widget.pdf", &bytes, &options).unwrap());
    let plain =
        jade_pdf2docx_parser::parse_pdf_bytes_with_options("owned-widget.pdf", &bytes, &options)
            .unwrap();
    assert!(
        plain
            .text_elements
            .iter()
            .all(|value| value.text != "Visible widget value 493" || value.bounds.x0 > 350.)
    );
}

/// PDFiumの本文差し替え後にも、同じ表示欄の所有と配置を保つ。
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn native_word_text_recovers_the_same_visible_widget() {
    let file = std::env::temp_dir().join(format!("jade-visible-widget-{}.pdf", std::process::id()));
    std::fs::write(&file, source()).unwrap();
    let parsed = jade_pdf2docx_parser::parse_pdf_for_word(&file, &ParseOptions::default());
    std::fs::remove_file(file).unwrap();
    assert_visible_fields(&parsed.unwrap());
}
