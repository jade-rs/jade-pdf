//! 単一の確認済みem帯を持つfooterだけ、本文と同じ原本行高をWordへ明示する。
use super::*;

/// 既知baselineと同じfont・字高の実測矩形を持つ単純な一行だけを採用する。
pub(super) fn spacing(line: &StructuredTextLine) -> Option<LineSpacing> {
    if line.runs.is_empty() || line.runs.len() > 64 {
        return None;
    }
    let first = line.runs.first()?;
    let bounds = first.style.source_bounds?;
    let font = first.style.font_name.as_ref()?;
    let height = first.style.font_size;
    if !(1. ..=128.).contains(&height)
        || !line.top_y.is_finite()
        || (line.top_y - bounds.y1).abs() > 0.001
        || line.runs.iter().any(|run| {
            let Some(b) = run.style.source_bounds else {
                return true;
            };
            run.text.is_empty()
                || run.style.font_name.as_ref() != Some(font)
                || run.style.font_size != height
                || run.style.baseline_offset.is_some()
                || run.style.ruby.is_some()
                || run.style.fill_stroke_width.is_some()
                || ![b.x0, b.y0, b.x1, b.y1].into_iter().all(f32::is_finite)
                || b.x0 >= b.x1
                || b.y0 >= b.y1
                || (b.y0 - bounds.y0).abs() > 0.001
                || (b.y1 - b.y0 - height).abs() > 0.001
        })
    {
        return None;
    }
    native_line_pitch::spacing(height, 0, 0)
}
