//! 単一の不透明な黒い細矩形だけを、元の全塗り範囲とclipで確認する。
use crate::{
    ParsedBounds, ParsedSourceDiagonal, decode::DecodeBudget, metadata_workspace::try_push,
};

/// 四辺すべてが見える縦の細矩形から、既存と同じ中心線・実幅を追加確保前に予約する。
pub(super) fn emit(
    budget: &DecodeBudget,
    output: &mut Vec<ParsedSourceDiagonal>,
    page: usize,
    bounds: ParsedBounds,
    clip: Option<&crate::form_clip::Clip>,
    page_clip: &crate::form_clip::Clip,
) -> Option<()> {
    let Some((line, width)) = super::super::thin_rect_to_line(
        bounds.x0,
        bounds.y0,
        bounds.x1 - bounds.x0,
        bounds.y1 - bounds.y0,
    ) else {
        return Some(());
    };
    let area = [bounds.x0, bounds.y0, bounds.x1, bounds.y1];
    let identity = [1., 0., 0., 1., 0., 0.];
    if line.x0 == line.x1
        && width.is_finite()
        && width > 0.
        && area.into_iter().all(f32::is_finite)
        && page_clip.contains_rect(area, identity)
        && clip.is_none_or(|clip| clip.contains_rect(area, identity))
    {
        try_push(
            budget,
            output,
            ParsedSourceDiagonal {
                page,
                start: [line.x0, line.y0],
                end: [line.x1, line.y1],
                stroke_width: width,
            },
        )?;
    }
    Some(())
}
