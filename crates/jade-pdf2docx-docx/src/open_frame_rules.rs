//! 横長のページで、どの表にもならなかった囲みと格子の罫線を選ぶ。
//!
//! 官報の横長のページには、ページの上下の端で切れて次のページへ続く囲み（官報 1036 の財務諸表の注記、
//! 1050 の計算の方法の囲み）や、中に別の表を並べた大きな外枠（1112・1196 の様式）がある。囲みの中は段の
//! 本文として組むので、表の罫線としては残らない。横長のページの本文は原本の高さに組むので、これらの罫線は
//! 用紙の原本の位置に線で引く。表がセルの辺として引く部分と、表の中の横の線は除く。

use crate::page_frame_rules::{AxisRule, lines_of};
use crate::{
    ParsedDocument, ParsedPage, PositionedTable, normalized_bounds, page_cut_frame,
    parsed_page_display_size_points,
};

/// 直交する罫線が接しているとみなす距離（pt）。
const CONTACT_PT: f32 = 1.5;
/// 囲みの上下の辺とみなす横罫線の長さの下限（pt）。短い線は字の下線や図の一部。
const MIN_SIDE_PT: f32 = 100.0;
/// 行の罫線の無い表とみなす、同じ高さに並ぶ列の線の数の下限。
const MIN_COLUMNS: usize = 3;
/// 表の範囲を除いた残りを線として引く長さの下限（pt）。これより短い残りは、表の辺とのずれ。
const MIN_REST_PT: f32 = 8.0;
/// 1 ページで囲みを探す罫線の数の上限。これより多いページは図面で、囲みは様式の図として扱う。
const MAX_RULES: usize = 2_000;

/// 囲みと格子の罫線（表示の座標）。
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct OpenFrameRules {
    /// 縦の線。
    pub(crate) upright: Vec<AxisRule>,
    /// 横の線。
    pub(crate) level: Vec<AxisRule>,
}

impl OpenFrameRules {
    /// 引く線が無いか。
    pub(crate) fn is_empty(&self) -> bool {
        self.upright.is_empty() && self.level.is_empty()
    }

    /// 表 `tables` がセルの辺として描く部分と、表の中の横の線を除く。
    pub(crate) fn subtract_tables<'a>(
        &mut self,
        tables: impl Iterator<Item = &'a PositionedTable>,
    ) {
        let (mut upright, mut level) = (Vec::new(), Vec::new());
        let mut pending = tables.collect::<Vec<_>>();
        while let Some(table) = pending.pop() {
            pending.extend(&table.nested_tables);
            drawn_by(table, &mut upright, &mut level);
        }
        self.upright = outside(&self.upright, upright);
        self.level = outside(&self.level, level);
    }
}

/// 表が描く辺。罫線と同じ向きに、位置の範囲 `at` と、線に沿った範囲 `along`。
#[derive(Debug, Clone, Copy)]
struct Drawn {
    /// 位置の範囲（一本の辺なら両端が同じ）。
    at: (f32, f32),
    /// 線に沿った範囲。
    along: (f32, f32),
}

/// 表 `table` が描く縦の辺を `upright` へ、横の辺を `level` へ加える。
///
/// 表の範囲の中でも、セルの側線を引かない行がある（官報 1196 の、本文の行ごとに分けた改正表）。行と
/// 列の境が分からない表は、範囲の全体を描くとみなす。横の辺は、いつも範囲の全体を描くとみなす。表の行は
/// 原本の高さから少しずれるので、用紙の位置に引く横の線は字を横切る（官報 1176）。
fn drawn_by(table: &PositionedTable, upright: &mut Vec<Drawn>, level: &mut Vec<Drawn>) {
    let b = normalized_bounds(table.bounds);
    level.push(Drawn {
        at: (b.y0, b.y1),
        along: (b.x0, b.x1),
    });
    let modeled = table
        .docx_table
        .as_ref()
        .zip(edges(table))
        .filter(|(model, (_, ys))| model.rows.len() + 1 == ys.len());
    let Some((model, (xs, ys))) = modeled else {
        upright.push(Drawn {
            at: (b.x0, b.x1),
            along: (b.y0, b.y1),
        });
        return;
    };
    for (row, heights) in model.rows.iter().zip(ys.windows(2)) {
        let along = (heights[1], heights[0]);
        let mut column = 0;
        for cell in row {
            let end = (column + cell.grid_span.max(1)).min(xs.len() - 1);
            let (left, right) = (xs[column], xs[end]);
            column = end;
            let sides = cell.borders.map_or([true; 2], |b| [b.left, b.right]);
            for at in [left, right]
                .into_iter()
                .zip(sides)
                .filter_map(|(at, drawn)| drawn.then_some(at))
            {
                upright.push(Drawn {
                    at: (at, at),
                    along,
                });
            }
        }
    }
}

