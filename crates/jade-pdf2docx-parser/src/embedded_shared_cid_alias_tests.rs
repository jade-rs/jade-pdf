//! 別のsubset名が同じdescriptorと元programを共有する場合を公開APIで検証する。
use super::{checksum, owned_cid_font, page_attribute_pdf, table, table_offset, word};
use proptest::prelude::*;

/// 同じ所有矩形をgid1とgid2へ明示的に配置した、三glyphの原本programを作る。
fn two_glyph_program() -> Vec<u8> {
    let original = owned_cid_font();
    let count = usize::from(word(&original, 4));
    let mut bytes = original[..12 + count * 16].to_vec();
    for index in 0..count {
        let at = 12 + index * 16;
        let tag: [u8; 4] = original[at..at + 4].try_into().unwrap();
        let mut payload = table(&original, &tag).to_vec();
        match &tag {
            b"glyf" => payload.extend_from_slice(table(&original, &tag)),
            b"loca" => payload.extend_from_slice(&(word(&payload, 4) * 2).to_be_bytes()),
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
    let program = two_glyph_program();
    let first = "BT /F1 10 Tf 20 120 Td <0001> Tj ET";
    let second = format!("BT /F2 10 Tf 80 120 Td <{second_gid:04X}> Tj ET");
    let content = if reverse {
        format!("{second}\n{first}")
    } else {
        format!("{first}\n{second}")
    };
    let mut pdf = page_attribute_pdf::pdf(&[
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
    ]);
    let marker = format!("9 0 obj\n<< /Length {} >>\nstream\n", program.len());
    let start = pdf
        .windows(marker.len())
        .position(|s| s == marker.as_bytes())
        .unwrap()
        + marker.len();
    pdf[start..start + program.len()].copy_from_slice(&program);
    (pdf, program)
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
    let index = (0..count)
        .find(|&i| word(sub, 16 + count * 2 + i * 2) <= unicode && unicode <= word(sub, 14 + i * 2))
        .unwrap();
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

/// 同じUnicodeを異なる元gidへ結び付けるalias群を、一つのWord書体へ統合しない。
#[test]
fn conflicting_alias_unicode_mapping_remains_unusable() {
    let (pdf, _) = shared_alias_pdf(2, 0x65e5, false);
    let parsed = crate::parse_pdf_bytes("owned-conflicting-cid.pdf", &pdf).unwrap();
    assert!(parsed.embedded_fonts.is_empty());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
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
