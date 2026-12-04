//! 罫線が省略された本文行でも、列をまたぐ原本の行の対応をWordで編集できるように保つ。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence;
use quick_xml::{Reader, events::Event};
use std::io::{Cursor, Read};

/// 横結合した見出しと本文の列罫線を持ち、各列へ同じbaselineの値を描く所有原本。
fn source(count: u16, pitch: u16, reverse: bool, synchronized: bool) -> Vec<u8> {
    source_with_units(count, pitch, reverse, synchronized, false)
}

/// 数値列だけの小さい単位行を本文帯の先頭に追加し、名称列と本文の行数を変える。
fn source_with_units(
    count: u16,
    pitch: u16,
    reverse: bool,
    synchronized: bool,
    units: bool,
) -> Vec<u8> {
    let bottom = 650 - count * pitch;
    let mut content = format!(
        "1 w 72 {bottom} m 272 {bottom} l S 72 670 m 272 670 l S 72 700 m 272 700 l S 72 {bottom} m 72 700 l S 172 {bottom} m 172 670 l S 272 {bottom} m 272 700 l S BT /F1 10 Tf 82 680 Td (Summary) Tj ET"
    );
    if units {
        content.push_str(" BT /F1 6 Tf 182 663 Td (units) Tj ET");
    }
    let mut order = (0..count).collect::<Vec<_>>();
    if reverse {
        order.reverse();
    }
    for index in order {
        let y = 650 - index * pitch;
        content.push_str(&format!(" BT /F1 10 Tf 82 {y} Td (Label-{index}) Tj ET"));
        if synchronized || index == 0 {
            content.push_str(&format!(" BT /F1 10 Tf 182 {y} Td (Value-{index}) Tj ET"));
        }
    }
    owned_pdf_content(&content)
}

/// 内容streamから既存と同じobject順・xref形式を生成し、所有対照のbyteを保つ。
fn owned_pdf_content(content: &str) -> Vec<u8> {
    owned_pdf_with_layout(content, "612 792", "Helvetica")
}

/// 原本のページ寸法とType 1 fontを指定してPDFを組み立てる。
fn owned_pdf_with_layout(content: &str, page_size: &str, font: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_size}] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /{font} /Encoding /WinAnsiEncoding >>"),
    ];
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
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

#[path = "support/source_table_logical_numeric_cases.rs"]
mod numeric_cases;

/// 公開byte APIのDOCXから、Word表の行とセルの本文を読み戻す。
fn table_rows(source: &[u8]) -> Vec<Vec<String>> {
    let xml = document_xml(source);
    let mut reader = Reader::from_str(&xml);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut text = false;
    loop {
        match reader.read_event().unwrap() {
            Event::Start(tag) if tag.name().as_ref() == b"w:tr" => row.clear(),
            Event::Start(tag) if tag.name().as_ref() == b"w:tc" => cell.clear(),
            Event::Start(tag) if tag.name().as_ref() == b"w:t" => text = true,
            Event::End(tag) if tag.name().as_ref() == b"w:t" => text = false,
            Event::Text(value) if text => cell.push_str(&value.decode().unwrap()),
            Event::End(tag) if tag.name().as_ref() == b"w:tc" => row.push(cell.clone()),
            Event::End(tag) if tag.name().as_ref() == b"w:tr" => rows.push(row.clone()),
            Event::Eof => return rows,
            _ => {}
        }
    }
}

