//! 開いた罫線表の幅広単位見出し・疎な数値本文・小注記を、元のWord行へ戻す。
use super::*;

/// 同じ表候補の罫線・通常本文・確認済み列。保存するPDFや公開IRは増やさない。
pub(super) struct Source<'a, 'p, 'r> {
    /// 同じ原本の空白・font・数値断片の文脈。
    pub(super) text: &'a native_table_text::TableTextSource<'p>,
    /// 元ページの下線と罫線の所有。
    pub(super) rules: &'a body_table_rules::TableRules<'r>,
    /// 対象の連結成分内の原本罫線。
    pub(super) graphics: &'a [ParsedGraphicElement],
    /// 整数グリッドへ投影する前の罫線。各行の原本ページを照合して使う。
    pub(super) original_graphics: &'a [ParsedGraphicElement],
    /// 文字から推定していない列位置。
    pub(super) xs: &'a [i32],
    /// 元の物理行の位置。
    pub(super) ys: &'a [i32],
    /// 数値対を含め、直接所有を確認した未加工のセル断片。
    pub(super) texts: &'a [Vec<Vec<ParsedTextElement>>],
    /// 本文まで通る一本の縦線と見出し実線で、文字推定より先に列を確定した候補。
    pub(super) single_spine: bool,
}

/// 一つの物理行から復元したモデルと、同じ座標へ対応するnativeセル。
struct Split {
    /// 原本にない横罫線を持たない論理行。
    rows: Vec<Vec<DocxTableCellModel>>,
    /// 同じ原本断片から作り直した書式付きセル。
    cells: Vec<Vec<Option<native_table_text::Cell>>>,
    /// 元の行の全高と一致するtwip行高。
    heights: Vec<f32>,
}

/// 幅広見出し、または本文縦線一本の証拠がある表で、通常分割できない原本行を復元する。
pub(super) fn refine(table: PositionedTable, source: &Source<'_, '_, '_>) -> PositionedTable {
    if table
        .source_rule_grid
        .as_ref()
        .is_some_and(|grid| !grid.right_framed_body)
        || !table.nested_tables.is_empty()
        || !table.source_cell_runs.is_empty()
        || source.graphics.iter().any(|g| g.dashed)
    {
        return table;
    }
    let Some(model) = &table.docx_table else {
        return table;
    };
    let physical_rows = table
        .source_rule_grid
        .as_ref()
        .filter(|grid| grid.right_framed_body && grid.ys.len() == source.ys.len())
        .map(|grid| grid.ys.as_slice());
    if model.rows.len() != source.texts.len()
        || model.rows.len() != table.native_cells.len()
        || model.rows.len() != table.row_heights_twips.len()
    {
        return table;
    }
    let mut rows = Vec::new();
    let mut cells = Vec::new();
    let mut heights = Vec::new();
    let mut changed = false;
    for (index, row) in model.rows.iter().enumerate() {
        if let Some(split) = split(
            row,
            &table.native_cells[index],
            table.row_heights_twips[index],
            index,
            source,
            physical_rows,
        ) {
            rows.extend(split.rows);
            cells.extend(split.cells);
            heights.extend(split.heights);
            changed = true;
        } else {
            rows.push(row.clone());
            cells.push(table.native_cells[index].clone());
            heights.push(table.row_heights_twips[index]);
        }
    }
    if changed {
        native_table_text::with_source_rows(table, DocxTableModel { rows }, cells, heights)
    } else {
        table
    }
}

