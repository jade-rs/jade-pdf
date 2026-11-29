//! 元programのページ別名を付けても、同じ原本要素の明示Tcを失わない。
use super::{SOURCE, owned_cid_font, reuse, source_with};
use proptest::prelude::*;

/// 同名の別programで日・本を二文字ずつ描き、原本の明示字間を付ける。
fn source(spacing: f32, reverse: bool, overprint: bool) -> Vec<u8> {
    let programs = [0x65e5, 0x672c].map(|unicode| {
        let fonts = reuse(SOURCE, &owned_cid_font(), unicode);
        assert_eq!(fonts.len(), 1);
        fonts.into_iter().next().unwrap().bytes
    });
    source_with("OwnedSharedCJK", reverse, false, &programs, |objects| {
        for index in [3, 9] {
            let draw = format!("BT /F 12 Tf {spacing} Tc 20 120 Td <00010001> Tj ET");
            objects[index] = super::page_attribute_pdf::stream(&if overprint {
                format!("{draw}\n{draw}")
            } else {
                draw
            });
        }
        objects[5] = objects[5].replace("<0041>", "<65E5>");
        objects[11] = objects[11].replace("<0042>", "<672C>");
    })
}

/// 確認済みprogramを選ぶ最終要素に、原本の字間だけが対応しているか調べる。
fn assert_spacing(
    parsed: &crate::ParsedDocument,
    spacing: &crate::SourceCharacterSpacing,
    expected: i32,
) {
    assert_eq!(parsed.embedded_fonts.len(), 2);
    assert_eq!(parsed.text_elements.len(), 2);
    for text in ["日日", "本本"] {
        let element = parsed
            .text_elements
            .iter()
            .find(|t| t.text == text)
            .unwrap();
        let name = element.font_name.as_deref().unwrap();
        assert!(name.starts_with("JadeCIDScope"));
        assert!(
            parsed
                .embedded_fonts
                .iter()
                .any(|font| font.font_name == name)
        );
        assert_eq!(spacing.get(element), Some(expected), "{text}: {name}");
    }
}

/// byte APIで別名を持つ最終要素へ、元の和文Tcを保持する。
#[test]
fn scoped_font_aliases_preserve_explicit_cjk_tracking() {
    let (parsed, spacing) = crate::parse_pdf_bytes_for_word_with_spacing(
        "owned-scoped-cjk-tracking.pdf",
        &source(1.25, false, false),
        &crate::ParseOptions::default(),
    )
    .unwrap();
    assert_spacing(&parsed, &spacing, 25);
}

/// SDK再照合後にも、ページごとの元programと同じ原本字間を返す。
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_scoped_font_aliases_preserve_explicit_cjk_tracking() {
    let input = source(-1.25, true, false);
    let limits = crate::ParseLimits::default();
    let mut budget = crate::decode::DecodeBudget::new(&limits);
    budget.capture_character_spacing = true;
    let (parsed, spacing) = crate::pdfium_backend::parse_pdf_with_source_spacing(
        std::path::Path::new("owned-native-scoped-cjk-tracking.pdf"),
        &input,
        &limits,
        &budget,
    )
    .unwrap();
    assert_spacing(&parsed, &spacing, -25);
}

/// 同じ座標の重ね刷りで破棄した根拠を、別名の付け替えで復活させない。
#[test]
fn scoped_aliases_do_not_revive_ambiguous_tracking() {
    let (parsed, spacing) = crate::parse_pdf_bytes_for_word_with_spacing(
        "owned-scoped-cjk-overprint.pdf",
        &source(1.25, false, true),
        &crate::ParseOptions::default(),
    )
    .unwrap();
    assert_eq!(parsed.embedded_fonts.len(), 2);
    assert_eq!(parsed.text_elements.len(), 4);
    assert!(
        parsed
            .text_elements
            .iter()
            .all(|text| spacing.get(text).is_none())
    );
}

/// 別名の更新後も、元のページ・座標・本文・fontを変えた要素には字間を渡さない。
#[test]
fn scoped_tracking_requires_the_unchanged_source_key() {
    let (parsed, spacing) = crate::parse_pdf_bytes_for_word_with_spacing(
        "owned-scoped-cjk-key.pdf",
        &source(1.25, false, false),
        &crate::ParseOptions::default(),
    )
    .unwrap();
    assert_spacing(&parsed, &spacing, 25);
    let original = &parsed.text_elements[0];
    for change in 0..7 {
        let mut altered = original.clone();
        match change {
            0 => altered.page += 1,
            1 => altered.bounds.x0 = f32::from_bits(altered.bounds.x0.to_bits() + 1),
            2 => altered.baseline_y = Some(altered.baseline_y.unwrap() + 0.01),
            3 => altered.font_size += 0.01,
            4 => altered.text.push('日'),
            5 => altered.font_name = Some("OwnedSharedCJK".into()),
            _ => altered.font_name = original.font_name.as_ref().map(|name| name.to_lowercase()),
        }
        assert_eq!(spacing.get(&altered), None, "changed field {change}");
    }
}

/// 停止した共有予算で別名を変更しても、確定済みの字間キーを破壊しない。
#[test]
fn stopped_budget_does_not_mutate_tracking_font_keys() {
    let (parsed, mut spacing) = crate::parse_pdf_bytes_for_word_with_spacing(
        "owned-scoped-cjk-stopped.pdf",
        &source(1.25, false, false),
        &crate::ParseOptions::default(),
    )
    .unwrap();
    let element = &parsed.text_elements[0];
    let budget = crate::decode::DecodeBudget::default();
    assert!(budget.charge_metadata_workspace_bytes(u64::MAX).is_none());
    assert_eq!(
        spacing.rename_font_in_pages(
            &budget,
            element.font_name.as_deref().unwrap(),
            "OtherProgram",
            |page| page == element.page,
        ),
        None
    );
    assert_eq!(spacing.get(element), Some(25));
    assert!(matches!(
        budget.check(),
        Err(crate::ParseError::ResourceLimit { .. })
    ));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// ページの順序と詰め・拡げを変えても、元のTcを別ページへ転用しない。
    #[test]
    fn scoped_tracking_is_page_order_and_spacing_invariant(
        reverse in any::<bool>(),
        quarter in (-12i16..=12).prop_filter("明示字間", |q| *q != 0),
    ) {
        let (parsed, spacing) = crate::parse_pdf_bytes_for_word_with_spacing(
            "owned-scoped-cjk-tracking-property.pdf",
            &source(f32::from(quarter) / 4., reverse, false),
            &crate::ParseOptions::default(),
        ).unwrap();
        assert_spacing(&parsed, &spacing, i32::from(quarter) * 5);
    }
}
