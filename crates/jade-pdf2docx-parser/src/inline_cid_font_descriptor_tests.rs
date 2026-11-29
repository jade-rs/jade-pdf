//! 直接辞書のFontDescriptorでも、既存cmapと元CIDを確認したprogramだけを保存する。
use super::{SOURCE, checksum, owned_cid_font, page_attribute_pdf, reuse, table_offset};
use proptest::prelude::*;

/// 先に検証済みの修復経路で、一つの可視Aをgid1へ割り当てた所有fontを作る。
fn program() -> Vec<u8> {
    let fonts = reuse(SOURCE, &owned_cid_font(), 65);
    assert_eq!(fonts.len(), 1);
    fonts.into_iter().next().unwrap().bytes
}

/// 原本辞書の配置を変えても、font payloadとobject番号を固定した素材を返す。
fn objects(name: &str, font: &[u8]) -> Vec<String> {
    vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F 5 0 R >> >> >>".into(),
        page_attribute_pdf::stream("BT /F 12 Tf 20 120 Td <0001> Tj ET"),
        format!("<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>"),
        format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /FontDescriptor << /Type /FontDescriptor /FontName /{name} /Flags 4 /FontFile2 8 0 R /Ascent 800 /Descent -200 /FontBBox [0 0 1000 1000] >> /CIDToGIDMap /Identity /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 1000 /W [1 [1000]] >>"),
        page_attribute_pdf::stream("1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfchar <0001> <0041> endbfchar"),
        page_attribute_pdf::stream(&"0".repeat(font.len())),
    ]
}

/// 子辞書・配列の参照形だけを変更し、所有関係とprogramは変えない。
fn descendant_form(objects: &mut Vec<String>, direct: bool, indirect_array: bool) {
    let child = if direct {
        let child = objects[5].clone();
        objects[5] = "<< /Type /OwnedUnused >>".into();
        child
    } else {
        "6 0 R".into()
    };
    let array = format!("[{child}]");
    let replacement = if indirect_array {
        objects.push(array);
        format!("{} 0 R", objects.len())
    } else {
        array
    };
    objects[4] = objects[4].replace("[6 0 R]", &replacement);
}

/// 外部fontやPDFを保存せず、直接descriptorと正式xrefを持つ一ページを作る。
fn pdf(name: &str, font: &[u8], replacements: &[(&str, &str)], extra: &[String]) -> Vec<u8> {
    let mut objects = objects(name, font);
    for body in &mut objects {
        for (from, to) in replacements {
            *body = body.replace(from, to);
        }
    }
    objects.extend_from_slice(extra);
    encode(&objects, font)
}

/// バイナリprogramを文字列へ変えず、確定したLengthとxrefの同長placeholderへ入れる。
fn encode(objects: &[String], font: &[u8]) -> Vec<u8> {
    let mut bytes = page_attribute_pdf::pdf(objects);
    let marker = format!("8 0 obj\n<< /Length {} >>\nstream\n", font.len());
    let start = bytes
        .windows(marker.len())
        .position(|p| p == marker.as_bytes())
        .unwrap()
        + marker.len();
    bytes[start..start + font.len()].copy_from_slice(font);
    bytes
}

/// 名前はresourceの同一性だけに使い、原本programを一byteも書き換えない。
#[test]
fn complete_unicode_program_survives_direct_cid_descriptor() {
    let font = program();
    for name in ["OwnedDirect", "CIDFont+F1", "ABCDEF+OwnedDirect"] {
        let parsed =
            crate::parse_pdf_bytes("owned-inline-CID.pdf", &pdf(name, &font, &[], &[])).unwrap();
        assert!(parsed.text_elements.iter().any(|text| text.text == "A"));
        assert_eq!(parsed.embedded_fonts.len(), 1, "{name}");
        assert_eq!(parsed.embedded_fonts[0].font_name, name);
        assert_eq!(parsed.embedded_fonts[0].bytes, font);
    }
}

/// CIDFont自体もDescendantFontsの直接辞書である場合に、元programを取りこぼさない。
#[test]
fn direct_descendant_and_direct_descriptor_keep_original_program() {
    let font = program();
    for indirect_array in [false, true] {
        let mut objects = objects("OwnedDirect", &font);
        descendant_form(&mut objects, true, indirect_array);
        let input = encode(&objects, &font);
        let parsed = crate::parse_pdf_bytes("owned-direct-descendant.pdf", &input).unwrap();
        assert_eq!(parsed.embedded_fonts.len(), 1);
        assert_eq!(parsed.embedded_fonts[0].bytes, font);
    }
}