/// 公開byte APIの出力本文XMLを、閉じたDOCX archiveから取り出す。
fn document_xml(source: &[u8]) -> String {
    let bytes = convert_minimum_pdf_bytes_to_docx_bytes("owned-logical-rows.pdf", source).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 属性の順序に依存せず、各Word行の高さとセルの上下辺の有無を読む。
fn geometry(xml: &str) -> Vec<RowGeometry> {
    let mut reader = Reader::from_str(xml);
    let mut rows = Vec::new();
    let mut row = (0, Vec::new());
    let mut cell = (false, false);
    loop {
        match reader.read_event().unwrap() {
            Event::Start(tag) if tag.name().as_ref() == b"w:tr" => row = (0, Vec::new()),
            Event::Start(tag) if tag.name().as_ref() == b"w:tc" => cell = (false, false),
            Event::Empty(tag) => {
                let value = tag
                    .attributes()
                    .map(Result::unwrap)
                    .find(|a| a.key.as_ref() == b"w:val");
                if let Some(value) = value {
                    match tag.name().as_ref() {
                        b"w:trHeight" => {
                            row.0 = std::str::from_utf8(&value.value).unwrap().parse().unwrap()
                        }
                        b"w:top" => cell.0 = value.value.as_ref() != b"nil",
                        b"w:bottom" => cell.1 = value.value.as_ref() != b"nil",
                        _ => {}
                    }
                }
            }
            Event::End(tag) if tag.name().as_ref() == b"w:tc" => row.1.push(cell),
            Event::End(tag) if tag.name().as_ref() == b"w:tr" => rows.push(row.clone()),
            Event::Eof => return rows,
            _ => {}
        }
    }
}

/// Word行の高さと、各セルの上下辺の有無。
type RowGeometry = (u32, Vec<(bool, bool)>);

/// 編集可能な行を増やしても原本にない横辺を描かず、外枠と表全体の高さを保つ。
#[test]
fn logical_rows_keep_original_edges_and_total_height() {
    for units in [false, true] {
        let rows = geometry(&document_xml(&source_with_units(3, 25, false, true, units)));
        assert_eq!(rows.len(), 4 + usize::from(units));
        assert_eq!(
            rows.iter().map(|row| row.0).sum::<u32>(),
            (50 + 3 * 25) * 20
        );
        assert_eq!(rows[0].1, [(true, true)]);
        assert!(rows[1].1.iter().all(|edges| *edges == (true, false)));
        assert!(
            rows[2..rows.len() - 1]
                .iter()
                .flat_map(|row| &row.1)
                .all(|edges| *edges == (false, false))
        );
        assert!(
            rows.last()
                .unwrap()
                .1
                .iter()
                .all(|edges| *edges == (false, true))
        );
    }
}

/// 文字の集合が一致しても、複数の名称・値を一つのWord行へまとめた出力は合格にしない。
#[test]
fn unruled_body_lines_retain_unambiguous_row_association() {
    assert_eq!(
        table_rows(&source(3, 25, false, true)),
        expected(3),
        "each original label must share a distinct Word row with its own value"
    );
}

/// 各列の罫線が見出しと本文を貫く、二列の所有PDF。
fn framed_source(items: &[(&str, &str)]) -> Vec<u8> {
    let mut content = String::from(
        "0.5 w 20 180 m 220 180 l S 20 165 m 220 165 l S 20 80 m 220 80 l S
         20 80 m 20 180 l S 120 80 m 120 180 l S 220 80 m 220 180 l S
         BT /F1 10 Tf 25 169 Td (Item) Tj ET BT /F1 10 Tf 125 169 Td (Amount) Tj ET",
    );
    for (index, (label, amount)) in items.iter().enumerate() {
        let y = 150 - 18 * index as i32;
        content.push_str(&format!(
            " BT /F1 10 Tf 25 {y} Td ({label}) Tj ET BT /F1 10 Tf 160 {y} Td ({amount}) Tj ET"
        ));
    }
    owned_pdf_with_layout(&content, "300 200", "Courier")
}

/// 狭い外枠でも明細を各行で編集でき、上下辺と原本の高さが保たれる。
#[test]
fn framed_body_preserves_editable_item_rows() {
    let items = [
        ("Cash", "9,000"),
        ("Loans", "7,000"),
        ("Bonds", "5,000"),
        ("Other", "3,000"),
    ];
    let source = framed_source(&items);
    let expected = [("Item", "Amount")]
        .into_iter()
        .chain(items)
        .map(|(label, amount)| vec![label.to_owned(), amount.to_owned()])
        .collect::<Vec<_>>();
    assert_eq!(table_rows(&source), expected);
    let rows = geometry(&document_xml(&source));
    assert_eq!(rows.len(), expected.len());
    assert_eq!(
        rows.iter().map(|row| row.0).collect::<Vec<_>>(),
        [310, 470, 360, 360, 520]
    );
    assert_eq!(rows[0].1, [(true, true); 2]);
    assert_eq!(rows[1].1, [(true, false); 2]);
    assert_eq!(rows[2].1, [(false, false); 2]);
    assert_eq!(rows[3].1, [(false, false); 2]);
    assert_eq!(rows[4].1, [(false, true); 2]);
}

/// 二列の本文の改行位置が揃っても、数値列の根拠がない場合はセルを保つ。
#[test]
fn framed_body_keeps_synchronized_prose_in_original_cells() {
    let paragraphs = [
        ("The first", "Another"),
        ("paragraph", "paragraph"),
        ("continues", "wraps here"),
        ("here.", "as well."),
    ];
    let rows = table_rows(&framed_source(&paragraphs));
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[1],
        [
            "The firstparagraphcontinueshere.",
            "Anotherparagraphwraps hereas well."
        ]
    );
}

