//! 本文まで通る一本の縦線で確認した表だけ、原本の小注記を数値の行へ戻す。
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

/// 同じ原本列に一意な通常数値がある小注記だけを復元し、曖昧な帯は従来出力へ戻す。
pub(super) fn recover<'a>(rows: &mut Vec<Vec<&'a ParsedTextElement>>, xs: &[i32]) -> Option<()> {
    if rows.is_empty() || rows.len() > 512 || rows.iter().any(Vec::is_empty) {
        return None;
    }
    let size = numeric_size(rows)?;
    for row in rows.iter() {
        if !row.iter().any(|e| e.font_size >= size * 0.95) && row.iter().any(|e| !marker(&e.text)) {
            return None;
        }
    }
    // 既存の添字復元と同じ初期座標順にし、確定した原本baseline順は復元後に戻す。
    rows.sort_by(|a, b| native_baseline::line_y(b[0]).total_cmp(&native_baseline::line_y(a[0])));
    inline_script_rows::recover(rows, None);
    rows.retain(|row| !row.is_empty());
    for row in rows.iter() {
        let main = row
            .iter()
            .max_by(|a, b| a.font_size.total_cmp(&b.font_size))?;
        if main.font_size < size * 0.95 {
            return None;
        }
        let baseline = main.baseline_y?;
        for note in row
            .iter()
            .filter(|e| e.baseline_y.is_some_and(|y| (y - baseline).abs() > 0.05))
        {
            if !marker(&note.text) || !(0.5..=0.85).contains(&(note.font_size / size)) {
                return None;
            }
            let col = source_numeric_table_pairs::column(note, xs)?;
            let candidates = row
                .iter()
                .filter(|e| {
                    source_numeric_table_pairs::decimal(&e.text)
                        && e.font_size >= size * 0.95
                        && e.baseline_y.is_some_and(|y| (y - baseline).abs() <= 0.05)
                        && source_numeric_table_pairs::column(e, xs) == Some(col)
                        && note.bounds.x0 >= e.bounds.x1 - 0.01
                        && note.bounds.x0 - e.bounds.x1 <= size * 0.5
                })
                .take(2)
                .count();
            if candidates != 1 {
                return None;
            }
        }
    }
    rows.sort_by(|a, b| {
        let baseline = |row: &Vec<&ParsedTextElement>| {
            row.iter()
                .max_by(|a, b| a.font_size.total_cmp(&b.font_size))
                .unwrap()
                .baseline_y
                .unwrap()
        };
        baseline(b).total_cmp(&baseline(a))
    });
    Some(())
}
