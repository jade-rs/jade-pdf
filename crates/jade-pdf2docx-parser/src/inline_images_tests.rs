//! 本文内画像の境界検出と、辞書の書き直しを確認する。
use super::*;
use proptest::prelude::*;

/// 画像が一つだけの本文を読み、前後の範囲と画像を返す。
fn read<'a>(content: &'a [u8], colors: Option<&[u8]>) -> (&'a [u8], &'a [u8], String, &'a [u8]) {
    let (start, end, image) = next_image(content, colors).unwrap();
    (
        &content[..start],
        &content[end..],
        String::from_utf8(image.dictionary).unwrap(),
        image.data,
    )
}

/// 省略名を正式名へ直し、前後の描画命令を保つ。
#[test]
fn abbreviations_are_expanded_and_surrounding_content_is_kept() {
    let (before, after, dictionary, data) = read(
        b"q (BI) Tj BI /W 2 /H 1 /BPC 8 /CS /RGB /F [/AHx /Fl] ID 0011> EI Q",
        None,
    );
    assert_eq!(before, b"q (BI) Tj ");
    assert_eq!(after, b" Q");
    assert_eq!(data, b"0011>");
    for expected in [
        "/Width 2",
        "/Height 1",
        "/BitsPerComponent 8",
        "/ColorSpace /DeviceRGB",
        "/Filter [/ASCIIHexDecode /FlateDecode]",
    ] {
        assert!(dictionary.contains(expected), "{dictionary}");
    }
}

/// 無圧縮画像に含まれる `EI` を終端とせず、宣言された長さを使う。
#[test]
fn raw_samples_containing_the_end_marker_are_kept() {
    let (_, after, _, data) = read(b"BI /W 6 /H 1 /BPC 8 /CS /G ID a EI b\nEI Q", None);
    assert_eq!(data, b"a EI b");
    assert_eq!(after, b" Q");
}

/// 圧縮画像では、後ろにbinaryが続く `EI` を終端とみなさない。
#[test]
fn compressed_data_continues_past_a_marker_followed_by_binary() {
    let (_, _, _, data) = read(
        b"BI /W 9 /H 9 /BPC 8 /CS /G /F /Fl ID x EI \xff\x01y\nEI\nQ",
        None,
    );
    assert_eq!(data, b"x EI \xff\x01y");
}

/// 資源名の色空間は定義に置き換え、標準の色空間名は変えない。
#[test]
fn named_color_spaces_use_their_resource_definition() {
    let colors = b"<< /C0 [/ICCBased 7 0 R] >>";
    let (_, _, named, _) = read(
        b"BI /W 1 /H 1 /BPC 8 /CS /C0 /F /AHx ID 00> EI",
        Some(colors),
    );
    assert!(named.contains("/ColorSpace [/ICCBased 7 0 R]"), "{named}");
    let (_, _, indexed, _) = read(
        b"BI /W 1 /H 1 /BPC 8 /CS [/I /RGB 0 <000000>] ID x EI",
        None,
    );
    assert!(
        indexed.contains("[/Indexed /DeviceRGB 0 <000000>]"),
        "{indexed}"
    );
}

/// 省略された1 bitの深度をmaskへ補う。
#[test]
fn image_masks_receive_their_implicit_depth() {
    let (_, _, dictionary, data) = read(b"BI /W 8 /H 2 /IM true ID ab EI", None);
    assert!(dictionary.contains("/BitsPerComponent 1"), "{dictionary}");
    assert_eq!(data, b"ab");
}

/// 終端や辞書が確定できない本文は書き直さない。
#[test]
fn incomplete_images_are_left_unchanged() {
    for content in [
        &b"BI /W 1 /H 1 ID x"[..],
        b"BI /W 1 /H",
        b"BI /W ID x EI",
        b"[BI] ID x EI",
    ] {
        assert!(next_image(content, None).is_none());
    }
}

proptest! {
    /// 任意の本文で停止し、返す範囲は入力内に収まる。
    #[test]
    fn arbitrary_content_has_bounded_ranges(tail in any::<Vec<u8>>()) {
        let mut content = b"BI /W 1 /H 1 /BPC 8 /CS /G ID ".to_vec();
        content.extend_from_slice(&tail);
        if let Some((start, end, image)) = next_image(&content, None) {
            prop_assert!(start <= end && end <= content.len());
            prop_assert!(image.data.len() <= tail.len());
        }
    }
}

/// 空白なしで `EI` が続くFlate画像も、圧縮データの終わりで区切り、次の画像までの描画を残す。
#[test]
fn a_marker_right_after_flate_data_ends_the_image() {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, b"abc").unwrap();
    let data = encoder.finish().unwrap();
    let image = [
        b"BI /W 1 /H 1 /BPC 8 /CS /RGB /F /Fl ID ".as_slice(),
        &data,
        b"EI Q",
    ]
    .concat();
    let content = [&image[..], b" 10 30 100 50 re f ", &image].concat();
    let (_, after, _, read_data) = read(&content, None);
    assert_eq!(read_data, data);
    assert!(after.starts_with(b" Q 10 30 100 50 re f BI "));
}

/// 終わりを確定できない画像は、次の画像まで飲み込まずに元のまま残す。
#[test]
fn an_unclear_end_does_not_swallow_the_next_image() {
    let content = b"BI /W 9 /H 9 /F /DCT ID xEI Q 1 0 0 rg BI /W 1 /H 1 /F /DCT ID y\nEI Q";
    assert!(next_image(content, None).is_none());
}
