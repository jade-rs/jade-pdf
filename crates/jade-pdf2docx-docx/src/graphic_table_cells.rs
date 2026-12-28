//! 欠けた辺を補わず、部分罫線を表現できる矩形のセル所有へ分割する。
use super::*;

/// 幾何推定の根拠に合わせて、セル結合と罫線書式を指定する。
pub(super) struct Options<'a> {
    /// 縦境界のない隣接セルの横結合を許す。
    pub(super) allow_horizontal_merges: bool,
    /// 原本に罫線がない見出し列を別セルとして保つ。
    pub(super) unruled_labels: bool,
    /// 共通基線で独立を確認した各行と、最上段の横結合を保つ。
    pub(super) open_side_rows: bool,
    /// 一つの論理境界へまとめた二重罫線。
    pub(super) doubles: &'a double_table_rules::DoubleRules,
    /// 各セルに割り当てた字の外接矩形（行・列の順）。空なら字の位置を使わない。
    pub(super) text_bounds: &'a [Vec<Option<ParsedBounds>>],
}

/// セル境界で使う向きと固定座標の順に並べた原本罫線。
struct BoundaryRules<'a> {
    /// 水平・垂直の順で、各方向の整数座標を小さい順に持つ。
    sorted: Vec<((bool, i32), &'a ParsedGraphicElement)>,
}

impl<'a> BoundaryRules<'a> {
    /// 実際の辺を判定するものと同じ投影で、一候補表の罫線を索引化する。
    fn new(graphics: &'a [ParsedGraphicElement]) -> Self {
        let mut sorted = graphics
            .iter()
            .filter_map(|graphic| {
                let bounds = normalized_bounds(graphic.bounds);
                let key = if is_horizontal_line(&bounds) {
                    (false, bounds.y0.round() as i32)
                } else if is_vertical_line(&bounds) {
                    (true, bounds.x0.round() as i32)
                } else {
                    return None;
                };
                Some((key, graphic))
            })
            .collect::<Vec<_>>();
        sorted.sort_unstable_by_key(|(key, _)| *key);
        Self { sorted }
    }

    /// 既存の1ptの座標許容範囲にある罫線だけを返す。
    fn near(
        &self,
        vertical: bool,
        fixed: i32,
    ) -> impl Iterator<Item = &'a ParsedGraphicElement> + '_ {
        let first = (vertical, fixed.saturating_sub(1));
        let last = (vertical, fixed.saturating_add(1));
        let offset = self.sorted.partition_point(|(key, _)| *key < first);
        self.sorted[offset..]
            .iter()
            .take_while(move |(key, _)| *key <= last)
            .map(|(_, graphic)| *graphic)
    }

    /// 指定した行区間を覆う縦罫線があるかを返す。
    fn vertical(&self, x: i32, bottom: i32, top: i32) -> bool {
        has_vertical_boundary_in_band(self.near(true, x), x, bottom, top)
    }

    /// 指定した列区間を覆う横罫線があるかを返す。
    fn horizontal(&self, y: i32, left: i32, right: i32) -> bool {
        has_horizontal_boundary_in_column_band(self.near(false, y), y, left, right)
    }
}

