//! 項目と説明が繰り返す原本行を、独立した折り返しを持つWordセルに戻す。
use super::*;

/// 一行分の原本座標を再現する二つのセル。
#[derive(Clone, Copy)]
pub(super) struct Row {
    /// 元の左段落のblock番号。
    pub(super) index: usize,
    /// section左端から説明欄の始点までのtwips。
    field: usize,
    /// 説明欄の始点から用紙右端までのtwips。
    description: usize,
    /// 項目の字下げ。
    indent: i32,
    /// 両欄が共有する原本のWord行高。
    pitch: i32,
    /// 説明欄の、項目からの縦方向のずれ。
    description_offset: i32,
    /// 別段落でも同じ位置にあると確認できる、説明欄の基準行。
    confirms_field: bool,
}

/// 同じ説明欄と複数の項目字下げが反復する場合だけ、残った水平断片を組む。
pub(super) fn select(blocks: &[StructuredBlock], origin: f32, width: f32) -> Vec<Row> {
    let Some(available) = pdf_points_to_twips(width - origin) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    let mut fields = BTreeMap::<usize, (usize, BTreeSet<i32>)>::new();
    for (index, pair) in blocks.windows(2).enumerate() {
        let [
            StructuredBlock::Paragraph {
                line: left,
                tabs: None,
                ..
            },
            StructuredBlock::Paragraph {
                line: right,
                tabs: None,
                ..
            },
        ] = pair
        else {
            continue;
        };
        if let Some(row) = candidate(index, left, right, origin, available) {
            if row.confirms_field {
                let band = fields.entry(row.field.div_ceil(10)).or_default();
                band.0 += 1;
                band.1.insert(row.indent / 20);
            }
            rows.push(row);
        }
    }
    let mut last = None;
    rows.retain(|row| {
        if last.is_some_and(|index| index + 1 == row.index) {
            return false;
        }
        let field = row.field.div_ceil(10);
        if !fields
            .range(field.saturating_sub(2)..=field.saturating_add(2))
            .any(|(_, (count, indents))| *count >= 4 && indents.len() >= 2)
        {
            return false;
        }
        last = Some(row.index);
        true
    });
    rows
}

/// 原本の近い基線・離れた横幅・Wordの行高が確認できる一組。
fn candidate(
    index: usize,
    left: &StructuredTextLine,
    right: &StructuredTextLine,
    origin: f32,
    available: usize,
) -> Option<Row> {
    let pitch = native_line_pitch::height_twips(structured_line_max_font_size(left))?;
    let offset = left.top_y - right.top_y;
    let exact_row = left
        .tab_baseline
        .zip(right.tab_baseline)
        .is_some_and(|(a, b)| a.join(b).is_some());
    let positioned_row = if left.tab_baseline.is_some() && right.tab_baseline.is_some() {
        offset.abs() * 40. <= pitch as f32
    } else {
        left.split_from_row
            && right.split_from_row
            && (left.tab_baseline.is_some() || right.tab_baseline.is_some())
            && offset.abs() <= 0.25
    };
    let left_end = pdf_points_to_twips(left.right_x - origin)?;
    let right_end = pdf_points_to_twips(right.right_x - origin)?;
    let indent = pdf_points_to_indent_twips(left.left_x - origin)?;
    let field = pdf_points_to_twips(right.left_x - origin)?;
    let description = available.checked_sub(field)?;
    if !(exact_row || positioned_row)
        || !offset.is_finite()
        || left.alignment != ParagraphAlignment::Left
        || right.alignment == ParagraphAlignment::Right
        || pitch != native_line_pitch::height_twips(structured_line_max_font_size(right))?
        || indent < 0
        || field.saturating_sub(left_end) < 20
        || left_end.saturating_sub(indent as usize) > available / 3
        || right_end > available
        || right_end.saturating_sub(field) < pitch as usize * 4
    {
        return None;
    }
    Some(Row {
        index,
        field,
        description,
        indent,
        pitch,
        description_offset: (offset * 20.).round() as i32,
        confirms_field: exact_row && right.alignment == ParagraphAlignment::Left,
    })
}

impl Row {
    /// 左右の文字と書式を元の順に出し、互いの欄をまたがず折り返す。
    pub(super) fn table(
        self,
        left: &StructuredTextLine,
        right: &StructuredTextLine,
        before: u32,
    ) -> Table {
        let spacing = native_line_pitch::spacing_twips(self.pitch, before, 0)
            .expect("verified positive source pitch");
        let label = structured_line_runs(left)
            .indent(Some(self.indent), None, None, None)
            .line_spacing(spacing);
        let description = structured_line_runs(right).line_spacing(
            native_line_pitch::spacing_twips(
                self.pitch,
                before.saturating_add_signed(self.description_offset),
                0,
            )
            .expect("verified positive source pitch"),
        );
        let cells = vec![
            TableCell::new()
                .width(self.field, WidthType::Dxa)
                .add_paragraph(label),
            TableCell::new()
                .width(self.description, WidthType::Dxa)
                .add_paragraph(description),
        ];
        Table::without_borders(vec![TableRow::new(cells)])
            .set_grid(vec![self.field, self.description])
            .width(self.field + self.description, WidthType::Dxa)
            .indent(0)
            .layout(TableLayoutType::Fixed)
            .margins(TableCellMargins::new().margin(0, 0, 0, 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 項目の字下げ、説明欄の位置、原本基線を持つ所有断片を作る。
    fn block(x: f32, width: f32, y: f32, alignment: ParagraphAlignment) -> StructuredBlock {
        let mut source = crate::source_grid_selection_tests::source()
            .text_elements
            .remove(0);
        source.baseline_y = Some(y - 7.);
        StructuredBlock::Paragraph {
            top_y: y,
            flow_index: 0,
            tabs: None,
            line: StructuredTextLine {
                top_y: y,
                left_x: x,
                right_x: x + width,
                alignment,
                runs: vec![StructuredTextRun {
                    text: "source".into(),
                    style: StructuredTextStyle {
                        font_size: 7.,
                        ..Default::default()
                    },
                }],
                tab_baseline: split_body_row_tabs::baseline(&[&source]),
                algorithm_marker_baseline: None,
                split_from_row: true,
                text: "source".into(),
            },
        }
    }

    /// 繰り返しが確認できた帯だけ、別の寄せ推定や上下のずれを持つ説明を含める。
    #[test]
    fn weaker_rows_do_not_establish_a_repeated_description_column() {
        let mut blocks = Vec::new();
        for index in 0..6 {
            let y = 680. - index as f32 * 25.;
            let x = if index % 2 == 0 { 40. } else { 60. };
            let align = if index == 4 {
                ParagraphAlignment::Center
            } else {
                ParagraphAlignment::Left
            };
            blocks.push(block(x, 80., y, ParagraphAlignment::Left));
            blocks.push(block(
                280.,
                171.,
                if index == 5 { y - 3. } else { y },
                align,
            ));
        }
        let rows = select(&blocks, 40., 612.);
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[5].description_offset, 60);
        assert!(select(&blocks[2..], 40., 612.).is_empty());
    }
}