/// 金額を書き入れる前の様式: 左右に科目の欄があり、金額の欄は空。
fn blank_form_source(left: &[&str], right: &[&str]) -> Vec<u8> {
    let mut content = String::from(
        "0.5 w 20 180 m 420 180 l S 20 165 m 420 165 l S 20 40 m 420 40 l S
         20 40 m 20 180 l S 120 40 m 120 180 l S 220 40 m 220 180 l S
         320 40 m 320 180 l S 420 40 m 420 180 l S
         BT /F1 10 Tf 25 169 Td (Item) Tj ET BT /F1 10 Tf 125 169 Td (Amount) Tj ET
         BT /F1 10 Tf 225 169 Td (Item) Tj ET BT /F1 10 Tf 325 169 Td (Amount) Tj ET",
    );
    for (x, labels) in [(25, left), (225, right)] {
        for (index, label) in labels.iter().enumerate() {
            let y = 150 - 14 * index as i32;
            content.push_str(&format!(" BT /F1 10 Tf {x} {y} Td ({label}) Tj ET"));
        }
    }
    owned_pdf_with_layout(&content, "440 200", "Courier")
}

/// 金額の欄が空の様式でも、左右の科目は 1 行ずつ別のWord行に置く（左右で数が違っても）。
#[test]
fn blank_form_items_get_one_row_each() {
    let left = ["Assets", "Cash", "Loans", "Bonds", "Other", "Land"];
    let right = ["Debts", "Deposits", "Bonds", "Other"];
    let rows = table_rows(&blank_form_source(&left, &right));
    let expected = [["Item", "Amount", "Item", "Amount"]
        .map(str::to_owned)
        .to_vec()]
    .into_iter()
    .chain((0..left.len()).map(|index| {
        vec![
            left[index].to_owned(),
            String::new(),
            right.get(index).copied().unwrap_or_default().to_owned(),
            String::new(),
        ]
    }))
    .collect::<Vec<_>>();
    assert_eq!(rows, expected);
}

/// 右の欄だけ行ごとに罫線を引き、左の欄の科目と金額が右の行をまたいで結合する貸借対照表。
fn merged_block_source(left: &[(&str, &str)], right: &[(&str, &str)]) -> Vec<u8> {
    let mut content = String::from(
        "0.5 w 20 180 m 420 180 l S 20 165 m 420 165 l S 20 40 m 420 40 l S
         220 151 m 420 151 l S 220 137 m 420 137 l S
         20 40 m 20 180 l S 120 40 m 120 180 l S 220 40 m 220 180 l S
         320 40 m 320 180 l S 420 40 m 420 180 l S
         BT /F1 10 Tf 25 169 Td (Item) Tj ET BT /F1 10 Tf 125 169 Td (Amount) Tj ET
         BT /F1 10 Tf 225 169 Td (Item) Tj ET BT /F1 10 Tf 325 169 Td (Amount) Tj ET",
    );
    for (x, items) in [(25, left), (225, right)] {
        for (index, (label, amount)) in items.iter().enumerate() {
            let y = 154 - 14 * index as i32;
            let amount_x = x + 160 - 6 * amount.len() as i32;
            content.push_str(&format!(
                " BT /F1 10 Tf {x} {y} Td ({label}) Tj ET BT /F1 10 Tf {amount_x} {y} Td ({amount}) Tj ET"
            ));
        }
    }
    owned_pdf_with_layout(&content, "440 200", "Courier")
}

