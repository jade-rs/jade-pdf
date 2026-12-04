//! 結合済みの実測描画を、罫線列と連続した見出しや同期数値行で確認してセルへ戻す。
use super::*;

#[path = "source_release_schedule.rs"]
pub(super) mod release_schedule;

/// 同じ原本列へ完全に収まった実測断片の集合。
struct Group {
    /// 文字から推定していない罫線列の番号。
    col: usize,
    /// 同じ列に属する元の文字。literal内部は分割しない。
    text: String,
    /// 名称の所属を別行と比較する実測左端。
    left: f32,
    /// 数値の配置を別行と比較する実測右端。
    right: f32,
}

/// 数値列の右端と、名称対では名称の左端も、別の二行が同時に裏付ける場合だけ認める。
pub(super) fn cells(
    text: &native_table_text::TableTextSource<'_>,
    spacing: &SourceCharacterSpacing,
    fragments: &[ParsedTextElement],
    xs: &[i32],
    ys: &[i32],
) -> Option<Vec<ParsedTextElement>> {
    if xs.len() == 6
        && ys.len() == 4
        && let Some(cells) = release_schedule::cells(text, spacing, fragments, xs, ys)
    {
        return Some(cells);
    }
    check(text, spacing, fragments, xs, ys)?;
    let mut result: Vec<ParsedTextElement> = Vec::new();
    let mut last_col = None;
    for part in fragments {
        let col = source_numeric_table_pairs::column(part, xs)?;
        if last_col == Some(col) {
            let previous = result.last_mut()?;
            previous.text.push_str(&part.text);
            previous.bounds = ParsedBounds {
                x0: previous.bounds.x0.min(part.bounds.x0),
                x1: previous.bounds.x1.max(part.bounds.x1),
                y0: previous.bounds.y0.min(part.bounds.y0),
                y1: previous.bounds.y1.max(part.bounds.y1),
            };
        } else {
            result.push(part.clone());
            last_col = Some(col);
        }
    }
    Some(result)
}

/// 既存出力への安全なfallbackを保ち、断片・列・照合元の件数を局所的に制限する。
fn check(
    text: &native_table_text::TableTextSource<'_>,
    spacing: &SourceCharacterSpacing,
    fragments: &[ParsedTextElement],
    xs: &[i32],
    ys: &[i32],
) -> Option<()> {
    if text.parsed.text_elements.len() > 8192 || xs.len() > 65 {
        return None;
    }
    let groups = partition(fragments, xs, ys)?;
    let first = fragments.first()?;
    let baseline = first.baseline_y?;
    let row = row_index_for_y(baseline, ys)?;
    if ruled_labels_match(&groups, row) {
        return Some(());
    }
    if !numeric_groups(&groups) {
        return None;
    }
    let mut anchors = groups
        .iter()
        .filter(|g| source_numeric_table_pairs::decimal(&g.text))
        .collect::<Vec<_>>();
    let label_pair = groups.len() == 2
        && anchors.len() == 1
        && groups[0].col == 0
        && groups[1].col == 1
        && !source_numeric_table_pairs::decimal(&groups[0].text);
    let numeric_pair =
        groups.len() == 2 && anchors.len() == 2 && groups[1].col == groups[0].col + 1;
    if !label_pair && (anchors.len() < 2 || groups.len() < 3 && !numeric_pair) {
        return None;
    }
    if label_pair {
        anchors.insert(0, &groups[0]);
    }
    let mut witnesses = vec![Vec::new(); anchors.len()];
    for owner in text.nonempty_texts(first.page) {
        let Some(y) = owner.baseline_y.filter(|y| y.is_finite()) else {
            continue;
        };
        if (owner.font_size - first.font_size).abs() > 0.05
            || (y - baseline).abs() <= 0.05
            || row_index_for_y(y, ys) != Some(row)
        {
            continue;
        }
        let candidate = if let Some(parts) = spacing
            .measured_text_fragments(owner)
            .and_then(|p| partition(p, xs, ys))
            .filter(|groups| numeric_groups(groups))
        {
            parts
        } else {
            let Some(ordinary) = source_numeric_table_pairs::column(owner, xs) else {
                continue;
            };
            if owner.text.trim().is_empty()
                || ordinary != 0 && !source_numeric_table_pairs::decimal(&owner.text)
            {
                continue;
            }
            vec![Group {
                col: ordinary,
                text: owner.text.clone(),
                left: owner.bounds.x0,
                right: owner.bounds.x1,
            }]
        };
        for group in &candidate {
            if let Some(index) = anchors.iter().position(|g| {
                g.col == group.col
                    && if source_numeric_table_pairs::decimal(&g.text) {
                        source_numeric_table_pairs::decimal(&group.text)
                            && (g.right - group.right).abs() <= 0.5
                    } else {
                        !source_numeric_table_pairs::decimal(&group.text)
                            && (g.left - group.left).abs() <= 0.5
                    }
            }) {
                witnesses[index].push(y);
            }
        }
    }
    for values in &mut witnesses {
        values.sort_unstable_by(f32::total_cmp);
        // 同じ基線の二重描画や複数候補を独立した裏付けとして数えない。
        if values.len() < 2 || values.windows(2).any(|v| v[1] - v[0] <= 0.1) {
            return None;
        }
    }
    let count = witnesses[0]
        .iter()
        .filter(|&&y| {
            witnesses[1..].iter().all(|values| {
                let index = values.partition_point(|value| *value < y);
                values.get(index).is_some_and(|v| (*v - y).abs() <= 0.05)
                    || index
                        .checked_sub(1)
                        .and_then(|i| values.get(i))
                        .is_some_and(|v| (*v - y).abs() <= 0.05)
            })
        })
        .take(2)
        .count();
    (count == 2).then_some(())
}

