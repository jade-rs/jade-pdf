//! 全高の領域の横で上下の段を囲む原本の枠を見つけ、段の表のセルの罫線にする。
//!
//! 枠は段の側を横切る罫線（上端・段の区切り・下端）と、全高の領域との境の縦の罫線からなる。
//! 段の表は枠の中の字や表だけを並べ、外の枠を持たないので、ここで原本の罫線から引き直す。
use super::*;
use docx_rs::{TableCellBorderPosition, TableCellBorders, TableChild, TableRowChild};
use std::ops::Range;

/// 原本の罫線と出力の位置を同じとみる差（twips、1pt）。
const MATCH_TWIPS: usize = 20;
/// 段の側を横切るとみる、罫線が覆う段の側の幅の割合。
const COVERAGE: f32 = 0.9;

/// 段の側を横切る原本の罫線。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Crossing {
    /// 用紙の上からの位置（twips）。
    pub(super) row: u32,
    /// 用紙の左からの、段の側に収めた横の範囲（twips）。
    pub(super) columns: Range<usize>,
    /// DOCX の罫線の太さ（1/8pt）。
    pub(super) size: usize,
}

/// 段の側を囲む原本の枠。見つからない辺は `None`。
#[derive(Debug, Default, PartialEq)]
pub(super) struct SplitFrame {
    /// 上の段の上端の罫線。
    pub(super) top: Option<Crossing>,
    /// 上下の段の区切りの罫線。
    pub(super) middle: Option<Crossing>,
    /// 下の段の下端の罫線。
    pub(super) bottom: Option<Crossing>,
    /// 段の側と全高の領域の境にある縦の罫線の太さ（1/8pt）。上端から下端まで通るときだけ持つ。
    pub(super) divider: Option<usize>,
}

/// 段の側の位置と、枠の候補を確かめる段の中身の範囲。
pub(super) struct SplitSide {
    /// 段の側の横の範囲（表示の pt）。
    pub(super) columns: (f32, f32),
    /// 全高の領域との境（twips、段の表のセルの端）。
    pub(super) edge: usize,
    /// 上の段と下の段の原本座標から表示の横へ戻す量。
    pub(super) offsets: [f32; 2],
    /// 柱の下端（twips）。これより上の罫線は柱の罫線。
    pub(super) top: u32,
    /// 上下の段の区切り（twips）。
    pub(super) divider_row: u32,
    /// 上の段の中身の上端（twips）。枠の上端はこれより 1pt まで下にあってよい。
    pub(super) content_top: u32,
    /// 下の段の中身の下端（twips、字の送りの余裕を含まない）。枠の下端はこれより 1pt まで上にあってよい。
    pub(super) content_bottom: u32,
}

/// 段の側を横切る罫線と、それを上端から下端まで結ぶ縦の罫線から枠を見つける。
/// 上端と下端は、両端を結ぶ縦の罫線が原本にあるときだけ枠とみる（段ごとに切られた欄外の罫線を除く）。
pub(super) fn split_frame(rules: &[&ParsedGraphicElement], side: &SplitSide) -> SplitFrame {
    let crossings = crossings(rules, side);
    let near = |a: u32, b: u32| a.abs_diff(b) as usize <= MATCH_TWIPS;
    let middle = crossings
        .iter()
        .find(|crossing| near(crossing.row, side.divider_row))
        .cloned();
    let bounded = |rule: &ParsedGraphicElement, top: u32, bottom: u32| {
        is_vertical(rule)
            && twips(rule.bounds.x0).is_some_and(|x| near(x, top))
            && twips(rule.bounds.x1).is_some_and(|x| near(x, bottom))
    };
    let box_edges = crossings
        .iter()
        .filter(|top| {
            top.row > side.top && top.row as usize <= side.content_top as usize + MATCH_TWIPS
        })
        .flat_map(|top| {
            crossings
                .iter()
                .filter(|bottom| bottom.row as usize + MATCH_TWIPS >= side.content_bottom as usize)
                .map(move |bottom| (top, bottom))
        })
        .filter(|(top, bottom)| rules.iter().any(|rule| bounded(rule, top.row, bottom.row)))
        .min_by_key(|(top, bottom)| bottom.row - top.row);
    let Some((top, bottom)) = box_edges else {
        return SplitFrame {
            middle,
            ..SplitFrame::default()
        };
    };
    let divider = rules
        .iter()
        .filter(|rule| bounded(rule, top.row, bottom.row))
        .find(|rule| {
            side.offsets.iter().any(|offset| {
                pdf_points_to_twips(rule.bounds.y0 - offset)
                    .is_some_and(|x| x.abs_diff(side.edge) <= MATCH_TWIPS)
            })
        })
        .map(|rule| table_border_size_for_pdf_rule(rule.stroke_width));
    SplitFrame {
        top: Some(top.clone()),
        middle,
        bottom: Some(bottom.clone()),
        divider,
    }
}

