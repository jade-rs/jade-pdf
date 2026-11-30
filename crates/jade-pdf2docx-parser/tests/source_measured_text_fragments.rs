//! 通常IRで結合したラベルと複数数値を、推定字幅や文字列分割なしで元の断片へ対応させる。
use jade_pdf2docx_parser::{
    ParseOptions, ParsedDocument, SourceCharacterSpacing, parse_pdf_bytes,
    parse_pdf_bytes_for_word_with_spacing,
};
use proptest::prelude::*;
#[allow(dead_code)]
#[path = "support/page_attribute_pdf.rs"]
mod fixture;

/// 明示幅・表示属性・原本の描画命令だけを変え、保存PDFを増やさず入力を作る。
fn source(content: &str, measured: bool, attributes: &str) -> Vec<u8> {
    let font = if measured {
        format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 /Widths [{}] >>",
            vec!["500"; 95].join(" ")
        )
    } else {
        "<< /Type /Font /Subtype /Type1 /BaseFont /OwnedUnknown /Encoding /WinAnsiEncoding >>"
            .into()
    };
    fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1200 1600] {attributes} /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >>"
        ),
        fixture::stream(content),
        font,
    ])
}

/// 公開Word経路から通常本文と、その本文だけへ照合できる補助情報を受け取る。
fn word(
    content: &str,
    measured: bool,
    attributes: &str,
) -> (ParsedDocument, SourceCharacterSpacing) {
    parse_pdf_bytes_for_word_with_spacing(
        "owned-measured-tj-fragments.pdf",
        &source(content, measured, attributes),
        &ParseOptions::default(),
    )
    .unwrap()
}

/// ラベルと三つの数値が同じTJで結合されても、それぞれの実測範囲を保持する。
#[test]
fn mixed_label_and_three_numbers_keep_measured_source_fragments() {
    let content = "BT /F 10 Tf 20 600 Td [(2024Y) -600 (120) -800 (-5) -800 (60)] TJ ET";
    let bytes = source(content, true, "");
    let (parsed, proof) = word(content, true, "");
    let ordinary = parse_pdf_bytes("owned-ordinary.pdf", &bytes).unwrap();
    assert_eq!(parsed.text_elements, ordinary.text_elements);
    assert_eq!(parsed.text_elements.len(), 1);
    let owner = &parsed.text_elements[0];
    let parts = proof
        .measured_text_fragments(owner)
        .expect("measured TJ fragments");
    assert_eq!(
        parts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(),
        ["2024Y", "120", "-5", "60"]
    );
    for (part, (left, right)) in parts
        .iter()
        .zip([(20., 45.), (51., 66.), (74., 84.), (92., 102.)])
    {
        assert!((part.bounds.x0 - left).abs() < 0.001);
        assert!((part.bounds.x1 - right).abs() < 0.001);
        assert_eq!(part.baseline_y, Some(600.));
        assert_eq!(part.font_name, owner.font_name);
    }
    assert!(proof.numeric_tj_pair(owner).is_none());
}

/// ラベルがあるため通常IRに残る広いTJ間隔も、拡大した文字行列と元operandで実測する。
#[test]
fn mixed_label_keeps_wide_tj_gaps_under_a_scaled_text_matrix() {
    let content = "BT /F 1 Tf 10 0 0 10 20 600 Tm [(Y) -2500 (120) -1800 (-5)] TJ ET";
    let (parsed, proof) = word(content, true, "");
    let ordinary = parse_pdf_bytes("owned-wide-mixed-TJ.pdf", &source(content, true, "")).unwrap();
    assert_eq!(parsed.text_elements, ordinary.text_elements);
    assert_eq!(parsed.text_elements.len(), 1);
    let parts = proof
        .measured_text_fragments(&parsed.text_elements[0])
        .expect("wide measured mixed TJ fragments");
    assert_eq!(
        parts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(),
        ["Y", "120", "-5"]
    );
    assert!((parts[1].bounds.x0 - 50.).abs() < 0.001);
    assert!((parts[2].bounds.x0 - 83.).abs() < 0.001);
    assert!(
        parts
            .iter()
            .all(|p| p.font_size == 10. && p.baseline_y == Some(600.))
    );
}