/// 元の行の矩形範囲を作り、本文から列を確認した場合は空欄も列単位で保つ。
pub(super) fn model(
    graphics: &[ParsedGraphicElement],
    xs: &[i32],
    ys: &[i32],
    cells: &[Vec<String>],
    underlines: &[Vec<Option<TextUnderline>>],
    options: Options<'_>,
) -> Option<DocxTableModel> {
    let Options {
        allow_horizontal_merges,
        unruled_labels,
        open_side_rows,
        doubles,
        text_bounds,
    } = options;
    if cells.is_empty()
        || cells.len().checked_add(1)? != ys.len()
        || xs.len() < 2
        || xs.windows(2).any(|p| p[0] >= p[1])
        || ys.windows(2).any(|p| p[0] >= p[1])
        || cells.iter().any(|r| r.len() + 1 != xs.len())
    {
        return None;
    }
    let size = table_border_size_for_pdf_rule(table_rule_stroke_width(graphics, xs, ys));
    let has_dashes = graphics.iter().any(|graphic| graphic.dashed);
    let rules = BoundaryRules::new(graphics);
    let mut needed = false;
    let mut rows = Vec::with_capacity(cells.len());
    for (ri, row) in cells.iter().enumerate() {
        let band = ys.len() - 2 - ri;
        let bottom = ys[band];
        let top = ys[band + 1];
        let mut col = 0;
        let mut output = Vec::new();
        while col < row.len() {
            let mut span = 1;
            let mut text = row[col].clone();
            let mut line = underlines
                .get(ri)
                .and_then(|r| r.get(col))
                .copied()
                .flatten();
            while allow_horizontal_merges
                && col + span < row.len()
                && !rules.vertical(xs[col + span], bottom, top)
                && (open_side_rows && ri == 0
                    || should_merge_across_missing_vertical_boundary(row, col, span)
                    || text_crosses_boundary(text_bounds.get(ri), col, span, xs[col + span]))
                && uniform_horizontal(&rules, xs, top, col, span + 1)
                && uniform_horizontal(&rules, xs, bottom, col, span + 1)
            {
                line = line.max(
                    underlines
                        .get(ri)
                        .and_then(|r| r.get(col + span))
                        .copied()
                        .flatten(),
                );
                if !row[col + span].trim().is_empty() {
                    if !text.trim().is_empty() {
                        text.push(' ');
                    }
                    text.push_str(row[col + span].trim());
                }
                span += 1;
            }
            // 横結合の上下は全小区間で同じと検証済み。接した複数線分も一つの辺として保つ。
            let borders = DocxCellBorders {
                diagonal_tl2br: None,
                diagonal_tr2bl: None,
                top: rules.horizontal(top, xs[col], xs[col + 1]),
                bottom: rules.horizontal(bottom, xs[col], xs[col + 1]),
                left: rules.vertical(xs[col], bottom, top),
                right: rules.vertical(xs[col + span], bottom, top),
                size_eighths_pt: size,
                source_side_sizes: [None; 4],
                source_side_doubles: [
                    doubles.size(false, top, xs[col], xs[col + span]),
                    doubles.size(true, xs[col], bottom, top),
                    doubles.size(false, bottom, xs[col], xs[col + span]),
                    doubles.size(true, xs[col + span], bottom, top),
                ],
                source_side_dashes: if has_dashes {
                    [
                        dashed_edge(&rules, false, top, xs[col], xs[col + span]),
                        dashed_edge(&rules, true, xs[col], bottom, top),
                        dashed_edge(&rules, false, bottom, xs[col], xs[col + span]),
                        dashed_edge(&rules, true, xs[col + span], bottom, top),
                    ]
                } else {
                    [false; 4]
                },
            };
            needed |= span > 1
                || !borders.top
                || !borders.bottom
                || !borders.left
                || !borders.right
                || borders.source_side_dashes.iter().any(|dashed| *dashed)
                || borders.source_side_doubles.iter().any(Option::is_some);
            output.push(DocxTableCellModel {
                text,
                underline: line.map(cell_underline::CellUnderline::Whole),
                alignment: ParagraphAlignment::Left,
                grid_span: span,
                vertical_merge: None,
                width_twips: None,
                borders: Some(borders),
            });
            col += span;
        }
        rows.push(output);
    }
    // 直前の行の同一範囲だけを接続する。T/L字の領域を単一の非矩形結合へ広げない。
    let mut previous = BTreeMap::<(usize, usize), (usize, usize)>::new();
    for ri in 0..rows.len() {
        let mut current = BTreeMap::new();
        let mut col = 0;
        for ci in 0..rows[ri].len() {
            let span = rows[ri][ci].grid_span;
            let key = (col, span);
            let owner = previous.get(&key).copied().filter(|(root, cell)| {
                if open_side_rows || unruled_labels && col == 0 {
                    return false;
                }
                let a = rows[*root][*cell].borders.expect("source borders assigned");
                let b = rows[ri][ci].borders.expect("source borders assigned");
                // 横結合時に境界の有無はspan全体で一致することを確認済み。
                a.left == b.left && a.right == b.right && !b.top
            });
            let owner = if let Some((root, cell)) = owner {
                let text = std::mem::take(&mut rows[ri][ci].text);
                let underline = rows[ri][ci].underline.clone();
                let continuation_borders = rows[ri][ci].borders.expect("source borders assigned");
                rows[ri][ci].vertical_merge = Some(DocxVerticalMerge::Continue);
                let restart = &mut rows[root][cell];
                if !text.is_empty() {
                    if !restart.text.is_empty() {
                        restart.text.push('\n');
                    }
                    restart.text.push_str(&text);
                }
                restart.underline = cell_underline::CellUnderline::widen(
                    restart.underline.take(),
                    underline
                        .as_ref()
                        .and_then(cell_underline::CellUnderline::line),
                );
                restart.vertical_merge = Some(DocxVerticalMerge::Restart);
                let borders = restart.borders.as_mut().expect("source borders assigned");
                borders.bottom = continuation_borders.bottom;
                borders.source_side_dashes[1] &= continuation_borders.source_side_dashes[1];
                borders.source_side_dashes[2] = continuation_borders.source_side_dashes[2];
                borders.source_side_dashes[3] &= continuation_borders.source_side_dashes[3];
                borders.source_side_doubles[2] = continuation_borders.source_side_doubles[2];
                for side in [1, 3] {
                    if borders.source_side_doubles[side]
                        != continuation_borders.source_side_doubles[side]
                    {
                        borders.source_side_doubles[side] = None;
                    }
                }
                needed = true;
                (root, cell)
            } else {
                (ri, ci)
            };
            current.insert(key, owner);
            col += span;
        }
        previous = current;
    }
    needed.then_some(DocxTableModel { rows })
}

