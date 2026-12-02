//! 独立した散文列を罫線付きの表へ変えず、識別子の表は編集可能なまま保つ。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence;
use quick_xml::{Reader, events::Event};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};

/// 外部assetを使わず、散文二列または識別子と説明の二列を持つ所有PDFを作る。
fn source(rows: usize, size: u16, codes: bool) -> (Vec<u8>, String) {
    source_with_columns(rows, size, codes, 2)
}

/// 同じ所有テキストで二段から四段までの原本を作る。
fn source_with_columns(rows: usize, size: u16, codes: bool, columns: usize) -> (Vec<u8>, String) {
    assert!((2..=4).contains(&columns));
    let mut content = "BT /F1 12 Tf 54 740 Td (Owned prose control) Tj ET".to_string();
    let mut expected = "Owned prose control".to_string();
    for row in 0..rows {
        let left = if codes {
            format!("FIELD_CODE_{row:02}")
        } else {
            format!("Left complete sentence number {row:02}")
        };
        let right = if codes {
            format!("Original description for field {row:02}")
        } else {
            format!("Right complete sentence number {row:02}")
        };
        let y = 700 - row * if codes { 14 } else { 20 };
        let third = format!("Third complete sentence number {row:02}");
        let fourth = format!("Fourth complete sentence number {row:02}");
        let xs: &[u16] = match columns {
            2 => &[54, 350],
            3 => &[54, 250, 446],
            _ => &[54, 250, 446, 642],
        };
        for (index, x) in xs.iter().enumerate() {
            let text = [&left, &right, &third, &fourth][index];
            content.push_str(&format!(" BT /F1 {size} Tf {x} {y} Td ({text}) Tj ET"));
            expected.push_str(text);
        }
    }
    let paper = if columns == 4 { "810 792" } else { "612 792" };
    (pdf(&content, paper, "Helvetica"), expected)
}

/// 用紙サイズと標準fontを指定して、所有の内容を一ページPDFにする。
fn pdf(content: &str, size: &str, font: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {size}] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /{font} /Encoding /WinAnsiEncoding >>"),
    ];
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!("trailer << /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    bytes
}

/// 公開byte APIの実際のWord本文XMLを取り出す。
fn document(source: &[u8]) -> String {
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("owned-prose-columns.pdf", source).unwrap();
    document_xml(&bytes)
}

