//! 原本の字形と字幅を保ち、確認した行box用の別名TrueTypeを生成する。
use jade_pdf2docx_parser::ParsedEmbeddedFont;
use ttf_parser::Face;
mod names;
mod sfnt;

/// 原本のascent/descentにそろえた、文書内だけで使うfontと縦寸法。
#[derive(Debug)]
pub(super) struct Normalized {
    /// 元のfontと区別するfamily名と、glyph/hint/advanceを保ったprogram。
    pub(super) font: ParsedEmbeddedFont,
    /// 一emを分ける正の原本ascent。
    pub(super) ascent: i16,
    /// 一emを分ける非正の原本descent。
    pub(super) descent: i16,
    /// 原本の一emのfont単位数。
    pub(super) units: u16,
}

/// 実際に使う輪郭・権利・生成容量を確認できる候補だけを、元fontとは別名で返す。
pub(super) fn normalize(
    font: &ParsedEmbeddedFont,
    text: &str,
    family: &str,
    limit: usize,
) -> Option<Normalized> {
    if limit < 12
        || family.eq_ignore_ascii_case(&font.font_name)
        || family.is_empty()
        || family.len() >= 63
        || !family
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'+')
        || family.matches('+').count() > 1
        || family.starts_with('+')
        || family.ends_with('+')
        || text.is_empty()
        || !text.bytes().all(|c| (32..=126).contains(&c))
        || text.trim().is_empty()
    {
        return None;
    }
    let tables = validated_tables(&font.bytes)?;
    let table = |tag: &[u8; 4]| {
        tables
            .iter()
            .find(|(name, _)| name == tag)
            .map(|(_, bytes)| *bytes)
    };
    for tag in [
        b"CFF ", b"CFF2", b"GSUB", b"GPOS", b"GDEF", b"kern", b"kerx", b"morx", b"mort", b"feat",
        b"fvar", b"gvar", b"HVAR", b"MVAR", b"VVAR", b"avar", b"cvar", b"DSIG", b"COLR", b"CPAL",
        b"CBDT", b"CBLC", b"EBDT", b"EBLC", b"sbix", b"SVG ", b"VDMX",
    ] {
        if table(tag).is_some() {
            return None;
        }
    }
    table(b"glyf")?;
    table(b"loca")?;
    let mut hhea = table(b"hhea")?.to_vec();
    let mut os2 = table(b"OS/2")?.to_vec();
    let face = Face::parse(&font.bytes, 0).ok()?;
    if face.names().into_iter().any(|name| {
        matches!(name.name_id, 1 | 3 | 4 | 6 | 16 | 18 | 21)
            && name
                .to_string()
                .is_some_and(|name| name.eq_ignore_ascii_case(family))
    }) {
        return None;
    }
    let (ascent, descent, units) = (i16_at(&hhea, 4)?, i16_at(&hhea, 6)?, face.units_per_em());
    let version = u16_at(&os2, 0)?;
    let flags = u16_at(&os2, 62)?;
    let permission = u16_at(&os2, 8)?;
    if ascent <= 0
        || descent > 0
        || i32::from(ascent) - i32::from(descent) != i32::from(units)
        || i16_at(&os2, 68)? != ascent
        || i16_at(&os2, 70)? != descent
        || version > 5
        || os2.len() < 78
        || (version >= 2 && os2.len() < 96)
        || (version == 5 && os2.len() < 100)
        || (version < 4 && flags & 0xff80 != 0)
        || (version >= 4 && flags & 0xfc00 != 0)
        || !matches!(permission & 0x0f, 0 | 8)
        || permission & !0x010f != 0
    {
        return None;
    }
    // 入力は印字ASCIIまでと確認済み。長い反復本文でも輪郭を読む回数は最大95に保つ。
    let mut seen = [false; 128];
    for scalar in text.chars() {
        let slot = &mut seen[scalar as usize];
        if *slot {
            continue;
        }
        *slot = true;
        let glyph = face.glyph_index(scalar)?;
        if glyph.0 == 0 {
            return None;
        }
        if !scalar.is_whitespace() {
            let bounds = face.glyph_bounding_box(glyph)?;
            if bounds.y_max > ascent || bounds.y_min < descent {
                return None;
            }
        }
    }
    hhea.get_mut(8..10)?.fill(0);
    os2.get_mut(72..74)?.fill(0);
    os2.get_mut(74..76)?
        .copy_from_slice(&u16::try_from(ascent).ok()?.to_be_bytes());
    os2.get_mut(76..78)?
        .copy_from_slice(&u16::try_from(-i32::from(descent)).ok()?.to_be_bytes());
    let name = names::rename(table(b"name")?, family)?;
    let bytes = sfnt::encode(&tables, &hhea, &os2, &name, limit)?;
    Some(Normalized {
        font: ParsedEmbeddedFont {
            font_name: family.into(),
            bytes,
        },
        ascent,
        descent,
        units,
    })
}

/// 全tableの境界・重なり・tagの一意性を、行metricsの利用前に共通で確認する。
pub(super) fn validated_tables(bytes: &[u8]) -> Option<Vec<([u8; 4], &[u8])>> {
    sfnt::read(bytes)
}

/// 範囲確認後にbig-endianのunsigned16bit値を読む。
fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?,
    ))
}

/// 下降量の符号を保ち、font単位の16bit値を読む。
fn i16_at(bytes: &[u8], offset: usize) -> Option<i16> {
    Some(i16::from_be_bytes(
        bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?,
    ))
}

#[cfg(test)]
#[path = "source_cell_font_metrics_tests.rs"]
mod tests;