/// 段の側の横幅を覆う、表示で横向きの実線。同じ高さで途切れた線分はつないで調べる。
fn crossings(rules: &[&ParsedGraphicElement], side: &SplitSide) -> Vec<Crossing> {
    let (left, right) = side.columns;
    let mut segments = rules
        .iter()
        .filter(|rule| !rule.dashed && rule.bounds.x1 - rule.bounds.x0 <= 1.5)
        .flat_map(|rule| {
            side.offsets.map(|offset| Segment {
                row: (rule.bounds.x0 + rule.bounds.x1) / 2.0,
                start: rule.bounds.y0 - offset,
                end: rule.bounds.y1 - offset,
                width: rule.stroke_width,
            })
        })
        .collect::<Vec<_>>();
    segments.sort_by(|a, b| a.row.total_cmp(&b.row).then(a.start.total_cmp(&b.start)));
    let mut runs: Vec<Segment> = Vec::new();
    for segment in segments {
        match runs.last_mut() {
            Some(run) if (segment.row - run.row).abs() <= 0.5 && segment.start <= run.end + 1.0 => {
                run.end = run.end.max(segment.end);
                run.width = run.width.max(segment.width);
            }
            _ => runs.push(segment),
        }
    }
    // 境の側は枠の縦の罫線で止まり、段の側の端（行の範囲）より手前で終わることがある。
    let outer_is_left =
        (right * 20.0 - side.edge as f32).abs() < (left * 20.0 - side.edge as f32).abs();
    runs.into_iter()
        .filter(|run| {
            let reaches_outer = if outer_is_left {
                run.start <= left + 1.0
            } else {
                run.end >= right - 1.0
            };
            reaches_outer && run.end.min(right) - run.start.max(left) >= COVERAGE * (right - left)
        })
        .filter_map(|run| {
            Some(Crossing {
                row: twips(run.row)?,
                columns: pdf_points_to_twips(run.start.max(left))?
                    ..pdf_points_to_twips(run.end.min(right))?,
                size: table_border_size_for_pdf_rule(run.width),
            })
        })
        .collect()
}

/// 表示の横へ戻した、横向きの罫線の一片（pt）。
#[derive(Clone, Copy)]
struct Segment {
    /// 縦の位置。
    row: f32,
    /// 横の始まり。
    start: f32,
    /// 横の終わり。
    end: f32,
    /// 線幅。
    width: f32,
}

/// 表示で縦向きの実線。
fn is_vertical(rule: &ParsedGraphicElement) -> bool {
    !rule.dashed && rule.bounds.y1 - rule.bounds.y0 <= 1.5
}

/// pt を twips の `u32` にする。
fn twips(points: f32) -> Option<u32> {
    u32::try_from(pdf_points_to_twips(points)?).ok()
}

/// 段の表のうち、罫線の横の範囲に収まるセルの上下と、境に接するセルの側に罫線を付ける。
/// `leading` は表の左端、`limit` は表を延ばせる右端（どちらも twips）。罫線の端が空白のセルの
/// 中にあれば、そこでセルを分け、罫線が表より先へ続けば `limit` まで空白のセルを足す。
pub(super) fn draw(
    table: &mut Table,
    leading: usize,
    limit: usize,
    top: Option<&Crossing>,
    bottom: Option<&Crossing>,
    divider: Option<(usize, usize)>,
) {
    let crossings = [top, bottom].into_iter().flatten().collect::<Vec<_>>();
    fit_blank_cells(table, leading, limit, &crossings);
    let widths = table.grid.clone();
    let Some(TableChild::TableRow(row)) = table.rows.first_mut() else {
        return;
    };
    let mut start = leading;
    for (child, width) in row.cells.iter_mut().zip(widths) {
        let TableRowChild::TableCell(cell) = child;
        let end = start + width;
        let under = |crossing: &&Crossing| {
            start + MATCH_TWIPS >= crossing.columns.start
                && end <= crossing.columns.end + MATCH_TWIPS
        };
        let mut borders = TableCellBorders::with_empty();
        let mut any = false;
        for (crossing, position) in [
            (top, TableCellBorderPosition::Top),
            (bottom, TableCellBorderPosition::Bottom),
        ] {
            if let Some(crossing) = crossing.filter(under) {
                borders = borders.set(table_cell_border_with_size(position, true, crossing.size));
                any = true;
            }
        }
        if let Some((edge, size)) = divider {
            for (at, position) in [
                (start, TableCellBorderPosition::Left),
                (end, TableCellBorderPosition::Right),
            ] {
                if at.abs_diff(edge) <= MATCH_TWIPS {
                    borders = borders.set(table_cell_border_with_size(position, true, size));
                    any = true;
                }
            }
        }
        if any {
            *cell = std::mem::take(cell).set_borders(borders);
        }
        start = end;
    }
}

