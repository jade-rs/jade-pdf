//! 二つの実測TJ断片を、実在する列と複数の原本数値行で照合する。
use super::*;

/// 隣接列の中に全字面が収まり、同じ二列に独立した二行以上の裏付けがある場合だけ認める。
pub(super) fn verified(
    parsed: &ParsedDocument,
    pair: &[ParsedTextElement; 2],
    xs: &[i32],
    ys: &[i32],
) -> bool {
    let [first, second] = pair;
    let Some(left) = column(first, xs) else {
        return false;
    };
    let Some(right) = column(second, xs) else {
        return false;
    };
    let Some(baseline) = first.baseline_y else {
        return false;
    };
    let Some(row) = row_index_for_y(baseline, ys) else {
        return false;
    };
    if right != left + 1
        || second.page != first.page
        || second.baseline_y != Some(baseline)
        || first.bounds.x1 >= xs[right] as f32
        || second.bounds.x0 <= xs[right] as f32
        || first.font_size != second.font_size
    {
        return false;
    }
    let mut baselines = [Vec::new(), Vec::new()];
    for text in &parsed.text_elements {
        if text.page != first.page
            || !decimal(&text.text)
            || (text.font_size - first.font_size).abs() > 0.05
        {
            continue;
        }
        let Some(y) = text.baseline_y.filter(|y| y.is_finite()) else {
            continue;
        };
        if (y - baseline).abs() <= 0.05 || row_index_for_y(y, ys) != Some(row) {
            continue;
        }
        for (i, source) in pair.iter().enumerate() {
            if column(text, xs) == Some(left + i)
                && (text.bounds.x1 - source.bounds.x1).abs() <= 0.5
            {
                baselines[i].push(y);
            }
        }
    }
    for values in &mut baselines {
        values.sort_unstable_by(f32::total_cmp);
        // 同じ帯の重ね刷りや複数の数値を独立した裏付け行と数えない。
        if values.windows(2).any(|v| v[1] - v[0] <= 0.1) {
            return false;
        }
    }
    let mut matches = 0;
    let (mut i, mut j) = (0, 0);
    while i < baselines[0].len() && j < baselines[1].len() {
        let delta = baselines[0][i] - baselines[1][j];
        if delta.abs() <= 0.05 {
            matches += 1;
            if matches >= 2 {
                return true;
            }
            i += 1;
            j += 1;
        } else if delta < 0. {
            i += 1;
        } else {
            j += 1;
        }
    }
    false
}

/// 一つの文字矩形全体が収まる原本列を、中心だけの近似でなく確認する。
pub(super) fn column(text: &ParsedTextElement, xs: &[i32]) -> Option<usize> {
    let b = text.bounds;
    if ![b.x0, b.x1, b.y0, b.y1, text.font_size]
        .into_iter()
        .all(f32::is_finite)
        || b.x0 >= b.x1
        || b.y0 >= b.y1
        || text.font_size <= 0.
    {
        return None;
    }
    let col = column_index_for_x((b.x0 + b.x1) * 0.5, xs)?;
    (b.x0 >= xs[col] as f32 && b.x1 <= xs[col + 1] as f32).then_some(col)
}

/// 原本の短い十進数だけを裏付けにし、空白を含む文字列や不正区切りを使わない。
pub(super) fn decimal(value: &str) -> bool {
    if value.is_empty() || value.len() > 32 || value.trim() != value {
        return false;
    }
    let value = value.strip_prefix(['+', '-', '−']).unwrap_or(value);
    let integer = if let Some((integer, fraction)) = value.split_once('.') {
        if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        integer
    } else {
        value
    };
    let mut groups = integer.split(',');
    let first = groups.next().unwrap_or("");
    !first.is_empty()
        && first.bytes().all(|b| b.is_ascii_digit())
        && (!integer.contains(',') || first.len() <= 3)
        && groups.all(|g| g.len() == 3 && g.bytes().all(|b| b.is_ascii_digit()))
}