/// 直接子辞書も、PDF escapeを復号したWord名の衝突や配列の共有を推測で解決しない。
#[test]
fn descendant_forms_reject_ambiguous_names_and_shared_arrays() {
    let font = program();
    for direct in [false, true] {
        for indirect_array in [false, true] {
            let mut source = objects("OwnedDirect", &font);
            descendant_form(&mut source, direct, indirect_array);
            source.push(
                "<< /Type /FontDescriptor /FontName /owne#64direct /Flags 4 /FontFile2 8 0 R >>"
                    .into(),
            );
            let parsed =
                crate::parse_pdf_bytes("owned-inline-name-collision.pdf", &encode(&source, &font))
                    .unwrap();
            assert!(
                !parsed
                    .embedded_fonts
                    .iter()
                    .any(|font| font.font_name == "OwnedDirect"),
                "{direct} {indirect_array}"
            );
        }
    }
    for direct in [false, true] {
        let mut source = objects("OwnedDirect", &font);
        descendant_form(&mut source, direct, true);
        source.push(source[4].replace("/BaseFont /OwnedDirect", "/BaseFont /OtherOwner"));
        let parsed =
            crate::parse_pdf_bytes("owned-shared-inline-array.pdf", &encode(&source, &font))
                .unwrap();
        assert!(parsed.embedded_fonts.is_empty(), "{direct}");
    }
}

/// 完成済みcmapでも、元CIDと違うUnicode字形やPDF幅を正しいと推測しない。
#[test]
fn conflicting_unicode_glyph_and_width_keep_fallback() {
    let font = program();
    for change in [
        ("<0001> <0041>", "<0001> <0042>"),
        ("/W [1 [1000]]", "/W [1 [900]]"),
        ("/CIDToGIDMap /Identity", "/CIDToGIDMap 7 0 R"),
    ] {
        let parsed = crate::parse_pdf_bytes(
            "owned-inline-CID.pdf",
            &pdf("OwnedDirect", &font, &[change], &[]),
        )
        .unwrap();
        assert!(parsed.embedded_fonts.is_empty(), "{change:?}");
    }
}

/// 間接descriptorに既に使われるWord名を、直接辞書で二重に名乗らない。
#[test]
fn same_word_name_on_another_descriptor_remains_ambiguous() {
    let font = program();
    let extra =
        ["<< /Type /FontDescriptor /FontName /owneddirect /Flags 4 /FontFile2 8 0 R >>".into()];
    let parsed = crate::parse_pdf_bytes(
        "owned-inline-CID.pdf",
        &pdf("OwnedDirect", &font, &[], &extra),
    )
    .unwrap();
    assert!(
        !parsed
            .embedded_fonts
            .iter()
            .any(|f| f.font_name == "OwnedDirect")
    );
}