/// 表 `table` の列の境の x（左から）と行の境の y（上から）。行の高さの和が範囲と合わない表は `None`。
fn edges(table: &PositionedTable) -> Option<(Vec<f32>, Vec<f32>)> {
    if let Some(grid) = &table.source_rule_grid {
        return Some((grid.xs.clone(), grid.ys.iter().rev().copied().collect()));
    }
    let b = normalized_bounds(table.bounds);
    let mut xs = vec![b.x0];
    for &width in &table.column_widths_twips {
        xs.push(xs[xs.len() - 1] + width as f32 / 20.0);
    }
    let mut ys = vec![b.y1];
    for &height in &table.row_heights_twips {
        ys.push(ys[ys.len() - 1] - height / 20.0);
    }
    let fits = |edge: f32, end: f32| (edge - end).abs() <= 2.0 * CONTACT_PT;
    (fits(xs[xs.len() - 1], b.x1) && fits(ys[ys.len() - 1], b.y0)).then_some((xs, ys))
}

/// 横長のページ `page` の、囲みか格子をなす罫線。`drawn` は別に描く罫線（ページの縁・段の境）か。
pub(crate) fn select(
    parsed: &ParsedDocument,
    page: &ParsedPage,
    drawn: impl Fn(&AxisRule) -> bool,
) -> OpenFrameRules {
    let (width, height) = parsed_page_display_size_points(page);
    if width <= height {
        return OpenFrameRules::default();
    }
    let graphics = page_cut_frame::without_clipped_ends(
        parsed
            .graphics
            .iter()
            .filter(|graphic| graphic.page == page.page_number && !graphic.dashed)
            .cloned()
            .collect(),
        height,
    );
    let level = lines_of(graphics.iter(), false);
    let upright = lines_of(graphics.iter(), true);
    if upright.len() + level.len() > MAX_RULES {
        return OpenFrameRules::default();
    }
    let ends = page_cut_frame::page_frame(&graphics, height);
    let columns = bare_columns(&upright, ends, &drawn);
    let bare = upright
        .iter()
        .zip(&columns)
        .filter_map(|(rule, &column)| column.then_some(*rule))
        .collect::<Vec<_>>();
    let framed = framed(&upright, &level);
    let (uprights, levels) = framed.split_at(upright.len());
    OpenFrameRules {
        upright: upright
            .iter()
            .zip(uprights)
            .zip(&columns)
            .flat_map(|((rule, &framed), &column)| {
                if column {
                    return vec![*rule];
                }
                if !framed {
                    return Vec::new();
                }
                split_at_bare_end(rule, &bare, &level)
                    .unwrap_or_else(|| visible_part(rule, &level, ends).into_iter().collect())
            })
            .filter(|rule| !drawn(rule))
            .collect(),
        level: level
            .iter()
            .zip(levels)
            .filter(|&(rule, &framed)| (framed || between(rule, &bare)) && !drawn(rule))
            .map(|(rule, _)| *rule)
            .collect(),
    }
}

/// 縦の線 `upright` ごとに、紙面の枠の端 `ends` から同じ高さまで [`MIN_COLUMNS`] 本以上並ぶ、行の罫線の
/// 無い表（官報 0326 の右下の貸借対照表の続き）の列の線か。段の境など別に描く線 `drawn` は数えない。
fn bare_columns(
    upright: &[AxisRule],
    ends: Option<(f32, f32)>,
    drawn: impl Fn(&AxisRule) -> bool,
) -> Vec<bool> {
    let Some((low, high)) = ends else {
        return vec![false; upright.len()];
    };
    let key = |rule: &AxisRule| {
        let long = rule.to - rule.from >= MIN_SIDE_PT;
        let cut = (rule.from - low).abs() <= CONTACT_PT || (rule.to - high).abs() <= CONTACT_PT;
        (long && cut && !drawn(rule)).then(|| (rule.from.round() as i32, rule.to.round() as i32))
    };
    let mut counts = std::collections::BTreeMap::new();
    for span in upright.iter().filter_map(key) {
        *counts.entry(span).or_insert(0) += 1;
    }
    upright
        .iter()
        .map(|rule| key(rule).is_some_and(|span| counts[&span] >= MIN_COLUMNS))
        .collect()
}

/// 囲みの縦の線 `rule` を、列の線 `bare` と同じ端までの部分と、横の線 `level` で閉じた残りに分ける。
///
/// 解析結果は、列の線と、同じ位置に続く別の表の辺を一本にまとめる（官報 0694 の左端の線。二つの間の
/// 空きは切り抜きで隠れている）。残りが横の線の間に閉じていなければ、続いた一本の線なので `None`。
fn split_at_bare_end(
    rule: &AxisRule,
    bare: &[AxisRule],
    level: &[AxisRule],
) -> Option<Vec<AxisRule>> {
    bare.iter().find_map(|column| {
        let (low, high) = (column.from - rule.from, rule.to - column.to);
        let rest = if high.abs() <= CONTACT_PT && low >= MIN_REST_PT {
            rule.between(rule.from, column.from)
        } else if low.abs() <= CONTACT_PT && high >= MIN_REST_PT {
            rule.between(column.to, rule.to)
        } else {
            return None;
        };
        let closed = visible_part(&rest, level, None)?;
        let gap = (column.from - closed.to).max(closed.from - column.to);
        (gap >= MIN_REST_PT).then(|| vec![rule.between(column.from, column.to), closed])
    })
}

