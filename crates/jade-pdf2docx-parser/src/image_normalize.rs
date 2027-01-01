//! 専用経路のないfilterの画像を、既存のFlateまたはcodec経路が読む一段の形へ直す。
use super::{
    DecodeBudget, ObjectBytes,
    byte_filters::{ByteFilter, names},
    image_attribute, image_icc, object_body_for_number,
};
use crate::{image_filter::ImageFilter, metadata, syntax::name_is};
use hayro_jpeg2000::{DecodeSettings, DecoderContext, Image};
use std::io::Write;

/// 最後の段が復元するもの。
enum Terminal {
    /// byte filterだけで画素列へ戻る。
    Samples,
    /// 残した一つの画像codecを既存経路へ渡す。
    Codec(&'static [u8]),
    /// JPEG 2000を画素列へ戻す。
    Jpeg2000,
}

/// 専用経路が扱えない宣言だけを、対応済みの段の組合せとして分類する。
fn terminal(dictionary: &[u8]) -> Option<(Vec<&[u8]>, Terminal)> {
    if metadata::value(dictionary, b"Filter").is_none() {
        return Some((Vec::new(), Terminal::Samples));
    }
    let mut names = names(dictionary)?;
    let last = *names.last()?;
    let terminal = if ByteFilter::read(last).is_some() {
        Terminal::Samples
    } else {
        names.pop();
        if metadata::is_name(last, b"JPXDecode") {
            Terminal::Jpeg2000
        } else {
            Terminal::Codec(
                [b"DCTDecode".as_slice(), b"CCITTFaxDecode", b"JBIG2Decode"]
                    .into_iter()
                    .find(|name| metadata::is_name(last, name))?,
            )
        }
    };
    names
        .iter()
        .all(|name| ByteFilter::read(name).is_some())
        .then_some((names, terminal))
}

/// 既存の専用経路に該当せず、この変換で読める画像かを判定する。
pub(super) fn is_candidate(dictionary: &[u8]) -> bool {
    metadata::dictionary_entries_complete(dictionary)
        && ImageFilter::read(dictionary).is_none()
        && terminal(dictionary).is_some()
}

/// 指定段のDecodeParmsを参照解決し、欠落/nullは空辞書として返す。
fn parameters<'a>(
    budget: &DecodeBudget,
    pdf: &'a [u8],
    value: Option<&'a [u8]>,
    index: usize,
    count: usize,
) -> Option<ObjectBytes<'a>> {
    let empty = ObjectBytes::Borrowed(b"<< >>".as_slice());
    let Some(value) = value.filter(|value| !image_icc::is_null(value)) else {
        return Some(empty);
    };
    let entry = match metadata::array_values(value, count) {
        Some(entries) if entries.len() == count => entries[index],
        None if count == 1 => value,
        _ => return None,
    };
    let resolved = match budget.reference(pdf, entry) {
        Some(number) => object_body_for_number(budget, pdf, number)?,
        None => ObjectBytes::Borrowed(entry),
    };
    if image_icc::is_null(&resolved) {
        return Some(empty);
    }
    metadata::dictionary_entries_complete(&resolved).then_some(resolved)
}

/// 外側のbyte filterを全て外し、一つのfilterだけを持つ辞書と本文へ直す。
pub(super) fn normalize(
    budget: &DecodeBudget,
    pdf: &[u8],
    dictionary: &[u8],
    data: &[u8],
    width: u32,
    height: u32,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let (filters, terminal) = terminal(dictionary)?;
    let count = filters.len() + usize::from(!matches!(terminal, Terminal::Samples));
    let value = if metadata::value(dictionary, b"DecodeParms").is_some() {
        Some(image_attribute(budget, pdf, dictionary, b"DecodeParms")?)
    } else {
        None
    };
    let mut current = std::borrow::Cow::Borrowed(data);
    for (index, name) in filters.iter().enumerate() {
        let parameters = parameters(budget, pdf, value.as_deref(), index, count)?;
        current = ByteFilter::read(name)?
            .decode(budget, pdf, &parameters, &current)?
            .into();
    }
    match terminal {
        Terminal::Samples => {
            let data = store(budget, &current)?;
            Some((
                rewrite(budget, dictionary, b"FlateDecode", b"<< >>", &[])?,
                data,
            ))
        }
        Terminal::Codec(name) => {
            let inner = parameters(budget, pdf, value.as_deref(), count - 1, count)?;
            if name == b"DCTDecode" {
                super::image_filter_chain::supported_color_transform(
                    budget, pdf, dictionary, &inner,
                )?;
            }
            let data = budget.copy_stream_bytes(&current)?;
            Some((rewrite(budget, dictionary, name, &inner, &[])?, data))
        }
        Terminal::Jpeg2000 => {
            let declared = metadata::value(dictionary, b"ColorSpace").is_some();
            let (data, color) = jpeg2000(budget, &current, width, height, declared)?;
            let mut replaced: Vec<(&[u8], &[u8])> = vec![(b"BitsPerComponent", b"8")];
            if !declared {
                replaced.push((b"ColorSpace", color));
            }
            Some((
                rewrite(budget, dictionary, b"FlateDecode", b"<< >>", &replaced)?,
                data,
            ))
        }
    }
}

