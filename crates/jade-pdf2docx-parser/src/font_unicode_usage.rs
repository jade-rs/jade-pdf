//! 完成Unicode cmapにも、実際に抽出した可視文字の字形があることを確認する。
use super::{dword, table, word};
use crate::{ParsedTextElement, decode::DecodeBudget};

/// 完成したWindows BMP cmapとすべてのUnicode代替表で、元のCIDと同じgidを確認する。
pub(crate) fn matches_identity(
    budget: &DecodeBudget,
    bytes: &[u8],
    mapping: &crate::text::ToUnicodeCMap,
) -> bool {
    identity_checked(budget, bytes, mapping) == Some(())
}

/// 既存の完成BMP検査を保ち、矛盾するplatform0・format12を先勝ちで隠さない。
fn identity_checked(
    budget: &DecodeBudget,
    bytes: &[u8],
    mapping: &crate::text::ToUnicodeCMap,
) -> Option<()> {
    if !super::subset_unicode_cmap_is_complete(bytes) {
        return None;
    }
    let cmap = table(bytes, b"cmap")?;
    let records = usize::from(word(cmap, 2)?);
    if !(1..=32).contains(&records) {
        return None;
    }
    let mut bmp = None;
    for index in 0..records {
        let at = 4 + index * 8;
        let sub = cmap.get(dword(cmap, at + 4)?..)?;
        if word(cmap, at)? == 3 && word(cmap, at + 2)? == 1 && word(sub, 0)? == 4 {
            let sub = sub.get(..usize::from(word(sub, 2)?))?;
            if bmp.is_some_and(|previous| previous != sub) {
                return None;
            }
            bmp = Some(sub);
        }
    }
    let bmp = bmp?;
    for index in 0..records {
        if budget.is_stopped() {
            return None;
        }
        let at = 4 + index * 8;
        let platform = word(cmap, at)?;
        let encoding = word(cmap, at + 2)?;
        if platform != 0 && !(platform == 3 && matches!(encoding, 1 | 10)) {
            continue;
        }
        let sub = cmap.get(dword(cmap, at + 4)?..)?;
        match word(sub, 0)? {
            4 => {
                if sub.get(..usize::from(word(sub, 2)?))? != bmp {
                    return None;
                }
            }
            12 => {
                validate_groups(sub.get(..dword(sub, 4)?)?)?;
            }
            14 if platform == 0 && encoding == 5 => continue,
            _ => return None,
        }
        for (id, unicode) in mapping.bmp_scalar_iter() {
            if budget.is_stopped() {
                return None;
            }
            let actual = if word(sub, 0)? == 4 {
                glyph4(sub, unicode)?
            } else {
                glyph12(sub, u32::from(unicode))?
            };
            if actual != u32::from(id) {
                return None;
            }
        }
    }
    (!budget.is_stopped()).then_some(())
}

/// 全font宣言の検証後、当該fontで実際に使うUnicodeの輪郭を借用lookupする。
pub(crate) fn covers(
    budget: &DecodeBudget,
    bytes: &[u8],
    name: &str,
    texts: &[ParsedTextElement],
) -> bool {
    checked(budget, bytes, name, texts) == Some(true)
}

