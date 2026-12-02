//! Copyright・license・styleを保ち、生成した縦metricsのfont名を原本から分ける。
use super::u16_at;

/// format0のrecord順と非名称の全bytesを保ち、family/識別名だけを一つの別名へ置く。
pub(super) fn rename(bytes: &[u8], family: &str) -> Option<Vec<u8>> {
    let count = usize::from(u16_at(bytes, 2)?);
    let storage = usize::from(u16_at(bytes, 4)?);
    let header = 6usize.checked_add(count.checked_mul(12)?)?;
    if u16_at(bytes, 0)? != 0
        || !(1..=256).contains(&count)
        || storage < header
        || storage > bytes.len()
    {
        return None;
    }
    let mut result = bytes.get(..header)?.to_vec();
    let mut pool = Vec::<u8>::new();
    let mut interned = Vec::<(Vec<u8>, u16)>::new();
    let mut keys = std::collections::BTreeSet::new();
    let mut required = [false; 3];
    for index in 0..count {
        let at = 6 + index * 12;
        let platform = u16_at(bytes, at)?;
        let encoding = u16_at(bytes, at + 2)?;
        let language = u16_at(bytes, at + 4)?;
        let id = u16_at(bytes, at + 6)?;
        if !keys.insert((platform, encoding, language, id)) {
            return None;
        }
        let length = usize::from(u16_at(bytes, at + 8)?);
        let start = storage.checked_add(usize::from(u16_at(bytes, at + 10)?))?;
        let original = bytes.get(start..start.checked_add(length)?)?;
        let value = if matches!(id, 1 | 3 | 4 | 6 | 16 | 18 | 21) {
            match id {
                1 => required[0] = true,
                4 => required[1] = true,
                6 => required[2] = true,
                _ => {}
            }
            match platform {
                0 | 3 => family
                    .encode_utf16()
                    .flat_map(u16::to_be_bytes)
                    .collect::<Vec<_>>(),
                1 => family.as_bytes().to_vec(),
                _ => return None,
            }
        } else {
            original.to_vec()
        };
        let offset = if let Some((_, at)) = interned.iter().find(|(text, _)| text == &value) {
            *at
        } else {
            let offset = u16::try_from(pool.len()).ok()?;
            if pool.len().checked_add(value.len())? > usize::from(u16::MAX) {
                return None;
            }
            pool.extend_from_slice(&value);
            interned.push((value.clone(), offset));
            offset
        };
        result[at + 8..at + 10].copy_from_slice(&u16::try_from(value.len()).ok()?.to_be_bytes());
        result[at + 10..at + 12].copy_from_slice(&offset.to_be_bytes());
    }
    if !required.into_iter().all(|v| v) {
        return None;
    }
    result[4..6].copy_from_slice(&u16::try_from(header).ok()?.to_be_bytes());
    result.extend_from_slice(&pool);
    Some(result)
}