/// 数値の同期を三行以上で確認し、原本基線の順序だけから疎な行の所属を決める。
fn split(
    row: &[DocxTableCellModel],
    native: &[Option<native_table_text::Cell>],
    height: f32,
    index: usize,
    source: &Source<'_, '_, '_>,
    physical_rows: Option<&[f32]>,
) -> Option<Split> {
    let cols = source.xs.len().checked_sub(1)?;
    if cols < 3
        || row.len() != cols
        || native.len() != cols
        || !height.is_finite()
        || height <= 0.
        || row.iter().any(|c| {
            c.grid_span != 1
                || c.vertical_merge.is_some()
                || c.underlined && !source.single_spine
                || c.borders
                    .is_none_or(|b| b.diagonal_tl2br.is_some() || b.diagonal_tr2bl.is_some())
        })
        || row
            .iter()
            .zip(native)
            .any(|(m, c)| !m.text.trim().is_empty() && c.is_none())
    {
        return None;
    }
    let band = source.ys.len().checked_sub(index + 2)?;
    let edge = |index| {
        physical_rows
            .and_then(|rows| rows.get(index).copied())
            .or_else(|| source.ys.get(index).map(|&y| y as f32))
    };
    let top = edge(band + 1)?;
    let bottom = edge(band)?;
    let mut elements = source
        .texts
        .get(index)?
        .iter()
        .flatten()
        .collect::<Vec<_>>();
    if elements.len() > 8192
        || elements.len() < 6
        || inventory(elements.iter().map(|e| e.text.as_str()))
            != inventory(row.iter().map(|c| c.text.as_str()))
        || elements.iter().any(|e| {
            e.baseline_y
                .is_none_or(|y| !y.is_finite() || y <= bottom || y >= top)
                || ![
                    e.bounds.x0,
                    e.bounds.x1,
                    e.bounds.y0,
                    e.bounds.y1,
                    e.font_size,
                ]
                .into_iter()
                .all(f32::is_finite)
                || e.font_size <= 0.
                || e.bounds.x0 < source.xs[0] as f32
                || e.bounds.x1 > *source.xs.last().unwrap() as f32
                || e.bounds.y0 < bottom
                // 罫線直下の原本基線に付くem矩形だけが、線の中心をわずかに越える。
                || e.bounds.y1
                    > top + physical_rows.map_or(0., |_| (e.font_size * 0.15).min(1.))
                || e.bounds.x0 >= e.bounds.x1
                || e.bounds.y0 >= e.bounds.y1
        })
    {
        return None;
    }
    elements.sort_by(|a, b| {
        b.baseline_y
            .unwrap()
            .total_cmp(&a.baseline_y.unwrap())
            .then(a.bounds.x0.total_cmp(&b.bounds.x0))
    });
    let mut lines: Vec<Vec<&ParsedTextElement>> = Vec::new();
    for element in elements {
        if let Some(line) = lines.last_mut()
            && line[0].baseline_y.unwrap() - element.baseline_y.unwrap() <= 0.05
        {
            line.push(element);
        } else {
            lines.push(vec![element]);
        }
    }
    let notes = if source.single_spine {
        let columns = single_spine_row_notes::Columns::from_rules(
            source.xs,
            source.ys,
            source.original_graphics,
            lines.first()?.first()?.page,
        );
        single_spine_row_lines::recover(&mut lines, source.xs, columns.as_ref())?
    } else {
        single_spine_row_notes::Verified::default()
    };
    if lines.len() < 3 || lines.len() > 256 {
        return None;
    }
    let numeric_rows = lines
        .iter()
        .filter(|line| {
            line.iter()
                .filter(|e| source_numeric_table_pairs::decimal(&e.text))
                .filter_map(|e| column_index_for_x((e.bounds.x0 + e.bounds.x1) * 0.5, source.xs))
                .collect::<BTreeSet<_>>()
                .len()
                >= 2
        })
        .count();
    if numeric_rows < 3 {
        return None;
    }
    let numeric_size = lines
        .iter()
        .flatten()
        .filter(|e| source_numeric_table_pairs::decimal(&e.text))
        .map(|e| e.font_size)
        .fold(f32::INFINITY, f32::min);
    let mut edges = vec![top];
    for line in lines.iter().skip(1) {
        edges.push(
            line.iter()
                .map(|e| e.bounds.y1)
                .fold(f32::NEG_INFINITY, f32::max),
        );
    }
    edges.push(bottom);
    if edges.windows(2).any(|e| e[0] <= e[1]) {
        return None;
    }
    let source_ys = edges.iter().rev().copied().collect::<Vec<_>>();
    let ys = source_ys
        .iter()
        .map(|y| y.round() as i32)
        .collect::<Vec<_>>();
    if ys.windows(2).any(|p| p[0] >= p[1]) {
        return None;
    }
    let mut models = Vec::new();
    let mut texts = Vec::new();
    let mut saw_wide_heading = false;
    let underlines = source
        .single_spine
        .then(|| source.rules.for_underlines(source.graphics));
    for (ri, line) in lines.iter().enumerate() {
        let mut line_texts = vec![Vec::new(); cols];
        let mut groups = (0..cols).map(|i| (i, i + 1)).collect::<Vec<_>>();
        for e in line {
            let note_column = notes.column(e);
            let col = note_column
                .or_else(|| column_index_for_x((e.bounds.x0 + e.bounds.x1) * 0.5, source.xs))?;
            line_texts[col].push((*e).clone());
            if note_column == Some(col)
                || e.bounds.x0 >= source.xs[col] as f32 && e.bounds.x1 <= source.xs[col + 1] as f32
            {
                continue;
            }
            if line.iter().any(|e| {
                source_numeric_table_pairs::decimal(&e.text) || e.font_size >= numeric_size * 0.95
            }) {
                return None;
            }
            let mut left = col;
            let mut right = col + 1;
            let ink_top = line
                .iter()
                .map(|e| e.bounds.y1)
                .fold(f32::NEG_INFINITY, f32::max);
            let ink_bottom = line
                .iter()
                .map(|e| e.bounds.y0)
                .fold(f32::INFINITY, f32::min);
            while left > 0
                && !vertical_intersects(source.graphics, source.xs[left], ink_bottom, ink_top)
            {
                left -= 1;
            }
            while right < cols
                && !vertical_intersects(source.graphics, source.xs[right], ink_bottom, ink_top)
            {
                right += 1;
            }
            if e.bounds.x0 < source.xs[left] as f32
                || e.bounds.x1 > source.xs[right] as f32
                || right - left < 2
            {
                return None;
            }
            for slot in &mut groups[left..right] {
                *slot = (left, right);
            }
            saw_wide_heading = true;
        }
        // 基線順に回収した断片もモデル本文と同じ横順にし、書式付きrunの照合を保つ。
        for texts in &mut line_texts {
            texts.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
        }
        let mut output = Vec::new();
        let mut col = 0;
        while col < cols {
            let (left, right) = groups[col];
            if left != col
                || right <= col
                || groups[left..right].iter().any(|g| *g != (left, right))
            {
                return None;
            }
            let mut elements = line_texts[left..right].iter().flatten().collect::<Vec<_>>();
            elements.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
            let mut text = String::new();
            for e in elements {
                append_cell_fragment(&mut text, e.text.trim());
            }
            let mut cell = row[left].clone();
            cell.text = text;
            cell.grid_span = right - left;
            if let Some(rules) = &underlines {
                cell.underlined = line_texts[left..right]
                    .iter()
                    .flatten()
                    .any(|e| parsed_text_has_underline(e, rules));
            }
            let mut borders = cell.borders?;
            borders.top &= ri == 0;
            borders.bottom &= ri + 1 == lines.len();
            if !borders.top {
                borders.source_side_sizes[0] = None;
            }
            if !borders.bottom {
                borders.source_side_sizes[2] = None;
            }
            borders.left =
                vertical_covers(source.graphics, source.xs[left], edges[ri + 1], edges[ri]);
            borders.right =
                vertical_covers(source.graphics, source.xs[right], edges[ri + 1], edges[ri]);
            borders.source_side_sizes[3] = row[right - 1].borders?.source_side_sizes[3];
            borders.source_side_dashes[3] = row[right - 1].borders?.source_side_dashes[3];
            cell.borders = Some(borders);
            output.push(cell);
            col = right;
        }
        models.push(output);
        texts.push(line_texts);
    }
    if !saw_wide_heading && !source.single_spine {
        return None;
    }
    let model = DocxTableModel { rows: models };
    let cells = native_table_text::cells_in_source_bands(
        source.text,
        source.rules,
        source.xs,
        &ys,
        &texts,
        &model,
        &source_ys,
    );
    for (ri, (row, cells)) in model.rows.iter().zip(&cells).enumerate() {
        for (model, cell) in row.iter().zip(cells) {
            if model.text.trim().is_empty() {
                continue;
            }
            let cell = cell.as_ref()?;
            if !native_table_text::fits_height_twips(
                cell,
                ((edges[ri] - edges[ri + 1]) * 20.).round(),
            ) {
                return None;
            }
        }
    }
    let extra = height - ((top - bottom) * 20.).round();
    let rounding = if physical_rows.is_some() { 1. } else { 0. };
    if extra < -rounding || !extra.is_finite() {
        return None;
    }
    let mut used = 0.;
    let mut heights = Vec::new();
    for i in 0..lines.len() {
        let cumulative = if i + 1 == lines.len() {
            height
        } else {
            ((top - edges[i + 1]) * 20.).round() + extra
        };
        let next = cumulative - used;
        if next <= 0. {
            return None;
        }
        heights.push(next);
        used = cumulative;
    }
    Some(Split {
        rows: model.rows,
        cells,
        heights,
    })
}