/// byteとnative fileの両経路で同じWord本文を読む。
fn document_xml(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// XMLの要素数・実段組の指定・可視本文を、属性の数字と区別して調べる。
fn properties(xml: &str) -> (usize, usize, bool, String) {
    let mut reader = Reader::from_str(xml);
    let (mut tables, mut rows, mut columns, mut visible) = (0, 0, false, false);
    let mut text = String::new();
    loop {
        match reader.read_event().unwrap() {
            Event::Start(t) | Event::Empty(t) => match t.name().as_ref() {
                b"w:tbl" => tables += 1,
                b"w:tr" => rows += 1,
                b"w:t" => visible = true,
                b"w:cols" => {
                    columns |= t.attributes().any(|a| {
                        let a = a.unwrap();
                        a.key.as_ref() == b"w:num" && a.value.as_ref() == b"2"
                    });
                }
                _ => {}
            },
            Event::End(t) if t.name().as_ref() == b"w:t" => visible = false,
            Event::Text(t) if visible => text.push_str(&t.decode().unwrap()),
            Event::Eof => return (tables, rows, columns, text),
            _ => {}
        }
    }
}

/// 段組による表示順の変化と、文字自体の欠落・追加を混同しない。
fn inventory(text: &str) -> BTreeMap<char, usize> {
    let mut result = BTreeMap::new();
    for c in text.chars().filter(|c| !c.is_whitespace()) {
        *result.entry(c).or_default() += 1;
    }
    result
}

/// 見出し・末尾注記の間に、値を含む独立した二段を配置する。
fn short_columns(rules: &str) -> Vec<u8> {
    let mut content = format!("{rules} BT /F1 10 Tf 20 240 Td (Heading above both columns) Tj ET");
    for (row, y) in [180, 168, 156, 144, 132, 120].into_iter().enumerate() {
        for (x, value) in [
            (20, format!("Left{row}")),
            (100, format!("{row}11")),
            (160, format!("Right{row}")),
            (250, format!("{row}22")),
        ] {
            content.push_str(&format!(" BT /F1 10 Tf {x} {y} Td ({value}) Tj ET"));
        }
    }
    content.push_str(" BT /F1 10 Tf 20 40 Td (Closing note across columns) Tj ET");
    pdf(&content, "300 260", "Courier")
}

/// 部分的な縦罫線の両側を独立した実段にし、本文の読順と全幅行を保つ。
#[test]
fn partial_height_rule_preserves_the_two_column_reading_order() {
    let xml = document(&short_columns("0.5 w 150 100 m 150 195 l S"));
    let (tables, _, columns, text) = properties(&xml);
    assert_eq!(tables, 0, "a standalone divider must not form a table");
    assert!(columns, "the editable section must have two columns");
    assert!(
        xml.contains(r#"w:sep="1""#),
        "the source divider must stay visible"
    );
    assert_eq!(xml.matches("<w:tab />").count(), 12);
    for position in [1600, 1800] {
        assert_eq!(
            xml.matches(&format!(r#"w:pos="{position}""#)).count(),
            6,
            "values must stay at their source x coordinates"
        );
    }
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut expected = String::from("Headingabovebothcolumns");
    for (side, value) in [("Left", "11"), ("Right", "22")] {
        for row in 0..6 {
            expected.push_str(&format!("{side}{row}{row}{value}"));
        }
    }
    expected.push_str("Closingnoteacrosscolumns");
    assert_eq!(compact, expected);
}

/// 独立した段間の縦罫線と、別の高さにある全幅の実表を一枚に組む。
fn divided_columns_and_table(table_above: bool, numeric: bool, joined_rule: bool) -> Vec<u8> {
    let table_top = if table_above { 301 } else { 116 };
    let body_top = if table_above { 230 } else { 274 };
    let (rule_bottom, rule_top) = if joined_rule {
        (
            (body_top - 87).min(table_top),
            (body_top + 12).max(table_top),
        )
    } else {
        (body_top - 87, body_top + 12)
    };
    let mut content = format!(
        "0.5 w 198 {rule_bottom} m 198 {rule_top} l S \
         BT /F1 12 Tf 81 350 Td (Source report across both columns) Tj ET \
         BT /F1 10 Tf 143 328 Td (Schedule and limits) Tj ET"
    );
    for x in [32, 198, 368] {
        content.push_str(&format!(" {x} {} m {x} {table_top} l S", table_top - 45));
    }
    for y in [table_top, table_top - 22, table_top - 45] {
        content.push_str(&format!(" 32 {y} m 368 {y} l S"));
    }
    for row in 0..2 {
        let y = table_top - 15 - row * 22;
        content.push_str(&format!(
            " BT /F1 10 Tf 42 {y} Td (Grid Asset {row}) Tj ET \
              BT /F1 10 Tf 208 {y} Td (Grid Limit {row}) Tj ET"
        ));
    }
    for row in 0..6 {
        let y = body_top - row * 16;
        let unit = if numeric { "Entry" } else { "Column" };
        content.push_str(&format!(
            " BT /F1 10 Tf 32 {y} Td (Left {unit} {row}) Tj ET \
              BT /F1 10 Tf 212 {y} Td (Right {unit} {row}) Tj ET"
        ));
        if numeric {
            for (x, value) in [(130, 101 + row), (323, 201 + row)] {
                content.push_str(&format!(" BT /F1 10 Tf {x} {y} Td ({value}) Tj ET"));
            }
        }
    }
    content.push_str(" BT /F1 10 Tf 81 25 Td (Closing note outside both columns) Tj ET");
    pdf(&content, "400 380", "Courier")
}

/// 見出し・表・注記を全幅のまま残し、縦罫線の両側だけを編集可能な二段にする。
#[test]
fn detached_divider_keeps_two_columns_next_to_a_full_width_table() {
    for table_above in [false, true] {
        for numeric in [false, true] {
            let xml = document(&divided_columns_and_table(table_above, numeric, false));
            let (tables, rows, columns, text) = properties(&xml);
            assert_eq!((tables, rows), (1, 2));
            assert!(
                columns,
                "missing column section, table_above={table_above}, numeric={numeric}"
            );
            assert!(xml.contains(r#"w:sep="1""#));
            assert_eq!(xml.matches(r#"w:type="column""#).count(), 1);
            assert_eq!(
                xml.matches("<w:tab />").count(),
                if numeric { 12 } else { 0 }
            );
            if numeric {
                for pos in [1960, 2220] {
                    assert_eq!(xml.matches(&format!(r#"w:pos="{pos}""#)).count(), 6);
                }
            }
            let unit = if numeric { "Entry" } else { "Column" };
            let mut expected = String::from("Source report across both columnsSchedule and limits");
            let heading_end = xml.find("Schedule and limits").unwrap();
            let heading_start = xml[..heading_end].rfind("<w:p ").unwrap();
            let first_boundary = xml.find(r#"w:num="1""#).unwrap();
            let first_body = xml.find(&format!("Left {unit} 0")).unwrap();
            let columns_end = xml.find(r#"w:num="2""#).unwrap();
            let last_note = xml.find("Closing note outside both columns").unwrap();
            let table_start = xml.find("<w:tbl>").unwrap();
            let table_end = xml.find("</w:tbl>").unwrap();
            let grid = "Grid Asset 0Grid Limit 0Grid Asset 1Grid Limit 1";
            // section property はその区間の末尾段落の本文より先に直列化される。
            assert!(heading_start < first_boundary && first_boundary < first_body);
            assert!(
                heading_end < first_body && first_body < columns_end && columns_end < last_note
            );
            if table_above {
                assert!(heading_end < table_start && table_end < first_boundary);
                expected.push_str(grid);
            } else {
                assert!(columns_end < table_start && table_end < last_note);
            }
            for (side, start) in [("Left", 101), ("Right", 201)] {
                for row in 0..6 {
                    expected.push_str(&format!("{side} {unit} {row}"));
                    if numeric {
                        expected.push_str(&(start + row).to_string());
                    }
                }
            }
            if !table_above {
                expected.push_str(grid);
            }
            expected.push_str("Closing note outside both columns");
            let compact = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
            assert_eq!(compact(&text), compact(&expected));
        }
    }
}

/// 多数の離れた断片があるページでも、中央を横断する本文が残るときは一段の読順を維持する。
#[test]
fn rejected_column_candidate_keeps_horizontal_row_order() {
    let mut text = "BT /F1 12 Tf 32 746 Td (Source review sheet) Tj ET".to_string();
    for row in 0..27 {
        let y = 700 - row * 19;
        text.push_str(&format!(
            " BT /F1 10 Tf 32 {y} Td (Left record {row:02} short outline) Tj ET \
              BT /F1 10 Tf 332 {y} Td (Right record {row:02} short outline) Tj ET"
        ));
        if row == 12 {
            text.push_str(&format!(
                " BT /F1 10 Tf 32 {} Td (A complete source sentence crosses the central part of the report) Tj ET",
                y - 9
            ));
        }
    }
    text.push_str(
        " BT /F1 10 Tf 32 160 Td (Left axis mark) Tj ET \
          BT /F1 10 Tf 332 158 Td (Right axis mark) Tj ET",
    );
    let xml = document(&pdf(&text, "612 792", "Courier"));
    let (tables, _, columns, body) = properties(&xml);
    assert_eq!(tables, 0);
    assert!(!columns);
    let mut next = 0;
    for row in 0..27 {
        for side in ["Left", "Right"] {
            let label = format!("{side} record {row:02}");
            let offset = body[next..]
                .find(&label)
                .unwrap_or_else(|| panic!("{label} is out of source row order"));
            next += offset + label.len();
        }
        if row == 12 {
            let label = "A complete source sentence crosses the central part of the report";
            let offset = body[next..].find(label).unwrap();
            next += offset + label.len();
        }
    }
    assert_eq!(
        xml.matches("<w:tab />").count(),
        27,
        "only the rows with a shared baseline use editable Word tabs"
    );
    assert_eq!(xml.matches(r#"w:pos="6000""#).count(), 27);
}

/// 表の罫線に接する区切りは、独立した段間の根拠に使わない。
#[test]
fn divider_connected_to_a_table_does_not_become_a_column_rule() {
    for table_above in [false, true] {
        let xml = document(&divided_columns_and_table(table_above, true, true));
        assert!(!xml.contains(r#"w:sep="1""#));
    }
}

/// 描画順とPDFiumの読順が異なっても、左右の項目名と数値の原本位置を保つ。
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_divided_number_rows_keep_their_original_text_owners() {
    use jade_pdf2docx_docx::{MinimumPdfToDocxRequest, convert_minimum_pdf_to_docx};
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("owned-ruled-columns.pdf");
    for table_above in [false, true] {
        std::fs::write(&input, divided_columns_and_table(table_above, true, false)).unwrap();
        let output = directory.path().join(format!("output-{table_above}.docx"));
        convert_minimum_pdf_to_docx(&MinimumPdfToDocxRequest {
            input_pdf_path: input.clone(),
            output_docx_path: output.clone(),
            ocr_text_lines: None,
            ocr_table: None,
            clean_output: true,
        })
        .unwrap();
        let xml = document_xml(&std::fs::read(output).unwrap());
        for (side, value, pos) in [("Left", 101, 1960), ("Right", 201, 2220)] {
            assert_eq!(xml.matches(&format!(r#"w:pos="{pos}""#)).count(), 6);
            for row in 0..6 {
                let label = format!("{side} Entry {row}");
                let paragraph = xml
                    .split("</w:p>")
                    .find(|part| part.contains(&label))
                    .unwrap();
                assert!(paragraph.contains(&format!(
                    r#"<w:t xml:space="preserve">{}</w:t>"#,
                    value + row
                )));
            }
        }
    }
}

/// 一行だけの縦線と横罫線付きの格子では、既存の編集可能な表を保つ。
#[test]
fn short_divider_or_table_rules_keep_the_existing_table() {
    for rules in [
        "",
        "0.5 w 150 174 m 150 185 l S",
        "0.5 w 150 100 m 150 195 l S 18 185 m 280 185 l S",
    ] {
        let (tables, rows, columns, _) = properties(&document(&short_columns(rules)));
        assert_eq!((tables, rows, columns), (1, 6, false), "{rules}");
    }
}

/// 原本に罫線のない独立した散文二列は、表を発明せず実際の二段組で保持する。
#[test]
fn ordinary_prose_columns_do_not_create_ruled_tables() {
    let (source, expected) = source(12, 10, false);
    let (tables, _, columns, text) = properties(&document(&source));
    assert_eq!(tables, 0, "independent prose must not become ruled tables");
    assert!(columns, "preserve the actual two-column body flow");
    assert_eq!(inventory(&text), inventory(&expected));
}

/// 識別子と説明を持つ原本を散文と誤判定せず、既存の編集可能な表を維持する。
#[test]
fn code_description_rows_keep_their_editable_table() {
    let (source, expected) = source(30, 10, true);
    let (tables, rows, _, text) = properties(&document(&source));
    assert_eq!((tables, rows), (1, 30));
    assert_eq!(inventory(&text), inventory(&expected));
}

/// 独立した三段・四段の散文を、原本の段順と改段で編集できる実段組にする。
#[test]
fn prose_columns_keep_word_section_and_reading_order() {
    for count in [3usize, 4] {
        for size in [8, 9, 10] {
            let (source, expected) = source_with_columns(10, size, false, count);
            let xml = document(&source);
            let (tables, _, two_columns, text) = properties(&xml);
            assert_eq!(
                tables, 0,
                "{count} prose columns at {size} pt must remain body text"
            );
            assert!(!two_columns);
            assert!(xml.contains(&format!(r#"w:num="{count}""#)));
            assert_eq!(xml.matches("<w:col ").count(), count);
            assert_eq!(xml.matches(r#"w:type="column""#).count(), count - 1);
            assert_eq!(inventory(&text), inventory(&expected));
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            let mut ordered = String::from("Ownedprosecontrol");
            for side in &["Left", "Right", "Third", "Fourth"][..count] {
                for row in 0..10 {
                    ordered.push_str(&format!("{side}completesentencenumber{row:02}"));
                }
            }
            assert_eq!(compact, ordered);
        }
    }
}

/// 短い識別子列を無視して、残り二列の説明だけを散文の二段組と誤認しない。
#[test]
fn three_column_code_and_prose_rows_keep_their_editable_table() {
    let (source, expected) = source_with_columns(10, 8, true, 3);
    let (tables, rows, columns, text) = properties(&document(&source));
    assert_eq!((tables, rows), (1, 10));
    assert!(!columns);
    assert_eq!(inventory(&text), inventory(&expected));
}

/// 実表と二列の散文が同じページにあり、表が段区間の外にある原本を作る。
fn prose_with_full_width_table(table_above: bool, count: usize) -> Vec<u8> {
    let table_top = if table_above { 710 } else { 410 };
    let prose_top = if table_above { 536 } else { 696 };
    let mut content = "BT /F1 12 Tf 54 744 Td (Owned report heading) Tj ET 0.5 w".to_string();
    let page_width = if count == 4 { 810 } else { 612 };
    let right_edge = page_width - 58;
    let middle = (54 + right_edge) / 2;
    for x in [54, middle, right_edge] {
        content.push_str(&format!(" {x} {} m {x} {table_top} l S", table_top - 75));
    }
    for row in 0..=3 {
        let y = table_top - row * 25;
        content.push_str(&format!(" 54 {y} m {right_edge} {y} l S"));
        if row < 3 {
            for (x, label) in [(62, "Item"), (middle + 8, "Value")] {
                content.push_str(&format!(
                    " BT /F1 10 Tf {x} {} Td ({label} {row:02}) Tj ET",
                    y - 17
                ));
            }
        }
    }
    for row in 0..10 {
        let y = prose_top - row * 13;
        for (column, label) in ["Left", "Middle", "Right", "Fourth"][..count]
            .iter()
            .enumerate()
        {
            let x = 54 + column * if count == 2 { 296 } else { 196 };
            content.push_str(&format!(
                " BT /F1 9 Tf {x} {y} Td ({label} prose document line {row:02}) Tj ET"
            ));
        }
    }
    content.push_str(" BT /F1 9 Tf 54 240 Td (End of the full-width report) Tj ET");
    pdf(&content, &format!("{page_width} 792"), "Helvetica")
}

/// 実表を全幅区間に残し、同じページの散文だけを原本の順序で改段する。
#[test]
fn full_width_table_stays_outside_the_prose_columns_on_the_same_page() {
    for count in 2..=4 {
        for table_above in [true, false] {
            let xml = document(&prose_with_full_width_table(table_above, count));
            let (tables, rows, _, text) = properties(&xml);
            assert_eq!((tables, rows), (1, 3));
            let column_count = format!(r#"w:num="{count}""#);
            let column_end_property = xml.find(&column_count).unwrap_or_else(|| {
                panic!("missing the {count}-column prose section, table_above={table_above}");
            });
            assert_eq!(xml.matches(r#"w:type="column""#).count(), count - 1);
            let table_start = xml.find("<w:tbl>").unwrap();
            let table_end = xml.find("</w:tbl>").unwrap();
            if table_above {
                let first_full_width_property = xml.find(r#"w:num="1""#).unwrap();
                assert!(table_end < first_full_width_property);
                assert!(first_full_width_property < column_end_property);
            } else {
                assert!(column_end_property < table_start);
            }
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            let mut body = String::new();
            for label in &["Left", "Middle", "Right", "Fourth"][..count] {
                for row in 0..10 {
                    body.push_str(&format!("{label}prosedocumentline{row:02}"));
                }
            }
            assert!(compact.contains(&body), "{compact}");
            assert_eq!(compact.matches("Item").count(), 3);
            assert_eq!(compact.matches("Value").count(), 3);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 24,
        failure_persistence: Some(Box::new(FileFailurePersistence::Direct("tests/source_prose_columns.proptest-regressions"))),
        ..ProptestConfig::default()
    })]

    /// 行数とfont sizeが変わっても、散文は実段組のまま全可視文字を保持する。
    #[test]
    fn prose_columns_keep_structure_and_text_at_source_sizes(
        rows in 8usize..=18,
        size in 8u16..=12,
    ) {
        let (source,expected)=source(rows,size,false);
        let (tables,_,columns,text)=properties(&document(&source));
        prop_assert_eq!(tables,0);
        prop_assert!(columns);
        prop_assert_eq!(inventory(&text),inventory(&expected));
    }

    /// 行数と文字幅を変えても、三列の散文と識別子を含む表を区別する。
    #[test]
    fn three_columns_preserve_source_prose_or_table(
        rows in 8usize..=18,
        size in 8u16..=10,
        codes in any::<bool>(),
    ) {
        let (source,expected)=source_with_columns(rows,size,codes,3);
        let xml=document(&source);
        let (tables,actual_rows,two_columns,text)=properties(&xml);
        prop_assert_eq!((tables,actual_rows), if codes { (1,rows) } else { (0,0) });
        prop_assert!(!two_columns);
        prop_assert_eq!(xml.contains(r#"w:num="3""#), !codes);
        prop_assert_eq!(inventory(&text),inventory(&expected));
    }
}
