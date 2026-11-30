//! 本文縦線一本の表で、実測名称の微小な基線差と小注記だけを数値行へ戻す。
use super::*;

/// 数字だけの小注記を本文の字高と誤認せず、最も多い実測数値の字高を選ぶ。
fn numeric_size(rows: &[Vec<&ParsedTextElement>]) -> Option<f32> {
    let mut sizes = BTreeMap::<u32, usize>::new();
    for element in rows
        .iter()
        .flatten()
        .filter(|e| source_numeric_table_pairs::decimal(&e.text))
    {
        *sizes.entry(element.font_size.to_bits()).or_default() += 1;
    }
    let (&bits, _) = sizes.iter().max_by_key(|(_, count)| *count)?;
    let size = f32::from_bits(bits);
    (size.is_finite() && size > 0.).then_some(size)
}

/// 原本文字の小さい参照番号や記号だけを認め、短い散文や単位行を移動させない。
fn marker(text: &str) -> bool {
    let text = text.trim();
    if matches!(text, "*" | "†" | "‡") {
        return true;
    }
    let number = text.strip_suffix(')').unwrap_or(text);
    (1..=2).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit())
}

/// 名称または名称と最初の数値列だけの部分行を、一意な独立数値行へ結ぶ。
fn recover_labels(rows: &mut Vec<Vec<&ParsedTextElement>>, xs: &[i32], size: f32) -> Option<()> {
    let anchors = single_spine_row_anchors::baselines(rows, xs, size);
    let mut moves = Vec::new();
    let mut numeric_targets = BTreeSet::new();
    for (source, row) in rows.iter().enumerate() {
        let mut labels = 0;
        let mut values = 0;
        let prefix = row.iter().all(|e| {
            if (e.font_size - size).abs() > 0.05 {
                return false;
            }
            match source_numeric_table_pairs::column(e, xs) {
                Some(0) => {
                    labels += 1;
                    true
                }
                Some(1) if source_numeric_table_pairs::decimal(&e.text) => {
                    values += 1;
                    true
                }
                _ => false,
            }
        });
        if !prefix || labels == 0 || values > 1 {
            continue;
        }
        let mut targets = anchors.iter().enumerate().filter_map(|(target, baseline)| {
            baseline
                .filter(|baseline| {
                    source != target
                        && row
                            .iter()
                            .all(|e| e.baseline_y.is_some_and(|y| (y - baseline).abs() <= 0.25))
                        && (values == 0
                            || !rows[target]
                                .iter()
                                .any(|e| source_numeric_table_pairs::column(e, xs) == Some(1)))
                })
                .map(|_| target)
        });
        if let Some(target) = targets.next() {
            if targets.next().is_some() || values != 0 && !numeric_targets.insert(target) {
                return None;
            }
            moves.push((source, target));
        }
    }
    for (source, target) in moves {
        let prefix = std::mem::take(&mut rows[source]);
        rows[target].extend(prefix);
    }
    rows.retain(|row| !row.is_empty());
    Some(())
}

/// 名称と同じ基線にある最初の数値を、注記と区別して一つだけ確認する。
fn prefix_value(
    text: &ParsedTextElement,
    row: &[&ParsedTextElement],
    xs: &[i32],
    size: f32,
) -> bool {
    source_numeric_table_pairs::column(text, xs) == Some(1)
        && (text.font_size - size).abs() <= 0.05
        && source_numeric_table_pairs::decimal(&text.text)
        && row
            .iter()
            .filter(|e| {
                source_numeric_table_pairs::column(e, xs) == Some(1)
                    && (e.font_size - size).abs() <= 0.05
                    && source_numeric_table_pairs::decimal(&e.text)
            })
            .count()
            == 1
        && row.iter().any(|e| {
            source_numeric_table_pairs::column(e, xs) == Some(0)
                && (e.font_size - size).abs() <= 0.05
                && e.baseline_y
                    .zip(text.baseline_y)
                    .is_some_and(|(y, base)| (y - base).abs() <= 0.05)
        })
}

/// 同じ原本列に一意な通常数値がある小注記だけを復元し、曖昧な帯は従来出力へ戻す。
pub(super) fn recover<'a>(
    rows: &mut Vec<Vec<&'a ParsedTextElement>>,
    xs: &[i32],
    columns: Option<&single_spine_row_notes::Columns>,
) -> Option<single_spine_row_notes::Verified<'a>> {
    if rows.is_empty() || rows.len() > 512 || rows.iter().any(Vec::is_empty) {
        return None;
    }
    let size = numeric_size(rows)?;
    recover_labels(rows, xs, size)?;
    for row in rows.iter() {
        if !row.iter().any(|e| e.font_size >= size * 0.95) && row.iter().any(|e| !marker(&e.text)) {
            return None;
        }
    }
    // 既存の添字復元と同じ初期座標順にし、確定した原本baseline順は復元後に戻す。
    rows.sort_by(|a, b| native_baseline::line_y(b[0]).total_cmp(&native_baseline::line_y(a[0])));
    inline_script_rows::recover(rows, None);
    rows.retain(|row| !row.is_empty());
    let anchors = single_spine_row_anchors::baselines(rows, xs, size);
    let mut baselines = Vec::with_capacity(rows.len());
    let mut notes = single_spine_row_notes::Verified::default();
    for (row, anchor) in rows.iter().zip(anchors) {
        let main = row
            .iter()
            .max_by(|a, b| a.font_size.total_cmp(&b.font_size))?;
        if main.font_size < size * 0.95 {
            return None;
        }
        let baseline = anchor.or(main.baseline_y)?;
        baselines.push(baseline);
        for note in row
            .iter()
            .filter(|e| e.baseline_y.is_some_and(|y| (y - baseline).abs() > 0.05))
        {
            let col = match columns {
                Some(columns) => columns.column(note),
                None => source_numeric_table_pairs::column(note, xs),
            }?;
            let left_prefix = prefix_value(note, row, xs, size);
            if (col == 0 || left_prefix)
                && (note.font_size - size).abs() <= 0.05
                && (note.baseline_y? - baseline).abs() <= 0.25
                && anchor.is_some()
            {
                continue;
            }
            if !marker(&note.text) || !(0.5..=0.85).contains(&(note.font_size / size)) {
                return None;
            }
            // 実線間の所有が確認できる場合だけ、既存の添字復元と同じ二文字幅を使う。
            let max_gap = size * if columns.is_some() { 2. } else { 0.5 };
            let candidates = row
                .iter()
                .filter(|e| {
                    source_numeric_table_pairs::decimal(&e.text)
                        && e.font_size >= size * 0.95
                        && e.baseline_y.is_some_and(|y| {
                            (y - baseline).abs() <= 0.05
                                || (y - baseline).abs() <= 0.25 && prefix_value(e, row, xs, size)
                        })
                        && source_numeric_table_pairs::column(e, xs) == Some(col)
                        && note.bounds.x0 >= e.bounds.x1 - 0.01
                        && note.bounds.x0 - e.bounds.x1 <= max_gap
                })
                .take(2)
                .count();
            if candidates != 1 {
                return None;
            }
            notes.push(note, col);
        }
    }
    let mut ordered = std::mem::take(rows)
        .into_iter()
        .zip(baselines)
        .collect::<Vec<_>>();
    ordered.sort_by(|a, b| b.1.total_cmp(&a.1));
    *rows = ordered.into_iter().map(|(row, _)| row).collect();
    Some(notes)
}
