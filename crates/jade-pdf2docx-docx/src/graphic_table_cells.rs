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
    /// 本文縦線が一本の表で、見出しと注番号の原本座標を照合できる場合だけ渡す。
    pub(super) source_header_notes: Option<&'a [Vec<Vec<ParsedTextElement>>]>,
    /// 一つの論理境界へまとめた二重罫線。
    pub(super) doubles: &'a double_table_rules::DoubleRules,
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
    underlines: &[Vec<bool>],
    options: Options<'_>,
) -> Option<DocxTableModel> {
    let Options {
        allow_horizontal_merges,
        unruled_labels,
        open_side_rows,
        source_header_notes,
        doubles,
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
            let mut underlined = underlines
                .get(ri)
                .and_then(|r| r.get(col))
                .copied()
                .unwrap_or(false);
            while allow_horizontal_merges
                && col + span < row.len()
                && !rules.vertical(xs[col + span], bottom, top)
                && (open_side_rows && ri == 0
                    || should_merge_across_missing_vertical_boundary(row, col, span)
                    || source_header_notes
                        .and_then(|source| source.get(ri))
                        .is_some_and(|source| {
                            joins_source_header_note(
                                &rules,
                                xs,
                                source,
                                col..col + span,
                                bottom,
                                top,
                            )
                        }))
                && uniform_horizontal(&rules, xs, top, col, span + 1)
                && uniform_horizontal(&rules, xs, bottom, col, span + 1)
            {
                underlined |= underlines
                    .get(ri)
                    .and_then(|r| r.get(col + span))
                    .copied()
                    .unwrap_or(false);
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
                underlined,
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
                let underlined = rows[ri][ci].underlined;
                let continuation_borders = rows[ri][ci].borders.expect("source borders assigned");
                rows[ri][ci].vertical_merge = Some(DocxVerticalMerge::Continue);
                let restart = &mut rows[root][cell];
                if !text.is_empty() {
                    if !restart.text.is_empty() {
                        restart.text.push('\n');
                    }
                    restart.text.push_str(&text);
                }
                restart.underlined |= underlined;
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

/// 実在する見出し枠内で、描画が接した小さい注番号を元の見出しと同じセルへ戻す。
fn joins_source_header_note(
    rules: &BoundaryRules<'_>,
    xs: &[i32],
    source: &[Vec<ParsedTextElement>],
    group: std::ops::Range<usize>,
    bottom: i32,
    top: i32,
) -> bool {
    let note_index = group.end;
    let Some([note]) = source.get(note_index).map(Vec::as_slice) else {
        return false;
    };
    let Some(digits) = note.text.strip_suffix(')') else {
        return false;
    };
    let Some(note_baseline) = note.baseline_y else {
        return false;
    };
    let (left, boundary, right) = (xs[group.start], xs[note_index], xs[note_index + 1]);
    if !(1..=2).contains(&digits.len())
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
        || !note.font_size.is_finite()
        || note.font_size <= 0.0
        || note.bounds.x0 < boundary as f32
        || note.bounds.x1 > right as f32
        || note.bounds.y0 < bottom as f32
        || note.bounds.y1 > top as f32
        || (group.start > 0 && !rules.vertical(left, bottom, top))
        || (note_index + 2 < xs.len() && !rules.vertical(right, bottom, top))
        || !rules.horizontal(bottom, left, right)
        || !rules.horizontal(top, left, right)
    {
        return false;
    }
    let mut texts = source[group].iter().flatten();
    let mut titles = texts.clone().filter(|text| {
        text.page == note.page
            && text.bounds.x0 >= left as f32
            && text.bounds.x0 < boundary as f32
            && text.bounds.x1 > boundary as f32
            && text.bounds.y0 >= bottom as f32
            && text.bounds.y1 <= top as f32
            && text.font_size.is_finite()
            && (text.bounds.x1 - note.bounds.x0).abs() <= 0.1
            && note.font_size < text.font_size * 0.8
            && text.baseline_y.is_some_and(|baseline| {
                (0.05..=text.font_size * 0.7).contains(&(note_baseline - baseline))
            })
    });
    let Some(title) = titles.next() else {
        return false;
    };
    titles.next().is_none()
        && texts.any(|text| {
            text.page == title.page
                && text.bounds.x0 >= left as f32
                && text.bounds.x1 <= right as f32
                && text.bounds.y0 >= bottom as f32
                && title
                    .baseline_y
                    .zip(text.baseline_y)
                    .is_some_and(|(title_y, y)| title_y - y >= title.font_size * 0.5)
        })
}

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

    /// 同じ物理見出しに接する上付き注を、本文列と同じ幅で途中分割しない。
    #[test]
    fn measured_header_note_stays_inside_its_ruled_heading() {
        let xs = [0, 20, 40, 60, 80];
        let ys = [0, 30];
        let rule = |x0, y0, x1, y1| ParsedGraphicElement {
            dashed: false,
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.5,
        };
        let mut graphics = vec![
            rule(0., 0., 80., 0.),
            rule(0., 30., 80., 30.),
            rule(20., 0., 20., 30.),
        ];
        let element = |label: &str, bounds: ParsedBounds, font_size: f32| ParsedTextElement {
            source_background: None,
            fill_stroke_width: None,
            baseline_y: Some(bounds.y0),
            page: 0,
            bounds,
            font_size,
            font_weight: None,
            font_name: None,
            fill_color: None,
            text: label.into(),
        };
        let source = vec![vec![
            Vec::new(),
            Vec::new(),
            vec![
                element(
                    "Grouped",
                    ParsedBounds {
                        x0: 31.,
                        y0: 15.,
                        x1: 62.,
                        y1: 22.,
                    },
                    7.,
                ),
                element(
                    "Subtitle",
                    ParsedBounds {
                        x0: 36.,
                        y0: 5.,
                        x1: 66.,
                        y1: 12.,
                    },
                    7.,
                ),
            ],
            vec![element(
                "4)",
                ParsedBounds {
                    x0: 62.03,
                    y0: 18.5,
                    x1: 65.8,
                    y1: 22.,
                },
                3.5,
            )],
        ]];
        let cells = vec![vec![
            "Outside".into(),
            "".into(),
            "Grouped Subtitle".into(),
            "4)".into(),
        ]];
        assert_eq!(source[0][3][0].text, cells[0][3]);
        let model_for = |graphics: &[ParsedGraphicElement]| {
            model(
                graphics,
                &xs,
                &ys,
                &cells,
                &[],
                Options {
                    allow_horizontal_merges: true,
                    unruled_labels: false,
                    open_side_rows: false,
                    source_header_notes: Some(&source),
                    doubles: &double_table_rules::DoubleRules::default(),
                },
            )
            .expect("partial source table")
        };
        let merged = model_for(&graphics);
        assert_eq!(merged.rows[0][1].grid_span, 3);
        assert!(merged.rows[0][1].text.contains("4)"));
        graphics.push(rule(60., 0., 60., 30.));
        let divided = model_for(&graphics);
        assert_eq!(divided.rows[0][1].grid_span, 2);
        assert_eq!(divided.rows[0][2].text, "4)");
    }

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
                    source_header_notes: None,
                    doubles: &double_table_rules::DoubleRules::default(),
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
}
