//! 別のsubset名が同じdescriptorと元programを共有する場合を公開APIで検証する。
use super::{checksum, owned_cid_font, page_attribute_pdf, table, table_offset, word};
use proptest::prelude::*;

#[path = "ruled_tj_gap_tests.rs"]
mod ruled_tj_gap_tests;

/// gid2が矩形または空の改行になる、三glyphの原本programを作る。
fn three_glyph_program(blank_cr: bool) -> Vec<u8> {
    let original = owned_cid_font();
    let count = usize::from(word(&original, 4));
    let mut bytes = original[..12 + count * 16].to_vec();
    for index in 0..count {
        let at = 12 + index * 16;
        let tag: [u8; 4] = original[at..at + 4].try_into().unwrap();
        let mut payload = table(&original, &tag).to_vec();
        match &tag {
            b"glyf" if !blank_cr => payload.extend_from_slice(table(&original, &tag)),
            b"loca" => {
                let end = word(&payload, 4) * if blank_cr { 1 } else { 2 };
                payload.extend_from_slice(&end.to_be_bytes());
            }
            b"hhea" if blank_cr => payload[34..36].copy_from_slice(&3u16.to_be_bytes()),
            b"hmtx" if blank_cr => {
                payload = [1000u16, 0, 1000, 0, 0, 0]
                    .into_iter()
                    .flat_map(u16::to_be_bytes)
                    .collect();
            }
            b"hmtx" => payload.extend_from_slice(&0u16.to_be_bytes()),
            b"maxp" => payload[4..6].copy_from_slice(&3u16.to_be_bytes()),
            b"head" => payload[8..12].fill(0),
            _ => (),
        }
        let offset = bytes.len();
        bytes[at + 4..at + 8].copy_from_slice(&checksum(&payload).to_be_bytes());
        bytes[at + 8..at + 12].copy_from_slice(&(offset as u32).to_be_bytes());
        bytes[at + 12..at + 16].copy_from_slice(&(payload.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&payload);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }
    let head = table_offset(&bytes, b"head");
    let adjustment = 0xb1b0afbau32.wrapping_sub(checksum(&bytes));
    bytes[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    assert_eq!(checksum(&bytes), 0xb1b0afba);
    bytes
}

/// 同じdescriptorへ別名のType0とCIDFontを結び、各ToUnicodeを別streamに保存する。
fn shared_alias_pdf(second_gid: u16, second_unicode: u16, reverse: bool) -> (Vec<u8>, Vec<u8>) {
    let (objects, program) = shared_alias_objects(second_gid, second_unicode, reverse);
    (encode_alias_pdf(&objects, &program), program)
}

/// 原本辞書の破損・別所有者を追加する前に、正式な連番objectを用意する。
fn shared_alias_objects(
    second_gid: u16,
    second_unicode: u16,
    reverse: bool,
) -> (Vec<String>, Vec<u8>) {
    let program = three_glyph_program(false);
    let first = "BT /F1 10 Tf 20 120 Td <0001> Tj ET";
    let second = format!("BT /F2 10 Tf 80 120 Td <{second_gid:04X}> Tj ET");
    let content = if reverse {
        format!("{second}\n{first}")
    } else {
        format!("{first}\n{second}")
    };
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 10 0 R >> >> >>".into(),
        page_attribute_pdf::stream(&content),
        "<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+OwnedCID /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 8 0 R >>".into(),
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+OwnedCID /FontDescriptor 7 0 R /CIDToGIDMap /Identity /DW 1000 /W [1 [1000 1000]] >>".into(),
        "<< /Type /FontDescriptor /FontName /ABCDEF+OwnedCID /Flags 4 /FontFile2 9 0 R /Ascent 800 /Descent -200 /FontBBox [0 0 1000 1000] >>".into(),
        page_attribute_pdf::stream("1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfchar <0001> <65E5> endbfchar"),
        page_attribute_pdf::stream(&"0".repeat(program.len())),
        "<< /Type /Font /Subtype /Type0 /BaseFont /GHIJKL+OwnedCID /Encoding /Identity-H /DescendantFonts [11 0 R] /ToUnicode 12 0 R >>".into(),
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /GHIJKL+OwnedCID /FontDescriptor 7 0 R /CIDToGIDMap /Identity /DW 1000 /W [1 [1000 1000]] >>".into(),
        page_attribute_pdf::stream(&format!("1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfchar <{second_gid:04X}> <{second_unicode:04X}> endbfchar")),
    ];
    (objects, program)
}

/// 変更済み辞書のLength・xrefを確定した後、同じ長さの元programを格納する。
fn encode_alias_pdf(objects: &[String], program: &[u8]) -> Vec<u8> {
    let mut pdf = page_attribute_pdf::pdf(objects);
    let marker = format!("9 0 obj\n<< /Length {} >>\nstream\n", program.len());
    let start = pdf
        .windows(marker.len())
        .position(|s| s == marker.as_bytes())
        .unwrap()
        + marker.len();
    pdf[start..start + program.len()].copy_from_slice(program);
    pdf
}

/// 共有aliasと同じWord名を持ち、二つのUnicode対gidだけが逆の別descriptorを追加する。
fn colliding_alias_pdf(name: &str, reverse: bool) -> Vec<u8> {
    let (mut objects, program) = shared_alias_objects(2, 0x672c, reverse);
    objects[2] = objects[2].replace("/F2 10 0 R", "/F2 10 0 R /F3 13 0 R");
    let content = objects[3]
        .split_once("\nstream\n")
        .unwrap()
        .1
        .strip_suffix("\nendstream")
        .unwrap();
    objects[3] =
        page_attribute_pdf::stream(&format!("{content}\nBT /F3 10 Tf 140 120 Td <0001> Tj ET"));
    objects.extend([
        format!("<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [14 0 R] /ToUnicode 16 0 R >>"),
        format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /FontDescriptor 15 0 R /CIDToGIDMap /Identity /DW 1000 /W [1 [1000 1000]] >>"),
        format!("<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontFile2 9 0 R /Ascent 800 /Descent -200 /FontBBox [0 0 1000 1000] >>"),
        page_attribute_pdf::stream("1 begincodespacerange <0000> <FFFF> endcodespacerange 2 beginbfchar <0001> <672C> <0002> <65E5> endbfchar"),
    ]);
    encode_alias_pdf(&objects, &program)
}

/// 生成format4の明示一文字segmentを独立に読み、元gidが保たれることを確認する。
fn cmap_gid(bytes: &[u8], unicode: u16) -> u16 {
    let cmap = table(bytes, b"cmap");
    let offset = (0..usize::from(word(cmap, 2)))
        .find_map(|index| {
            let at = 4 + index * 8;
            (word(cmap, at) == 3 && word(cmap, at + 2) == 1)
                .then(|| u32::from_be_bytes(cmap[at + 4..at + 8].try_into().unwrap()) as usize)
        })
        .unwrap();
    let sub = &cmap[offset..];
    assert_eq!(word(sub, 0), 4);
    let count = usize::from(word(sub, 6)) / 2;
    let Some(index) = (0..count).find(|&i| {
        word(sub, 16 + count * 2 + i * 2) <= unicode && unicode <= word(sub, 14 + i * 2)
    }) else {
        return 0;
    };
    assert_eq!(word(sub, 16 + count * 6 + index * 2), 0);
    unicode.wrapping_add(word(sub, 16 + count * 4 + index * 2))
}

/// 別aliasの完成mapを統合しても、原本のgid・輪郭・advanceと二つの参照名を保つ。
#[test]
fn distinct_subset_aliases_share_the_verified_unicode_union() {
    let (pdf, original) = shared_alias_pdf(2, 0x672c, false);
    let parsed = crate::parse_pdf_bytes("owned-shared-cid.pdf", &pdf).unwrap();
    assert!(parsed.text_elements.iter().any(|t| t.text.contains('日')));
    assert!(parsed.text_elements.iter().any(|t| t.text.contains('本')));
    let names: Vec<_> = parsed
        .embedded_fonts
        .iter()
        .map(|f| f.font_name.as_str())
        .collect();
    assert_eq!(names, ["ABCDEF+OwnedCID", "GHIJKL+OwnedCID"]);
    for font in &parsed.embedded_fonts {
        assert_eq!(cmap_gid(&font.bytes, 0x65e5), 1);
        assert_eq!(cmap_gid(&font.bytes, 0x672c), 2);
        for tag in [b"glyf", b"loca", b"hmtx", b"name", b"OS/2"] {
            assert_eq!(table(&font.bytes, tag), table(&original, tag));
        }
    }
}

/// 既定幅を持つ空の改行を除き、共有するすべての可視文字を元のglyphへ対応させる。
#[test]
fn blank_carriage_return_preserves_printable_alias_glyphs() {
    let (mut objects, visible) = shared_alias_objects(1, 0x672c, false);
    let blank = three_glyph_program(true);
    objects[11] = page_attribute_pdf::stream(
        "1 begincodespacerange <0000> <FFFF> endcodespacerange 2 beginbfchar <0001> <672C> <0002> <000D> endbfchar",
    );
    objects[8] = page_attribute_pdf::stream(&"0".repeat(blank.len()));
    let parsed =
        crate::parse_pdf_bytes("owned-blank-cr.pdf", &encode_alias_pdf(&objects, &blank)).unwrap();
    assert_eq!(parsed.embedded_fonts.len(), 2);
    for font in &parsed.embedded_fonts {
        assert_eq!(cmap_gid(&font.bytes, 0x65e5), 1);
        assert_eq!(cmap_gid(&font.bytes, 0x672c), 1);
        assert_eq!(cmap_gid(&font.bytes, u16::from(b'\r')), 0);
        assert_eq!(table(&font.bytes, b"glyf"), table(&blank, b"glyf"));
    }

    // 幅と輪郭を持つglyphで同じ制御文字を宣言しても、幅の不一致は拒否する。
    objects[8] = page_attribute_pdf::stream(&"0".repeat(visible.len()));
    objects[10] = objects[10].replace("/W [1 [1000 1000]]", "/W [1 [1000 0]]");
    let parsed = crate::parse_pdf_bytes(
        "owned-visible-cr.pdf",
        &encode_alias_pdf(&objects, &visible),
    )
    .unwrap();
    assert!(parsed.embedded_fonts.is_empty());
}

/// 一つの元gidへ異なるUnicodeが対応しても、各aliasの文字列と両対応を失わない。
#[test]
fn different_unicode_scalars_can_share_one_original_alias_glyph() {
    let (pdf, _) = shared_alias_pdf(1, 0x6708, true);
    let parsed = crate::parse_pdf_bytes("owned-shared-glyph.pdf", &pdf).unwrap();
    assert_eq!(parsed.embedded_fonts.len(), 2);
    for font in &parsed.embedded_fonts {
        assert_eq!(cmap_gid(&font.bytes, 0x65e5), 1);
        assert_eq!(cmap_gid(&font.bytes, 0x6708), 1);
    }
}

/// 親だけが別名で、子は共有descriptorの正式名を保つ場合も元gidを失わない。
#[test]
fn alias_parent_can_keep_the_canonical_descendant_name() {
    let (mut objects, original) = shared_alias_objects(2, 0x672c, false);
    objects[10] = objects[10].replace("GHIJKL+OwnedCID", "ABCDEF+OwnedCID");
    let parsed = crate::parse_pdf_bytes(
        "owned-canonical-descendant.pdf",
        &encode_alias_pdf(&objects, &original),
    )
    .unwrap();
    assert_eq!(parsed.embedded_fonts.len(), 2);
    for font in &parsed.embedded_fonts {
        assert_eq!(cmap_gid(&font.bytes, 0x65e5), 1);
        assert_eq!(cmap_gid(&font.bytes, 0x672c), 2);
        assert_eq!(table(&font.bytes, b"glyf"), table(&original, b"glyf"));
    }
}

/// 親ごとの完成ToUnicodeは、同じCIDFont子を参照していても独立に検証する。
#[test]
fn distinct_type0_aliases_can_share_one_canonical_cid_child() {
    let (mut objects, program) = shared_alias_objects(2, 0x672c, false);
    objects[9] = objects[9].replace("[11 0 R]", "[6 0 R]");
    objects[10] = "<< /Type /OwnedUnused >>".into();
    let parsed = crate::parse_pdf_bytes(
        "owned-shared-cid-child.pdf",
        &encode_alias_pdf(&objects, &program),
    )
    .unwrap();
    assert_eq!(parsed.embedded_fonts.len(), 2);
    for font in &parsed.embedded_fonts {
        assert_eq!(cmap_gid(&font.bytes, 0x65e5), 1);
        assert_eq!(cmap_gid(&font.bytes, 0x672c), 2);
        assert_eq!(table(&font.bytes, b"hmtx"), table(&program, b"hmtx"));
    }
}

/// 同じdescriptorへの未確認の子参照を、親の共有という理由で隠さない。
#[test]
fn shared_child_does_not_hide_an_unverified_descriptor_owner() {
    let (mut objects, program) = shared_alias_objects(2, 0x672c, false);
    objects[9] = objects[9].replace("[11 0 R]", "[6 0 R]");
    let parsed = crate::parse_pdf_bytes(
        "owned-shared-child-foreign-owner.pdf",
        &encode_alias_pdf(&objects, &program),
    )
    .unwrap();
    assert!(parsed.embedded_fonts.is_empty());
}

/// 同じfamilyというだけでは、親名と正式descriptor名以外の子名を推測しない。
#[test]
fn unknown_descendant_name_does_not_inherit_alias_identity() {
    for name in ["ZZZZZZ+OwnedCID", "ABCDEF+OtherFace"] {
        let (mut objects, program) = shared_alias_objects(2, 0x672c, false);
        objects[10] = objects[10].replace("GHIJKL+OwnedCID", name);
        let parsed = crate::parse_pdf_bytes(
            "owned-unknown-descendant.pdf",
            &encode_alias_pdf(&objects, &program),
        )
        .unwrap();
        assert!(parsed.embedded_fonts.is_empty());
    }
}

/// 同じUnicodeを異なる元gidへ結び付けるalias群を、一つのWord書体へ統合しない。
#[test]
fn conflicting_alias_unicode_mapping_remains_unusable() {
    let (pdf, _) = shared_alias_pdf(2, 0x65e5, false);
    let parsed = crate::parse_pdf_bytes("owned-conflicting-cid.pdf", &pdf).unwrap();
    assert!(parsed.embedded_fonts.is_empty());
}

/// 同じWord名の別program対応を、可視Unicodeを含むという理由だけで残さない。
#[test]
fn alias_name_collision_cannot_promote_an_unrelated_singleton() {
    for name in ["GHIJKL+OwnedCID", "GHIJKL+ownedcid", "GHIJKL+#4FwnedCID"] {
        let parsed = crate::parse_pdf_bytes(
            "owned-alias-collision.pdf",
            &colliding_alias_pdf(name, false),
        )
        .unwrap();
        assert!(
            parsed
                .text_elements
                .iter()
                .any(|text| text.text.contains('日'))
        );
        assert!(
            parsed
                .text_elements
                .iter()
                .any(|text| text.text.contains('本'))
        );
        assert!(
            parsed.embedded_fonts.is_empty(),
            "ambiguous Word alias {name} retained a font"
        );
    }
}

/// 未確認Encoding・幅・名前・世代・重複keyを共有の復元根拠にしない。
#[test]
fn unverified_alias_contexts_do_not_promote_programs() {
    for (index, from, to) in [
        (9, "/Encoding /Identity-H", "/Encoding /Identity-V"),
        (10, "/W [1 [1000 1000]]", "/W [1 [1000 990]]"),
        (
            9,
            "/BaseFont /GHIJKL+OwnedCID",
            "/BaseFont /GHIJKL+OtherFace",
        ),
        (
            9,
            "/Encoding /Identity-H",
            "/Encoding /Identity-H /#45ncoding /Identity-H",
        ),
        (10, "/CIDToGIDMap /Identity", "/CIDToGIDMap 1 0 R"),
        (9, "/DescendantFonts [11 0 R]", "/DescendantFonts [11 1 R]"),
    ] {
        let (mut objects, program) = shared_alias_objects(2, 0x672c, false);
        assert!(objects[index].contains(from));
        objects[index] = objects[index].replace(from, to);
        let result = crate::parse_pdf_bytes(
            "owned-unverified-alias.pdf",
            &encode_alias_pdf(&objects, &program),
        );
        assert!(result.map_or(true, |parsed| parsed.embedded_fonts.is_empty()));
    }
}

/// 共有programの取得・複製も既存のfont容量へ数え、停止時は部分fontを返さない。
#[test]
fn public_alias_recovery_obeys_zero_font_budget() {
    let (pdf, _) = shared_alias_pdf(2, 0x672c, false);
    let limits = crate::ParseLimits {
        max_total_embedded_font_bytes: 0,
        ..Default::default()
    };
    assert!(matches!(
        crate::parse_pdf_bytes_with_limits("owned-alias-limit.pdf", &pdf, &limits),
        Err(crate::ParseError::ResourceLimit { .. })
    ));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 子の正式名・別名表記・共有と描画順序によらず、各親のToUnicodeを保つ。
    #[test]
    fn canonical_or_alias_descendant_keeps_each_parent_mapping(canonical in any::<bool>(), shared_child in any::<bool>(), reverse in any::<bool>(), unicode in 0x4e00u16..0x65e5) {
        let (mut objects, program) = shared_alias_objects(2, unicode, reverse);
        if canonical {
            objects[10] = objects[10].replace("GHIJKL+OwnedCID", "ABCDEF+OwnedCID");
        }
        if shared_child {
            objects[9] = objects[9].replace("[11 0 R]", "[6 0 R]");
            objects[10] = "<< /Type /OwnedUnused >>".into();
        }
        let parsed = crate::parse_pdf_bytes("owned-descendant-name-order.pdf", &encode_alias_pdf(&objects, &program)).unwrap();
        prop_assert_eq!(parsed.embedded_fonts.len(), 2);
        for font in &parsed.embedded_fonts {
            prop_assert_eq!(cmap_gid(&font.bytes, 0x65e5), 1);
            prop_assert_eq!(cmap_gid(&font.bytes, unicode), 2);
        }
    }

    /// PDF名escape・大文字小文字・描画順序によらず、矛盾するWord aliasを公開しない。
    #[test]
    fn word_alias_collision_is_unambiguous(escaped in any::<bool>(), lowercase in any::<bool>(), reverse in any::<bool>()) {
        let name = if lowercase { "GHIJKL+ownedcid" } else if escaped { "GHIJKL+#4FwnedCID" } else { "GHIJKL+OwnedCID" };
        let parsed = crate::parse_pdf_bytes("owned-alias-case.pdf", &colliding_alias_pdf(name, reverse)).unwrap();
        prop_assert!(parsed.embedded_fonts.is_empty());
    }

    /// 容量境界によらず、完成した両aliasか資源上限だけを返し、一方だけ残さない。
    #[test]
    fn alias_font_capacity_never_exposes_partial_output(limit in 0u64..8192) {
        let (pdf, _) = shared_alias_pdf(2, 0x672c, false);
        let limits = crate::ParseLimits { max_total_embedded_font_bytes: limit, ..Default::default() };
        match crate::parse_pdf_bytes_with_limits("owned-alias-budget.pdf", &pdf, &limits) {
            Ok(parsed) => prop_assert_eq!(parsed.embedded_fonts.len(), 2),
            Err(error) => prop_assert!(matches!(error, crate::ParseError::ResourceLimit { .. }), "font capacity must stop with a resource limit"),
        }
    }

    /// 描画順序と別Unicodeの値を変えても、aliasの一方だけを採用して欠落を隠さない。
    #[test]
    fn compatible_alias_order_keeps_both_source_glyphs(unicode in 0x4e00u16..0x65e5, reverse in any::<bool>()) {
        let (pdf, _) = shared_alias_pdf(2, unicode, reverse);
        let parsed = crate::parse_pdf_bytes("owned-alias-order.pdf", &pdf).unwrap();
        prop_assert_eq!(parsed.embedded_fonts.len(), 2);
        for font in &parsed.embedded_fonts {
            prop_assert_eq!(cmap_gid(&font.bytes, 0x65e5), 1);
            prop_assert_eq!(cmap_gid(&font.bytes, unicode), 2);
        }
    }
}
