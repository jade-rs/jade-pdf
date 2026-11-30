//! 一本の本文縦線で確認した表だけ、同期数値列と独立した左右端から基線を確認する。
use super::*;

/// 名称列を根拠にせず、別々の二つ以上の数値列が一致する実測基線を返す。
fn dense(row: &[&ParsedTextElement], xs: &[i32], size: f32) -> Option<f32> {
    let mut numbers = Vec::new();
    for e in row.iter().filter(|e| {
        (e.font_size - size).abs() <= 0.05 && source_numeric_table_pairs::decimal(&e.text)
    }) {
        let col = source_numeric_table_pairs::column(e, xs)?;
        if col != 0 {
            numbers.push((e.baseline_y?, col));
        }
    }
    numbers.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut groups: Vec<(f32, BTreeSet<usize>)> = Vec::new();
    for (y, col) in numbers {
        if let Some((baseline, columns)) = groups.last_mut()
            && (*baseline - y).abs() <= 0.05
        {
            columns.insert(col);
        } else {
            groups.push((y, BTreeSet::from([col])));
        }
    }
    let mut anchors = groups.iter().filter(|(_, columns)| columns.len() >= 2);
    let baseline = anchors.next()?.0;
    anchors.next().is_none().then_some(baseline)
}

/// 一数値だけの行を、別々の同期数値行二つ以上の名称左端・数値右端で照合する。
fn sparse(
    row: &[&ParsedTextElement],
    rows: &[Vec<&ParsedTextElement>],
    dense: &[Option<f32>],
    xs: &[i32],
    size: f32,
) -> Option<f32> {
    if !row.iter().all(|e| {
        (e.font_size - size).abs() <= 0.05
            && matches!(source_numeric_table_pairs::column(e, xs), Some(0 | 1))
    }) {
        return None;
    }
    let mut values = row.iter().filter(|e| {
        source_numeric_table_pairs::column(e, xs) == Some(1)
            && source_numeric_table_pairs::decimal(&e.text)
    });
    let value = values.next()?;
    if values.next().is_some() {
        return None;
    }
    let baseline = value.baseline_y?;
    // 近い同期行がある先頭二列は、その行へ戻す部分行であり独立した疎な行ではない。
    if dense.iter().flatten().any(|y| (y - baseline).abs() <= 0.25) {
        return None;
    }
    let label_left = row
        .iter()
        .filter(|e| {
            source_numeric_table_pairs::column(e, xs) == Some(0)
                && e.baseline_y.is_some_and(|y| (y - baseline).abs() <= 0.05)
        })
        .map(|e| e.bounds.x0)
        .min_by(f32::total_cmp)?;
    let mut witnesses = Vec::new();
    for (other, &y) in rows.iter().zip(dense) {
        let Some(y) = y.filter(|y| (y - baseline).abs() > 0.05) else {
            continue;
        };
        let normal = |e: &&ParsedTextElement| {
            (e.font_size - size).abs() <= 0.05
                && e.baseline_y.is_some_and(|base| (base - y).abs() <= 0.05)
        };
        let left = other.iter().copied().filter(normal).any(|e| {
            source_numeric_table_pairs::column(e, xs) == Some(0)
                && (e.bounds.x0 - label_left).abs() <= 0.5
        });
        let right = other.iter().copied().filter(normal).any(|e| {
            source_numeric_table_pairs::column(e, xs) == Some(1)
                && source_numeric_table_pairs::decimal(&e.text)
                && (e.bounds.x1 - value.bounds.x1).abs() <= 0.5
        });
        if left && right {
            witnesses.push(y);
        }
    }
    witnesses.sort_by(f32::total_cmp);
    if witnesses.len() < 2 || witnesses.windows(2).any(|p| p[1] - p[0] <= 0.1) {
        return None;
    }
    Some(baseline)
}

/// 他の疎な行を証拠として再利用せず、独立した同期行だけで各行の基線を固定する。
pub(super) fn baselines(
    rows: &[Vec<&ParsedTextElement>],
    xs: &[i32],
    size: f32,
) -> Vec<Option<f32>> {
    let dense = rows
        .iter()
        .map(|row| dense(row, xs, size))
        .collect::<Vec<_>>();
    rows.iter()
        .zip(&dense)
        .map(|(row, &anchor)| anchor.or_else(|| sparse(row, rows, &dense, xs, size)))
        .collect()
}
