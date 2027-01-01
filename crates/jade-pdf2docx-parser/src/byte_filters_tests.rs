use super::*;
use crate::ParseLimits;
use proptest::prelude::*;

/// 129 byteまでのliteral runだけを使う、試験用の可逆な符号化。
fn encode_literals(bytes: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    for chunk in bytes.chunks(128) {
        output.push(chunk.len() as u8 - 1);
        output.extend_from_slice(chunk);
    }
    output.push(128);
    output
}

/// 空白・奇数桁・終端を仕様どおり処理し、16進以外の文字を拒否する。
#[test]
fn ascii_hex_follows_pdf_rules() {
    let budget = DecodeBudget::default();
    for (encoded, expected) in [
        (b">".as_slice(), Some(b"".to_vec())),
        (b"4a 6B\n>", Some(b"Jk".to_vec())),
        (b"4a7>", Some(vec![0x4a, 0x70])),
        (b"4a>zz", Some(vec![0x4a])),
        (b"4g>", None),
    ] {
        assert_eq!(ascii_hex(encoded, &budget), expected, "{encoded:?}");
    }
}

/// literal・反復・EODを復元し、途中で切れたrunを部分結果にしない。
#[test]
fn run_length_restores_runs_and_rejects_truncation() {
    let budget = DecodeBudget::default();
    assert_eq!(
        run_length(&[2, b'a', b'b', b'c', 254, b'z', 128, 9], &budget),
        Some(b"abczzz".to_vec())
    );
    assert_eq!(run_length(&[129, b'x'], &budget), Some(vec![b'x'; 128]));
    assert_eq!(run_length(&[2, b'a'], &budget), None);
    assert_eq!(run_length(&[200], &budget), None);
}

/// 小さな圧縮入力から大きな出力を作る場合も、確保前に展開上限で止める。
#[test]
fn run_length_obeys_stream_limit() {
    let limits = ParseLimits {
        max_decoded_stream_bytes: 127,
        ..Default::default()
    };
    let budget = DecodeBudget::new(&limits);
    assert!(run_length(&[129, 0], &budget).is_none());
    assert!(budget.is_stopped());
}

/// 本文は外側から順に復号し、対応しない連鎖は対象にしない。
#[test]
fn content_chain_is_decoded_outside_in() {
    let budget = DecodeBudget::default();
    let dictionary = b"<< /Filter [/ASCIIHexDecode /RunLengthDecode] >>";
    assert!(handles_content(dictionary));
    assert_eq!(
        decode_content(&budget, dictionary, b"01 42 54 80>").as_deref(),
        Some(b"BT".as_slice())
    );
    for other in [
        b"<< /Filter /FlateDecode >>".as_slice(),
        b"<< /Filter [/ASCIIHexDecode /DCTDecode] >>",
        b"<< /Length 1 >>",
    ] {
        assert!(!handles_content(other));
    }
}

proptest! {
    /// 任意のbyte列を二段で符号化しても、元の列へ戻る。
    #[test]
    fn hex_and_runs_round_trip(bytes in prop::collection::vec(any::<u8>(), 0..600)) {
        let budget = DecodeBudget::default();
        let hex: String = encode_literals(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
        let dictionary = b"<< /Filter [/ASCIIHexDecode /RunLengthDecode] >>";
        prop_assert_eq!(
            decode_content(&budget, dictionary, format!("{hex}>").as_bytes()),
            Some(bytes)
        );
    }

    /// 任意の破損入力でpanicしない。
    #[test]
    fn arbitrary_input_never_panics(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
        let budget = DecodeBudget::default();
        let _ = ascii_hex(&bytes, &budget);
        let _ = run_length(&bytes, &budget);
    }
}
