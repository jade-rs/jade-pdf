//! 1 bit CCITT外部maskの極性・寸法・確保境界を固定する。
use super::*;

/// 停止済みの予算はCCITT maskを確保せず、キャンセル理由を保持する。
#[test]
fn ccitt_mask_keeps_cancellation() {
    let token = crate::ParseCancellation::new();
    let budget = DecodeBudget::with_cancellation(&ParseLimits::default(), Some(&token));
    token.cancel();
    assert!(
        image_ccitt::decode_gray(&budget, b"", b"broken", 2, 1, b"<< /K -1 /Columns 2 >>")
            .is_none()
    );
    assert!(matches!(budget.check(), Err(ParseError::Cancelled)));
}

/// CCITTマスクは一画素一byteの容量で復号し、同じ予算上の再確保も累積する。
#[test]
fn ccitt_mask_uses_one_storage_byte_per_sample() {
    use fax::{Color, encoder::Encoder};
    let mut encoder = Encoder::new(fax::VecWriter::new());
    encoder
        .encode_line([Color::White, Color::Black].into_iter(), 2)
        .unwrap();
    let mut bits = encoder.finish().unwrap();
    bits.pad();
    let target = DecodeBudget::new(&ParseLimits {
        max_total_image_storage_bytes: 2,
        ..ParseLimits::default()
    });
    let parameters = b"<< /K -1 /Columns 2 >>";
    let bytes = bits.finish();
    assert_eq!(
        image_ccitt::decode_gray(&target, b"", &bytes, 2, 1, parameters),
        Some(vec![255, 0])
    );
    assert!(target.check().is_ok());
    assert!(image_ccitt::decode_gray(&target, b"", &bytes, 2, 1, parameters).is_none());
    assert!(matches!(
        target.check(),
        Err(ParseError::ResourceLimit {
            resource: "image storage bytes",
            limit: 2,
            actual: 4,
        })
    ));

    let padded = DecodeBudget::new(&ParseLimits {
        max_total_image_storage_bytes: 5,
        ..ParseLimits::default()
    });
    assert_eq!(
        image_ccitt::decode_gray(&padded, b"", &bytes, 3, 1, parameters),
        Some(vec![255, 0, 255])
    );
    assert!(padded.check().is_ok());
}
