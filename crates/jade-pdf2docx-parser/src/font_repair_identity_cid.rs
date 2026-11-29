//! 明示CID/gid対応と原本字幅を検証し、欠落したUnicode cmapだけを追加する。
use super::*;
use crate::{
    cid_widths::Metrics, object_index::Objects, resource_resolver::ResourceResolver,
    text::ToUnicodeCMap,
};

#[path = "font_repair_identity_sfnt.rs"]
mod sfnt;
#[path = "font_repair_shared_cid.rs"]
mod shared;
pub(crate) use shared::repair as repair_shared;

#[path = "font_existing_identity_cid.rs"]
mod existing;
pub(crate) use existing::verified as existing_program_is_verified;

/// 原本の全対応を検証した後、同じglyph IDを使うUnicode cmapとchecksumを生成する。
pub(crate) fn repair(
    budget: &DecodeBudget,
    objects: &Objects<'_>,
    descriptor: u32,
    bytes: &[u8],
    mapping: &ToUnicodeCMap,
) -> Option<Vec<u8>> {
    if budget.is_stopped() || !mapping.is_complete_word_bmp_mapping() {
        return None;
    }
    let context = crate::identity_cid_font::for_descriptor(budget, objects, descriptor)?;
    let font = sfnt::Font::read(bytes)?;
    let mut resolver = ResourceResolver::new(objects, budget);
    let widths = Metrics::read_with_source(&mut resolver, context.parent, budget, &[])?;
    let mut glyphs = budget.font_vector::<Glyph>(mapping.bmp_scalar_iter().count())?;
    let mut work = 0usize;
    for (id, unicode) in mapping.bmp_scalar_iter() {
        if budget.is_stopped() || id == 0 || !font.glyph(id, unicode, &mut work) {
            return None;
        }
        let code = id.to_be_bytes();
        let mut code = code.as_slice();
        let (_, width, _) = widths.next_glyph(&mut code, 1000.)?;
        let expected = font.advance(id)?;
        // PDFの整数幅はTrueTypeの1000/em換算を丸めた値でもよい。実数幅は原値と照合する。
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
    let output = rebuild_sfnt_with_table(budget, bytes, *b"cmap", &cmap)?;
    crate::font_validation::subset_unicode_cmap_is_complete(&output).then_some(output)
}
