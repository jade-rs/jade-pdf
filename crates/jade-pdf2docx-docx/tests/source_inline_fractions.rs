use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;

#[path = "support/docx_assert.rs"]
mod docx_assert;
#[path = "support/pdf_builders.rs"]
mod pdf_builders;

/// PDFの描画命令から公開APIが出力した編集可能なWord文書を開く。
fn convert(content: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let source = pdf_builders::pdf(content, true);
    let bytes =
        convert_minimum_pdf_bytes_to_docx_bytes("owned-formula.pdf", source.as_bytes()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let docx = directory.path().join("owned-formula.docx");
    std::fs::write(&docx, bytes).unwrap();
    (directory, docx)
}

/// 分子が別々に描画されても、前後の本文と同じ段落内で編集できる。
#[test]
fn stacked_fraction_is_editable_in_its_prose_line() {
    for numerator in [
        "BT /F1 8 Tf 66.5 126 Td (75) Tj ET",
        "BT /F1 8 Tf 66.5 126 Td (7) Tj ET BT /F1 8 Tf 70.948 126 Td (5) Tj ET",
    ] {
        for rule in ["0.5 w 64 124 m 78 124 l S", "64 123.75 14 0.5 re f"] {
            let (_directory, docx) = convert(&format!(
                "BT /F1 12 Tf 13 120 Td (Share is ) Tj ET \
                 {numerator} {rule} \
                 BT /F1 8 Tf 64.3 115 Td (100) Tj ET \
                 BT /F1 12 Tf 85 120 Td ( today) Tj ET"
            ));
            assert_eq!(
                docx_assert::paragraph_texts_in_docx(&docx),
                ["Share is 75/100 today"],
                "{numerator}; {rule}"
            );
            assert!(!docx_assert::read_document_xml(&docx).contains("<w:u "));
        }
    }
}

/// 本文と同じサイズで罫線を挟む金額は個別に編集できる。
#[test]
fn body_sized_amounts_separated_by_a_rule_stay_independent() {
    let (_directory, docx) = convert(
        "BT /F1 12 Tf 20 120 Td (Share is) Tj ET \
         BT /F1 12 Tf 68 129 Td (75) Tj ET 0.5 w 63 125 m 84 125 l S \
         BT /F1 12 Tf 64.5 113 Td (100) Tj ET \
         BT /F1 12 Tf 88 120 Td (today) Tj ET",
    );
    let texts = docx_assert::paragraph_texts_in_docx(&docx);
    assert!(texts.iter().any(|p| p == "75"), "{texts:?}");
    assert!(texts.iter().any(|p| p == "100"), "{texts:?}");
    assert!(texts.iter().all(|p| !p.contains('/')), "{texts:?}");
}

/// 罫線表に属する数字は本文に移さず、元のセルに個別に残す。
#[test]
fn ruled_table_owns_stacked_numbers() {
    let (_directory, docx) = convert(
        "0.5 w 14 98 135 47 re S 14 109 m 149 109 l S 14 134 m 149 134 l S \
         96 98 m 96 145 l S \
         BT /F1 12 Tf 20 120 Td (Share is) Tj ET \
         BT /F1 8 Tf 66.5 126 Td (75) Tj ET 64 124 m 78 124 l S \
         BT /F1 8 Tf 64.3 115 Td (100) Tj ET \
         BT /F1 12 Tf 81.5 120 Td (to) Tj ET \
         BT /F1 12 Tf 106 120 Td (Review) Tj ET \
         BT /F1 8 Tf 20 101 Td (Bottom) Tj ET \
         BT /F1 8 Tf 106 101 Td (Note) Tj ET",
    );
    assert_eq!(docx_assert::count_table_tags_in_docx(&docx), 1);
    let texts = docx_assert::text_nodes_in_docx(&docx);
    assert!(texts.iter().any(|p| p.trim() == "75"), "{texts:?}");
    assert!(texts.iter().any(|p| p.trim() == "100"), "{texts:?}");
    assert!(texts.iter().all(|p| !p.contains('/')), "{texts:?}");
}

/// 二本の罫線に同じ数値が対応する場合は、無理に一つの分数へ解釈しない。
#[test]
fn two_plausible_rules_leave_the_numbers_uncombined() {
    let (_directory, docx) = convert(
        "BT /F1 12 Tf 13 120 Td (Share is ) Tj ET \
         BT /F1 8 Tf 66.5 126 Td (75) Tj ET \
         0.5 w 64 123 m 78 123 l S 64 125 m 78 125 l S \
         BT /F1 8 Tf 64.3 115 Td (100) Tj ET \
         BT /F1 12 Tf 85 120 Td ( today) Tj ET",
    );
    let texts = docx_assert::paragraph_texts_in_docx(&docx).join("\n");
    assert!(texts.contains("75") && texts.contains("100"), "{texts}");
    assert!(!texts.contains('/'), "{texts}");
}
