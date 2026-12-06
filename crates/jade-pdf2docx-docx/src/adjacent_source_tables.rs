//! 同じ上端の独立した罫線表だけを浮動配置し、一組分の高さを本文へ残す。
use super::{ParsedGraphicElement, ParsedPage, PositionedTable, StructuredBlock};
use docx_rs::{Paragraph, Table, TablePositionProperty};

/// 連続する横並び表の位置と、最後の表の後だけ確保する本文高。
#[derive(Clone, Copy)]
pub(super) struct Placement {
    /// 原本の左端をページ左端から測ったtwips。
    x: i32,
    /// 原本の上端をページ上端から測ったtwips。
    y: i32,
    /// 組の下端をPDF上向き座標で保持する。
    pub(super) bottom: f32,
    /// 組の末尾で一回だけ確保する高さ。
    pub(super) reserve: Option<i32>,
}

/// 位置と高さが、丸めても正のtwipsとして表現可能か確認する。
fn twips(value: f32) -> Option<i32> {
    let value = (f64::from(value) * 20.0).round();
    (value.is_finite() && (0.0..=f64::from(i32::MAX)).contains(&value)).then_some(value as i32)
}

/// 座標の整数化誤差一単位を含め、元の外辺全体が実線分で覆われるか検査する。
fn covered(low: f32, high: f32, intervals: impl Iterator<Item = (f32, f32)>) -> bool {
    if !low.is_finite() || !high.is_finite() || low >= high {
        return false;
    }
    let mut intervals: Vec<_> = intervals
        .filter(|(a, b)| a.is_finite() && b.is_finite() && a < b)
        .collect();
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut reached = low;
    for (start, end) in intervals {
        if start - 1.0 > reached {
            return false;
        }
        reached = reached.max(end + 1.0);
        if reached >= high {
            return true;
        }
    }
    false
}

/// 編集可能な複数行・複数列の独立した罫線表だけを候補にする。
fn candidate<'a>(block: &'a StructuredBlock, page: &ParsedPage) -> Option<&'a PositionedTable> {
    let StructuredBlock::Table { table, .. } = block else {
        return None;
    };
    let b = table.bounds;
    (table.nested_tables.is_empty()
        && table.table.rows.len() >= 2
        && table.column_widths_twips.len() >= 2
        && [b.x0, b.x1, b.y0, b.y1].iter().all(|v| v.is_finite())
        && 0.0 <= b.x0
        && b.x0 < b.x1
        && b.x1 <= page.width
        && 0.0 <= b.y0
        && b.y0 < b.y1
        && b.y1 <= page.height)
        .then_some(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 単独表や重なりを先に除外し、独立した横並び表だけで罫線viewを一度作る。
    #[test]
    fn page_graphics_are_projected_only_for_eligible_groups() {
        use super::super::{
            infer_positioned_tables_from_pdf_graphics, source_grid_selection_tests,
            table_rule_topology,
        };
        let mut parsed = source_grid_selection_tests::source();
        let left = infer_positioned_tables_from_pdf_graphics(&parsed).remove(0);
        let mut right = left.clone();
        right.bounds.x0 += 200.;
        right.bounds.x1 += 200.;
        parsed.pages[0].width = 500.;
        let translated: Vec<_> = parsed
            .graphics
            .iter()
            .cloned()
            .map(|mut rule| {
                rule.bounds.x0 += 200.;
                rule.bounds.x1 += 200.;
                rule
            })
            .collect();
        parsed.graphics.extend(translated);
        for (tables, grids) in [
            (vec![left.clone()], 0),
            (vec![left.clone(), left.clone()], 0),
            (vec![left, right], 1),
        ] {
            let mut blocks: Vec<_> = tables
                .into_iter()
                .map(|table| StructuredBlock::Table {
                    order_index: 0,
                    top_y: table.bounds.y1,
                    table,
                    band_rank: (false, 0),
                })
                .collect();
            let calls = std::cell::Cell::new(0);
            let placements = select(&mut blocks, parsed.pages.first(), false, || {
                calls.set(calls.get() + 1);
                table_rule_topology::page(&parsed, 0)
            });
            assert_eq!(calls.get(), grids);
            assert!(
                placements
                    .iter()
                    .all(|placement| placement.is_some() == (grids == 1))
            );
        }
    }

    /// 交差する横罫線の両側で分かれた外辺も、量子化誤差の範囲で連続して覆う。
    #[test]
    fn segmented_outer_edge_has_complete_coverage() {
        assert!(covered(0.0, 60.0, [(31.0, 60.0), (0.0, 29.0)].into_iter()));
        assert!(!covered(0.0, 60.0, [(0.0, 28.0), (31.0, 60.0)].into_iter()));
        assert!(!covered(0.0, 60.0, [(0.0, 29.0), (31.0, 58.0)].into_iter()));
    }

    /// 回転ページの左右に続く表を、間の実罫線を確認したときだけ同じ高さに置く。
    #[test]
    fn continued_tables_share_the_source_top_on_a_rotated_page() {
        use super::super::{
            ParsedBounds, infer_positioned_table_from_graphics, source_grid_selection_tests,
        };
        let mut parsed = source_grid_selection_tests::source();
        parsed.pages[0].width = 120.;
        parsed.pages[0].height = 500.;
        parsed.pages[0].rotation = 270;
        parsed
            .graphics
            .retain(|rule| super::super::is_vertical_line(&rule.bounds) || rule.bounds.y0 == 0.);
        let left = infer_positioned_table_from_graphics(&parsed, 0, &parsed.graphics).unwrap();
        let mut right = left.clone();
        right.bounds.x0 += 200.;
        right.bounds.x1 += 200.;
        let mut blocks = [left, right].map(|table| StructuredBlock::Table {
            order_index: 0,
            top_y: table.bounds.y1,
            table,
            band_rank: (false, 0),
        });
        let mut rules = parsed.graphics.clone();
        rules.extend(parsed.graphics.iter().cloned().map(|mut rule| {
            rule.bounds.x0 += 200.;
            rule.bounds.x1 += 200.;
            rule
        }));
        let without_divider = select(&mut blocks, parsed.pages.first(), false, || rules.clone());
        assert!(without_divider.iter().all(Option::is_none));
        rules.push(ParsedGraphicElement {
            page: 0,
            stroke_width: 0.5,
            dashed: false,
            bounds: ParsedBounds {
                x0: 180.,
                y0: 0.,
                x1: 180.,
                y1: 80.,
            },
        });
        let placed = select(&mut blocks, parsed.pages.first(), false, || rules);
        let [Some(a), Some(b)] = placed.as_slice() else {
            panic!("both sides of the divided source table should be placed");
        };
        assert_eq!(a.y, b.y);
        assert_eq!(b.x - a.x, 4000);
        assert_eq!(a.reserve, None);
        assert_eq!(b.reserve, Some(1600));
    }
}

