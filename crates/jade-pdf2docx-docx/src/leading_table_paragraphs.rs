//! 原本基線を確認できる先頭段落を、後続の罫線表を動かさずに配置する。
use super::*;

/// 前余白と表直前の後余白の間で基線補正を移し、表までの総高を保つ。
pub(super) fn spacings(
    blocks: &[StructuredBlock],
    after_spacing: &[Option<u32>],
) -> Option<Vec<LineSpacing>> {
    let count = blocks
        .iter()
        .take_while(|block| matches!(block, StructuredBlock::Paragraph { .. }))
        .count();
    let StructuredBlock::Table { table, .. } = blocks.get(count)? else {
        return None;
    };
    if count == 0 || table.source_rule_grid.is_none() || !table.nested_tables.is_empty() {
        return None;
    }
    let mut previous_line = None;
    let mut previous_shift = 0;
    let mut spacings = Vec::with_capacity(count);
    for (index, block) in blocks[..count].iter().enumerate() {
        let StructuredBlock::Paragraph { line, .. } = block else {
            return None;
        };
        let height = source_line_height(line)?;
        // Wordの固定行では基線が行高の4/5の位置にある。原本はemの下端が基線。
        let shift = (height + 2) / 5;
        let before = if previous_line.is_some() {
            pdf_vertical_blank_gap_twips(previous_line, line)?
        } else {
            0
        }
        .checked_add_signed(shift - previous_shift)?;
        let after = if index + 1 == count {
            after_spacing
                .get(index)
                .copied()
                .flatten()?
                .checked_sub(u32::try_from(shift).ok()?)?
        } else {
            0
        };
        spacings.push(native_line_pitch::spacing_twips(height, before, after)?);
        previous_line = Some(line);
        previous_shift = shift;
    }
    Some(spacings)
}

/// 同じ原本em・明示基線・fontを使った通常の一行だけを固定行として扱う。
fn source_line_height(line: &StructuredTextLine) -> Option<i32> {
    if line.split_from_row || line.text.chars().any(char::is_control) {
        return None;
    }
    let visible = || line.runs.iter().filter(|run| !run.text.trim().is_empty());
    let first = &visible().next()?.style;
    let size = first.font_size;
    let half_points = pdf_font_size_to_half_points(size)?;
    if first.font_name.is_none()
        || half_points as f32 != size * 2.
        || size != structured_line_max_font_size(line)
        || !visible().all(|run| {
            let style = &run.style;
            style.font_name == first.font_name
                && style.font_size == size
                && style.baseline_offset.is_none()
                && style
                    .source_bounds
                    .is_some_and(|bounds| (bounds.y1 - line.top_y).abs() < 0.001)
        })
    {
        return None;
    }
    i32::try_from(half_points.checked_mul(10)?).ok()
}