/// 字間変更のため別TJへ分かれた一数値も、隣接する描画の全実測断片として保持する。
#[test]
fn adjacent_tj_commands_with_tracking_changes_keep_the_complete_owner() {
    let content = "BT /F 1 Tf 10 0 0 10 20 600 Tm [(Y) -2500 (120) -1800 (96)] TJ 0.0003 Tc [(3) 0 (,038) -1800 (-5)] TJ ET";
    let (parsed, proof) = word(content, true, "");
    let ordinary =
        parse_pdf_bytes("owned-adjacent-TJ-tracking.pdf", &source(content, true, "")).unwrap();
    assert_eq!(parsed.text_elements, ordinary.text_elements);
    assert_eq!(parsed.text_elements.len(), 1);
    let parts = proof
        .measured_text_fragments(&parsed.text_elements[0])
        .expect("all measured adjacent TJ fragments");
    assert_eq!(
        parts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(),
        ["Y", "120", "96", "3", ",038", "-5"]
    );
    assert!(
        parts
            .iter()
            .all(|p| p.font_size == 10. && p.baseline_y == Some(600.))
    );
}

/// 同じ文字object内の独立Tjも、元の実測位置を保つ全断片へ対応させる。
#[test]
fn adjacent_tj_literals_keep_their_measured_positions() {
    let (parsed, proof) = word("BT /F 10 Tf 20 600 Td (Y) Tj (120) Tj ET", true, "");
    assert_eq!(parsed.text_elements.len(), 1);
    let parts = proof
        .measured_text_fragments(&parsed.text_elements[0])
        .expect("measured adjacent Tj literals");
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].text, "Y");
    assert_eq!(parts[1].text, "120");
    assert_eq!(parts[0].bounds.x0, 20.);
    assert_eq!(parts[1].bounds.x0, 25.);
}

/// 別文字objectの近接本文を一つの親へ混ぜず、後続object内の根拠だけを返す。
#[test]
fn separate_text_objects_do_not_share_fragment_ownership() {
    let (parsed, proof) = word(
        "BT /F 10 Tf 20 600 Td (Z) Tj ET BT /F 10 Tf 25 600 Td [(2024Y) -600 (120) -800 (-5)] TJ ET",
        true,
        "",
    );
    assert_eq!(parsed.text_elements.len(), 2);
    assert!(
        proof
            .measured_text_fragments(&parsed.text_elements[0])
            .is_none()
    );
    let parts = proof
        .measured_text_fragments(&parsed.text_elements[1])
        .unwrap();
    assert_eq!(
        parts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(),
        ["2024Y", "120", "-5"]
    );
}

/// literal内の空白や推定幅を断片にせず、別命令・非表示・回転・切り抜きも拒否する。
#[test]
fn literal_unmeasured_separate_hidden_rotated_and_clipped_inputs_have_no_fragments() {
    let draw = "BT /F 10 Tf 20 600 Td [(2024Y) -600 (120) -800 (-5)] TJ ET";
    for (content, measured, attributes) in [
        (
            "BT /F 10 Tf 20 600 Td [(2024Y120 -5)] TJ ET".into(),
            true,
            "",
        ),
        (draw.into(), false, ""),
        (
            "BT /F 10 Tf 20 600 Td (2024Y) Tj ET BT /F 10 Tf 45 600 Td (120) Tj ET".into(),
            true,
            "",
        ),
        (
            "BT /F 10 Tf 20 600 Td [(2024Y) 100 (120) -800 (-5)] TJ ET".into(),
            true,
            "",
        ),
        (
            "BT /F 10 Tf 3 Tr 20 600 Td [(2024Y) -600 (120)] TJ ET".into(),
            true,
            "",
        ),
        (format!("q 0 1 -1 0 1200 0 cm {draw} Q"), true, ""),
        (draw.into(), true, "/Rotate 90"),
        (draw.into(), true, "/CropBox [25 20 500 700]"),
        (format!("q 25 590 100 30 re W n {draw} Q"), true, ""),
    ] {
        let (parsed, proof) = word(&content, measured, attributes);
        assert!(
            parsed
                .text_elements
                .iter()
                .all(|e| proof.measured_text_fragments(e).is_none()),
            "{content}: {attributes}"
        );
    }
}

