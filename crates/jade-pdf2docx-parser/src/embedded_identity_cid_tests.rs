//! 原本CIDとglyph IDが同じで、Unicode cmapだけが欠けた日本語subsetを検証する。
use super::{DecodeBudget, ParseLimits, embedded_fonts, font_descriptor_cmaps};
use crate::text;
use proptest::prelude::*;

#[path = "embedded_shared_cid_alias_tests.rs"]
mod shared_aliases;

#[path = "inline_cid_font_descriptor_tests.rs"]
mod inline_descriptors;

#[path = "page_scoped_cid_font_tests.rs"]
mod page_scoped;

#[path = "../../jade-pdf2docx-docx/src/layout_space/writer.rs"]
mod owned_writer;
#[allow(dead_code)]
#[path = "../tests/support/page_attribute_pdf.rs"]
mod page_attribute_pdf;

/// 同一のCIDFontを一つのType0だけが所有する、明示Identity-Hの原本metadata。
const SOURCE: &[u8] = b"1 0 obj << /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+OwnedCID /Encoding /Identity-H /DescendantFonts [2 0 R] /ToUnicode 5 0 R >> endobj\n2 0 obj << /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+OwnedCID /FontDescriptor 3 0 R /CIDToGIDMap /Identity /DW 1000 /W [1 [1000]] >> endobj\n3 0 obj << /Type /FontDescriptor /FontName /ABCDEF+OwnedCID /Flags 4 /FontFile2 4 0 R >> endobj";

/// 単一の明示二byte CIDだけを、指定した一つのUnicode BMP scalarへ結び付ける。
fn mapping(unicode: u16) -> crate::text::ToUnicodeCMap {
    let raw = format!(
        "1 begincodespacerange <0000> <FFFF> endcodespacerange\n1 beginbfchar <0001> <{unicode:04X}> endbfchar"
    );
    text::parse_tounicode_body(&DecodeBudget::default(), raw.as_bytes())
}

/// 原本metadata・font program・完成CMapを既存のfont collectorへ渡す。
fn reuse(source: &[u8], bytes: &[u8], unicode: u16) -> Vec<crate::ParsedEmbeddedFont> {
    let cmap = mapping(unicode);
    let budget = DecodeBudget::default();
    let fonts = embedded_fonts::build(
        &budget,
        source,
        |number| (number == 4).then(|| bytes.to_vec()),
        |descriptor| {
            assert_eq!(descriptor, 3);
            cmap.clone()
        },
    );
    budget.check().unwrap();
    fonts
}

/// 所有矩形をgid1へ移し、PDFで省略可能なcmapだけを取り除いた有効なTrueTypeを作る。
fn owned_cid_font() -> Vec<u8> {
    let mut original = owned_writer::encode("OwnedCID");
    let loca = table_offset(&original, b"loca");
    original[loca + 2..loca + 4].fill(0);
    let hhea = table_offset(&original, b"hhea");
    original[hhea + 14..hhea + 16].copy_from_slice(&500u16.to_be_bytes());
    let count = usize::from(word(&original, 4));
    let mut tables = Vec::new();
    for index in 0..count {
        let at = 12 + index * 16;
        let tag: [u8; 4] = original[at..at + 4].try_into().unwrap();
        if tag != *b"cmap" {
            let mut data = table(&original, &tag).to_vec();
            if tag == *b"head" {
                data[8..12].fill(0);
            }
            tables.push((tag, data));
        }
    }
    let count = tables.len();
    let power = count.next_power_of_two() / 2;
    let mut bytes = vec![0; 12 + count * 16];
    bytes[..4].copy_from_slice(&[0, 1, 0, 0]);
    for (at, value) in [
        (4, count as u16),
        (6, (power * 16) as u16),
        (8, power.trailing_zeros() as u16),
        (10, ((count - power) * 16) as u16),
    ] {
        bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
    }
    for (index, (tag, data)) in tables.iter().enumerate() {
        let at = 12 + index * 16;
        let offset = bytes.len();
        bytes[at..at + 4].copy_from_slice(tag);
        for (relative, value) in [
            (4, checksum(data)),
            (8, offset as u32),
            (12, data.len() as u32),
        ] {
            bytes[at + relative..at + relative + 4].copy_from_slice(&value.to_be_bytes());
        }
        bytes.extend(data);
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }
    let head = table_offset(&bytes, b"head");
    let adjustment = 0xb1b0afbau32.wrapping_sub(checksum(&bytes));
    bytes[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    assert_eq!(checksum(&bytes), 0xb1b0afba);
    bytes
}

/// 所有fixtureのbig-endian wordを独立に読む。
fn word(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes(bytes[at..at + 2].try_into().unwrap())
}

/// 所有fixtureのdirectoryから指定tableの先頭を読む。
fn table_offset(bytes: &[u8], tag: &[u8; 4]) -> usize {
    (0..usize::from(word(bytes, 4)))
        .find_map(|index| {
            let at = 12 + index * 16;
            (&bytes[at..at + 4] == tag)
                .then(|| u32::from_be_bytes(bytes[at + 8..at + 12].try_into().unwrap()) as usize)
        })
        .unwrap()
}

/// tableの長さをdirectoryから読み、paddingを除く原本payloadを比較する。
fn table<'a>(bytes: &'a [u8], tag: &[u8; 4]) -> &'a [u8] {
    let offset = table_offset(bytes, tag);
    let at = (0..usize::from(word(bytes, 4)))
        .map(|index| 12 + index * 16)
        .find(|&at| &bytes[at..at + 4] == tag)
        .unwrap();
    let length = u32::from_be_bytes(bytes[at + 12..at + 16].try_into().unwrap()) as usize;
    &bytes[offset..offset + length]
}

