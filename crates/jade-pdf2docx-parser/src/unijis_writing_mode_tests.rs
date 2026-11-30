//! 標準CMapの水平書字宣言を、未対応のUnicode→CID字幅対応と区別する。
use super::*;
use crate::decode::DecodeBudget;
use proptest::prelude::*;

/// 幅表を用意せず、局所Font辞書だけから確認できる書字方向を検査する。
fn read(dictionary: &[u8], objects: &Objects<'_>) -> Metrics {
    Metrics::read(objects, dictionary, &DecodeBudget::default(), b"")
}

/// 水平書字が既知でも、Unicode値をCID番号としてDW/Wへ流さない。
#[test]
fn unijis_horizontal_declaration_does_not_invent_cid_width_mapping() {
    let metrics=read(b"<< /Subtype /Type0 /Encoding /UniJIS-UTF16-H /DescendantFonts [<< /Subtype /CIDFontType2 /DW 1000 /W [45 [1] 49 [999]] >>] >>",&Objects::default());
    assert!(metrics.is_horizontal());
    for bytes in [b"\x00-".as_slice(), b"\x001", b"\x65\xe5"] {
        let mut remaining = bytes;
        assert!(metrics.next_glyph(&mut remaining, 8.).is_none());
        assert_eq!(remaining, bytes);
    }
}

/// named Encodingの有効な世代だけを使い、同名の古いobjectへ戻らない。
#[test]
fn writing_mode_resolves_effective_indirect_encoding_generation() {
    let objects = Objects::from([(5, (2, b"/UniJIS-UTF16-H".as_slice()))]);
    assert!(read(b"<< /Subtype /Type0 /Encoding 5 2 R >>", &objects).is_horizontal());
    assert!(!read(b"<< /Subtype /Type0 /Encoding 5 0 R >>", &objects).is_horizontal());
}

/// 不完全・曖昧・別のCMap名を、末尾Hという見た目だけで正立方向へ昇格しない。
#[test]
fn unconfirmed_or_ambiguous_named_writing_modes_remain_unknown() {
    for dictionary in [
        "<< /Subtype /Type0 /Encoding /UniJIS-UTF16-V >>",
        "<< /Subtype /Type0 /Encoding /Unknown-H >>",
        "<< /Subtype /Type0 /Encoding /UniJIS-UTF16-H-extra >>",
        "<< /Subtype /Type0 /Encoding (UniJIS-UTF16-H) >>",
        "<< /Subtype /Type0 /Encoding null >>",
        "<< /Subtype /Type0 /Encoding /UniJIS-UTF16-H /Encoding /UniJIS-UTF16-V >>",
        "<< /Subtype /Type0 /Encoding /UniJIS-UTF16-H /Subtype /Type1 >>",
        "<< /Subtype /Type0 /Encoding /UniJIS-UTF16-H /Broken >>",
    ] {
        assert!(
            !read(dictionary.as_bytes(), &Objects::default()).is_horizontal(),
            "{dictionary}"
        );
    }
}

/// 公開parserでは、明示水平CMapと実描画行列から基線を確認し、未知字幅とは混同しない。
#[test]
fn unijis_public_text_retains_its_explicit_horizontal_baseline() {
    let content = "BT /F 8 Tf 1 0 0 1 100 25 Tm <002D0031002D> Tj ET";
    let source = format!(
        "%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >> endobj\n4 0 obj << /Length {} >> stream\n{content}\nendstream endobj\n5 0 obj << /Type /Font /Subtype /Type0 /BaseFont /MSPGothic /Encoding /UniJIS-UTF16-H /DescendantFonts [6 0 R] >> endobj\n6 0 obj << /Type /Font /Subtype /CIDFontType2 /BaseFont /MSPGothic /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 5 >> /DW 1000 >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF",
        content.len()
    );
    let parsed = crate::parse_pdf_bytes("owned-unijis-horizontal.pdf", source.as_bytes()).unwrap();
    assert_eq!(parsed.text_elements.len(), 1);
    assert_eq!(parsed.text_elements[0].text, "-1-");
    assert_eq!(parsed.text_elements[0].baseline_y, Some(25.));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 未確認のCID幅を大小に変えても、書字方向の証拠や未知の字幅対応を変えない。
    #[test]
    fn unijis_mode_is_independent_of_unmapped_CID_widths(default in 0u32..4000,declared in 0u32..4000) {
        let dictionary=format!("<< /Subtype /Type0 /Encoding /UniJIS-UTF16-H /DescendantFonts [<< /Subtype /CIDFontType2 /DW {default} /W [49 [{declared}]] >>] >>");
        let metrics=read(dictionary.as_bytes(),&Objects::default());
        prop_assert!(metrics.is_horizontal());
        let mut raw=b"\x001".as_slice();
        prop_assert!(metrics.next_glyph(&mut raw,8.).is_none());
        prop_assert_eq!(raw,b"\x001");
    }
}
