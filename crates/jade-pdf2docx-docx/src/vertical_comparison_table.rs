//! 物理用紙より幅が広い縦書きの新旧対照表を、原本の向きで Word の表にする。
use super::*;
use docx_rs::{TableChild, TableRowChild, TextDirectionType};

/// 縦書きはセルに指定し、表だけの section は物理用紙の向きに戻す。
pub(super) fn apply_section_directions(document: &mut Vec<u8>, sections: &BTreeSet<usize>) {
    if sections.is_empty() {
        return;
    }
    let Ok(xml) = std::str::from_utf8(document) else {
        return;
    };
    let direction = r#"w:textDirection w:val="tbRl""#;
    let mut vertical_index = 0;
    let mut rewritten = String::with_capacity(xml.len());
    for chunk in xml.split_inclusive("</w:sectPr>") {
        if let Some(section) = chunk.rfind("<w:sectPr")
            && let Some(relative) = chunk[section..].find(direction)
        {
            if sections.contains(&vertical_index) {
                let start = section + relative;
                rewritten.push_str(&chunk[..start]);
                rewritten.push_str(r#"w:textDirection w:val="lrTb""#);
                rewritten.push_str(&chunk[start + direction.len()..]);
            } else {
                rewritten.push_str(chunk);
            }
            vertical_index += 1;
        } else {
            rewritten.push_str(chunk);
        }
    }
    *document = rewritten.into_bytes();
}

/// 回転後の表を、縦書きセルを持つ原本の向きの表にする。
pub(super) fn restore(
    output: &Table,
    bounds: ParsedBounds,
    page_width: f32,
    left_margin: f32,
    model: Option<&DocxTableModel>,
    native: &[Option<native_table_text::Cell>],
) -> Option<Table> {
    if bounds.x1 - bounds.x0 <= page_width
        || bounds.y0 < left_margin
        || bounds.y1 > page_width
        || output.grid.len() < 2
        || output.grid.contains(&0)
    {
        return None;
    }
    let [TableChild::TableRow(row)] = output.rows.as_slice() else {
        return None;
    };
    let cells = model.map(|model| model.rows.as_slice());
    let cells = match cells {
        Some([cells]) if cells.len() == output.grid.len() => Some(cells.as_slice()),
        Some(_) => return None,
        None => None,
    };
    if row.cells.len() != output.grid.len()
        || cells.is_some_and(|cells| {
            cells
                .iter()
                .any(|cell| cell.grid_span != 1 || cell.vertical_merge.is_some())
        })
    {
        return None;
    }
    let width = native
        .iter()
        .flatten()
        .filter_map(native_table_text::continued_cell_min_width)
        .fold(bounds.y1 - bounds.y0, f32::max)
        .min(page_width - bounds.y0);
    let width = pdf_points_to_twips(width).filter(|width| *width > 0)?;
    let indent = pdf_points_to_indent_twips(bounds.y0 - left_margin)?;
    // 回した座標の左は原本の上。列の順を保ち、列幅を物理行高にする。
    let rows = row
        .cells
        .iter()
        .zip(&output.grid)
        .enumerate()
        .map(|(index, (TableRowChild::TableCell(cell), &height))| {
            let mut cell = cell
                .clone()
                .width(width, WidthType::Dxa)
                .text_direction(TextDirectionType::TbRlV);
            if let Some(borders) = cells.and_then(|cells| cells[index].borders) {
                cell = cell.set_borders(table_cell_borders(physical_borders(borders)));
            }
            TableRow::new(vec![cell])
                .row_height(height as f32)
                .height_rule(HeightRule::Exact)
                .cant_split()
        })
        .collect();
    let mut table = Table::new(rows).set_grid(vec![width]);
    table.property = output
        .property
        .clone()
        .width(width, WidthType::Dxa)
        .indent(indent);
    Some(table)
}

/// 回した座標の上・左・下・右の罫線を、物理用紙の辺へ戻す。
fn physical_borders(borders: DocxCellBorders) -> DocxCellBorders {
    let physical = [1, 2, 3, 0];
    DocxCellBorders {
        top: borders.left,
        left: borders.bottom,
        bottom: borders.right,
        right: borders.top,
        diagonal_tl2br: borders.diagonal_tr2bl,
        diagonal_tr2bl: borders.diagonal_tl2br,
        source_side_sizes: physical.map(|index| borders.source_side_sizes[index]),
        source_side_dashes: physical.map(|index| borders.source_side_dashes[index]),
        source_side_doubles: physical.map(|index| borders.source_side_doubles[index]),
        ..borders
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    /// 対照表だけの section の向きを変え、前後の本文とセルの指定を保つ。
    #[test]
    fn only_the_comparison_table_section_uses_physical_flow() {
        let vertical = r#"<w:sectPr><w:textDirection w:val="tbRl" /></w:sectPr>"#;
        let horizontal = r#"<w:sectPr><w:textDirection w:val="lrTb" /></w:sectPr>"#;
        let cell = r#"<w:tcPr><w:textDirection w:val="tbRlV" /></w:tcPr>"#;
        let source = format!("{vertical}{horizontal}{cell}{vertical}{vertical}");
        let mut output = source.into_bytes();
        apply_section_directions(&mut output, &BTreeSet::from([1]));
        assert_eq!(
            String::from_utf8(output).unwrap(),
            format!("{vertical}{horizontal}{cell}{horizontal}{vertical}"),
        );
    }

    /// 回した座標の 2 欄を、縦書きの上段・下段として物理用紙の中に置く。
    #[test]
    fn a_wide_comparison_table_uses_vertical_cells_in_source_order() {
        let source = Table::new(vec![TableRow::new(vec![
            TableCell::new().add_paragraph(Paragraph::new().add_run(text_run("改正後"))),
            TableCell::new().add_paragraph(Paragraph::new().add_run(text_run("改正前"))),
        ])])
        .set_grid(vec![7100, 7120]);
        let bounds = ParsedBounds {
            x0: 69.5,
            y0: 45.5,
            x1: 780.5,
            y1: 546.0,
        };
        let table = restore(&source, bounds, 595.0, 0.0, None, &[]).expect("縦書きの対照表");
        assert_eq!(table.grid, vec![10010]);
        let xml = String::from_utf8(table.build()).expect("表の XML");
        assert_eq!(xml.matches("w:val=\"tbRlV\"").count(), 2);
        assert!(xml.find("改正後").unwrap() < xml.find("改正前").unwrap());
        assert!(restore(&source, bounds, 842.0, 0.0, None, &[]).is_none());
    }
}
