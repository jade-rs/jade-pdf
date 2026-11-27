//! 元の基線を使う前提として、字形・権利・name・容量の不変条件を独立に検査する。
use super::*;
use proptest::prelude::*;
use ttf_parser::{Face, Tag};

/// 独立readerで原本tableのoffsetを得る。
fn offset(bytes: &[u8], tag: &[u8; 4]) -> usize {
    Face::parse(bytes, 0)
        .unwrap()
        .raw_face()
        .table_records
        .into_iter()
        .find(|r| r.tag == Tag::from_bytes(tag))
        .unwrap()
        .offset as usize
}

/// 所有するA字形に、version3・異なるWin行高・余分なgapを持たせる。
fn source(gap: u16, extra: u16) -> ParsedEmbeddedFont {
    let mut font = crate::source_grid_selection_tests::source()
        .embedded_fonts
        .remove(0);
    let hhea = offset(&font.bytes, b"hhea");
    let os2 = offset(&font.bytes, b"OS/2");
    for (at, value) in [
        (hhea + 8, gap),
        (os2, 3),
        (os2 + 72, gap),
        (os2 + 74, 800 + extra),
        (os2 + 76, 200 + extra),
    ] {
        font.bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
    }
    font
}

/// table単位と全体を、padding込みのSFNT checksumで検査する。
fn checksum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0u32, |sum, part| {
        let mut word = [0; 4];
        word[..part.len()].copy_from_slice(part);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// 名前と行metrics以外の全tableを比較し、styleやライセンスの変更も区別する。
fn verify(original: &ParsedEmbeddedFont, result: &Normalized) {
    assert_eq!(
        (result.ascent, result.descent, result.units),
        (800, -200, 1000)
    );
    assert_eq!(result.font.font_name, "JadeLineOwned");
    let a = Face::parse(&original.bytes, 0).unwrap();
    let b = Face::parse(&result.font.bytes, 0).unwrap();
    assert_eq!(a.number_of_glyphs(), b.number_of_glyphs());
    assert_eq!(a.glyph_index('A'), b.glyph_index('A'));
    let glyph = a.glyph_index('A').unwrap();
    assert_eq!(a.glyph_bounding_box(glyph), b.glyph_bounding_box(glyph));
    assert_eq!(a.glyph_hor_advance(glyph), b.glyph_hor_advance(glyph));
    assert_eq!(checksum(&result.font.bytes), 0xb1b0afba);
    for record in a.raw_face().table_records {
        let tag = record.tag;
        let before = a.raw_face().table(tag).unwrap();
        let after = b.raw_face().table(tag).unwrap();
        if tag == Tag::from_bytes(b"head") {
            let mut expected = before.to_vec();
            expected[8..12].copy_from_slice(&after[8..12]);
            assert_eq!(expected, after);
        } else if tag == Tag::from_bytes(b"hhea") {
            let mut expected = before.to_vec();
            expected[8..10].fill(0);
            assert_eq!(expected, after);
        } else if tag == Tag::from_bytes(b"OS/2") {
            let mut expected = before.to_vec();
            expected[72..74].fill(0);
            expected[74..76].copy_from_slice(&800u16.to_be_bytes());
            expected[76..78].copy_from_slice(&200u16.to_be_bytes());
            assert_eq!(expected, after); // version3・fsSelection・fsTypeも元のまま。
        } else if tag != Tag::from_bytes(b"name") {
            assert_eq!(before, after, "{tag:?}");
        }
    }
    for id in [0, 2, 5, 13] {
        let names = |face: &Face<'_>| {
            face.names()
                .into_iter()
                .filter(|n| n.name_id == id)
                .map(|n| n.name.to_vec())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&a), names(&b), "license/style name{id}");
    }
    for name in b
        .names()
        .into_iter()
        .filter(|n| matches!(n.name_id, 1 | 3 | 4 | 6))
    {
        assert_eq!(name.to_string().as_deref(), Some("JadeLineOwned"));
    }
    for record in b.raw_face().table_records {
        assert_eq!(record.offset % 4, 0);
        let mut bytes = b.raw_face().table(record.tag).unwrap().to_vec();
        if record.tag == Tag::from_bytes(b"head") {
            bytes[8..12].fill(0);
        }
        assert_eq!(checksum(&bytes), record.check_sum);
    }
}

/// version3の予約bitを使わず、全縦metricsをそろえて字形と権利情報を保つ。
#[test]
fn source_glyphs_survive_distinct_named_consistent_metrics() {
    let original = source(250, 200);
    let before = original.bytes.clone();
    let normalized = normalize(&original, "AAA", "JadeLineOwned", 64 * 1024).unwrap();
    verify(&original, &normalized);
    assert_eq!(original.bytes, before);
    assert_eq!(
        normalized.font.bytes,
        normalize(&original, "AAA", "JadeLineOwned", 64 * 1024)
            .unwrap()
            .font
            .bytes
    );
}

