//! 一em未満の数値間隔を通常IRでは結合し、Word用の補助情報だけで実測operandを保つ。
use jade_pdf2docx_parser::{
    ParseOptions, ParsedDocument, SourceCharacterSpacing, parse_pdf_bytes,
    parse_pdf_bytes_for_word_with_spacing,
};
use proptest::prelude::*;

/// 保存済みPDFや描画fontを追加せず、明示幅の有無と表示原点を制御する所有入力。
fn source(content: &str, measured: bool, crop: bool) -> Vec<u8> {
    source_with_attributes(
        content,
        measured,
        if crop { "/CropBox [10 20 500 700]" } else { "" },
    )
}

/// 回転や部分切り抜きも正式なpage辞書として組み立て、xrefの位置を保つ。
fn source_with_attributes(content: &str, measured: bool, attributes: &str) -> Vec<u8> {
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
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {attributes} /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        font,
    ];
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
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

/// 公開Word経路の本文と、通常IRを変更しない付随情報を一緒に返す。
fn word(content: &str, measured: bool, crop: bool) -> (ParsedDocument, SourceCharacterSpacing) {
    parse_pdf_bytes_for_word_with_spacing(
        "owned-source-numeric-tj-pairs.pdf",
        &source(content, measured, crop),
        &ParseOptions::default(),
    )
    .unwrap()
}

/// 人口推計の最初の二数値を、文字列の空白から推測せず元operandの矩形へ対応させる。
#[test]
fn preserves_measured_pair_without_changing_joined_body_or_later_one_em_boundary() {
    let content = "BT /F 10 Tf 20 600 Td [(63,014) -792.7 (118,533) -1300.6 (57,520)] TJ ET";
    let (parsed, proof) = word(content, true, false);
    let ordinary = parse_pdf_bytes("owned-ordinary.pdf", &source(content, true, false)).unwrap();
    assert_eq!(parsed.text_elements, ordinary.text_elements);
    assert_eq!(parsed.text_elements[0].text, "63,014 118,533");
    let pair = proof
        .numeric_tj_pair(&parsed.text_elements[0])
        .expect("measured source operands");
    assert_eq!(
        [pair[0].text.as_str(), pair[1].text.as_str()],
        ["63,014", "118,533"]
    );
    for (element, left, right) in [(&pair[0], 20., 50.), (&pair[1], 57.927, 92.927)] {
        assert!((element.bounds.x0 - left).abs() < 0.001);
        assert!((element.bounds.x1 - right).abs() < 0.001);
        assert_eq!(element.baseline_y, Some(600.));
    }
    assert!(proof.numeric_tj_pair(&parsed.text_elements[1]).is_none());
}

/// 表示原点の移動は親と二operandへ同じように適用する。
#[test]
fn crop_translation_preserves_the_same_owner_and_child_coordinates() {
    let (parsed, proof) = word("BT /F 8 Tf 20 600 Td [(12) -800 (34)] TJ ET", true, true);
    let owner = &parsed.text_elements[0];
    let pair = proof
        .numeric_tj_pair(owner)
        .expect("translated source pair");
    assert_eq!(owner.bounds.x0, 10.);
    assert_eq!(pair[0].bounds.x0, 10.);
    assert!((pair[1].bounds.x0 - 24.4).abs() < 0.001);
    assert_eq!(pair[0].baseline_y, Some(580.));
    assert_eq!(pair[1].baseline_y, Some(580.));
}

/// 一つのliteral内の空白、推定幅、非数値、三つ目の結合operandから二数値を捏造しない。
#[test]
fn ambiguous_unmeasured_and_non_numeric_inputs_have_no_pair_proof() {
    for (array, measured) in [
        ("[(12 34)]", true),
        ("[(12) -800 (34)]", false),
        ("[(word) -800 (34)]", true),
        ("[(12) -800 (word)]", true),
        ("[(12) 0 (34)]", true),
        ("[(12) 800 (34)]", true),
        ("[(12) -800 (34) -800 (56)]", true),
        ("[(12) -800 (34) 0 (5)]", true),
    ] {
        let (parsed, proof) = word(
            &format!("BT /F 8 Tf 20 600 Td {array} TJ ET"),
            measured,
            false,
        );
        assert!(
            parsed
                .text_elements
                .iter()
                .all(|t| proof.numeric_tj_pair(t).is_none()),
            "{array}"
        );
    }
}

