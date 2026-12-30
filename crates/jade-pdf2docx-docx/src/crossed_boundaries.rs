//! 罫線で囲んだ表の行で、縦罫線の通らない列の境界を字の行がまたぐ場合に、またがれた境界の両側の
//! 列を一つの列として字を割り当てる。
//!
//! 枠の中で表の横に置いた備考（官報 0459・0651）は、表の列の境界を備考の行が通り抜ける。字の
//! 行を中心の x で列に割り当てると、一つの項の行が別々のセルへ分かれ、両方のセルに字があるので
//! 横に結合されず、行の順が崩れる。字の行がまたいだ境界は、その行（表の行）では列の境界ではない。

use super::*;

/// 表の行ごとの、列から割り当て先の列（またがれた境界で結んだ列の組の最初の列）への対応。
pub(super) struct CrossedBoundaries(Vec<Vec<usize>>);

impl CrossedBoundaries {
    /// 表の字 `texts` と格子 `xs`・`ys`、罫線 `graphics` から、行ごとの列の組を作る。
    pub(super) fn new<'a>(
        texts: impl Iterator<Item = &'a ParsedTextElement>,
        xs: &[i32],
        ys: &[i32],
        graphics: &[ParsedGraphicElement],
    ) -> Self {
        let rows = ys.len().saturating_sub(1);
        let cols = xs.len().saturating_sub(1);
        let mut crossed = vec![vec![false; xs.len()]; rows];
        for text in texts {
            let bounds = normalized_bounds(text.bounds);
            let Some(row) = row_index_for_y((bounds.y0 + bounds.y1) / 2.0, ys) else {
                continue;
            };
            let band = ys.len() - 2 - row;
            let (bottom, top) = (ys[band], ys[band + 1]);
            // 字の幅の半分を超えて両側に出ている境界だけをまたいだとみなす（はみ出しは除く）。
            let reach = text.font_size.max(1.0) / 2.0;
            for (k, &x) in xs.iter().enumerate().take(cols).skip(1) {
                if bounds.x0 < x as f32 - reach
                    && bounds.x1 > x as f32 + reach
                    && mergeable(graphics, xs, k, bottom, top)
                {
                    crossed[row][k] = true;
                }
            }
        }
        Self(
            crossed
                .iter()
                .map(|boundaries| {
                    let mut first = 0;
                    (0..cols)
                        .map(|col| {
                            if !boundaries[col] {
                                first = col;
                            }
                            first
                        })
                        .collect()
                })
                .collect(),
        )
    }

    /// 行 `row` の列 `col` の字を割り当てる列。
    pub(super) fn column(&self, row: usize, col: usize) -> usize {
        self.0
            .get(row)
            .and_then(|cols| cols.get(col))
            .copied()
            .unwrap_or(col)
    }
}

/// 行 `bottom..top` の境界 `xs[k]` に縦罫線が無く、両側の列の上下の辺の罫線の有無が同じか
/// （表のセルの組み立てが境界の両側を一つのセルに結合できる）。
fn mergeable(
    graphics: &[ParsedGraphicElement],
    xs: &[i32],
    k: usize,
    bottom: i32,
    top: i32,
) -> bool {
    let edge = |y: i32, col: usize| {
        has_horizontal_boundary_in_column_band(graphics, y, xs[col], xs[col + 1])
    };
    !spaced_labels::ruled(graphics, xs[k] as f32, bottom as f32, top as f32)
        && edge(top, k - 1) == edge(top, k)
        && edge(bottom, k - 1) == edge(bottom, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 行 `y0..y1` の、`x0..x1` を占める字の行。
    fn line(text: &str, x0: f32, x1: f32, y0: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0,
                x1,
                y1: y0 + 8.0,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: text.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// `x` の、`y0..y1` の縦罫線。
    fn rule(x: f32, y0: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0,
                x1: x,
                y1,
            },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    /// 官報 0459: 枠の中の表の下の行の備考は、上の行だけを分ける縦罫線の位置をまたいで組む。
    /// またがれた境界の列は、備考の行の中では一つの列（最初の列）に割り当てる。
    #[test]
    fn a_note_line_across_an_unruled_boundary_goes_to_the_first_column() {
        let xs = [70, 141, 205, 412];
        let ys = [100, 200, 260];
        // 上の行（y 200..260）だけを分ける縦罫線。
        let graphics = [rule(141.0, 200.0, 260.0), rule(205.0, 200.0, 260.0)];
        let texts = [
            line("一", 88.0, 96.0, 180.0),
            line("「次の図面」は省略し", 104.0, 408.0, 180.0),
            line("るとともに", 96.0, 288.0, 170.0),
        ];
        let crossed = CrossedBoundaries::new(texts.iter(), &xs, &ys, &graphics);
        assert_eq!(
            (0..3).map(|col| crossed.column(1, col)).collect::<Vec<_>>(),
            [0, 0, 0]
        );
        assert_eq!(
            (0..3).map(|col| crossed.column(0, col)).collect::<Vec<_>>(),
            [0, 1, 2]
        );
    }

    /// 上の辺の罫線が境界の片側の列にしか無い行（官報 0986 の入れ子の見出しの横の行）は、
    /// 一つのセルに結合できないので、字の行がまたいでも列を寄せない。
    #[test]
    fn a_boundary_with_uneven_edges_stays_a_column_boundary() {
        let xs = [10, 18, 210];
        let ys = [100, 120];
        let mut top = rule(0.0, 0.0, 0.0);
        top.bounds = ParsedBounds {
            x0: 18.0,
            y0: 120.0,
            x1: 210.0,
            y1: 120.0,
        };
        let texts = [line("令和七年産主食用米等生産量", 14.0, 200.0, 106.0)];
        let crossed = CrossedBoundaries::new(texts.iter(), &xs, &ys, &[top]);
        assert_eq!(
            (0..2).map(|col| crossed.column(0, col)).collect::<Vec<_>>(),
            [0, 1]
        );
    }

    /// 縦罫線の通る境界は、字がはみ出しても列の境界として残す。
    #[test]
    fn a_ruled_boundary_stays_a_column_boundary() {
        let xs = [70, 141, 205];
        let ys = [100, 200];
        let graphics = [rule(141.0, 100.0, 200.0)];
        let texts = [line("長い字の行", 80.0, 190.0, 150.0)];
        let crossed = CrossedBoundaries::new(texts.iter(), &xs, &ys, &graphics);
        assert_eq!(
            (0..2).map(|col| crossed.column(0, col)).collect::<Vec<_>>(),
            [0, 1]
        );
    }
}