/// 本文の並べ替えで文字を増減していないことを、空白以外の出現数で確認する。
fn inventory<'a>(texts: impl Iterator<Item = &'a str>) -> BTreeMap<char, usize> {
    let mut result = BTreeMap::new();
    for ch in texts.flat_map(str::chars).filter(|c| !c.is_whitespace()) {
        *result.entry(ch).or_default() += 1;
    }
    result
}

/// 見出しの字面と少しでも交差する縦線があれば、その境界を横結合しない。
fn vertical_intersects(graphics: &[ParsedGraphicElement], x: i32, bottom: f32, top: f32) -> bool {
    graphics.iter().any(|g| {
        let b = normalized_bounds(g.bounds);
        is_vertical_line(&b) && (b.x0 - x as f32).abs() <= 1. && b.y1 > bottom && b.y0 < top
    })
}

/// 実在する線分の和が行帯全体を覆う場合だけ縦辺を描き、中断を延長しない。
fn vertical_covers(graphics: &[ParsedGraphicElement], x: i32, bottom: f32, top: f32) -> bool {
    let mut spans = graphics
        .iter()
        .filter_map(|g| {
            let b = normalized_bounds(g.bounds);
            (is_vertical_line(&b) && (b.x0 - x as f32).abs() <= 1. && b.y1 > bottom && b.y0 < top)
                .then_some((b.y0, b.y1))
        })
        .collect::<Vec<_>>();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut end = bottom;
    for (start, stop) in spans {
        if start > end + 0.05 {
            return false;
        }
        end = end.max(stop);
        if end >= top - 0.05 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 線の字幅や本文から境界を推定せず、所有する原本線分を直接与える。
    fn vertical(x: f32, bottom: f32, top: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                x1: x,
                y0: bottom,
                y1: top,
            },
            stroke_width: 0.5,
            dashed: false,
        }
    }

    /// 接した線分の和は使い、部分的な線や実在する中断を全高の辺へ延長しない。
    #[test]
    fn only_complete_source_segment_unions_become_cell_sides() {
        assert!(!vertical_covers(&[], 10, 0., 20.));
        assert!(vertical_covers(&[vertical(10., 0., 20.)], 10, 0., 20.));
        assert!(vertical_covers(
            &[vertical(10., 10., 20.), vertical(10., 0., 10.)],
            10,
            0.,
            20.
        ));
        assert!(!vertical_covers(
            &[vertical(10., 0., 9.), vertical(10., 10., 20.)],
            10,
            0.,
            20.
        ));
        assert!(!vertical_covers(&[vertical(10., 8., 12.)], 10, 0., 20.));
        assert!(vertical_intersects(&[vertical(10., 8., 12.)], 10, 0., 20.));
        assert!(!vertical_intersects(
            &[vertical(10., 0., 8.), vertical(10., 12., 20.)],
            10,
            8.,
            12.
        ));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]
        /// 線分を移動・拡大しても、原本の空隙を新しい縦辺で埋めない。
        #[test]
        fn interrupted_sides_remain_absent_under_source_transforms(dx in 0i32..100,dy in 0u16..100,scale in 1u16..4,gap in 1u16..20) {
            let bottom=f32::from(dy);let middle=bottom+10.*f32::from(scale);let gap=f32::from(gap)/4.;let top=middle+gap+10.*f32::from(scale);
            let lines=[vertical(dx as f32,bottom,middle),vertical(dx as f32,middle+gap,top)];
            prop_assert!(!vertical_covers(&lines,dx,bottom,top));
            prop_assert!(!vertical_intersects(&lines,dx,middle,middle+gap));
        }
    }
}