/// 元tableのchecksumも更新し、拒否の理由を破損ではなく実際の埋め込み権利に固定する。
fn permission_font(permission: u16) -> Vec<u8> {
    let mut font = program();
    let os2 = table_offset(&font, b"OS/2");
    font[os2 + 8..os2 + 10].copy_from_slice(&permission.to_be_bytes());
    let head = table_offset(&font, b"head");
    font[head + 8..head + 12].fill(0);
    let count = usize::from(u16::from_be_bytes(font[4..6].try_into().unwrap()));
    for index in 0..count {
        let at = 12 + index * 16;
        let start = u32::from_be_bytes(font[at + 8..at + 12].try_into().unwrap()) as usize;
        let len = u32::from_be_bytes(font[at + 12..at + 16].try_into().unwrap()) as usize;
        let sum = checksum(&font[start..start + len]);
        font[at + 4..at + 8].copy_from_slice(&sum.to_be_bytes());
    }
    let adjustment = 0xb1b0afbau32.wrapping_sub(checksum(&font));
    font[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    font
}

/// 直接辞書でもrestricted・preview-only・bitmap-onlyをeditable embeddingへ広げない。
#[test]
fn direct_descriptor_keeps_embedding_permission_guards() {
    for permission in [2, 4, 0x200, 0x208] {
        let parsed = crate::parse_pdf_bytes(
            "owned-inline-CID.pdf",
            &pdf("OwnedDirect", &permission_font(permission), &[], &[]),
        )
        .unwrap();
        assert!(parsed.embedded_fonts.is_empty(), "{permission}");
    }
}

/// 重複key・未確認世代・名前不一致・複数のType0所有者を受け入れない。
#[test]
fn direct_descriptor_requires_unambiguous_context() {
    let font = program();
    for change in [
        ("/Flags 4", "/Flags 4 /Flags 32"),
        ("/FontFile2 8 0 R", "/FontFile2 8 0 R /FontFile2 7 0 R"),
        ("/FontFile2 8 0 R", "/FontFile2 8 1 R"),
        ("/FontName /OwnedDirect", "/FontName /Other"),
        ("/Identity-H", "/Identity-V"),
    ] {
        let parsed = crate::parse_pdf_bytes(
            "owned-inline-CID.pdf",
            &pdf("OwnedDirect", &font, &[change], &[]),
        )
        .unwrap();
        assert!(parsed.embedded_fonts.is_empty(), "{change:?}");
    }
    let extra = ["<< /Type /Font /Subtype /Type0 /BaseFont /Other /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>".into()];
    let parsed = crate::parse_pdf_bytes(
        "owned-inline-CID.pdf",
        &pdf("OwnedDirect", &font, &[], &extra),
    )
    .unwrap();
    assert!(parsed.embedded_fonts.is_empty());
}

/// font保存量上限0で部分fontを黙って返さず、共有上限を正しく報告する。
#[test]
fn direct_font_obeys_zero_font_budget() {
    let font = program();
    let limits = crate::ParseLimits {
        max_total_embedded_font_bytes: 0,
        ..Default::default()
    };
    let result = crate::parse_pdf_bytes_with_limits(
        "owned-inline-CID.pdf",
        &pdf("OwnedDirect", &font, &[], &[]),
        &limits,
    );
    assert!(matches!(
        result,
        Err(crate::ParseError::ResourceLimit { limit: 0, .. })
    ));
}

/// native補完で未対応の可視文字が加わっても、直接descriptorのfontを使い続けない。
#[test]
fn text_revalidation_removes_an_uncovered_visible_character() {
    let font = program();
    let input = pdf("OwnedDirect", &font, &[], &[]);
    let budget = crate::decode::DecodeBudget::default();
    let (mut parsed, _, _) = crate::parser::parse_pdf_bytes_with_viewports(
        "owned-inline-revalidation.pdf".into(),
        &input,
        &crate::ParseLimits::default(),
        &budget,
    )
    .unwrap();
    assert_eq!(parsed.embedded_fonts.len(), 1);
    parsed.text_elements[0].text = "B".into();
    crate::parser::inline_cid_fonts::retain_actual(
        &budget,
        &input,
        &mut parsed.embedded_fonts,
        &parsed.text_elements,
    );
    assert!(parsed.embedded_fonts.is_empty());
    budget.check().unwrap();
}

/// 再構築しない経路では、table checksumが正しくても全体調整値の破損を保存しない。
#[test]
fn inline_program_requires_original_whole_font_checksum() {
    let mut font = program();
    let head = table_offset(&font, b"head");
    font[head + 8] ^= 1;
    assert_ne!(checksum(&font), 0xb1b0afba);
    let parsed = crate::parse_pdf_bytes(
        "owned-inline-checksum.pdf",
        &pdf("OwnedDirect", &font, &[], &[]),
    )
    .unwrap();
    assert!(parsed.embedded_fonts.is_empty());
}

/// 全tableのpayloadとchecksumを保っても、非整列のstandalone programは採用しない。
#[test]
fn inline_program_requires_four_byte_table_alignment() {
    let original = program();
    let count = usize::from(u16::from_be_bytes(original[4..6].try_into().unwrap()));
    let directory_end = 12 + count * 16;
    let mut font = original[..directory_end].to_vec();
    font.push(0);
    font.extend_from_slice(&original[directory_end..]);
    for index in 0..count {
        let at = 12 + index * 16 + 8;
        let offset = u32::from_be_bytes(font[at..at + 4].try_into().unwrap());
        assert_eq!(offset % 4, 0);
        font[at..at + 4].copy_from_slice(&(offset + 1).to_be_bytes());
    }
    let head = table_offset(&font, b"head");
    font[head + 8..head + 12].fill(0);
    // head自体も非整列なので、全体wordへ跨るfieldのbyte位置を補って調整する。
    let adjustment = 0xb1b0afbau32
        .wrapping_sub(checksum(&font))
        .rotate_left(((head + 8) % 4 * 8) as u32);
    font[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    assert_eq!(checksum(&font), 0xb1b0afba);
    let parsed = crate::parse_pdf_bytes(
        "owned-inline-unaligned.pdf",
        &pdf("OwnedDirect", &font, &[], &[]),
    )
    .unwrap();
    assert!(parsed.embedded_fonts.is_empty());
}

proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(32))]
    /// 任意のASCII familyでも直接descriptorの同じ元programと字形を保持する。
    #[test]
    fn arbitrary_name_preserves_the_same_source_program(suffix in "[A-Za-z]{1,20}", direct in any::<bool>(), indirect_array in any::<bool>()) {
        let name = format!("Owned{suffix}");
        let font = program();
        let mut source = objects(&name, &font);
        descendant_form(&mut source, direct, indirect_array);
        let parsed = crate::parse_pdf_bytes("owned-inline-CID.pdf", &encode(&source, &font)).unwrap();
        prop_assert_eq!(parsed.embedded_fonts.len(), 1);
        prop_assert_eq!(&parsed.embedded_fonts[0].font_name, &name);
        prop_assert_eq!(&parsed.embedded_fonts[0].bytes, &font);
    }

    /// 辞書の配置にかかわらず、実CIDの元advanceと異なるPDF幅を拒否する。
    #[test]
    fn arbitrary_incompatible_width_keeps_fallback(width in (0u16..=2000).prop_filter("original advance differs", |width| *width != 1000), direct in any::<bool>(), indirect_array in any::<bool>()) {
        let font = program();
        let mut source = objects("OwnedDirect", &font);
        source[5] = source[5].replace("/W [1 [1000]]", &format!("/W [1 [{width}]]"));
        descendant_form(&mut source, direct, indirect_array);
        let parsed = crate::parse_pdf_bytes("owned-inline-CID-width.pdf", &encode(&source, &font)).unwrap();
        prop_assert!(parsed.embedded_fonts.is_empty());
    }
}