/// SFNTのpaddingをゼロとしたword総和を独立に計算する。
fn checksum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// PDF内でtable間paddingを省略・変更したprogramを、同じpayloadと個別checksumで作る。
fn packed_font(padding: usize) -> Vec<u8> {
    let original = owned_cid_font();
    let count = usize::from(word(&original, 4));
    let mut bytes = original[..12 + count * 16].to_vec();
    for index in 0..count {
        let at = 12 + index * 16;
        let tag: [u8; 4] = original[at..at + 4].try_into().unwrap();
        let mut payload = table(&original, &tag).to_vec();
        if tag == *b"head" {
            payload[8..12].fill(0);
        }
        let offset = bytes.len();
        bytes[at + 4..at + 8].copy_from_slice(&checksum(&payload).to_be_bytes());
        bytes[at + 8..at + 12].copy_from_slice(&(offset as u32).to_be_bytes());
        bytes.extend(payload);
        bytes.resize(bytes.len() + padding, 0);
    }
    bytes
}

/// 空のsimple輪郭、または空gid0だけを参照するcompositeを、正しいchecksumで作る。
fn zero_ink_font(composite: bool) -> Vec<u8> {
    let mut bytes = owned_cid_font();
    let start = table_offset(&bytes, b"glyf");
    let length = table(&bytes, b"glyf").len();
    bytes[start..start + length].fill(0);
    if composite {
        bytes[start..start + 2].copy_from_slice(&(-1i16).to_be_bytes());
    }
    let head = table_offset(&bytes, b"head");
    bytes[head + 8..head + 12].fill(0);
    for index in 0..usize::from(word(&bytes, 4)) {
        let at = 12 + index * 16;
        let tag: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
        let sum = checksum(table(&bytes, &tag));
        bytes[at + 4..at + 8].copy_from_slice(&sum.to_be_bytes());
    }
    let adjustment = 0xb1b0afbau32.wrapping_sub(checksum(&bytes));
    bytes[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    assert_eq!(checksum(&bytes), 0xb1b0afba);
    bytes
}

/// 非空のglyf範囲でも、pointを持たない字形を可視文字の復元根拠にしない。
#[test]
fn zero_ink_visible_cid_glyphs_remain_unusable() {
    for composite in [false, true] {
        assert!(reuse(SOURCE, &zero_ink_font(composite), 0x65e5).is_empty());
    }
}

/// 空白は輪郭を持たなくても、元のgid・字幅・Unicode対応を保持できる。
#[test]
fn zero_ink_space_keeps_its_original_advance() {
    for composite in [false, true] {
        let bytes = zero_ink_font(composite);
        let fonts = reuse(SOURCE, &bytes, 0x20);
        assert_eq!(fonts.len(), 1);
        assert_eq!(table(&fonts[0].bytes, b"hmtx"), table(&bytes, b"hmtx"));
    }
}

/// Wordのfamily参照では区別できない、同じ名前を持つ別fontの宣言を加える。
fn same_name_descriptor_source(escaped: bool, before: bool) -> Vec<u8> {
    let name = if escaped {
        "#41BCDEF+OwnedCID"
    } else {
        "ABCDEF+OwnedCID"
    };
    let duplicate = format!(
        "7 0 obj << /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [8 0 R] /ToUnicode 6 0 R >> endobj\n8 0 obj << /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /FontDescriptor 9 0 R /CIDToGIDMap /Identity /DW 1000 >> endobj\n9 0 obj << /Type /FontDescriptor /FontName /{name} /Flags 4 /FontFile2 10 0 R >> endobj"
    );
    let source = std::str::from_utf8(SOURCE).unwrap();
    if before {
        format!("{duplicate}\n{source}").into_bytes()
    } else {
        format!("{source}\n{duplicate}").into_bytes()
    }
}

/// 独立したresourceでも同名のprogramをWordで分離できなければ、新たな再利用を見送る。
#[test]
fn same_name_cid_descriptors_keep_the_existing_fallback() {
    assert!(
        reuse(
            &same_name_descriptor_source(false, false),
            &owned_cid_font(),
            0x65e5
        )
        .is_empty()
    );
}

/// 原本PDFのpacked tableを拒まず、payloadを保ってWord用の四byte整列へ再構築する。
#[test]
fn packed_pdf_font_tables_retain_their_original_glyphs() {
    let bytes = packed_font(0);
    let fonts = reuse(SOURCE, &bytes, 0x65e5);
    assert_eq!(fonts.len(), 1);
    for tag in [b"glyf", b"loca", b"hmtx", b"name", b"OS/2"] {
        assert_eq!(table(&fonts[0].bytes, tag), table(&bytes, tag));
    }
    assert_eq!(checksum(&fonts[0].bytes), 0xb1b0afba);
}

/// 元の矩形・gid・字幅・名前を残し、明示Unicodeから同じgidへ到達できるようにする。
#[test]
fn identity_cid_subset_recovers_its_explicit_unicode_glyph() {
    let bytes = owned_cid_font();
    assert!(!crate::font_validation::subset_unicode_cmap_is_complete(
        &bytes
    ));
    let fonts = reuse(SOURCE, &bytes, 0x65e5);
    assert_eq!(
        fonts.len(),
        1,
        "a verified source CID glyph must remain reusable"
    );
    assert_eq!(fonts[0].font_name, "ABCDEF+OwnedCID");
    let restored = &fonts[0].bytes;
    assert!(crate::font_validation::subset_unicode_cmap_is_complete(
        restored
    ));
    assert_eq!(checksum(restored), 0xb1b0afba);
    for tag in [b"glyf", b"loca", b"hmtx", b"name", b"OS/2", b"maxp"] {
        assert_eq!(table(restored, tag), table(&bytes, tag));
    }
    let cmap = table(restored, b"cmap");
    let offset = (0..usize::from(word(cmap, 2)))
        .find_map(|index| {
            let at = 4 + index * 8;
            (word(cmap, at) == 3 && word(cmap, at + 2) == 1)
                .then(|| u32::from_be_bytes(cmap[at + 4..at + 8].try_into().unwrap()) as usize)
        })
        .unwrap();
    let sub = &cmap[offset..];
    assert_eq!(word(sub, 0), 4);
    let segments = usize::from(word(sub, 6)) / 2;
    assert_eq!(word(sub, 14), 0x65e5);
    assert_eq!(0x65e5u16.wrapping_add(word(sub, 16 + segments * 4)), 1);
}

/// Type0の完成mapを、直接・間接の単一DescendantFontsを介して同じdescriptorへ共有する。
#[test]
fn type0_mapping_reaches_its_unique_cid_descriptor() {
    let map = mapping(0x65e5);
    for source in [
        SOURCE.to_vec(),
        String::from_utf8(SOURCE.to_vec())
            .unwrap()
            .replace("/DescendantFonts [2 0 R]", "/DescendantFonts 6 0 R")
            .into_bytes()
            .into_iter()
            .chain(b"\n6 0 obj [2 0 R] endobj".iter().copied())
            .collect(),
    ] {
        let budget = DecodeBudget::default();
        let maps =
            font_descriptor_cmaps::build(&budget, &source, |number| (number == 1).then_some(&map));
        assert!(
            maps.get(&3)
                .is_some_and(|value| value.shares_storage_with(&map))
        );
        budget.check().unwrap();
    }
}

/// 不確かなencoding・種別・共有所有・PDF字幅を、新たな字形対応の根拠にしない。
#[test]
fn ambiguous_identity_cid_contexts_keep_the_existing_fallback() {
    let bytes = owned_cid_font();
    let original = String::from_utf8(SOURCE.to_vec()).unwrap();
    for (from, to) in [
        ("/Identity-H", "/Identity-V"),
        ("/CIDFontType2", "/CIDFontType0"),
        ("/CIDToGIDMap /Identity", "/CIDToGIDMap 9 0 R"),
        ("/CIDToGIDMap /Identity", ""),
        ("/Flags 4", "/Flags 36"),
        ("/DescendantFonts [2 0 R]", "/DescendantFonts [2 1 R]"),
        ("/DescendantFonts [2 0 R]", "/DescendantFonts [2 0 R 2 0 R]"),
        ("/W [1 [1000]]", "/W [1 [990]]"),
        ("/W [1 [1000]]", "/W [1 [1e3]]"),
        (
            "/Encoding /Identity-H",
            "/Encoding /Identity-H /#45ncoding /Identity-H",
        ),
    ] {
        assert!(reuse(original.replace(from, to).as_bytes(), &bytes, 0x65e5).is_empty());
    }
    let shared = format!(
        "{original}\n7 0 obj << /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+OwnedCID /Encoding /Identity-H /DescendantFonts [2 0 R] /ToUnicode 5 0 R >> endobj"
    );
    assert!(reuse(shared.as_bytes(), &bytes, 0x65e5).is_empty());
}

/// 元の輪郭を持たないgidや、未許可のfontをUnicode表だけで昇格させない。
#[test]
fn missing_glyphs_and_restricted_permissions_stay_unusable() {
    let bytes = owned_cid_font();
    let map = text::parse_tounicode_body(
        &DecodeBudget::default(),
        b"1 begincodespacerange <0000> <FFFF> endcodespacerange\n1 beginbfchar <0002> <65E5> endbfchar",
    );
    assert!(
        embedded_fonts::build(
            &DecodeBudget::default(),
            SOURCE,
            |_| Some(bytes.clone()),
            |_| map.clone()
        )
        .is_empty()
    );
    let mut restricted = bytes;
    let os2 = table_offset(&restricted, b"OS/2");
    restricted[os2 + 8..os2 + 10].copy_from_slice(&2u16.to_be_bytes());
    assert!(reuse(SOURCE, &restricted, 0x65e5).is_empty());
}

/// 修復後のfont配列を予約できなければ、候補も部分cmapも公開しない。
#[test]
fn identity_cid_repair_obeys_the_shared_font_budget() {
    let bytes = owned_cid_font();
    let map = mapping(0x65e5);
    let budget = DecodeBudget::new(&ParseLimits {
        max_total_embedded_font_bytes: 0,
        ..Default::default()
    });
    assert!(
        embedded_fonts::build(&budget, SOURCE, |_| Some(bytes.clone()), |_| map.clone()).is_empty()
    );
    assert!(budget.is_stopped());
}

/// 完成cmapがあっても、実際に抽出した別の可視文字を未使用と読み替えない。
#[test]
fn repaired_cid_font_must_cover_actual_visible_unicode() {
    for (text, retained) in [("日", true), ("日本", false)] {
        let mut fonts = reuse(SOURCE, &owned_cid_font(), 0x65e5);
        let element = crate::ParsedTextElement {
            source_background: None,
            baseline_y: Some(100.),
            page: 0,
            bounds: crate::ParsedBounds {
                x0: 20.,
                y0: 100.,
                x1: 40.,
                y1: 110.,
            },
            font_size: 10.,
            font_weight: Some(400),
            fill_stroke_width: None,
            font_name: Some("ABCDEF+OwnedCID".into()),
            fill_color: Some("000000".into()),
            text: text.into(),
        };
        embedded_fonts::retain_actual_subset_coverage(
            &DecodeBudget::default(),
            &mut fonts,
            &[element],
        );
        assert_eq!(!fonts.is_empty(), retained, "actual text {text}");
    }
}

/// 正式なxref・binary font stream・Type0 resourceを、公開parser経由で検証する。
#[test]
fn public_parser_reuses_the_verified_cid_program() {
    let program = owned_cid_font();
    let mut pdf = page_attribute_pdf::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F 5 0 R >> >> >>".into(),
        page_attribute_pdf::stream("BT /F 10 Tf 20 100 Td <0001> Tj ET"),
        "<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+OwnedCID /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 8 0 R >>".into(),
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+OwnedCID /FontDescriptor 7 0 R /CIDToGIDMap /Identity /DW 1000 /W [1 [1000]] >>".into(),
        "<< /Type /FontDescriptor /FontName /ABCDEF+OwnedCID /Flags 4 /FontFile2 9 0 R /Ascent 800 /Descent -200 /FontBBox [0 0 1000 1000] >>".into(),
        page_attribute_pdf::stream("1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfchar <0001> <65E5> endbfchar"),
        page_attribute_pdf::stream(&"0".repeat(program.len())),
    ]);
    let marker = format!("9 0 obj\n<< /Length {} >>\nstream\n", program.len());
    let start = pdf
        .windows(marker.len())
        .position(|bytes| bytes == marker.as_bytes())
        .unwrap()
        + marker.len();
    pdf[start..start + program.len()].copy_from_slice(&program);
    let parsed = crate::parse_pdf_bytes("owned-identity-cid.pdf", &pdf).unwrap();
    assert!(
        parsed
            .text_elements
            .iter()
            .any(|text| text.text.contains('日'))
    );
    assert_eq!(parsed.embedded_fonts.len(), 1);
    assert_eq!(parsed.embedded_fonts[0].font_name, "ABCDEF+OwnedCID");
    assert_eq!(
        table(&parsed.embedded_fonts[0].bytes, b"glyf"),
        table(&program, b"glyf")
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// PDF名escapeとobject順序を変えても、別descriptorの同名fontを同一faceへ結び付けない。
    #[test]
    fn same_name_cid_ownership_is_unambiguous(escaped in any::<bool>(), before in any::<bool>()) {
        prop_assert!(reuse(&same_name_descriptor_source(escaped, before), &owned_cid_font(), 0x65e5).is_empty());
    }

    /// scalarや空輪郭の格納形式によらず、可視字形のないfontを新たに埋め込まない。
    #[test]
    fn zero_ink_does_not_prove_visible_cjk(unicode in 0x4e00u16..0x9fff, composite in any::<bool>()) {
        prop_assert!(reuse(SOURCE, &zero_ink_font(composite), unicode).is_empty());
    }

    /// CJK scalarの値で輪郭やgidが変わらず、PDFが明示した対応だけを追加する。
    #[test]
    fn explicit_cjk_scalar_preserves_the_source_outline(unicode in 0x4e00u16..0x9fff) {
        let bytes = owned_cid_font();
        let fonts = reuse(SOURCE, &bytes, unicode);
        prop_assert_eq!(fonts.len(), 1);
        prop_assert_eq!(table(&fonts[0].bytes, b"glyf"), table(&bytes, b"glyf"));
        prop_assert_eq!(table(&fonts[0].bytes, b"loca"), table(&bytes, b"loca"));
    }

    /// directory・checksum・輪郭の任意byteが壊れてもpanicせず、採用時は完成fontだけを返す。
    #[test]
    fn damaged_identity_cid_program_never_exposes_partial_repair(at in 0usize..4096, value in any::<u8>()) {
        let mut bytes = owned_cid_font();
        let at = at % bytes.len();
        bytes[at] = value;
        let fonts = reuse(SOURCE, &bytes, 0x65e5);
        for font in fonts {
            prop_assert!(crate::font_validation::subset_unicode_cmap_is_complete(&font.bytes));
            prop_assert_eq!(checksum(&font.bytes), 0xb1b0afba);
        }
    }

    /// 実使用に未対応の文字が一つでもあれば、完成cmapの存在だけでfontを保持しない。
    #[test]
    fn actual_unicode_coverage_requires_every_visible_scalar(chars in prop::collection::vec(prop_oneof![Just('日'), any::<char>()], 0..30)) {
        let mut fonts = reuse(SOURCE, &owned_cid_font(), 0x65e5);
        let expected = chars.iter().all(|ch| *ch == '日' || ch.is_whitespace() || ch.is_control());
        let element = crate::ParsedTextElement {
            source_background: None, baseline_y: None, page: 0,
            bounds: crate::ParsedBounds { x0: 0., y0: 0., x1: 100., y1: 10. },
            font_size: 10., font_weight: None, fill_stroke_width: None,
            font_name: Some("ABCDEF+OwnedCID".into()), fill_color: None,
            text: chars.into_iter().collect(),
        };
        embedded_fonts::retain_actual_subset_coverage(&DecodeBudget::default(), &mut fonts, &[element]);
        prop_assert_eq!(!fonts.is_empty(), expected);
    }

    /// 元table間のpadding量にかかわらず、生成directoryと全体checksumはstandalone形式になる。
    #[test]
    fn packed_table_padding_does_not_change_original_payloads(padding in 0usize..4) {
        let bytes = packed_font(padding);
        let fonts = reuse(SOURCE, &bytes, 0x65e5);
        prop_assert_eq!(fonts.len(), 1);
        prop_assert_eq!(table(&fonts[0].bytes, b"glyf"), table(&bytes, b"glyf"));
        prop_assert_eq!(checksum(&fonts[0].bytes), 0xb1b0afba);
        for index in 0..usize::from(word(&fonts[0].bytes, 4)) {
            let at = 12 + index * 16;
            let offset = u32::from_be_bytes(fonts[0].bytes[at + 8..at + 12].try_into().unwrap());
            prop_assert_eq!(offset % 4, 0);
        }
    }
}
