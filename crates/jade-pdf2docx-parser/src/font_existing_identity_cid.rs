//! 完成cmap付きの元programを修復せず、CID・Unicode・輪郭・advanceを照合する。
use crate::{
    cid_widths::Metrics, decode::DecodeBudget, object_index::Objects,
    resource_resolver::ResourceResolver, text::ToUnicodeCMap,
};

/// 直接descriptorの所有関係を確認した呼出し元へ、既存glyph対応の一致だけを返す。
pub(crate) fn verified(
    budget: &DecodeBudget,
    objects: &Objects<'_>,
    parent: &[u8],
    bytes: &[u8],
    mapping: &ToUnicodeCMap,
) -> bool {
    check(budget, objects, parent, bytes, mapping).is_some()
}

/// 全対応で元gidと字幅を検査し、既存の整数丸め以外の幅補正を加えない。
fn check(
    budget: &DecodeBudget,
    objects: &Objects<'_>,
    parent: &[u8],
    bytes: &[u8],
    mapping: &ToUnicodeCMap,
) -> Option<()> {
    if budget.is_stopped()
        || !mapping.is_complete_word_bmp_mapping()
        || !crate::font_validation::complete_unicode_cmap_matches_cids(budget, bytes, mapping)
    {
        return None;
    }
    let font = super::sfnt::Font::read_existing(bytes)?;
    let mut resolver = ResourceResolver::new(objects, budget);
    let widths = Metrics::read_with_source(&mut resolver, parent, budget, &[])?;
    let mut work = 0;
    for (id, unicode) in mapping.bmp_scalar_iter() {
        if budget.is_stopped() || id == 0 || !font.glyph(id, unicode, &mut work) {
            return None;
        }
        let code = id.to_be_bytes();
        let mut remaining = code.as_slice();
        let (_, width, _) = widths.next_glyph(&mut remaining, 1000.)?;
        let width = f64::from(width);
        let expected = font.advance(id)?;
        if width != expected && (width.fract() != 0. || width != expected.round()) {
            return None;
        }
    }
    (!budget.is_stopped()).then_some(())
}