/// 原本の一意な親と書式が一致しない場合、近くの文字から根拠を借りない。
#[test]
fn duplicate_and_modified_owners_have_no_fragments() {
    let draw = "BT /F 10 Tf 20 600 Td [(2024Y) -600 (120) -800 (-5)] TJ ET";
    let (duplicate, proof) = word(&format!("{draw} {draw}"), true, "");
    assert!(
        duplicate
            .text_elements
            .iter()
            .all(|e| proof.measured_text_fragments(e).is_none())
    );
    let (parsed, proof) = word(draw, true, "");
    let owner = &parsed.text_elements[0];
    assert!(proof.measured_text_fragments(owner).is_some());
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
        assert!(proof.measured_text_fragments(&altered).is_none());
    }
}

/// cropの原点変更は全断片へ同じように適用し、元の実測値を丸めない。
#[test]
fn crop_translation_keeps_each_measured_fragment() {
    let (parsed, proof) = word(
        "BT /F 10 Tf 20 600 Td [(2024Y) -600 (120) -800 (-5)] TJ ET",
        true,
        "/CropBox [10 20 500 700]",
    );
    let parts = proof
        .measured_text_fragments(&parsed.text_elements[0])
        .unwrap();
    assert_eq!(parts[0].bounds.x0, 10.);
    assert!((parts[1].bounds.x0 - 41.).abs() < 0.001);
    assert!(parts.iter().all(|p| p.baseline_y == Some(580.)));
}

/// 上限を超えた一つのTJから、途中までの断片を完全な所有として返さない。
#[test]
fn more_than_sixty_four_operands_do_not_return_partial_fragments() {
    let array = (0..65).map(|_| "(A) -100").collect::<Vec<_>>().join(" ");
    let (parsed, proof) = word(&format!("BT /F 2 Tf 20 600 Td [{array}] TJ ET"), true, "");
    assert!(
        parsed
            .text_elements
            .iter()
            .all(|e| proof.measured_text_fragments(e).is_none())
    );
}

/// 補助情報の確保も共有metadata予算へ課金し、不足を無言の省略として成功させない。
#[test]
fn fragment_storage_obeys_the_shared_metadata_budget() {
    let bytes = source(
        "BT /F 10 Tf 20 600 Td [(2024Y) -600 (120) -800 (-5)] TJ ET",
        true,
        "",
    );
    let parse = |limit| {
        parse_pdf_bytes_for_word_with_spacing(
            "owned-tj-fragments-budget.pdf",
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
    assert!(
        proof
            .measured_text_fragments(&parsed.text_elements[0])
            .is_some()
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 原点・字の大きさ・間隔を変えても、同じ原本の三断片を実測位置へ戻す。
    #[test]
    fn fragment_coordinates_follow_source_translation_and_size(x in 20u16..150,y in 100u16..600,size in 6u16..24,gap in 250u16..3500) {
        let content=format!("BT /F {size} Tf {x} {y} Td [(Y) -{gap} (12) -{gap} (34)] TJ ET");
        let (parsed,proof)=word(&content,true,"");
        prop_assert_eq!(parsed.text_elements.len(),1);
        let parts=proof.measured_text_fragments(&parsed.text_elements[0]);
        prop_assert!(parts.is_some());let parts=parts.unwrap();
        prop_assert_eq!(parts.len(),3);
        prop_assert_eq!(parts.iter().map(|p|p.text.as_str()).collect::<Vec<_>>(),["Y","12","34"]);
        let expected=f32::from(x)+f32::from(size)*(0.5+f32::from(gap)/1000.);
        prop_assert!((parts[1].bounds.x0-expected).abs()<0.001);
        prop_assert!(parts.iter().all(|p|p.baseline_y==Some(f32::from(y))));
    }
}
