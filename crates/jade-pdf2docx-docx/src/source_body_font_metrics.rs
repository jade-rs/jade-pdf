//! 原本programを変更せず、自然な一em行boxを全指標で確認する。
use ttf_parser::{Face, Permissions, Tag};

/// 通常のTrueTypeで、hhea・typo・Winが同じ一emを表すgapなしfaceだけを返す。
pub(super) fn read(bytes: &[u8]) -> Option<Face<'_>> {
    super::source_cell_font_metrics::validated_tables(bytes)?;
    let face = Face::parse(bytes, 0).ok()?;
    let raw = face.raw_face();
    for tag in [
        b"CFF ", b"CFF2", b"GSUB", b"GPOS", b"GDEF", b"kern", b"kerx", b"morx", b"mort", b"fvar",
        b"gvar", b"HVAR", b"MVAR", b"VVAR", b"avar", b"cvar", b"VDMX", b"COLR", b"CPAL", b"CBDT",
        b"CBLC", b"sbix", b"SVG ",
    ] {
        if raw.table(Tag::from_bytes(tag)).is_some() {
            return None;
        }
    }
    raw.table(Tag::from_bytes(b"glyf"))?;
    raw.table(Tag::from_bytes(b"loca"))?;
    let h = raw.table(Tag::from_bytes(b"hhea"))?;
    let o = raw.table(Tag::from_bytes(b"OS/2"))?;
    let (ascent, descent) = (signed(h, 4)?, signed(h, 6)?);
    let version = unsigned(o, 0)?;
    if ascent <= 0
        || descent > 0
        || i32::from(ascent) - i32::from(descent) != i32::from(face.units_per_em())
        || signed(h, 8)? != 0
        || signed(o, 68)? != ascent
        || signed(o, 70)? != descent
        || signed(o, 72)? != 0
        || unsigned(o, 74)? != u16::try_from(ascent).ok()?
        || i32::from(unsigned(o, 76)?) != -i32::from(descent)
        || version > 5
        || o.len() < 78
        || (version >= 2 && o.len() < 96)
        || (version == 5 && o.len() < 100)
        || !matches!(
            face.permissions(),
            Some(Permissions::Installable | Permissions::Editable)
        )
        || face.ascender() != ascent
        || face.descender() != descent
        || face.line_gap() != 0
    {
        return None;
    }
    Some(face)
}

/// 範囲確認した二byteをunsignedのfont値として読む。
fn unsigned(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        bytes.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

/// 正負を保ってascent・descent・gapを読む。
fn signed(bytes: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_be_bytes(
        bytes.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 未使用の末尾tableが欠けても、部分fontの行metricsだけで有効にしない。
    #[test]
    fn truncated_declared_table_keeps_fallback() {
        let font = crate::source_grid_selection_tests::owned_character_font(
            "OwnedBodyMetrics",
            '日' as u16,
        );
        assert!(read(&font.bytes).is_some());
        assert!(read(&font.bytes[..font.bytes.len() - 1]).is_none());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]
        /// 任意位置で切れた所有fontは、参照範囲を越えず全文書の従来配置へ戻す。
        #[test]
        fn every_truncated_font_keeps_fallback(cut in 0usize..4096) {
            let font=crate::source_grid_selection_tests::owned_character_font("OwnedBodyTruncation",'日' as u16);
            let end=cut.min(font.bytes.len()-1);
            prop_assert!(read(&font.bytes[..end]).is_none());
        }
    }
}