/// 原本の上下左右を覆う実罫線があり、文字揃えだけから作った表ではないと確認する。
pub(super) fn framed(table: &PositionedTable, graphics: &[ParsedGraphicElement]) -> bool {
    let b = table.bounds;
    let valid = |g: &&ParsedGraphicElement| {
        let r = g.bounds;
        g.page == table.page
            && [r.x0, r.x1, r.y0, r.y1, g.stroke_width]
                .iter()
                .all(|v| v.is_finite())
            && g.stroke_width > 0.0
    };
    [b.y0, b.y1].iter().all(|y| {
        covered(
            b.x0,
            b.x1,
            graphics.iter().filter(valid).filter_map(|g| {
                let r = g.bounds;
                ((r.y0 - r.y1).abs() <= 0.01 && (r.y0 - y).abs() <= 1.0).then_some((r.x0, r.x1))
            }),
        )
    }) && [b.x0, b.x1].iter().all(|x| {
        covered(
            b.y0,
            b.y1,
            graphics.iter().filter(valid).filter_map(|g| {
                let r = g.bounds;
                ((r.x0 - r.x1).abs() <= 0.01 && (r.x0 - x).abs() <= 1.0).then_some((r.y0, r.y1))
            }),
        )
    })
}

/// 独立した罫線表の間を、両表の高さを覆う実線で分けた段か確認する。
pub(super) fn has_column_rule(
    left: &PositionedTable,
    right: &PositionedTable,
    graphics: &[ParsedGraphicElement],
) -> bool {
    let a = left.bounds;
    let b = right.bounds;
    graphics.iter().any(|graphic| {
        let line = graphic.bounds;
        let inset = graphic.stroke_width * 0.5 + 1.0;
        graphic.page == left.page
            && graphic.stroke_width.is_finite()
            && graphic.stroke_width > 0.0
            && !graphic.dashed
            && (line.x0 - line.x1).abs() <= 0.01
            && line.x0 >= a.x1 + inset
            && line.x1 <= b.x0 - inset
            && line.y0 <= a.y0.min(b.y0) + 1.0
            && line.y1 >= a.y1.max(b.y1) - 1.0
    })
}

