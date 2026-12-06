//! Wordが一字ずつ描いた縦書き本文を編集可能な段落へ復元する。
use jade_pdf2docx_docx::{
    MinimumPdfToDocxRequest, convert_minimum_pdf_bytes_to_docx_bytes, convert_minimum_pdf_to_docx,
};
use std::fmt::Write;
use std::io::{Cursor, Read};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 横書き用のフォントを描画し、ToUnicodeで各字を日本語へ対応させる合成PDF。
fn source(first: &str, second: Option<&str>) -> Vec<u8> {
    let kids = if second.is_some() {
        "3 0 R 8 0 R"
    } else {
        "3 0 R"
    };
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        format!("<< /Type /Pages /Count {} /Kids [{kids}] /MediaBox [0 0 300 400] >>", 1 + usize::from(second.is_some())),
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /J 5 0 R /L 7 0 R >> >> /Contents 4 0 R >>".into(),
        fixture::stream(first),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding /ToUnicode 6 0 R >>".into(),
        fixture::stream(concat!(
            "1 begincodespacerange\n<00> <FF>\nendcodespacerange\n10 beginbfchar\n",
            "<41> <3053>\n<42> <3093>\n<43> <306B>\n<44> <3061>\n<45> <306F>\n",
            "<46> <3055>\n<47> <3088>\n<48> <3046>\n<49> <306A>\n<4A> <3089>\nendbfchar"
        )),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    if let Some(second) = second {
        objects.extend([
            "<< /Type /Page /Parent 2 0 R /Resources << /Font << /J 5 0 R /L 7 0 R >> >> /Contents 9 0 R >>".into(),
            fixture::stream(second),
        ]);
    }
    fixture::pdf(&objects)
}

/// 一字ずつ独立した描画命令を並べる。
fn glyphs(text: &str, x: usize, y: usize, dx: usize, dy: usize) -> String {
    text.chars()
        .enumerate()
        .map(|(i, c)| {
            let code = b'A'
                + "こんにちはさようなら"
                    .chars()
                    .position(|ch| ch == c)
                    .unwrap() as u8;
            format!(
                "BT /J 12 Tf {} {} Td ({}) Tj ET\n",
                x + i * dx,
                y - i * dy,
                char::from(code)
            )
        })
        .collect()
}

/// 変換後のDOCXから指定XML partを取り出す。
fn xml(docx: &[u8], path: &str) -> String {
    let mut value = String::new();
    zip::ZipArchive::new(Cursor::new(docx))
        .unwrap()
        .by_name(path)
        .unwrap()
        .read_to_string(&mut value)
        .unwrap();
    value
}

/// pure bytes経路と、CLIが使うPDFiumのファイル経路の両方で変換する。
fn convert_both(pdf: &[u8]) -> [Vec<u8>; 2] {
    let memory = convert_minimum_pdf_bytes_to_docx_bytes("owned-prose.pdf", pdf).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let input_pdf_path = temp.path().join("prose.pdf");
    let output_docx_path = temp.path().join("prose.docx");
    std::fs::write(&input_pdf_path, pdf).unwrap();
    convert_minimum_pdf_to_docx(&MinimumPdfToDocxRequest {
        input_pdf_path,
        output_docx_path: output_docx_path.clone(),
        clean_output: true,
        ocr_text_lines: None,
        ocr_table: None,
    })
    .unwrap();
    [memory, std::fs::read(output_docx_path).unwrap()]
}

