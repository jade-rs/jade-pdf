//! 短い数値間隔を従来どおり結合しても、後続する実測TJの広い位置間隔を失わない。
use jade_pdf2docx_parser::{ParsedTextElement, parse_pdf_bytes};
use proptest::prelude::*;

/// 描画用fontは添付せず、明示500単位の字幅で位置だけを確認する所有PDF。
fn source(content: &str, measured: bool) -> Vec<u8> {
    let font = if measured {
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths [{}] >>",
            vec!["500"; 95].join(" ")
        )
    } else {
        "<< /Type /Font /Subtype /Type1 /BaseFont /OwnedUnknown /Encoding /WinAnsiEncoding >>"
            .into()
    };
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1000 792] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>".into(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        font,
    ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer << /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    pdf
}

/// 公開bytes APIを通し、文字・実測の矩形・baselineを加工せず返す。
fn extract(array: &str, measured: bool) -> Vec<ParsedTextElement> {
    let content = format!("BT /F 10 Tf 20 600 Td {array} TJ ET");
    parse_pdf_bytes(
        "owned-numeric-tj-atom-positions.pdf",
        &source(&content, measured),
    )
    .unwrap()
    .text_elements
}

/// 原本と同じ0.7927emの結合を保持し、続く1.3006em以上の数値位置を再び分離する。
#[test]
fn a_joined_numeric_pair_does_not_swallow_later_wide_tj_gaps() {
    let elements = extract(
        "[(63,014) -792.7 (118,533) -1300.6 (57,520) -1300.6 (61,013) -1808.5 (4,064) -2077.8 (2,063) -1808.5 (2,002)]",
        true,
    );
    assert_eq!(
        elements.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(),
        [
            "63,014 118,533",
            "57,520",
            "61,013",
            "4,064",
            "2,063",
            "2,002"
        ]
    );
    for (element, x) in elements
        .iter()
        .zip([20., 105.933, 148.939, 197.024, 242.802, 285.887])
    {
        assert!((element.bounds.x0 - x).abs() < 0.001, "{element:?}");
        assert_eq!(element.baseline_y, Some(600.));
    }
}

/// 非数値operand、別TJ、短い間隔を、蓄積した本文の末尾だけを見て数値列にしない。
#[test]
fn non_numeric_atoms_and_short_gaps_keep_the_legacy_join() {
    for array in [
        "[(12) -500 (34) -1500 (word) -1500 (56)]",
        "[(word) -500 (12) -1500 (34)]",
        "[(12 34) -1500 (56)]",
        "[(12) -500 (34) -1500 (12,34) -1500 (56)]",
        "[(12) -500 (34) -1500 (x56) -1500 (78)]",
        "[(12) -500 (34) -999.9 (56)]",
    ] {
        let actual = extract(array, true);
        assert_eq!(actual.len(), 1, "{array}: {actual:?}");
    }
    let pdf = source(
        "BT /F 10 Tf 20 600 Td [(12) -500 (34)] TJ 0 -20 Td [(word) -1500 (56)] TJ ET",
        true,
    );
    let actual = parse_pdf_bytes("owned-separate-tj.pdf", &pdf).unwrap();
    assert_eq!(actual.text_elements.len(), 2);
    assert_eq!(actual.text_elements[1].text, "word 56");
}

/// 推定幅だけのfontでは、新しい原本矩形の根拠を作らない。
#[test]
fn unmeasured_numeric_atoms_do_not_create_position_proof() {
    let actual = extract("[(12) -500 (34) -1500 (56)]", false);
    assert_eq!(actual.len(), 1);
    assert_eq!(actual[0].text, "12 34 56");
}

/// 個別には不完全なoperandから組み上がる十進数も、従来の一em境界を維持する。
#[test]
fn decimals_assembled_from_non_decimal_atoms_keep_existing_boundaries() {
    for (array, expected) in [
        ("[(1.) 0 (25) -1500 (34)]", ["1.25", "34"]),
        ("[(1) 0 (,) 0 (234) -1500 (56)]", ["1,234", "56"]),
    ] {
        let actual = extract(array, true);
        assert_eq!(
            actual.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(),
            expected
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 最初の間隔を一em未満に保ち、後続の一em以上の境界と実測の位置を変更しない。
    #[test]
    fn joined_prefix_does_not_disable_the_inclusive_one_em_boundary(
        tight in 200u16..1000,
        wide in 1000u16..4000,
        first in 10u16..99,
        second in 10u16..99,
        third in 10u16..99,
    ) {
        let array = format!("[({first}) -{tight} ({second}) -{wide} ({third})]");
        let actual = extract(&array, true);
        prop_assert_eq!(actual.len(), 2, "{}", array);
        prop_assert_eq!(&actual[0].text, &format!("{first} {second}"));
        prop_assert_eq!(&actual[1].text, &third.to_string());
        let expected_x = 40. + f32::from(tight + wide) * 0.01;
        prop_assert!((actual[1].bounds.x0 - expected_x).abs() < 0.001);
        prop_assert_eq!(actual[1].baseline_y, Some(600.));
    }
}