/// 重複描画で一意な所有がない場合と、利用側が親を書き換えた場合は根拠を返さない。
#[test]
fn duplicate_and_modified_owners_are_rejected() {
    let draw = "BT /F 8 Tf 20 600 Td [(12) -800 (34)] TJ ET";
    let (duplicate, proof) = word(&format!("{draw}\n{draw}"), true, false);
    assert!(
        duplicate
            .text_elements
            .iter()
            .all(|t| proof.numeric_tj_pair(t).is_none())
    );
    let (parsed, proof) = word(draw, true, false);
    let owner = &parsed.text_elements[0];
    assert!(proof.numeric_tj_pair(owner).is_some());
    for i in 0..8 {
        let mut altered = owner.clone();
        match i {
            0 => altered.text.push('0'),
            1 => altered.bounds.x0 += 0.01,
            2 => altered.baseline_y = Some(599.),
            3 => altered.font_name = Some("Other".into()),
            4 => altered.page += 1,
            5 => altered.font_size += 0.1,
            6 => altered.fill_color = Some("FF0000".into()),
            _ => altered.font_weight = Some(700),
        }
        assert!(proof.numeric_tj_pair(&altered).is_none());
    }
}

/// 別show命令・不可視描画・回転・切り抜きから、二operandの完全な位置を推定しない。
#[test]
fn separate_shows_hidden_rotated_and_clipped_text_have_no_pair_proof() {
    let draw = "BT /F 8 Tf 20 600 Td [(12) -800 (34)] TJ ET";
    for (content, attributes) in [
        ("BT /F 8 Tf 20 600 Td (12) Tj (34) Tj ET".into(), ""),
        (
            "BT /F 8 Tf 3 Tr 20 600 Td [(12) -800 (34)] TJ ET".into(),
            "",
        ),
        (format!("q 0 1 -1 0 612 0 cm {draw} Q"), ""),
        (draw.into(), "/Rotate 90"),
        (draw.into(), "/Rotate 180"),
        (draw.into(), "/CropBox [25 20 500 700]"),
        (format!("q 25 590 100 30 re W n {draw} Q"), ""),
    ] {
        let bytes = source_with_attributes(&content, true, attributes);
        let (parsed, proof) = parse_pdf_bytes_for_word_with_spacing(
            "owned-unproven-numeric-pair.pdf",
            &bytes,
            &ParseOptions::default(),
        )
        .unwrap();
        assert!(
            parsed
                .text_elements
                .iter()
                .all(|t| proof.numeric_tj_pair(t).is_none()),
            "{content}: {attributes}"
        );
    }
}

/// 補助断片も同じ累積確保上限に従い、容量不足を根拠の省略として成功させない。
#[test]
fn numeric_pair_storage_obeys_the_shared_metadata_budget() {
    let bytes = source("BT /F 8 Tf 20 600 Td [(12) -800 (34)] TJ ET", true, false);
    let parse = |limit| {
        parse_pdf_bytes_for_word_with_spacing(
            "owned-numeric-pair-budget.pdf",
            &bytes,
            &ParseOptions {
                limits: jade_pdf2docx_parser::ParseLimits {
                    max_total_metadata_workspace_bytes: limit,
                    ..Default::default()
                },
                ..Default::default()
            },
        )
    };
    let mut low = 0;
    let mut high = jade_pdf2docx_parser::ParseLimits::default().max_total_metadata_workspace_bytes;
    while low < high {
        let middle = low + (high - low) / 2;
        if parse(middle).is_ok() {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    assert!(low > 0);
    assert!(matches!(
        parse(low - 1),
        Err(jade_pdf2docx_parser::ParseError::ResourceLimit {
            resource: "metadata workspace bytes",
            ..
        })
    ));
    let (parsed, proof) = parse(low).unwrap();
    assert!(proof.numeric_tj_pair(&parsed.text_elements[0]).is_some());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 平行移動・文字サイズ・一em未満の間隔を変えても実測座標を同じ式で保つ。
    #[test]
    fn source_operands_follow_translation_and_scale(
        x in 20u16..150, y in 100u16..600, size in 6u16..24, gap in 250u16..1000,
        left in 10u16..99, right in 10u16..99,
    ) {
        let content = format!("BT /F {size} Tf {x} {y} Td [({left}) -{gap} ({right})] TJ ET");
        let (parsed, proof) = word(&content, true, false);
        prop_assert_eq!(parsed.text_elements.len(), 1);
        let pair = proof.numeric_tj_pair(&parsed.text_elements[0]);
        prop_assert!(pair.is_some());
        let pair = pair.unwrap();
        let expected = f32::from(x) + f32::from(size) * (1. + f32::from(gap) / 1000.);
        prop_assert!((pair[1].bounds.x0 - expected).abs() < 0.001);
        prop_assert_eq!(pair[0].baseline_y, Some(f32::from(y)));
        prop_assert_eq!(pair[1].baseline_y, Some(f32::from(y)));
    }
}
