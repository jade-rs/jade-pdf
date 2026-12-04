//! 別名ごとの原本幅を照合し、全aliasに同一のUnicode対gid対応を渡す。
use super::*;
use crate::ParsedEmbeddedFont;

/// 整合する別名群だけに、元tableを保つ同一の完成programを予算内で複製する。
pub(crate) fn repair<'map>(
    budget: &DecodeBudget,
    objects: &Objects<'_>,
    descriptor: u32,
    bytes: &[u8],
    mapping: impl FnMut(u32) -> Option<&'map ToUnicodeCMap>,
) -> Option<Vec<ParsedEmbeddedFont>> {
    if budget.is_stopped()
        || !matches!(
            crate::parser::sfnt_embedding_permission(bytes),
            crate::parser::SfntEmbeddingPermission::Allowed
        )
    {
        return None;
    }
    let aliases =
        crate::identity_cid_aliases::for_descriptor(budget, objects, descriptor, mapping)?;
    let font = sfnt::Font::read(bytes)?;
    let capacity = aliases.iter().try_fold(0usize, |count, alias| {
        count.checked_add(alias.mapping.bmp_scalar_iter().count())
    })?;
    if capacity > 32 * 8190 {
        return None;
    }
    let mut glyphs = budget.font_vector::<Glyph>(capacity)?;
    let mut work = 0;
    for alias in &aliases {
        let mut resolver = ResourceResolver::new(objects, budget);
        let widths = Metrics::read_with_source(&mut resolver, alias.parent, budget, &[])?;
        for (id, unicode) in alias.mapping.bmp_scalar_iter() {
            if budget.is_stopped() || id == 0 || !font.glyph(id, unicode, &mut work) {
                return None;
            }
            let expected = font.advance(id)?;
            // WordはCRを制御文字として扱う。空の幅0 glyphにもPDFの既定幅が適用され得る。
            if unicode == u16::from(b'\r') && expected == 0. && font.empty_glyph(id) {
                continue;
            }
            let code = id.to_be_bytes();
            let mut code = code.as_slice();
            let (_, width, _) = widths.next_glyph(&mut code, 1000.)?;
            let width = f64::from(width);
            if width != expected && (width.fract() != 0. || width != expected.round()) {
                return None;
            }
            glyphs.push(Glyph {
                unicode,
                id,
                order: 0,
            });
        }
    }
    glyphs.sort_unstable_by_key(|glyph| (glyph.unicode, glyph.id));
    if glyphs
        .windows(2)
        .any(|pair| pair[0].unicode == pair[1].unicode && pair[0].id != pair[1].id)
    {
        return None;
    }
    glyphs.dedup_by_key(|glyph| glyph.unicode);
    if glyphs.is_empty() || budget.is_stopped() {
        return None;
    }
    let cmap = build_unicode_bmp_cmap(budget, &glyphs)?;
    let recovered = rebuild_sfnt_with_table(budget, bytes, *b"cmap", &cmap)?;
    if !crate::font_validation::subset_unicode_cmap_is_complete(&recovered) {
        return None;
    }
    let count = aliases.len();
    let mut recovered = Some(recovered);
    let mut fonts = budget.metadata_vector(count)?;
    for (index, alias) in aliases.into_iter().enumerate() {
        let bytes = if index + 1 == count {
            recovered.take()?
        } else {
            let original = recovered.as_ref()?;
            let mut bytes = budget.font_vector(original.len())?;
            bytes.extend_from_slice(original);
            bytes
        };
        fonts.push(ParsedEmbeddedFont {
            font_name: alias.name,
            bytes,
        });
    }
    (!budget.is_stopped()).then_some(fonts)
}