/// 行 `row` の `col` から `span` 個のセルの字か、次のセルの字が、列の境目 `x` を
/// [`CROSSING_TEXT_PT`] より深くまたぐか（罫線の無い境目をまたぐ字は 1 つのセルの字）。
fn text_crosses_boundary(
    row: Option<&Vec<Option<ParsedBounds>>>,
    col: usize,
    span: usize,
    x: i32,
) -> bool {
    let Some(row) = row else {
        return false;
    };
    let x = x as f32;
    let before = row[col..col + span]
        .iter()
        .flatten()
        .any(|bounds| bounds.x1 > x + CROSSING_TEXT_PT);
    let after = row
        .get(col + span)
        .copied()
        .flatten()
        .is_some_and(|bounds| bounds.x0 < x - CROSSING_TEXT_PT);
    before || after
}

/// 列の境目をまたぐとみる字のはみ出しの最小の深さ（pt）。
const CROSSING_TEXT_PT: f32 = 2.0;

/// 全辺を覆う破線があり、同じ辺の内部に実線が重ならない場合だけ破線にする。
fn dashed_edge(
    rules: &BoundaryRules<'_>,
    vertical: bool,
    fixed: i32,
    start: i32,
    end: i32,
) -> bool {
    let mut covered = false;
    for graphic in rules.near(vertical, fixed) {
        let b = normalized_bounds(graphic.bounds);
        let (from, to) = if vertical { (b.y0, b.y1) } else { (b.x0, b.x1) };
        let (from, to) = (from.round() as i32, to.round() as i32);
        if from >= end || to <= start {
            continue;
        }
        if !graphic.dashed {
            return false;
        }
        covered |= from <= start.saturating_add(TABLE_RULE_JOIN_TOLERANCE_PT)
            && to >= end.saturating_sub(TABLE_RULE_JOIN_TOLERANCE_PT);
    }
    covered
}