/// 罫線の端で空白のセルを分け、罫線の終わりまで空白のセルを足す。
fn fit_blank_cells(table: &mut Table, leading: usize, limit: usize, crossings: &[&Crossing]) {
    let Some(TableChild::TableRow(row)) = table.rows.first_mut() else {
        return;
    };
    let cuts = crossings
        .iter()
        .flat_map(|crossing| [crossing.columns.start, crossing.columns.end])
        .collect::<Vec<_>>();
    let mut cells = Vec::with_capacity(row.cells.len());
    let mut grid = Vec::with_capacity(table.grid.len());
    let mut start = leading;
    for (TableRowChild::TableCell(cell), &width) in row.cells.drain(..).zip(&table.grid) {
        let end = start + width;
        let mut inner = cuts
            .iter()
            .copied()
            .filter(|&cut| cut > start + MATCH_TWIPS && cut + MATCH_TWIPS < end)
            .collect::<Vec<_>>();
        if inner.is_empty() || !is_blank(&cell) {
            cells.push(TableRowChild::TableCell(cell));
            grid.push(width);
        } else {
            inner.sort_unstable();
            inner.dedup();
            let mut from = start;
            for to in inner.into_iter().chain([end]) {
                cells.push(TableRowChild::TableCell(blank_cell(to - from)));
                grid.push(to - from);
                from = to;
            }
        }
        start = end;
    }
    let reach = cuts.into_iter().max().unwrap_or(start).min(limit);
    if reach > start + MATCH_TWIPS && cells.len() < WORD_MAX_CELLS_PER_ROW {
        cells.push(TableRowChild::TableCell(blank_cell(reach - start)));
        grid.push(reach - start);
        start = reach;
    }
    row.cells = cells;
    table.grid = grid;
    table.property = std::mem::take(&mut table.property).width(start - leading, WidthType::Dxa);
}

/// 段の表の空きと同じ、字を持たない空白のセル。
fn blank_cell(width: usize) -> TableCell {
    TableCell::new()
        .width(width, WidthType::Dxa)
        .add_paragraph(vertical_table_lanes::gap(1))
}

/// 段の表の空きのセル（中身が run を持たない段落だけ）か。
fn is_blank(cell: &TableCell) -> bool {
    cell.children.iter().all(|child| {
        matches!(child, docx_rs::TableCellContent::Paragraph(paragraph) if paragraph.children.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    /// 表示の横 `start`〜`end` を覆う、縦の位置 `row` の横向きの罫線（段の原本座標、offset 0）。
    fn across(row: f32, start: f32, end: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: row,
                x1: row,
                y0: start,
                y1: end,
            },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    /// 全高の領域が右にある段の側（表示の横 46〜361.6）で、枠が境の手前（340）で止まり、
    /// 途中で切れた線分でも枠とみて、左の余白から続く空白のセルを枠の端で分ける。
    #[test]
    fn a_left_side_frame_stopping_at_its_divider_splits_the_leading_blank_cell() {
        let rules = [
            across(57.0, 46.0, 361.6),
            across(69.5, 46.0, 200.0),
            across(69.5, 200.0, 340.0),
            across(425.0, 46.0, 340.0),
            across(780.5, 46.0, 340.0),
            ParsedGraphicElement {
                bounds: ParsedBounds {
                    x0: 69.5,
                    x1: 780.5,
                    y0: 340.0,
                    y1: 340.0,
                },
                ..across(0.0, 0.0, 0.0)
            },
        ];
        let rules = rules.iter().collect::<Vec<_>>();
        let side = SplitSide {
            columns: (46.0, 361.6),
            edge: 7232,
            offsets: [0.0, 0.0],
            top: 1140,
            divider_row: 8500,
            content_top: 1500,
            content_bottom: 15500,
        };
        let frame = split_frame(&rules, &side);
        let rows = [&frame.top, &frame.middle, &frame.bottom].map(|edge| {
            edge.as_ref()
                .map(|crossing| (crossing.row, crossing.columns.clone()))
        });
        assert_eq!(
            rows,
            [
                Some((1390, 920..6800)),
                Some((8500, 920..6800)),
                Some((15610, 920..6800)),
            ]
        );
        assert_eq!(frame.divider, None);

        let mut table = Table::without_borders(vec![TableRow::new(vec![
            blank_cell(3000),
            TableCell::new()
                .width(3000, WidthType::Dxa)
                .add_paragraph(Paragraph::new().add_run(Run::new().add_text("本文"))),
        ])])
        .set_grid(vec![3000, 3000]);
        draw(
            &mut table,
            0,
            7232,
            frame.top.as_ref(),
            frame.middle.as_ref(),
            None,
        );
        assert_eq!(table.grid, [920, 2080, 3000, 800]);
        let xml = String::from_utf8(table.build()).unwrap();
        assert_eq!(xml.matches(r#"<w:top w:val="single""#).count(), 3);
        assert_eq!(xml.matches(r#"<w:bottom w:val="single""#).count(), 3);
    }
}
