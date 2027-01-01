//! 画像だけを抜き出すPDFの組み立てを確認する。
use super::*;

/// 間接参照の番号だけを拾い、世代や単独の数値を番号とみなさない。
#[test]
fn references_are_read_from_dictionaries_and_arrays() {
    let body = b"<</ColorSpace 41 0 R/Decode[1 0]/SMask 7 0 R/K[/ICCBased 16 0 R]/R 3>>";
    assert_eq!(references(body).collect::<Vec<_>>(), [41, 7, 16]);
}

/// 色空間を含む到達objectだけを移し、無関係なobjectは複製しない。
#[test]
fn isolated_document_contains_only_reachable_objects() {
    let pdf = b"%PDF-1.7\n1 0 obj\n[/Indexed /DeviceRGB 1 2 0 R]\nendobj\n2 0 obj\n<000000FFFFFF>\nendobj\n3 0 obj\n<< /Subtype /Image /ColorSpace 1 0 R /Length 1 >>\nstream\nx\nendstream\nendobj\n4 0 obj\n(unrelated)\nendobj\n";
    let budget = DecodeBudget::default();
    let image = &pdf[memchr::memmem::find(pdf, b"<< /Subtype").unwrap()..];
    let payload = memchr::memmem::find(image, b"x\nendstream").unwrap();
    budget.cache_streams(
        pdf,
        &[crate::structure::StreamSpan {
            dictionary: &image[..memchr::memmem::find(image, b"\nstream").unwrap()],
            payload: &image[payload..payload + 1],
            object_offset: None,
            object_number: Some(3),
        }],
    );
    let output = isolated_document(&budget, pdf, 3).unwrap();
    let text = String::from_utf8_lossy(&output);
    assert!(
        text.contains("/Indexed") && text.contains("<000000FFFFFF>"),
        "{text}"
    );
    assert!(!text.contains("unrelated"), "{text}");
    assert!(text.contains("/Root 4 0 R"), "{text}");
}

/// 最大に近い番号への参照があっても、番号の計算をあふれさせない。
#[test]
fn references_near_the_maximum_number_are_rejected() {
    let pdf = b"3 0 obj\n[4294967293 0 R]\nendobj\n";
    assert!(isolated_document(&DecodeBudget::default(), pdf, 3).is_none());
}