/// 縦書きページ内の囲みを、元の寸法の表と見出しを含む横書きの本文オブジェクトにする。
#[test]
fn vertical_prose_preserves_an_upright_table_and_caption_in_the_body() {
    let mut first = String::new();
    for (x, column) in [
        (515, "ONE"),
        (487, "TWO"),
        (459, "THREE"),
        (431, "FOUR"),
        (403, "FIVE"),
    ] {
        writeln!(first, "BT /F 12 Tf 0 -1 1 0 {x} 744 Tm (VERTICAL DOCUMENT COLUMN {column} TEXT AND NOTES OVER HERE) Tj ET").unwrap();
    }
    first.push_str("0.55 w 65 84 235 152 re S\nBT /F 10 Tf 80 224 Td (BALANCE SHEET) Tj ET\n");
    for y in [90, 132, 174, 216] {
        writeln!(first, "72 {y} m 294 {y} l S").unwrap();
    }
    for x in [72, 186, 294] {
        writeln!(first, "{x} 90 m {x} 216 l S").unwrap();
    }
    for (y, label, amount) in [
        (190, "CURRENT ASSETS", "15300.00"),
        (151, "LIABILITIES", "8200.00"),
        (110, "EQUITY VALUE", "7100.00"),
    ] {
        writeln!(first, "BT /F 11 Tf 84 {y} Td ({label}) Tj ET").unwrap();
        writeln!(first, "BT /F 11 Tf 200 {y} Td ({amount}) Tj ET").unwrap();
    }
    let pdf = fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 2 /Kids [3 0 R 6 0 R] /MediaBox [0 0 595 842] /Resources << /Font << /F 5 0 R >> >> >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".into(),
        fixture::stream(&first),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 7 0 R >>".into(),
        fixture::stream("BT /F 12 Tf 40 720 Td (Horizontal control page) Tj ET"),
    ]);
    for docx in convert_both(&pdf) {
        let document = xml(&docx, "word/document.xml");
        assert_eq!(document.matches(r#"w:val="tbRl""#).count(), 1);
        let (before, content) = document
            .split_once("<w:txbxContent>")
            .expect("editable text box for the horizontal table");
        let (content, after) = content.split_once("</w:txbxContent>").unwrap();
        assert!(before.contains("<wp:anchor"));
        assert!(document.contains("vert=\"horz\""));
        assert!(content.find("BALANCE SHEET").unwrap() < content.find("<w:tbl>").unwrap());
        assert_eq!(content.matches("<w:tr>").count(), 3);
        assert_eq!(content.matches("<w:tc>").count(), 6);
        assert!(content.contains("w:w=\"2280\"") && content.contains("w:w=\"2160\""));
        for token in ["BALANCE SHEET", "15300.00", "8200.00", "7100.00"] {
            assert_eq!(document.matches(token).count(), 1, "{token}");
            assert!(content.contains(token), "{token}");
        }
        assert!(after.contains("Horizontal control page"));
        assert!(!after.contains("<w:txbxContent>"));
    }
}

/// 上下二段の罫線表と、必要に応じて表の右に入る縦書き本文を作る。
fn ruled_vertical_grids_source(prose: bool) -> Vec<u8> {
    let mut content = String::from("0.5 w 23 200 m 142 200 l S 142 200 m 279 200 l S\n");
    for (tier, ys) in [[226, 276, 335], [52, 112, 174]].into_iter().enumerate() {
        let third_column = if prose { 245 } else { 265 };
        for y in ys {
            writeln!(content, "36 {y} m {third_column} {y} l S").unwrap();
        }
        for x in [36, 112, 191, third_column] {
            writeln!(content, "{x} {} m {x} {} l S", ys[0], ys[2]).unwrap();
        }
        for (row, y) in [ys[2] - 8, ys[1] - 8].into_iter().enumerate() {
            for (column, x) in [53, 137, 215].into_iter().enumerate() {
                let codes = if [tier, row, column] == [0, 0, 2] {
                    "FGHIJ"
                } else {
                    "ABCDE"
                };
                writeln!(content, "BT /J 12 Tf 0 -1 1 0 {x} {y} Tm ({codes}) Tj ET").unwrap();
            }
        }
        if prose {
            writeln!(
                content,
                "BT /J 8 Tf 0 -1 1 0 264 {} Tm (FGHIJFGHIJ) Tj ET",
                ys[2] - 8
            )
            .unwrap();
        }
    }
    source(&content, None)
}

/// 上下二段に並ぶ縦書きの表を、用紙上の位置と編集可能なセルを保って復元する。
#[test]
fn ruled_vertical_grids_keep_physical_rows_and_columns() {
    for docx in convert_both(&ruled_vertical_grids_source(false)) {
        let document = xml(&docx, "word/document.xml");
        let frames: Vec<_> = document
            .split("<w:txbxContent>")
            .skip(1)
            .map(|tail| tail.split_once("</w:txbxContent>").unwrap().0)
            .collect();
        assert_eq!(
            frames.len(),
            2,
            "body has {} tables, {} column breaks",
            document.matches("<w:tbl>").count(),
            document.matches(r#"w:type="column""#).count()
        );
        assert_eq!(document.matches("<w:tbl>").count(), 2);
        assert!(!document.contains(r#"w:type="column""#));
        assert!(document.contains(r#"tIns="381000""#));
        assert!(document.contains(r#"tIns="2425700""#));
        for frame in frames {
            assert_eq!(frame.matches("<w:tr>").count(), 2);
            assert_eq!(frame.matches("<w:tc>").count(), 6);
            assert_eq!(frame.matches(r#"w:val="tbRlV""#).count(), 6);
            for width in ["1520", "1580", "1480"] {
                assert!(frame.contains(&format!(r#"<w:gridCol w:w="{width}""#)));
            }
        }
        assert_eq!(document.matches("さようなら").count(), 1);
        assert_eq!(document.matches("こんにちは").count(), 11);
    }
}

/// 縦書き本文が同じ段にあっても、原本の表を用紙座標の編集可能な格子にする。
#[test]
fn ruled_vertical_grids_beside_prose_keep_physical_rows_and_columns() {
    for docx in convert_both(&ruled_vertical_grids_source(true)) {
        let document = xml(&docx, "word/document.xml");
        let framed_tables = document
            .split("<w:txbxContent>")
            .skip(1)
            .filter_map(|tail| tail.split_once("</w:txbxContent>").map(|(frame, _)| frame))
            .filter(|frame| frame.contains("こんにちは") && frame.matches("<w:tc>").count() == 6)
            .count();
        assert_eq!(framed_tables, 2);
        assert_eq!(document.matches("こんにちは").count(), 11);
        assert_eq!(document.matches("さようならさようなら").count(), 2);
    }
}

/// 縦書きと同程度の字数を持つ横書き表も、区切り罫が明確なら別々の向きで復元する。
#[test]
fn mixed_vertical_prose_preserves_two_horizontal_frames() {
    let mut first = String::from("0.5 w 46 600 m 386 600 l S\n");
    for x in [510, 490, 460, 440] {
        for (y, label) in [(755, "UPPER"), (566, "LOWER")] {
            writeln!(
                first,
                "BT /F 8 Tf 0 -1 1 0 {x} {y} Tm ({label} VERTICAL COLUMN {x}) Tj ET"
            )
            .unwrap();
        }
    }
    for (x, title) in [(46, "WEST"), (300, "EAST")] {
        writeln!(first, "{x} 85 220 152 re S").unwrap();
        writeln!(
            first,
            "BT /F 10 Tf {} 224 Td ({title} STATEMENT) Tj ET",
            x + 15
        )
        .unwrap();
        for y in [90, 132, 174, 216] {
            writeln!(first, "{} {y} m {} {y} l S", x + 5, x + 215).unwrap();
        }
        for x in [x + 5, x + 115, x + 215] {
            writeln!(first, "{x} 90 m {x} 216 l S").unwrap();
        }
        for (y, label, amount) in [
            (190, "CURRENT ASSETS", "15300"),
            (151, "LIABILITIES", "8200"),
            (110, "EQUITY VALUE", "7100"),
        ] {
            writeln!(first, "BT /F 10 Tf {} {y} Td ({label}) Tj ET", x + 12).unwrap();
            writeln!(first, "BT /F 10 Tf {} {y} Td ({amount}) Tj ET", x + 125).unwrap();
        }
    }
    let make_pdf = |content: &str| {
        fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 595 842] /Resources << /Font << /F 5 0 R >> >> >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".into(),
        fixture::stream(content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    ])
    };
    for docx in convert_both(&make_pdf(&first)) {
        let document = xml(&docx, "word/document.xml");
        assert_eq!(document.matches(r#"w:val="tbRl""#).count(), 1);
        assert_eq!(document.matches("<w:txbxContent>").count(), 2);
        for title in ["WEST STATEMENT", "EAST STATEMENT"] {
            assert_eq!(document.matches(title).count(), 1);
        }
        assert!(document.contains("UPPER VERTICAL COLUMN"));
        assert!(document.contains("LOWER VERTICAL COLUMN"));
    }
    let control = first.replacen("0.5 w 46 600 m 386 600 l S\n", "", 1);
    for docx in convert_both(&make_pdf(&control)) {
        assert!(!xml(&docx, "word/document.xml").contains("<w:txbxContent>"));
    }
}

/// 横書き表と縦書き公告を囲む罫線を、上下に並べたまま組む。
#[test]
fn ruled_strips_keep_financial_tables_beside_vertical_notices() {
    let content = |closed: bool| {
        let mut pdf = String::from("BT /L 10 Tf 24 375 Td (GAZETTE) Tj ET\n");
        for (index, y) in [228, 91].into_iter().enumerate() {
            pdf.push_str("1.08 w\n");
            if closed || index == 0 {
                writeln!(pdf, "24 {y} 252 122 re S 0.36 w 26 {} 248 118 re S", y + 2).unwrap();
            } else {
                writeln!(
                    pdf,
                    "276 {y} m 24 {y} l 24 {} l 276 {} l S",
                    y + 122,
                    y + 122
                )
                .unwrap();
            }
            writeln!(
                pdf,
                "BT /L 9 Tf 34 {} Td (STRIP {index} FINANCIAL STATEMENT) Tj ET",
                y + 104
            )
            .unwrap();
            writeln!(
                pdf,
                "BT /L 8 Tf 34 {} Td (Year-end assets and balances) Tj ET",
                y + 91
            )
            .unwrap();
            writeln!(
                pdf,
                "1.08 w 34 {} 140 74 re S 0.36 w 102 {} m 102 {} l S",
                y + 12,
                y + 12,
                y + 86
            )
            .unwrap();
            for (offset, label, amount) in [
                (18, "Total assets", "7100.00"),
                (28, "Equity", "4200.00"),
                (38, "Liabilities", "2900.00"),
                (48, "Capital", "3200.00"),
                (58, "Reserves", "1000.00"),
                (68, "Fixed assets", "2100.00"),
                (78, "Current assets", "5000.00"),
            ] {
                writeln!(pdf, "34 {} m 174 {} l S", y + offset - 4, y + offset - 4).unwrap();
                writeln!(pdf, "BT /L 6 Tf 39 {} Td ({label}) Tj ET", y + offset).unwrap();
                writeln!(pdf, "BT /L 6 Tf 110 {} Td ({amount}) Tj ET", y + offset).unwrap();
            }
            for x in [202, 214, 226, 238, 250, 262] {
                writeln!(
                    pdf,
                    "BT /L 8 Tf 0 -1 1 0 {x} {} Tm (MERGER NOTICE) Tj ET",
                    y + 104
                )
                .unwrap();
            }
        }
        pdf
    };
    let marker = r#"w:val="2440" w:hRule="atLeast""#;
    for docx in convert_both(&source(&content(true), None)) {
        let document = xml(&docx, "word/document.xml");
        assert_eq!(document.matches(marker).count(), 2);
        assert_eq!(document.matches(r#"w:val="tbRl""#).count(), 2);
        for title in ["STRIP 0 FINANCIAL STATEMENT", "STRIP 1 FINANCIAL STATEMENT"] {
            assert_eq!(document.matches(title).count(), 1);
        }
    }
    for docx in convert_both(&source(&content(false), None)) {
        assert!(!xml(&docx, "word/document.xml").contains(marker));
    }
}

/// PDFの描画順と異なっていても縦の列を右から左へ読み、次ページを横書きで開く。
#[test]
fn vertical_prose_keeps_columns_and_does_not_turn_the_next_page() {
    let first = [
        glyphs("さようなら", 210, 310, 0, 12),
        glyphs("こんにちは", 232, 322, 0, 12),
        "BT /L 12 Tf 40 368 Td (Vertical title) Tj ET\n".into(),
        "BT /L 12 Tf 40 24 Td (Vertical footer) Tj ET\n".into(),
    ]
    .concat();
    let pdf = source(
        &first,
        Some("BT /L 12 Tf 40 320 Td (Horizontal page) Tj ET"),
    );
    for docx in convert_both(&pdf) {
        let document = xml(&docx, "word/document.xml");
        assert_eq!(document.matches("w:val=\"tbRl\"").count(), 1, "{document}");
        let right = document.find("こんにちは").unwrap();
        let left = document.find("さようなら").unwrap();
        let horizontal = document.find("Horizontal page").unwrap();
        assert!(right < left && left < horizontal);
        assert!(!document[horizontal..].contains("w:val=\"tbRl\""));
        assert!(document[..right].contains("w:after=\"200\""));
        assert!(document[right..left].contains("w:left=\"240\""));
        assert!(document[horizontal..].contains("w:val=\"nextPage\""));
        assert!(xml(&docx, "word/header1.xml").contains("Vertical title"));
        assert!(xml(&docx, "word/footer1.xml").contains("Vertical footer"));
        assert!(!xml(&docx, "word/header2.xml").contains("Vertical title"));
        assert!(!xml(&docx, "word/footer2.xml").contains("Vertical footer"));
    }
}

/// 一字ずつ描いた横書きの行が、密な縦組みの候補に数えられない。
#[test]
fn tightly_aligned_horizontal_rows_keep_their_direction() {
    let first = [
        glyphs("こんにちは", 42, 322, 12, 0),
        glyphs("さようなら", 42, 308, 12, 0),
        glyphs("こんにちは", 42, 294, 12, 0),
    ]
    .concat();
    let pdf = source(&first, None);
    for docx in convert_both(&pdf) {
        let document = xml(&docx, "word/document.xml");
        assert!(!document.contains("w:val=\"tbRl\""));
        let text = document
            .split("<w:t ")
            .skip(1)
            .map(|run| {
                run.split_once('>')
                    .unwrap()
                    .1
                    .split_once("</w:t>")
                    .unwrap()
                    .0
            })
            .collect::<String>();
        assert_eq!(text, "こんにちはさようならこんにちは");
    }
}

/// 同じ高さで横に離れて並ぶ長い縦書き列も、本文の向きを保つ。
#[test]
fn long_spaced_vertical_columns_stay_prose() {
    let right = "こんにちは".repeat(6);
    let left = "さようなら".repeat(6);
    let content = [
        glyphs(&left, 40, 370, 0, 11),
        glyphs(&right, 95, 370, 0, 11),
        glyphs(&left, 150, 370, 0, 11),
        glyphs(&right, 205, 370, 0, 11),
    ]
    .concat();
    for docx in convert_both(&source(&content, None)) {
        let document = xml(&docx, "word/document.xml");
        assert!(document.contains("w:val=\"tbRl\""));
        assert!(!document.contains("<w:tbl>"));
        assert_eq!(document.matches(&right).count(), 2);
        assert_eq!(document.matches(&left).count(), 2);
    }
}

/// 短い和文の項目が横書きで並ぶ長い一覧は、全経路で編集可能な表になる。
#[test]
fn long_japanese_item_rows_keep_four_editable_columns() {
    let mut content = String::new();
    for row in 0..30 {
        let y = 370 - row * 11;
        for (x, text) in [(15, "ABCDE"), (90, "FGHIJ"), (165, "ABCDE"), (240, "FGHIJ")] {
            writeln!(content, "BT /J 12 Tf {x} {y} Td ({text}) Tj ET").unwrap();
        }
    }
    for docx in convert_both(&source(&content, None)) {
        let document = xml(&docx, "word/document.xml");
        assert_eq!(document.matches("<w:tbl>").count(), 1);
        assert_eq!(document.matches("<w:tr>").count(), 30);
        assert_eq!(document.matches("<w:tc>").count(), 120);
        assert_eq!(document.matches("こんにちは").count(), 60);
        assert_eq!(document.matches("さようなら").count(), 60);
    }
}
