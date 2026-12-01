//! 大判原図の用紙外枠と、同じ文字を引き取る内側の表を区別する。
use super::*;

/// 同じ原本文字を取る内側の表がある場合は、用紙四辺の未確認単一セルを本文の外枠とする。
pub(super) fn resolve_overlapping_frame(
    source: &native_table_text::TableTextSource<'_>,
    page: usize,
    tables: &mut Vec<PositionedTable>,
) {
    if tables.len() < 2 {
        return;
    }
    let Some(source_page) = source
        .parsed
        .pages
        .iter()
        .find(|candidate| candidate.page_number == page)
        .filter(|page| word_page_fit::is_oversized(page))
    else {
        return;
    };
    let (width, height) = parsed_page_display_size_points(source_page);
    let rejected = tables.iter().enumerate().find_map(|(frame_index, frame)| {
        if !positioned_table_is_wide_single_cell_container(frame)
            || !frame.plain_source_grid
            || !frame.nested_tables.is_empty()
            || !frame.source_cell_runs.is_empty()
            || source_grid_selection::verified(frame)
        {
            return None;
        }
        let frame_bounds = normalized_bounds(frame.bounds);
        let tolerance = TABLE_RULE_JOIN_TOLERANCE_PT as f32;
        if [
            frame_bounds.x0,
            frame_bounds.y0,
            frame_bounds.x1 - width,
            frame_bounds.y1 - height,
        ]
        .into_iter()
        .any(|offset| offset.abs() > tolerance)
        {
            return None;
        }
        let frame_area = table_bounds_area(frame_bounds);
        let other = tables.iter().enumerate().find(|(_, other)| {
            let inner = normalized_bounds(other.bounds);
            let inner_area = table_bounds_area(inner);
            inner_area < frame_area
                && inner_area * MIN_NESTED_PARENT_AREA_RATIO >= frame_area
                && inner.x0 >= frame_bounds.x0
                && inner.y0 >= frame_bounds.y0
                && inner.x1 <= frame_bounds.x1
                && inner.y1 <= frame_bounds.y1
                && source
                    .nonempty_texts(page)
                    .any(|text| text_element_is_in_table(text, other))
        });
        let (other_index, other) = other?;
        // 実表の証拠がなく、外枠の一セルですべての原本文字を保存できる場合は、
        // 重なった未確認の分割だけを落とす。独立した小さな子表は内枠に残す。
        Some(
            if other.nested_tables.is_empty()
                && !source_grid_selection::verified(other)
                && text_grid_ownership::preserves(source.parsed, frame)
            {
                other_index
            } else {
                frame_index
            },
        )
    });
    if let Some(index) = rejected {
        tables.remove(index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 用紙全体の外枠と、ほぼ同じ範囲を占める内枠を与える。
    fn fixture(parsed: &mut ParsedDocument) -> (PositionedTable, PositionedTable) {
        let [table]: [PositionedTable; 1] = infer_positioned_tables_from_pdf_graphics(parsed)
            .try_into()
            .unwrap_or_else(|_| panic!("expected a single fixture table"));
        parsed.pages[0].width = 2000.;
        parsed.pages[0].height = 1200.;
        parsed.text_elements.truncate(1);
        let original = &mut parsed.text_elements[0];
        original.bounds = ParsedBounds {
            x0: 500.,
            y0: 500.,
            x1: 550.,
            y1: 510.,
        };
        let mut frame = parent_container_table_from_component(&table);
        frame.bounds = ParsedBounds {
            x0: 1.,
            y0: 2.,
            x1: 1999.,
            y1: 1198.,
        };
        frame.table = OcrTable::new(vec![vec![original.text.clone()]]);
        frame.plain_source_grid = true;
        let mut inner = parent_container_table_from_component(&table);
        inner.bounds = ParsedBounds {
            x0: 50.,
            y0: 50.,
            x1: 1950.,
            y1: 1150.,
        };
        inner.table = OcrTable::new(vec![vec![original.text.clone(), String::new()]]);
        (frame, inner)
    }

    /// 両方の候補が同じ文字を取る場合に、照合できた一セルだけを残す。
    #[test]
    fn retains_the_complete_frame_over_an_unverified_grid() {
        let mut parsed = source_grid_selection_tests::source();
        let (frame, inner) = fixture(&mut parsed);
        for oversized in [false, true] {
            parsed.pages[0].width = if oversized { 2000. } else { 1550. };
            let source = native_table_text::TableTextSource::new(&parsed);
            let mut tables = vec![frame.clone(), inner.clone()];
            resolve_overlapping_frame(&source, 0, &mut tables);
            assert_eq!(tables.len(), if oversized { 1 } else { 2 });
            assert_eq!(tables[0].bounds, frame.bounds);
        }
    }

    /// 内枠が本物の小表だけを所有する場合は、その子表を出力用に残す。
    #[test]
    fn retains_the_container_with_independent_child_tables() {
        let mut parsed = source_grid_selection_tests::source();
        let (frame, mut inner) = fixture(&mut parsed);
        let mut child = inner.clone();
        child.bounds = ParsedBounds {
            x0: 450.,
            y0: 450.,
            x1: 600.,
            y1: 550.,
        };
        inner.table = OcrTable::new(vec![vec![String::new()]]);
        inner.nested_tables.push(child);
        let source = native_table_text::TableTextSource::new(&parsed);
        let mut tables = vec![frame, inner.clone()];
        resolve_overlapping_frame(&source, 0, &mut tables);
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].bounds, inner.bounds);
        assert_eq!(tables[0].nested_tables.len(), 1);
    }
}