/// 隣接する罫線列の先頭見出しまたは括弧付き数値を、実測断片の役割から照合する。
fn ruled_labels_match(groups: &[Group], row: usize) -> bool {
    let [first, _, _, _, ..] = groups else {
        return false;
    };
    if groups.windows(2).any(|pair| pair[1].col != pair[0].col + 1) {
        return false;
    }
    if row == 0
        && let Some(start) = month(&first.text)
    {
        return groups
            .iter()
            .enumerate()
            .all(|(index, group)| month(&group.text) == Some((start - 1 + index) % 12 + 1));
    }
    groups.iter().all(|group| {
        group
            .text
            .strip_prefix('(')
            .and_then(|value| value.strip_suffix(')'))
            .is_some_and(|value| source_numeric_table_pairs::decimal(value.trim()))
    })
}

/// PDF内の半角・全角数字を読み、月の範囲と接尾辞を照合する。
fn month(label: &str) -> Option<usize> {
    let digits = label.trim().strip_suffix('月')?;
    if !(1..=2).contains(&digits.chars().count()) {
        return None;
    }
    let month = digits.chars().try_fold(0, |value, digit| {
        let digit = match digit {
            '0'..='9' => digit as usize - '0' as usize,
            '０'..='９' => digit as usize - '０' as usize,
            _ => return None,
        };
        Some(value * 10 + digit)
    })?;
    (1..=12).contains(&month).then_some(month)
}

/// 数値の照合では先頭列にだけ名称を許す。
fn numeric_groups(groups: &[Group]) -> bool {
    groups
        .iter()
        .all(|group| group.col == 0 || source_numeric_table_pairs::decimal(&group.text))
}

/// 実測矩形全体が同じ罫線行と列へ収まる場合だけ、隣接する元断片を列内で連結する。
fn partition(parts: &[ParsedTextElement], xs: &[i32], ys: &[i32]) -> Option<Vec<Group>> {
    if !(2..=64).contains(&parts.len()) || xs.len() < 4 || xs.windows(2).any(|v| v[0] >= v[1]) {
        return None;
    }
    let first = parts.first()?;
    let baseline = first.baseline_y.filter(|y| y.is_finite())?;
    let row = row_index_for_y(baseline, ys)?;
    let mut groups: Vec<Group> = Vec::new();
    for part in parts {
        let col = source_numeric_table_pairs::column(part, xs)?;
        if part.page != first.page
            || part.font_size != first.font_size
            || part.font_name != first.font_name
            || part.baseline_y != Some(baseline)
            || row_index_for_y(part.bounds.y0, ys) != Some(row)
            || row_index_for_y(part.bounds.y1, ys) != Some(row)
            || part.text.trim().is_empty()
        {
            return None;
        }
        if let Some(last) = groups.last_mut() {
            if col < last.col {
                return None;
            }
            if col == last.col {
                if (part.bounds.x0 - last.right).abs() > 0.05 {
                    return None;
                }
                last.text.push_str(part.text.trim());
                last.right = last.right.max(part.bounds.x1);
                continue;
            }
            if last.right >= xs[col] as f32 || part.bounds.x0 <= xs[col] as f32 {
                return None;
            }
        }
        groups.push(Group {
            col,
            text: part.text.trim().to_owned(),
            left: part.bounds.x0,
            right: part.bounds.x1,
        });
    }
    Some(groups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_cross_the_year_only_in_consecutive_columns() {
        let mut headings = ["11月", "１２月", "１月", "2月"]
            .into_iter()
            .enumerate()
            .map(|(index, text)| Group {
                col: index + 2,
                text: text.into(),
                left: 0.,
                right: 0.,
            })
            .collect::<Vec<_>>();
        assert!(ruled_labels_match(&headings, 0));
        assert!(!ruled_labels_match(&headings, 1));
        headings[2].col += 1;
        assert!(!ruled_labels_match(&headings, 0));
        headings[2].col -= 1;
        headings[2].text = "０月".into();
        assert!(!ruled_labels_match(&headings, 0));
    }

    #[test]
    fn bracketed_values_require_a_numeric_value_in_each_column() {
        let mut values = ["( 2.07)", "(2.11)", "(-0.12)", "(0.07)"]
            .into_iter()
            .enumerate()
            .map(|(col, text)| Group {
                col,
                text: text.into(),
                left: 0.,
                right: 0.,
            })
            .collect::<Vec<_>>();
        assert!(ruled_labels_match(&values, 3));
        values[2].text = "(estimate)".into();
        assert!(!ruled_labels_match(&values, 3));
    }
}