/// JPEG 2000を8 bitの色成分へ戻し、圧縮せずzlib形式へ包む。PDF側に色空間があれば索引値を色へ変換しない。
fn jpeg2000(
    budget: &DecodeBudget,
    data: &[u8],
    width: u32,
    height: u32,
    declared_color: bool,
) -> Option<(Vec<u8>, &'static [u8])> {
    let settings = DecodeSettings {
        resolve_palette_indices: !declared_color,
        ..Default::default()
    };
    let image = Image::new(data, &settings).ok()?;
    if (image.width(), image.height()) != (width, height) {
        return None;
    }
    let colors = usize::from(image.color_space().num_channels());
    let color: &[u8] = match colors {
        1 => b"/DeviceGray",
        3 => b"/DeviceRGB",
        4 if declared_color => b"/DeviceCMYK",
        _ => return None,
    };
    let pixels = usize::try_from(u64::from(width) * u64::from(height)).ok()?;
    // 保存できない画像を復号しないよう、出力を先に確保する。decoder内部の配列は画素数の上限で抑える。
    let mut encoder = stored(budget, pixels.checked_mul(colors)?)?;
    let mut context = DecoderContext::default();
    let decoded = image.decode(&mut context).ok()?;
    let components = decoded.components().get(..colors)?;
    if components.iter().any(|item| item.samples().len() != pixels) {
        return None;
    }
    let mut samples = Vec::with_capacity(65536 * colors);
    for pixel in 0..pixels {
        if pixel % 65536 == 0 {
            if budget.is_stopped() {
                return None;
            }
            encoder.write_all(&samples).ok()?;
            samples.clear();
        }
        for component in components {
            let maximum = ((1u64 << component.bit_depth().min(32)) - 1) as f32;
            let value = component.samples()[pixel] * 255. / maximum;
            samples.push(value.round().clamp(0., 255.) as u8);
        }
    }
    encoder.write_all(&samples).ok()?;
    Some((encoder.finish().ok()?, color))
}

/// 既存のFlate経路へ渡すため、圧縮処理をせずzlib形式へ包む。
fn store(budget: &DecodeBudget, data: &[u8]) -> Option<Vec<u8>> {
    let mut encoder = stored(budget, data.len())?;
    encoder.write_all(data).ok()?;
    encoder.finish().ok()
}

/// `length` byteを圧縮せずに書ける容量を、画像の予算から確保する。
fn stored(budget: &DecodeBudget, length: usize) -> Option<flate2::write::ZlibEncoder<Vec<u8>>> {
    let capacity = length.checked_add(length / 512)?.checked_add(64)?;
    let output = budget.image_vector(capacity)?;
    Some(flate2::write::ZlibEncoder::new(
        output,
        flate2::Compression::none(),
    ))
}

/// filterと指定属性だけを置き換え、mask・Decode・色空間などの宣言は保つ。
fn rewrite(
    budget: &DecodeBudget,
    dictionary: &[u8],
    filter: &[u8],
    parameters: &[u8],
    replaced: &[(&[u8], &[u8])],
) -> Option<Vec<u8>> {
    let retained = metadata::entries(dictionary)?.filter(|(key, _)| {
        !name_is(key, b"Filter")
            && !name_is(key, b"DecodeParms")
            && !replaced.iter().any(|(name, _)| name_is(key, name))
    });
    let capacity = dictionary
        .len()
        .checked_mul(2)?
        .checked_add(parameters.len())?
        .checked_add(128)?;
    let mut output = budget.try_vector_capacity(capacity)?;
    output.extend_from_slice(b"<< /Filter /");
    output.extend_from_slice(filter);
    output.extend_from_slice(b" /DecodeParms ");
    output.extend_from_slice(parameters);
    for (key, value) in replaced.iter().copied().chain(retained) {
        output.extend_from_slice(b"\n/");
        output.extend_from_slice(key);
        output.push(b' ');
        output.extend_from_slice(value);
    }
    output.extend_from_slice(b"\n>>");
    Some(output)
}