/// 同じ高さの範囲を共有する表専用ページで、明示の段境界と各外枠を確認して浮動配置する。
fn staggered_column_placements<'a>(
    blocks: &mut [StructuredBlock],
    page: &ParsedPage,
    graphics: impl FnOnce() -> &'a [ParsedGraphicElement],
) -> Option<Vec<Option<Placement>>> {
    if blocks.len() < 2 {
        return None;
    }
    let mut tables: Vec<_> = blocks
        .iter()
        .map(|block| candidate(block, page))
        .collect::<Option<_>>()?;
    let tops = tables.iter().map(|table| table.bounds.y1);
    let top = tops.clone().fold(f32::NEG_INFINITY, f32::max);
    let lowest_top = tops.fold(f32::INFINITY, f32::min);
    let bottoms = tables.iter().map(|table| table.bounds.y0);
    let bottom = bottoms.clone().fold(f32::INFINITY, f32::min);
    let highest_bottom = bottoms.fold(f32::NEG_INFINITY, f32::max);
    if top - lowest_top <= 0.25 || lowest_top <= highest_bottom {
        return None;
    }
    tables.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
    let graphics = graphics();
    if !tables
        .windows(2)
        .all(|pair| has_column_rule(pair[0], pair[1], graphics))
        || !tables.iter().all(|table| framed(table, graphics))
    {
        return None;
    }
    let height = twips(top - bottom).filter(|height| *height > 0)?;
    let placements = tables
        .iter()
        .enumerate()
        .map(|(index, table)| {
            Some(Some(Placement {
                x: twips(table.bounds.x0)?,
                y: twips(page.height - table.bounds.y1)?,
                bottom,
                reserve: (index + 1 == tables.len()).then_some(height),
            }))
        })
        .collect::<Option<Vec<_>>>()?;
    blocks.sort_by(|a, b| {
        let x = |block| candidate(block, page).map(|table| table.bounds.x0);
        x(a).unwrap_or(0.0).total_cmp(&x(b).unwrap_or(0.0))
    });
    Some(placements)
}

/// 段組み・回転・交差する本文や画像を避け、横に離れた連続表の組だけを選ぶ。
pub(super) fn select(
    blocks: &mut [StructuredBlock],
    page: Option<&ParsedPage>,
    columned: bool,
    graphics: impl FnOnce() -> Vec<ParsedGraphicElement>,
) -> Vec<Option<Placement>> {
    if let Some(page) =
        page.filter(|page| !columned && matches!(page.rotation.rem_euclid(360), 90 | 270))
    {
        return continued_pairs(blocks, page, graphics);
    }
    let graphics = std::cell::LazyCell::new(graphics);
    let mut result = vec![None; blocks.len()];
    let Some(page) = page.filter(|p| {
        !columned
            && p.rotation == 0
            && p.width.is_finite()
            && p.height.is_finite()
            && p.width > 0.0
            && p.height > 0.0
    }) else {
        return result;
    };
    if let Some(placements) = staggered_column_placements(blocks, page, || graphics.as_slice()) {
        return placements;
    }
    let mut start = 0;
    while start < blocks.len() {
        let Some(first) = candidate(&blocks[start], page) else {
            start += 1;
            continue;
        };
        let top = first.bounds.y1;
        let end = start
            + blocks[start..]
                .iter()
                .take_while(|b| {
                    candidate(b, page).is_some_and(|t| (t.bounds.y1 - top).abs() <= 0.25)
                })
                .count();
        if end - start < 2 {
            start = end;
            continue;
        }
        let mut tables: Vec<_> = blocks[start..end]
            .iter()
            .map(|b| candidate(b, page).unwrap())
            .collect();
        tables.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
        let bottom = tables
            .iter()
            .map(|t| t.bounds.y0)
            .fold(f32::INFINITY, f32::min);
        let overlap = tables
            .windows(2)
            .any(|p| p[0].bounds.x1 + 2.0 > p[1].bounds.x0);
        let obstructed = blocks.iter().enumerate().any(|(i, b)| {
            if (start..end).contains(&i) {
                return false;
            }
            match b {
                StructuredBlock::Paragraph { line, .. } => {
                    line.top_y >= bottom && line.top_y <= top
                }
                StructuredBlock::Image { image, .. } => {
                    image.bounds.y0 < top && image.bounds.y1 > bottom
                }
                StructuredBlock::Table { table, .. } => {
                    table.bounds.y0 < top && table.bounds.y1 > bottom
                }
            }
        });
        if !overlap
            && !obstructed
            && tables.iter().all(|t| framed(t, &graphics))
            && tables.iter().all(|t| twips(t.bounds.x0).is_some())
            && let (Some(y), Some(height)) = (twips(page.height - top), twips(top - bottom))
            && height > 0
        {
            for i in start..end {
                if let Some(x) = twips(candidate(&blocks[i], page).unwrap().bounds.x0) {
                    result[i] = Some(Placement {
                        x,
                        y,
                        bottom,
                        reserve: (i + 1 == end).then_some(height),
                    });
                }
            }
        }
        start = end;
    }
    result
}

