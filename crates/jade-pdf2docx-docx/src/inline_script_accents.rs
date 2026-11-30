//! 添字と同じ仮の行へ入った原寸の無幅アクセントを、確認できる数式の基底へ戻す。
use super::ParsedTextElement;

/// 同じ書体の隣接行で一意の基底が確認できる場合だけ、位置を変えずに行の所属を戻す。
pub(super) fn recover<'a>(rows: &mut [Vec<&'a ParsedTextElement>], changed: &mut [bool]) {
    let mut assignments = Vec::new();
    for (source, row) in rows.iter().enumerate() {
        for (position, mark) in row.iter().copied().enumerate() {
            if !is_zero_advance_mark(mark) || !has_small_script(row, mark.font_size) {
                continue;
            }
            let neighbours = [
                source.checked_sub(1),
                (source + 1 < rows.len()).then_some(source + 1),
            ];
            let mut owners = neighbours.into_iter().flatten().flat_map(|target| {
                rows[target]
                    .iter()
                    .filter(move |base| owns_mark(base, mark))
                    .map(move |_| target)
            });
            if let Some(target) = owners.next()
                && owners.next().is_none()
            {
                assignments.push((source, position, target));
            }
        }
    }
    for (source, position, target) in assignments.into_iter().rev() {
        let mark = rows[source].remove(position);
        rows[target].push(mark);
        changed[source] = true;
        changed[target] = true;
    }
}

/// 送り幅がなく、基線と書体が明示された単独の結合アクセントを識別する。
fn is_zero_advance_mark(mark: &ParsedTextElement) -> bool {
    if !mark.bounds.x0.is_finite()
        || mark.bounds.x0 != mark.bounds.x1
        || !mark.font_size.is_finite()
        || mark.font_size <= 0.
        || mark.font_name.is_none()
        || !mark.baseline_y.is_some_and(f32::is_finite)
    {
        return false;
    }
    let mut glyphs = mark.text.chars();
    matches!(glyphs.next(), Some('\u{0300}'..='\u{036f}')) && glyphs.next().is_none()
}

/// 同じ仮の行に小さい添字が実在する場合に絞り、独立したアクセント行を対象外にする。
fn has_small_script(row: &[&ParsedTextElement], mark_size: f32) -> bool {
    row.iter().any(|glyph| {
        (0.5..=0.85).contains(&(glyph.font_size / mark_size)) && glyph.bounds.x0 < glyph.bounds.x1
    })
}

/// 数式用Unicode文字の送り終端と原寸のアクセントの位置および書体を照合する。
fn owns_mark(base: &ParsedTextElement, mark: &ParsedTextElement) -> bool {
    let size = mark.font_size;
    let x = mark.bounds.x0;
    base.font_name == mark.font_name
        && (base.font_size - size).abs() <= size * 0.05
        && base.bounds.x0 < base.bounds.x1
        && x >= base.bounds.x0
        && (-0.05..=size * 0.5).contains(&(base.bounds.x1 - x))
        && base
            .baseline_y
            .zip(mark.baseline_y)
            .is_some_and(|(base, mark)| (0.25..=size * 0.35).contains(&(base - mark).abs()))
        && matches!(
            base.text.trim_end().chars().next_back(),
            Some('\u{1d400}'..='\u{1d7ff}')
        )
}