/// 生成直後の正確なbytes数を含む上限を越えたら、部分fontを公開しない。
#[test]
fn generated_font_respects_the_exact_storage_boundary() {
    let font = source(100, 100);
    let result = normalize(&font, "A", "JadeLineOwned", 64 * 1024).unwrap();
    assert!(normalize(&font, "A", "JadeLineOwned", result.font.bytes.len() - 1).is_none());
    assert_eq!(
        normalize(&font, "A", "JadeLineOwned", result.font.bytes.len())
            .unwrap()
            .font
            .bytes,
        result.font.bytes
    );
}

/// PDFのsubset接頭辞だけが違っても、原本/installed faceの内部familyを再利用しない。
#[test]
fn generated_family_must_differ_from_the_original_internal_name() {
    let mut font = source(100, 100);
    font.font_name = "ABCDEF+OwnedGridProof".into();
    assert!(normalize(&font, "A", "OwnedGridProof", 64 * 1024).is_none());
    assert!(normalize(&font, "A", "ownedgridproof", 64 * 1024).is_none());
}

/// 元の書体名を末尾へ残す別名でも、字形・字幅と正しいname recordを保持する。
#[test]
fn distinct_generated_reference_keeps_the_source_design_suffix() {
    let font = source(100, 100);
    let family = "JadeLineOwned+OwnedGridProof";
    let result = normalize(&font, "A", family, font.bytes.len()).unwrap();
    assert_eq!(result.font.font_name, family);
    let face = Face::parse(&result.font.bytes, 0).unwrap();
    assert!(
        face.names()
            .into_iter()
            .filter(|n| matches!(n.name_id, 1 | 4 | 6))
            .all(|n| n.to_string().as_deref() == Some(family))
    );
    assert_eq!(
        face.glyph_hor_advance(face.glyph_index('A').unwrap()),
        Some(1000)
    );
}

/// 内部familyが別名でも、PDF側の表示名との大文字小文字だけの差を区別に使わない。
#[test]
fn external_pdf_name_is_also_compared_without_case() {
    let mut font = source(100, 100);
    font.font_name = "PdfDisplayName".into();
    assert!(normalize(&font, "A", "pdfdisplayname", 64 * 1024).is_none());
}

/// embeddingの予約bitやbitmap-onlyを、編集可能なoutline許可として扱わない。
#[test]
fn unknown_permission_bits_do_not_allow_generated_programs() {
    for flags in [16u16, 32, 512, 0x4000] {
        let mut font = source(100, 100);
        let os2 = offset(&font.bytes, b"OS/2");
        font.bytes[os2 + 8..os2 + 10].copy_from_slice(&flags.to_be_bytes());
        assert!(normalize(&font, "A", "JadeLineOwned", 64 * 1024).is_none());
    }
}

/// 原本にない文字・clip域を越える輪郭・埋め込み制限へ推測で進まない。
#[test]
fn missing_outlines_and_restricted_fonts_remain_unchanged() {
    let font = source(250, 200);
    assert!(normalize(&font, "B", "JadeLineOwned", 64 * 1024).is_none());
    let mut high = font.clone();
    let glyf = offset(&high.bytes, b"glyf");
    high.bytes[glyf + 8..glyf + 10].copy_from_slice(&900i16.to_be_bytes());
    high.bytes[glyf + 22..glyf + 24].copy_from_slice(&900i16.to_be_bytes());
    let head = offset(&high.bytes, b"head");
    high.bytes[head + 42..head + 44].copy_from_slice(&900i16.to_be_bytes());
    assert!(normalize(&high, "A", "JadeLineOwned", 64 * 1024).is_none());
    for flags in [2u16, 4, 512] {
        let mut restricted = font.clone();
        let os2 = offset(&restricted.bytes, b"OS/2");
        restricted.bytes[os2 + 8..os2 + 10].copy_from_slice(&flags.to_be_bytes());
        assert!(normalize(&restricted, "A", "JadeLineOwned", 64 * 1024).is_none());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 原本gapとWin差を別々に変えても、glyph/width/licenseと予約bitを維持する。
    #[test]
    fn metric_differences_do_not_change_source_programs(gap in 1u16..1000, extra in 1u16..1000) {
        let original = source(gap, extra);
        let before = original.bytes.clone();
        let result = normalize(&original, "A", "JadeLineOwned", 64 * 1024).unwrap();
        verify(&original, &result);
        prop_assert_eq!(original.bytes, before);
    }

    /// 有効fontの任意byteが壊れてもpanicせず、返す場合は容量と独立readerの条件を保つ。
    #[test]
    fn corrupted_tables_are_bounded_and_never_panic(index in 0usize..4096, bits in 1u8..=255, limit in 0usize..4096) {
        let mut font = source(100, 100);
        let at=index%font.bytes.len();font.bytes[at]^=bits;
        let before=font.bytes.clone();
        if let Some(result)=normalize(&font,"A","JadeLineOwned",limit) {
            prop_assert!(result.font.bytes.len()<=limit);
            prop_assert!(Face::parse(&result.font.bytes,0).is_ok());
            prop_assert_eq!(checksum(&result.font.bytes),0xb1b0afba);
        }
        prop_assert_eq!(font.bytes,before);
    }
}