/// lookup表と元locaを一度取得し、文字列やglyph配列を複製しない。
fn checked(
    budget: &DecodeBudget,
    bytes: &[u8],
    name: &str,
    texts: &[ParsedTextElement],
) -> Option<bool> {
    let cmap = table(bytes, b"cmap")?;
    let mut bmp = None;
    let mut supplementary = None;
    for record in 0..usize::from(word(cmap, 2)?) {
        let at = 4 + record * 8;
        let platform = word(cmap, at)?;
        let encoding = word(cmap, at + 2)?;
        let sub = cmap.get(dword(cmap, at + 4)?..)?;
        if platform == 3 && encoding == 1 && word(sub, 0)? == 4 {
            let data = sub.get(..usize::from(word(sub, 2)?))?;
            if bmp.is_some_and(|previous| previous != data) {
                return None;
            }
            bmp = Some(data);
        }
        if (platform == 0 || platform == 3 && encoding == 10) && word(sub, 0)? == 12 {
            let data = sub.get(..dword(sub, 4)?)?;
            validate_groups(data)?;
            if supplementary.is_some_and(|previous| previous != data) {
                return None;
            }
            supplementary = Some(data);
        }
    }
    let bmp = bmp?;
    let count = word(table(bytes, b"maxp")?, 4)?;
    let loca = table(bytes, b"loca")?;
    let glyf = table(bytes, b"glyf")?;
    let long = match word(table(bytes, b"head")?, 50)? {
        0 => false,
        1 => true,
        _ => return None,
    };
    for element in texts
        .iter()
        .filter(|text| text.font_name.as_deref() == Some(name))
    {
        for scalar in element.text.chars() {
            if budget.is_stopped() {
                return None;
            }
            // 制御・分離用空白は既存のWord文字処理に任せ、可視文字を未使用と扱わない。
            if scalar.is_whitespace() || scalar.is_control() {
                continue;
            }
            let code = u32::from(scalar);
            let glyph = if code <= 0xffff {
                glyph4(bmp, code as u16)?
            } else {
                glyph12(supplementary?, code)?
            };
            if glyph == 0 || glyph >= u32::from(count) {
                return Some(false);
            }
            let offset = |id: u32| -> Option<usize> {
                if long {
                    dword(loca, usize::try_from(id).ok()?.checked_mul(4)?)
                } else {
                    Some(usize::from(word(loca, usize::try_from(id).ok()?.checked_mul(2)?)?) * 2)
                }
            };
            let start = offset(glyph)?;
            let end = offset(glyph + 1)?;
            if start >= end || end > glyf.len() {
                return Some(false);
            }
        }
    }
    Some(true)
}

/// 完成format4の昇順segmentを二分探索し、Wordへ使う元glyph IDを読む。
fn glyph4(sub: &[u8], code: u16) -> Option<u32> {
    let count = usize::from(word(sub, 6)?);
    if count == 0 || count % 2 != 0 {
        return None;
    }
    let count = count / 2;
    sub.get(..16 + count * 8)?;
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if word(sub, 14 + middle * 2)? < code {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    if low == count {
        return None;
    }
    let first = word(sub, 16 + count * 2 + low * 2)?;
    if code < first {
        return None;
    }
    let delta = word(sub, 16 + count * 4 + low * 2)?;
    let at = 16 + count * 6 + low * 2;
    let range = usize::from(word(sub, at)?);
    let glyph = if range == 0 {
        code.wrapping_add(delta)
    } else {
        let value = word(
            sub,
            at.checked_add(range)?
                .checked_add(usize::from(code - first) * 2)?,
        )?;
        if value == 0 {
            0
        } else {
            value.wrapping_add(delta)
        }
    };
    Some(u32::from(glyph))
}

/// 非BMPを元から持つfontを保持できるよう、format12の全範囲を境界・昇順検査する。
fn validate_groups(sub: &[u8]) -> Option<()> {
    let count = dword(sub, 12)?;
    sub.get(..16usize.checked_add(count.checked_mul(12)?)?)?;
    let mut previous = None;
    for index in 0..count {
        let at = 16 + index * 12;
        let start = dword(sub, at)?;
        let end = dword(sub, at + 4)?;
        if start > end || end > 0x10ffff || previous.is_some_and(|previous| previous >= start) {
            return None;
        }
        dword(sub, at + 8)?.checked_add(end - start)?;
        previous = Some(end);
    }
    Some(())
}

/// format12でもUnicode値からgidを二分探索し、非BMP文字を未確認で除外しない。
fn glyph12(sub: &[u8], code: u32) -> Option<u32> {
    let count = dword(sub, 12)?;
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if dword(sub, 16 + middle * 12 + 4)? < code as usize {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    if low == count {
        return None;
    }
    let at = 16 + low * 12;
    let start = u32::try_from(dword(sub, at)?).ok()?;
    if code < start {
        return None;
    }
    u32::try_from(dword(sub, at + 8)?)
        .ok()?
        .checked_add(code - start)
}
