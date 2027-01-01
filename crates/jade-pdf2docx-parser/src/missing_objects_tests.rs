//! 参照先のないobjectの補完を確認する。
use super::*;
use proptest::prelude::*;

/// 画像20番を参照する、書き直し済みのPDF。
const SAVED: &[u8] = b"%PDF-1.7\n1 0 obj\n<</Pages 2 0 R/X 20 0 R>>\nendobj\n2 0 obj\n<<>>\nendobj\nxref\n0 1\n0000000000 65535 f \ntrailer\n<</Root 1 0 R/Size 3>>\nstartxref\n77\n%%EOF\n";

/// 参照が揃った文書は1 byteも変えない。
#[test]
fn complete_documents_are_unchanged() {
    let saved = b"1 0 obj <</A 1 0 R>> endobj trailer <</Root 1 0 R>> startxref 0".to_vec();
    assert_eq!(complete(b"", saved.clone()), saved);
}

/// 元ファイルにある本文を、そこから先の参照も含めて写す。
#[test]
fn unlisted_objects_are_copied_with_their_dependencies() {
    let original = b"20 0 obj\n<</Length 9/C 21 0 R>>\nstream\n9 0 R endobj\nendstream\nendobj\n21 0 obj /DeviceGray endobj";
    let output = complete(original, SAVED.to_vec());
    let added = String::from_utf8(output[SAVED.len()..].to_vec()).unwrap();
    assert!(
        added.contains("20 0 obj\n<</Length 9/C 21 0 R>>\nstream\n9 0 R endobj\nendstream\nendobj"),
        "{added}"
    );
    assert!(added.contains("21 0 obj\n/DeviceGray\nendobj"), "{added}");
    assert!(!added.contains("\n9 0 obj"), "{added}");
    assert!(added.contains("/Size 22 /Root 1 0 R /Prev 77"), "{added}");
}

/// どこにもない参照先はnullになり、暗号化された本文は平文として写さない。
#[test]
fn absent_or_encrypted_objects_become_null() {
    for original in [
        &b""[..],
        b"20 0 obj (secret) endobj trailer <</Encrypt 5 0 R>>",
    ] {
        let output = complete(original, SAVED.to_vec());
        let added = String::from_utf8(output[SAVED.len()..].to_vec()).unwrap();
        assert!(added.contains("20 0 obj\nnull\nendobj"), "{added}");
        assert!(!added.contains("secret"), "{added}");
    }
}

/// 参照表の位置は、書き足した各objectの先頭を指す。
#[test]
fn appended_table_points_at_each_object() {
    let output = complete(b"", SAVED.to_vec());
    let text = std::str::from_utf8(&output).unwrap();
    let start: usize = text
        .rsplit("startxref\n")
        .next()
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(text[start..].starts_with("xref\n"));
    let entry = text[start..].split("20 1\n").nth(1).unwrap();
    let offset: usize = entry[..10].parse().unwrap();
    assert!(text[offset..].starts_with("20 0 obj\n"));
}

proptest! {
    /// 任意のbyte列でも停止し、元の内容を先頭に保つ。
    #[test]
    fn arbitrary_input_keeps_the_saved_prefix(original in any::<Vec<u8>>(), saved in any::<Vec<u8>>()) {
        let output = complete(&original, saved.clone());
        prop_assert!(output.starts_with(&saved));
    }
}

/// `endobj`のない定義が続いても、後の定義を重ねて写さない。
#[test]
fn nested_headers_do_not_duplicate_bodies() {
    let original = b"20 0 obj\n[21 0 R]\n21 0 obj\n(once)\nendobj";
    let output = complete(original, SAVED.to_vec());
    let added = String::from_utf8(output[SAVED.len()..].to_vec()).unwrap();
    assert!(added.matches("(once)").count() <= 1, "{added}");
}
