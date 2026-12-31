//! 囲みの中で、左端をそろえて並ぶ行を左寄せに直す。
use super::{ParagraphAlignment, StructuredTextLine};

/// 左端がそろうとみなすずれの上限（pt）。
const EDGE_TOLERANCE: f32 = 0.5;
/// 左端をそろえた並びとみなす行の数の下限（自分を含む）。
const MIN_SHARED_LINES: usize = 3;

/// 左端が三行以上でそろう行を左寄せにする。行の寄せは囲みの幅から行ごとに推定するので、箇条書きの
/// 短い行が中央や右に寄り、字の幅が原本と違う分だけ頭がずれる（官報 0367 の「２　随意契約の予定日」）。
///
/// 右端のそろう行のほうが多ければ、右寄せの行とみて変えない（官報 0627 の見出しと日付の行）。
pub(super) fn left_align(lines: &mut [StructuredTextLine]) {
    let lefts = Edges::new(lines.iter().map(|line| line.left_x));
    let rights = Edges::new(lines.iter().map(|line| line.right_x));
    for line in lines {
        let shared = lefts.shared(line.left_x);
        if shared >= MIN_SHARED_LINES && shared > rights.shared(line.right_x) {
            line.alignment = ParagraphAlignment::Left;
        }
    }
}

/// 昇順に並べた行の端の位置。
struct Edges(Vec<f32>);

impl Edges {
    /// 行の端の位置を並べる。
    fn new(edges: impl Iterator<Item = f32>) -> Self {
        let mut edges = edges.collect::<Vec<_>>();
        edges.sort_by(f32::total_cmp);
        Self(edges)
    }

    /// `edge` にそろう行の数。
    fn shared(&self, edge: f32) -> usize {
        let first = self.0.partition_point(|&x| x < edge - EDGE_TOLERANCE);
        let end = self.0.partition_point(|&x| x <= edge + EDGE_TOLERANCE);
        end.saturating_sub(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `left_x` から `right_x` までの、`alignment` と推定された行。
    fn line(left_x: f32, right_x: f32, alignment: ParagraphAlignment) -> StructuredTextLine {
        StructuredTextLine {
            top_y: 100.,
            left_x,
            right_x,
            alignment,
            runs: Vec::new(),
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
            text: String::new(),
        }
    }

    /// 箇条書きの行は左寄せに直し、左端のそろわない見出しの中央寄せと、右端のそろう行の多い右寄せは
    /// 残す。
    #[test]
    fn lines_sharing_a_left_edge_are_left_aligned() {
        use ParagraphAlignment::{Center, Left, Right};
        let mut lines = [
            line(54., 90., Left),
            line(54., 200., Center),
            line(54.2, 250., Right),
            line(110., 180., Center),
            line(110., 180., Center),
        ];
        left_align(&mut lines);
        assert_eq!(
            lines.map(|line| line.alignment),
            [Left, Left, Left, Center, Center]
        );

        let mut lines = [
            line(54., 280., Right),
            line(54., 90., Left),
            line(54., 120., Left),
            line(150., 280., Right),
            line(170., 280., Right),
        ];
        left_align(&mut lines);
        assert_eq!(lines[0].alignment, Right);
    }
}