/// 結合後の辺に部分罫線を隠さないよう、元の各小区間の有無が同じことを確認する。
fn uniform_horizontal(
    rules: &BoundaryRules<'_>,
    xs: &[i32],
    y: i32,
    col: usize,
    span: usize,
) -> bool {
    let first = rules.horizontal(y, xs[col], xs[col + 1]);
    (col + 1..col + span).all(|c| rules.horizontal(y, xs[c], xs[c + 1]) == first)
}

#[cfg(test)]
thread_local! {
    /// セル辺を調べるときに訪問した原本罫線の数。
    pub(super) static BOUNDARY_RULE_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 長い完全gridでは、各セル辺の判定を近くの罫線だけで済ませる。
    #[test]
    fn cell_edges_use_only_neighboring_rules() {
        let xs = [0, 100, 200];
        let ys = (0..=200).map(|index| index * 15).collect::<Vec<_>>();
        let top = *ys.last().unwrap() as f32;
        let horizontal = ys.iter().map(|y| ParsedBounds {
            x0: 0.,
            y0: *y as f32,
            x1: 200.,
            y1: *y as f32,
        });
        let vertical = xs.iter().map(|x| ParsedBounds {
            x0: *x as f32,
            y0: 0.,
            x1: *x as f32,
            y1: top,
        });
        let graphics = horizontal
            .chain(vertical)
            .map(|bounds| ParsedGraphicElement {
                dashed: false,
                page: 0,
                bounds,
                stroke_width: 0.5,
            })
            .collect::<Vec<_>>();
        let cells = vec![vec!["Left".into(), "Right".into()]; ys.len() - 1];
        BOUNDARY_RULE_VISITS.with(|visits| visits.set(0));
        assert!(
            model(
                &graphics,
                &xs,
                &ys,
                &cells,
                &[],
                Options {
                    allow_horizontal_merges: true,
                    unruled_labels: false,
                    open_side_rows: false,
                    doubles: &double_table_rules::DoubleRules::default(),
                    text_bounds: &[],
                }
            )
            .is_none()
        );
        let visits = BOUNDARY_RULE_VISITS.with(std::cell::Cell::get);
        assert!(
            visits <= 16 * cells.len(),
            "visited {visits} rules for {} rows",
            cells.len()
        );
    }

    /// 官報 1059: 列の罫線の通らない行の「［121～219　略］」は、字が列の境目をまたぐので、
    /// 両方の欄に字があっても 1 つのセルに結合する（狭い番号の欄で折り返さない）。
    #[test]
    fn text_crossing_a_missing_column_rule_merges_the_row() {
        let xs = [0, 30, 200];
        let ys = [0, 20, 120];
        let rule = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            dashed: false,
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.5,
        };
        // 番号の欄の縦罫線は上の行だけに引かれる。
        let graphics = vec![
            rule(0., 0., 200., 0.),
            rule(0., 20., 200., 20.),
            rule(0., 120., 200., 120.),
            rule(0., 0., 0., 120.),
            rule(200., 0., 200., 120.),
            rule(30., 20., 30., 120.),
        ];
        let cells = vec![
            vec!["120".into(), "削除".into()],
            vec!["［121～219".into(), "略］".into()],
        ];
        let bounds = |x0: f32, x1: f32, y0: f32| {
            Some(ParsedBounds {
                x0,
                y0,
                x1,
                y1: y0 + 8.,
            })
        };
        let text_bounds = vec![
            vec![bounds(5., 20., 60.), bounds(40., 56., 60.)],
            vec![bounds(5., 45., 6.), bounds(53., 69., 6.)],
        ];
        let modeled = model(
            &graphics,
            &xs,
            &ys,
            &cells,
            &[],
            Options {
                allow_horizontal_merges: true,
                unruled_labels: false,
                open_side_rows: false,
                doubles: &double_table_rules::DoubleRules::default(),
                text_bounds: &text_bounds,
            },
        )
        .expect("missing rule needs a model");
        assert_eq!(modeled.rows[0].len(), 2);
        assert_eq!(modeled.rows[1].len(), 1);
        assert_eq!(modeled.rows[1][0].grid_span, 2);
        assert_eq!(modeled.rows[1][0].text, "［121～219 略］");
    }
}