/// 横の線 `rule` の両端が、列の線 `bare` に接するか（官報 0694 の、小計の上の短い線）。
fn between(rule: &AxisRule, bare: &[AxisRule]) -> bool {
    let touches = |end: f32| {
        bare.iter().any(|column| {
            (column.at - end).abs() <= CONTACT_PT
                && column.from - CONTACT_PT <= rule.at
                && rule.at <= column.to + CONTACT_PT
        })
    };
    touches(rule.from) && touches(rule.to)
}

/// 縦の線 `rule` の、両端が横の線 `level` に接するか紙面の枠の端 `ends` に届く部分。
///
/// 解析結果は、切り抜きで隠れた先が他の罫線をまたがない線を元の長さのまま持つ（官報 1242 の左上の表の
/// 縦の線は、下端の行から 70pt 下まで続く）。囲みと格子の線は横の線か枠の端で終わるので、その先は
/// 原本で見えない。
fn visible_part(rule: &AxisRule, level: &[AxisRule], ends: Option<(f32, f32)>) -> Option<AxisRule> {
    let first = level.partition_point(|side| side.at < rule.from - CONTACT_PT);
    let stops = level[first..]
        .iter()
        .take_while(|side| side.at <= rule.to + CONTACT_PT)
        .filter(|side| side.from - CONTACT_PT <= rule.at && rule.at <= side.to + CONTACT_PT)
        .map(|side| side.at)
        .collect::<Vec<_>>();
    let (&lowest, &highest) = (stops.first()?, stops.last()?);
    let at_end =
        |value: f32, end: Option<f32>| end.is_some_and(|end| (value - end).abs() <= CONTACT_PT);
    let from = if at_end(rule.from, ends.map(|ends| ends.0)) {
        rule.from
    } else {
        lowest.max(rule.from)
    };
    let to = if at_end(rule.to, ends.map(|ends| ends.1)) {
        rule.to
    } else {
        highest.min(rule.to)
    };
    (to > from).then(|| rule.between(from, to))
}

/// 縦の線 `upright` と横の線 `level`（どちらも位置の順）ごとに、二本以上の縦の線が接する
/// [`MIN_SIDE_PT`] 以上の横の線とつながっているか。縦の線、横の線の順に返す。
fn framed(upright: &[AxisRule], level: &[AxisRule]) -> Vec<bool> {
    let mut parents = (0..upright.len() + level.len()).collect::<Vec<_>>();
    let mut sides = Vec::new();
    for (index, side) in level.iter().enumerate() {
        let node = upright.len() + index;
        let first = upright.partition_point(|rule| rule.at < side.from - CONTACT_PT);
        let mut touching = 0;
        for (offset, rule) in upright[first..].iter().enumerate() {
            if rule.at > side.to + CONTACT_PT {
                break;
            }
            if rule.from - CONTACT_PT <= side.at && side.at <= rule.to + CONTACT_PT {
                touching += 1;
                let (a, b) = (root(&mut parents, first + offset), root(&mut parents, node));
                parents[a] = b;
            }
        }
        if touching >= 2 && side.to - side.from >= MIN_SIDE_PT {
            sides.push(node);
        }
    }
    let roots = sides
        .into_iter()
        .map(|node| root(&mut parents, node))
        .collect::<std::collections::BTreeSet<_>>();
    (0..parents.len())
        .map(|node| roots.contains(&root(&mut parents, node)))
        .collect()
}

/// つながりの代表を返し、たどった道を縮める。
fn root(parents: &mut [usize], mut node: usize) -> usize {
    while parents[node] != node {
        parents[node] = parents[parents[node]];
        node = parents[node];
    }
    node
}

/// 罫線 `rules` の、同じ向きの辺 `drawn` が覆わない部分。
fn outside(rules: &[AxisRule], mut drawn: Vec<Drawn>) -> Vec<AxisRule> {
    drawn.sort_by(|a, b| a.along.0.total_cmp(&b.along.0));
    let mut rest = Vec::new();
    for rule in rules {
        let covered = drawn
            .iter()
            .filter(|side| (side.at.0 - CONTACT_PT..=side.at.1 + CONTACT_PT).contains(&rule.at))
            .map(|side| (side.along.0 - CONTACT_PT, side.along.1 + CONTACT_PT));
        let mut from = rule.from;
        for (start, end) in covered.chain([(rule.to, rule.to)]) {
            if start.min(rule.to) - from >= MIN_REST_PT {
                rest.push(rule.between(from, start.min(rule.to)));
            }
            from = from.max(end);
        }
    }
    rest
}

#[cfg(test)]
#[path = "open_frame_rules_tests.rs"]
mod tests;