/// 左の欄の科目が右の行より多くても、結合を行ごとに分け、最後の行に重なる科目も 1 行ずつに分ける。
#[test]
fn a_merged_item_block_splits_by_the_rows_beside_it() {
    let left = [("Cash", "9"), ("Loans", "7"), ("Bonds", "5"), ("Land", "3")];
    let right = [("Debts", "8"), ("Bonds", "6"), ("Equity", "10")];
    let rows = table_rows(&merged_block_source(&left, &right));
    assert_eq!(
        rows,
        [
            vec!["Item", "Amount", "Item", "Amount"],
            vec!["Cash", "9", "Debts", "8"],
            vec!["Loans", "7", "Bonds", "6"],
            vec!["Bonds", "5", "Equity", "10"],
            vec!["Land", "3", "", ""],
        ]
    );
}

/// 2 行に折り返した科目の高さの中ほどに金額を置いた行は、科目の 2 行と金額を一つの行にする。
#[test]
fn an_amount_centred_beside_a_wrapped_name_stays_with_both_lines() {
    let mut content = String::from(
        "0.5 w 20 180 m 220 180 l S 20 165 m 220 165 l S 20 60 m 220 60 l S
         20 60 m 20 180 l S 120 60 m 120 180 l S 220 60 m 220 180 l S
         BT /F1 10 Tf 25 169 Td (Item) Tj ET BT /F1 10 Tf 125 169 Td (Amount) Tj ET",
    );
    for (y, label, amount) in [
        (150, "Cash", "9,000"),
        (136, "Loans", "7,000"),
        (122, "Bonds", "5,000"),
        (108, "Unrealized", ""),
        (94, "gains", ""),
    ] {
        content.push_str(&format!(" BT /F1 10 Tf 25 {y} Td ({label}) Tj ET"));
        if !amount.is_empty() {
            content.push_str(&format!(" BT /F1 10 Tf 160 {y} Td ({amount}) Tj ET"));
        }
    }
    content.push_str(" BT /F1 10 Tf 160 101 Td (3,000) Tj ET");
    let rows = table_rows(&owned_pdf_with_layout(&content, "300 200", "Courier"));
    assert_eq!(
        rows,
        [
            vec!["Item", "Amount"],
            vec!["Cash", "9,000"],
            vec!["Loans", "7,000"],
            vec!["Bonds", "5,000"],
            vec!["Unrealizedgains", "3,000"],
        ]
    );
}

/// 金額の欄が空の様式で、左の科目の欄が右の欄の区分（罫線で分けた二つの区分）をまたいで結合
/// しても、区分ごとに分けてから科目を 1 行ずつの行に置く。
#[test]
fn a_blank_form_merged_across_two_blocks_gets_one_row_per_item() {
    let mut content = String::from(
        "0.5 w 20 180 m 420 180 l S 20 165 m 420 165 l S 20 25 m 420 25 l S
         220 101 m 420 101 l S
         20 25 m 20 180 l S 120 25 m 120 180 l S 220 25 m 220 180 l S
         320 25 m 320 180 l S 420 25 m 420 180 l S
         BT /F1 10 Tf 25 169 Td (Item) Tj ET BT /F1 10 Tf 125 169 Td (Amount) Tj ET
         BT /F1 10 Tf 225 169 Td (Item) Tj ET BT /F1 10 Tf 325 169 Td (Amount) Tj ET",
    );
    let left = [
        "Assets", "Cash", "Loans", "Bonds", "Land", "Other", "Goods", "Tools", "Shares",
    ];
    let right = [
        "Debts", "Deposits", "Bonds", "Loans", "Equity", "Capital", "Surplus", "Reserve",
    ];
    for (index, label) in left.iter().enumerate() {
        let y = 150 - 14 * index as i32;
        content.push_str(&format!(" BT /F1 10 Tf 25 {y} Td ({label}) Tj ET"));
    }
    for (index, label) in right.iter().enumerate() {
        let y = 150 - 14 * index as i32;
        content.push_str(&format!(" BT /F1 10 Tf 225 {y} Td ({label}) Tj ET"));
    }
    let rows = table_rows(&owned_pdf_with_layout(&content, "440 200", "Courier"));
    let names = rows
        .iter()
        .map(|row| (row[0].as_str(), row[2].as_str()))
        .collect::<Vec<_>>();
    let expected = [("Item", "Item")]
        .into_iter()
        .chain(
            left.iter()
                .enumerate()
                .map(|(index, name)| (*name, right.get(index).copied().unwrap_or_default())),
        )
        .collect::<Vec<_>>();
    assert_eq!(names, expected);
}

