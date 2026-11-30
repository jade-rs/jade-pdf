//! 明示UniJIS-UTF16-Hの文字codeを、CIDやShift-JISと取り違えず復号する。
use super::*;
use crate::{ParseError, ParseLimits};
use proptest::prelude::*;

/// Unicodeから生成した所有byte列だけを、BOMなしのUTF-16BEで組み立てる。
fn bytes(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

/// 同じUTF-16BE codeはliteralとhexの構文に依存せず同じ文字列へ戻る。
#[test]
fn unijis_utf16_literal_and_hex_codes_decode_without_nuls() {
    for text in ["日本-1-", "𠮷", "\u{feff}字", ""] {
        for literal in [false, true] {
            assert_eq!(
                operand::decode_bytes(
                    &DecodeBudget::default(),
                    &bytes(text),
                    literal,
                    &ToUnicodeCMap::default(),
                    Some("UniJIS-UTF16-H"),
                )
                .as_deref(),
                Some(text),
                "{text:?} / {literal}"
            );
        }
    }
}

/// hexのpaddingとliteralのoctal escapeを解いた後のcodeを等価に扱う。
#[test]
fn unijis_utf16_pdf_operand_syntax_preserves_folio_text() {
    for raw in [
        b"<002D0031002D>".as_slice(),
        b"(\\000\\055\\000\\061\\000\\055)".as_slice(),
    ] {
        assert_eq!(
            operand::decode(
                &DecodeBudget::default(),
                raw,
                &ToUnicodeCMap::default(),
                Some("UniJIS-UTF16-H")
            )
            .as_deref(),
            Some("-1-")
        );
    }
}

/// 奇数byteや不完全surrogateは、先頭の有効文字だけを返さず全operandを拒否する。
#[test]
fn unijis_utf16_malformed_codes_never_emit_partial_text() {
    for raw in [
        &[0, 65, 0][..],
        &[0, 65, 0xd8, 0][..],
        &[0xdc, 0][..],
        &[0xd8, 0, 0, 65][..],
    ] {
        for literal in [false, true] {
            assert!(
                operand::decode_bytes(
                    &DecodeBudget::default(),
                    raw,
                    literal,
                    &ToUnicodeCMap::default(),
                    Some("UniJIS-UTF16-H")
                )
                .is_none(),
                "{raw:?} / {literal}"
            );
        }
    }
}

/// 明示ToUnicodeの対応が全codeを覆う場合は、named encodingより優先する。
#[test]
fn explicit_tounicode_still_precedes_unijis_utf16() {
    let budget = DecodeBudget::default();
    let cmap = parse_tounicode_cmap_from_bytes(&budget, b"1 beginbfchar <0041> <65E5> endbfchar")
        .finish(&budget);
    for literal in [false, true] {
        assert_eq!(
            operand::decode_bytes(
                &DecodeBudget::default(),
                &[0, 65],
                literal,
                &cmap,
                Some("UniJIS-UTF16-H")
            )
            .as_deref(),
            Some("日")
        );
    }
}

/// 復号結果のUTF-8容量も累積metadata予算で確保前に確認する。
#[test]
fn unijis_utf16_output_capacity_is_inclusive() {
    for limit in [5, 6] {
        let budget = DecodeBudget::new(&ParseLimits {
            max_total_metadata_workspace_bytes: limit,
            ..Default::default()
        });
        let actual = operand::decode_bytes(
            &budget,
            &bytes("日本"),
            true,
            &ToUnicodeCMap::default(),
            Some("UniJIS-UTF16-H"),
        );
        if limit == 6 {
            assert_eq!(actual.as_deref(), Some("日本"));
            assert!(budget.check().is_ok());
        } else {
            assert!(actual.is_none());
            assert!(matches!(
                budget.check(),
                Err(ParseError::ResourceLimit {
                    resource: "metadata workspace bytes",
                    actual: 6,
                    ..
                })
            ));
        }
    }
}

/// encoding名が異なるliteralの従来UTF-8経路を、文字codeの推測で変えない。
#[test]
fn unrelated_literal_encoding_keeps_its_existing_semantics() {
    for encoding in [
        None,
        Some("Identity-H"),
        Some("90ms-RKSJ-H"),
        Some("UniJIS-UTF16-H-extra"),
    ] {
        assert_eq!(
            operand::decode_bytes(
                &DecodeBudget::default(),
                "日本".as_bytes(),
                true,
                &ToUnicodeCMap::default(),
                encoding
            )
            .as_deref(),
            Some("日本")
        );
    }
}

/// 原本の標準CMap名を通して、公開parserにもBOMなしのUTF-16BEが届く。
#[test]
fn public_parser_decodes_unijis_utf16_without_tounicode() {
    let content = "BT /F 12 Tf 1 0 0 1 100 100 Tm <65E5672C002D0031002D> Tj ET";
    let source = format!(
        "%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << /Font << /F 5 0 R >> >> /Contents 4 0 R >> endobj\n4 0 obj << /Length {} >> stream\n{content}\nendstream endobj\n5 0 obj << /Type /Font /Subtype /Type0 /BaseFont /MSPGothic /Encoding /UniJIS-UTF16-H /DescendantFonts [6 0 R] >> endobj\n6 0 obj << /Type /Font /Subtype /CIDFontType2 /BaseFont /MSPGothic /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 5 >> /DW 1000 >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF",
        content.len()
    );
    let parsed = crate::parse_pdf_bytes("owned-unijis-utf16.pdf", source.as_bytes()).unwrap();
    assert_eq!(
        parsed
            .text_elements
            .iter()
            .map(|t| t.text.as_str())
            .collect::<String>(),
        "日本-1-"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 全Unicode scalarとsurrogate pairで、literal/hexの復号結果を所有原文へ照合する。
    #[test]
    fn unijis_utf16_roundtrips_unicode_scalars(chars in prop::collection::vec(any::<char>(),0..64)) {
        let expected=chars.into_iter().collect::<String>();
        let raw=bytes(&expected);
        for literal in [false,true] {
            prop_assert_eq!(operand::decode_bytes(&DecodeBudget::default(),&raw,literal,&ToUnicodeCMap::default(),Some("UniJIS-UTF16-H")),Some(expected.clone()));
        }
    }
}
