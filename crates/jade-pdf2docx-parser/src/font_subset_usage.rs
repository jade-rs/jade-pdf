//! 原本の単一WinAnsi resourceに必要なASCII字形だけを、既存Unicode cmapで照合する。
use crate::{decode::DecodeBudget, metadata, syntax, text::ToUnicodeCMap};

/// 実際に復号した同名fontの全印字ASCIIにも、元のUnicode cmapの輪郭があるか確認する。
pub(crate) fn text_is_complete(
    budget: &DecodeBudget,
    bytes: &[u8],
    name: &str,
    texts: &[crate::ParsedTextElement],
) -> bool {
    let mut required = [false; 128];
    let mut count = 0;
    for text in texts
        .iter()
        .filter(|text| text.font_name.as_deref() == Some(name))
    {
        if budget.is_stopped() {
            return false;
        }
        for (index, byte) in text.text.bytes().enumerate() {
            if index % 256 == 0 && budget.is_stopped() {
                return false;
            }
            if byte.is_ascii_control() {
                continue;
            }
            if !(32..=126).contains(&byte) {
                return false;
            }
            let slot = &mut required[usize::from(byte)];
            if !*slot {
                *slot = true;
                count += 1;
            }
        }
    }
    count > 0
        && !budget.is_stopped()
        && super::complete_codes(bytes, Some(&required), Some(count)) == Some(true)
}

/// A DOCX renderer can select an embedded subset when another run's
/// original font is unavailable. A stale cmap entry for any character
/// in those runs would then paint a blank.
pub(crate) fn keeps_fallback(
    budget: &DecodeBudget,
    bytes: &[u8],
    name: &str,
    texts: &[crate::ParsedTextElement],
) -> bool {
    let mut used = [0u64; 1024];
    for text in texts
        .iter()
        .filter(|text| text.font_name.as_deref() != Some(name))
    {
        if budget.is_stopped() {
            return false;
        }
        for (index, character) in text.text.chars().enumerate() {
            if index % 256 == 0 && budget.is_stopped() {
                return false;
            }
            if let Ok(code) = u16::try_from(u32::from(character)) {
                let code = usize::from(code);
                used[code / 64] |= 1u64 << (code % 64);
            }
        }
    }
    !budget.is_stopped()
        && super::count_covered_codes(bytes, |code| {
            let code = usize::from(code);
            used[code / 64] & (1u64 << (code % 64)) != 0
        })
        .is_some()
}

/// 明示ToUnicodeとWinAnsiのASCIIが一致し、必要な全輪郭が残る原本subsetだけを再利用する。
pub(crate) fn source_is_complete(
    budget: &DecodeBudget,
    source: &[u8],
    descriptor: u32,
    bytes: &[u8],
    mapping: &ToUnicodeCMap,
) -> bool {
    verified(budget, source, descriptor, bytes, mapping).is_some()
}

/// 推測・字形置換・program変更をせず、未使用の宣言だけを全font検査から除く。
fn verified(
    budget: &DecodeBudget,
    source: &[u8],
    descriptor: u32,
    bytes: &[u8],
    mapping: &ToUnicodeCMap,
) -> Option<()> {
    if budget.is_stopped()
        || bytes.get(..4)? != [0, 1, 0, 0]
        || !mapping.declares_identity_ascii()
        || mapping.bmp_scalar_iter().count() == 0
        || !mapping
            .bmp_scalar_iter()
            .all(|(code, unicode)| (32..=126).contains(&code) && code == unicode)
    {
        return None;
    }
    let mut descriptor_body = None;
    let mut font = None;
    for object in metadata::objects(source, None) {
        if budget.is_stopped() {
            return None;
        }
        if object.number == descriptor {
            if descriptor_body.is_some()
                || object.generation != 0
                || !unique(object.body, &[b"Type", b"FontName", b"Flags", b"FontFile2"])
                || !metadata::has_type(object.body, b"FontDescriptor")
            {
                return None;
            }
            let flags = metadata::value(object.body, b"Flags").and_then(syntax::integer)?;
            let (file, generation) = metadata::value(object.body, b"FontFile2")
                .and_then(metadata::reference_with_generation)?;
            if flags & 36 != 32 || file == 0 || generation != 0 {
                return None;
            }
            descriptor_body = Some(object.body);
        }
        let reference = metadata::value(object.body, b"FontDescriptor")
            .and_then(metadata::reference_with_generation);
        if reference.is_some_and(|(number, _)| number == descriptor) {
            if font.is_some()
                || object.generation != 0
                || reference != Some((descriptor, 0))
                || !unique(
                    object.body,
                    &[
                        b"Type",
                        b"Subtype",
                        b"BaseFont",
                        b"FontDescriptor",
                        b"Encoding",
                        b"ToUnicode",
                        b"FirstChar",
                        b"LastChar",
                    ],
                )
                || !metadata::has_type(object.body, b"Font")
                || !metadata::is_name(metadata::value(object.body, b"Subtype")?, b"TrueType")
                || !metadata::is_name(
                    metadata::value(object.body, b"Encoding")?,
                    b"WinAnsiEncoding",
                )
            {
                return None;
            }
            let (cmap, generation) = metadata::value(object.body, b"ToUnicode")
                .and_then(metadata::reference_with_generation)?;
            let first = metadata::value(object.body, b"FirstChar").and_then(syntax::integer)?;
            let last = metadata::value(object.body, b"LastChar").and_then(syntax::integer)?;
            if cmap == 0
                || generation != 0
                || first > last
                || last > 255
                || !mapping
                    .bmp_scalar_iter()
                    .all(|(code, _)| (first..=last).contains(&usize::from(code)))
            {
                return None;
            }
            font = Some(object.body);
        }
    }
    let font = font?;
    let descriptor_body = descriptor_body?;
    if metadata::value(font, b"BaseFont")? != metadata::value(descriptor_body, b"FontName")? {
        return None;
    }
    // 原本にない合字・代替・可変字形をWord側で選ぶ可能性があるfontは、この補助経路へ入れない。
    let count = usize::from(super::word(bytes, 4)?);
    if !(1..=128).contains(&count) {
        return None;
    }
    for index in 0..count {
        let tag = bytes.get(12 + 16 * index..16 + 16 * index)?;
        if [
            b"GSUB", b"GPOS", b"GDEF", b"kern", b"kerx", b"morx", b"mort", b"feat", b"fvar",
            b"gvar", b"HVAR", b"MVAR", b"VVAR", b"avar", b"cvar", b"DSIG", b"CFF ", b"CFF2",
            b"COLR", b"CPAL", b"CBDT", b"CBLC", b"EBDT", b"EBLC", b"sbix", b"SVG ",
        ]
        .iter()
        .any(|unsupported| tag == *unsupported)
        {
            return None;
        }
    }
    (super::complete(bytes, Some(mapping))? && !budget.is_stopped()).then_some(())
}

/// 完全な辞書で重要属性を一意にし、重複した宣言へ初出を勝手に選ばない。
fn unique(dictionary: &[u8], keys: &[&[u8]]) -> bool {
    metadata::dictionary_entries_complete(dictionary)
        && keys.iter().all(|key| {
            metadata::entries(dictionary).is_some_and(|entries| {
                entries
                    .filter(|(name, _)| syntax::name_is(name, key))
                    .count()
                    <= 1
            })
        })
}