/// 横長ページの同じ高さにある継続表を、原本の段境界で照合して並べる。
fn continued_pairs(
    blocks: &[StructuredBlock],
    page: &ParsedPage,
    graphics: impl FnOnce() -> Vec<ParsedGraphicElement>,
) -> Vec<Option<Placement>> {
    let mut result = vec![None; blocks.len()];
    let (width, height) = super::parsed_page_display_size_points(page);
    let graphics = std::cell::LazyCell::new(graphics);
    let continued = |table: &PositionedTable| {
        table.row_heights_are_minimums
            && table.table.row_count() == 1
            && table.column_widths_twips.len() >= 2
            && table.nested_tables.is_empty()
            && super::landscape_positioned_page::inside_page(table.bounds, width, height)
    };
    for (index, pair) in blocks.windows(2).enumerate() {
        let [
            StructuredBlock::Table { table: first, .. },
            StructuredBlock::Table { table: second, .. },
        ] = pair
        else {
            continue;
        };
        let (a, b) = (first.bounds, second.bounds);
        if result[index].is_some()
            || !continued(first)
            || !continued(second)
            || (a.y0 - b.y0).abs() > 1.
            || (a.y1 - b.y1).abs() > 1.
        {
            continue;
        }
        let (left, right) = if a.x0 < b.x0 {
            (first, second)
        } else {
            (second, first)
        };
        if !has_column_rule(left, right, &graphics) {
            continue;
        }
        let top = a.y1.max(b.y1);
        let bottom = a.y0.min(b.y0);
        // 両表の高さで本文や他の表が流れる場合は、用紙固定の配置へ移さない。
        if blocks.iter().enumerate().any(|(other, block)| {
            if (index..=index + 1).contains(&other) {
                return false;
            }
            match block {
                StructuredBlock::Paragraph { line, .. } => {
                    line.top_y > bottom + 1.
                        && line.top_y - super::structured_line_max_font_size(line) < top - 1.
                }
                StructuredBlock::Table { table, .. } => {
                    table.bounds.y0 < top - 1. && table.bounds.y1 > bottom + 1.
                }
                StructuredBlock::Image { image, .. } => {
                    image.bounds.y0 < top - 1. && image.bounds.y1 > bottom + 1.
                }
            }
        }) {
            continue;
        }
        let (Some(first_x), Some(second_x), Some(y), Some(reserve)) = (
            twips(a.x0),
            twips(b.x0),
            twips(height - top),
            twips(top - bottom),
        ) else {
            continue;
        };
        result[index] = Some(Placement {
            x: first_x,
            y,
            bottom,
            reserve: None,
        });
        result[index + 1] = Some(Placement {
            x: second_x,
            y,
            bottom,
            reserve: Some(reserve),
        });
    }
    result
}

impl Placement {
    /// セルと行列は変更せず、ページ原点から測った位置を付ける。
    pub(super) fn table(self, table: Table) -> Table {
        table.position(
            TablePositionProperty::new()
                .vertical_anchor("page")
                .horizontal_anchor("page")
                .position_x(self.x)
                .position_y(self.y)
                .left_from_text(0)
                .right_from_text(0),
        )
    }

    /// 後続本文や表が横へ回り込まないよう、一組の原本高を一度だけ確保する。
    pub(super) fn reservation(self) -> Option<Paragraph> {
        Some(
            Paragraph::new().line_spacing(super::native_line_pitch::spacing_twips(
                self.reserve?,
                0,
                0,
            )?),
        )
    }
}