/// 同期する反復行を持たない複数行のセルは、他列の一行と推測で分割しない。
#[test]
fn unmatched_multiline_cells_keep_the_original_grid_rows() {
    assert_eq!(table_rows(&source(3, 25, false, false)).len(), 2);
}

/// 行数だけが同じでもbaselineが異なる列は、一つの論理行へ関連付けない。
#[test]
fn equal_line_counts_without_shared_baselines_keep_the_original_grid() {
    let mut pdf = String::from_utf8(source(3, 25, false, true)).unwrap();
    let length = pdf.len();
    for index in 0..3 {
        let y = 650 - index * 25;
        pdf = pdf.replace(
            &format!("182 {y} Td (Value-{index})"),
            &format!("182 {} Td (Value-{index})", y - 6),
        );
    }
    assert_eq!(pdf.len(), length, "keep all xref and stream lengths exact");
    assert_eq!(table_rows(pdf.as_bytes()).len(), 2);
}

/// 数値列だけに単位があっても、三つの名称と値を再び一つのWord行へ潰さない。
#[test]
fn smaller_numeric_unit_prefix_does_not_hide_the_body_rows() {
    let mut rows = expected(3);
    rows.insert(1, vec![String::new(), "units".to_string()]);
    assert_eq!(
        table_rows(&source_with_units(3, 25, false, true, true)),
        rows
    );
}

/// 所有原本を描画する前に定義した、物理的な上から下への名称・値の対応。
fn expected(count: u16) -> Vec<Vec<String>> {
    std::iter::once(vec!["Summary".to_string()])
        .chain((0..count).map(|index| vec![format!("Label-{index}"), format!("Value-{index}")]))
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 16,
        failure_persistence: Some(Box::new(FileFailurePersistence::Direct("tests/source_table_logical_rows.proptest-regressions"))),
        ..ProptestConfig::default()
    })]
    /// 行数・行間・描画順にかかわらず、各値は対応する名称と同じ一意なWord行に残る。
    #[test]
    fn original_row_association_is_independent_of_paint_order(
        count in 3u16..7,
        pitch in 16u16..30,
        reverse in any::<bool>(),
        units in any::<bool>(),
    ) {
        let mut rows = expected(count);
        if units { rows.insert(1, vec![String::new(), "units".to_string()]); }
        prop_assert_eq!(table_rows(&source_with_units(count, pitch, reverse, true, units)), rows);
    }
}

/// 新規領域だけに所有原本を保存し、全ページの確認前にはfile製品APIへ渡さない。
#[test]
#[ignore = "fresh JADE_LOGICAL_TABLE_EXPORT_DIR required; review all source pages before file conversion"]
fn export_owned_logical_rows_before_file_product() {
    let dir = std::path::PathBuf::from(std::env::var_os("JADE_LOGICAL_TABLE_EXPORT_DIR").unwrap());
    std::fs::create_dir(&dir).unwrap();
    for (name, bytes) in [
        ("merged-header-synchronized.pdf", source(3, 25, false, true)),
        ("merged-header-bottom-up.pdf", source(3, 25, true, true)),
        (
            "merged-header-numeric-units.pdf",
            source_with_units(3, 25, false, true, true),
        ),
        (
            "merged-header-unmatched-multiline.pdf",
            source(3, 25, false, false),
        ),
    ] {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(name))
            .unwrap();
        file.write_all(&bytes).unwrap();
    }
}
