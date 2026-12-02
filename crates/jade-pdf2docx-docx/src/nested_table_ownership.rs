//! 子表の認定と配置に、親表の原本に対応する列境界・行境界を使う。
use super::*;

/// 行ごとに子表と元の列番号を持ち、セル結合でも子表の出力順を保つ。
#[derive(Default)]
pub(super) struct Ownership<'a> {
    /// 元の子表順を維持した、行ごとの列番号と子表。
    rows: BTreeMap<usize, Vec<(usize, &'a PositionedTable)>>,
}

impl<'a> Ownership<'a> {
    /// 各子表の中心を一度だけ割り当て、境界付近で二つのセルに出力しない。
    pub(super) fn new(parent: &'a PositionedTable) -> Self {
        let mut result = Self::default();
        if parent.nested_tables.is_empty() {
            return result;
        }
        let (Some(xs), Some(ys)) = (columns(parent), rows(parent)) else {
            return result;
        };
        for child in &parent.nested_tables {
            let bounds = normalized_bounds(child.bounds);
            let x = (f64::from(bounds.x0) + f64::from(bounds.x1)) / 2.0;
            let y = -(f64::from(bounds.y0) + f64::from(bounds.y1)) / 2.0;
            if let (Some(column), Some(row)) = (band_at(&xs, x), band_at(&ys, y)) {
                result.rows.entry(row).or_default().push((column, child));
            }
        }
        result
    }

    /// 指定セルの列範囲に属する子表を、検出時と同じ順序で返す。
    pub(super) fn for_cell(
        &self,
        row: usize,
        column: usize,
        span: usize,
    ) -> Vec<&'a PositionedTable> {
        let end = column.saturating_add(span.max(1));
        self.rows
            .get(&row)
            .into_iter()
            .flatten()
            .filter(|(index, _)| *index >= column && *index < end)
            .map(|(_, table)| *table)
            .collect()
    }
}

/// 子表の認定と出力で、同じ実際の列境界を参照する。
pub(super) fn fits_column(parent: &PositionedTable, child: ParsedBounds) -> bool {
    let Some(edges) = columns(parent) else {
        return false;
    };
    let child = normalized_bounds(child);
    let left = f64::from(child.x0);
    let right = f64::from(child.x1);
    let Some(column) = band_at(&edges, (left + right) / 2.0) else {
        return false;
    };
    left >= edges[column] - 3.0 && right <= edges[column + 1] + 3.0
}

/// 原本罫線または原本由来の列幅を、左から右への絶対座標にする。
fn columns(parent: &PositionedTable) -> Option<Vec<f64>> {
    let count = parent.table.col_count()?;
    if let Some(grid) = parent
        .source_rule_grid
        .as_ref()
        .filter(|g| g.xs.len() == count + 1)
    {
        return Some(grid.xs.iter().copied().map(f64::from).collect());
    }
    let bounds = normalized_bounds(parent.bounds);
    measured_edges(
        f64::from(bounds.x0),
        f64::from(bounds.x1),
        count,
        parent.column_widths_twips.iter().map(|&width| width as f64),
    )
}

/// 原本罫線または原本由来の行高を、上から下へ増える負のY座標にする。
fn rows(parent: &PositionedTable) -> Option<Vec<f64>> {
    let count = parent.table.row_count();
    if let Some(grid) = parent
        .source_rule_grid
        .as_ref()
        .filter(|g| g.ys.len() == count + 1)
    {
        return Some(grid.ys.iter().rev().map(|&y| -f64::from(y)).collect());
    }
    let bounds = normalized_bounds(parent.bounds);
    measured_edges(
        -f64::from(bounds.y1),
        -f64::from(bounds.y0),
        count,
        parent.row_heights_twips.iter().copied().map(f64::from),
    )
}

/// 妥当な原本寸法の比を外枠に合わせ、寸法未確定時は従来の等分を使う。
fn measured_edges(
    start: f64,
    end: f64,
    count: usize,
    weights: impl ExactSizeIterator<Item = f64> + Clone,
) -> Option<Vec<f64>> {
    let extent = end - start;
    if count == 0 || !extent.is_finite() || extent <= 0.0 {
        return None;
    }
    let sum = weights.clone().sum::<f64>();
    if weights.len() == count
        && sum.is_finite()
        && weights
            .clone()
            .all(|weight| weight.is_finite() && weight > 0.0)
    {
        let mut consumed = 0.0;
        return Some(
            std::iter::once(start)
                .chain(weights.map(|weight| {
                    consumed += weight;
                    start + extent * (consumed / sum)
                }))
                .collect(),
        );
    }
    Some(
        (0..=count)
            .map(|index| start + extent * index as f64 / count as f64)
            .collect(),
    )
}

/// 半開区間で一つのセルを選び、外枠だけ親子認定の中心許容差を認める。
fn band_at(edges: &[f64], coordinate: f64) -> Option<usize> {
    let first = *edges.first()?;
    let last = *edges.last()?;
    if edges.len() < 2
        || !coordinate.is_finite()
        || coordinate < first - 2.0
        || coordinate > last + 2.0
    {
        return None;
    }
    Some(
        edges
            .partition_point(|&edge| edge <= coordinate)
            .saturating_sub(1)
            .min(edges.len() - 2),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 実寸で決まった内側境界と外枠を、それぞれ一つの帯だけへ割り当てる。
    #[test]
    fn unequal_cell_edges_have_unique_owners() {
        let edges = measured_edges(0.0, 200.0, 2, [40.0, 160.0].into_iter()).unwrap();
        assert_eq!(edges, [0.0, 40.0, 200.0]);
        assert_eq!(band_at(&edges, 39.9), Some(0));
        assert_eq!(band_at(&edges, 40.0), Some(1));
        assert_eq!(band_at(&edges, 200.0), Some(1));
        assert_eq!(band_at(&edges, 202.1), None);
    }
}
