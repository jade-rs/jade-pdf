//! 元の全tableを残し、変更したname/行metricsを整列したSFNTへ梱包する。
use super::u16_at;

/// 境界・重なり・一意なtagを確認して、元のSFNT directoryを借用する。
pub(super) fn read(bytes: &[u8]) -> Option<Vec<([u8; 4], &[u8])>> {
    if bytes.get(..4)? != [0, 1, 0, 0] {
        return None;
    }
    let count = usize::from(u16_at(bytes, 4)?);
    if !(1..=128).contains(&count) {
        return None;
    }
    let header = 12usize.checked_add(count.checked_mul(16)?)?;
    bytes.get(..header)?;
    let mut ranges = Vec::new();
    let mut tables = Vec::new();
    for index in 0..count {
        let at = 12 + index * 16;
        let tag: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        let start = usize::try_from(u32_at(bytes, at + 8)?).ok()?;
        let end = start.checked_add(usize::try_from(u32_at(bytes, at + 12)?).ok()?)?;
        if start < header
            || tables.iter().any(|(other, _)| other == &tag)
            || ranges.iter().any(|&(a, b)| start < b && a < end)
        {
            return None;
        }
        ranges.push((start, end));
        tables.push((tag, bytes.get(start..end)?));
    }
    Some(tables)
}

/// 生成量を予約前に確認し、glyph/hint/advance等は元の全tableをコピーする。
pub(super) fn encode(
    tables: &[([u8; 4], &[u8])],
    hhea: &[u8],
    os2: &[u8],
    name: &[u8],
    limit: usize,
) -> Option<Vec<u8>> {
    let payload = |tag: &[u8; 4], original| match tag {
        b"hhea" => hhea,
        b"OS/2" => os2,
        b"name" => name,
        _ => original,
    };
    let header = 12usize.checked_add(tables.len().checked_mul(16)?)?;
    let total = tables.iter().try_fold(header, |size, (tag, data)| {
        size.checked_add(align(payload(tag, *data).len())?)
    })?;
    if total > limit || total > u32::MAX as usize {
        return None;
    }
    let mut output = Vec::new();
    output.try_reserve_exact(total).ok()?;
    output.resize(header, 0);
    output[..4].copy_from_slice(&[0, 1, 0, 0]);
    let count = u16::try_from(tables.len()).ok()?;
    let power = 1u16.checked_shl(15 - count.leading_zeros())?;
    for (at, value) in [
        (4, count),
        (6, power * 16),
        (8, (15 - count.leading_zeros()) as u16),
        (10, count * 16 - power * 16),
    ] {
        output[at..at + 2].copy_from_slice(&value.to_be_bytes());
    }
    let mut head = None;
    for (index, (tag, original)) in tables.iter().enumerate() {
        let at = 12 + index * 16;
        let offset = output.len();
        let data = payload(tag, *original);
        output[at..at + 4].copy_from_slice(tag);
        put32(&mut output, at + 8, offset)?;
        put32(&mut output, at + 12, data.len())?;
        output.extend_from_slice(data);
        if tag == b"head" {
            if data.len() < 54 {
                return None;
            }
            output[offset + 8..offset + 12].fill(0);
            head = Some(offset);
        }
        let sum = checksum(&output[offset..]);
        output[at + 4..at + 8].copy_from_slice(&sum.to_be_bytes());
        output.resize(offset.checked_add(align(data.len())?)?, 0);
    }
    let head = head?;
    let adjustment = 0xb1b0afbau32.wrapping_sub(checksum(&output));
    output[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
    Some(output)
}

/// paddingを含む次の4byte境界へ安全に丸める。
fn align(size: usize) -> Option<usize> {
    Some(size.checked_add(3)? & !3)
}

/// table末尾のゼロpaddingを加えた32bitのchecksumを求める。
fn checksum(bytes: &[u8]) -> u32 {
    bytes.chunks(4).fold(0u32, |sum, part| {
        let mut word = [0; 4];
        word[..part.len()].copy_from_slice(part);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// directory用の32bit値をchecked変換して書く。
fn put32(bytes: &mut [u8], at: usize, value: usize) -> Option<()> {
    bytes
        .get_mut(at..at.checked_add(4)?)?
        .copy_from_slice(&u32::try_from(value).ok()?.to_be_bytes());
    Some(())
}

/// 範囲確認後にdirectoryの32bit値を読む。
fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}
