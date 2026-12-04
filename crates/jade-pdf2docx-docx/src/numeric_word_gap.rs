//! 横幅を縮めた別々の数値欄を、本文runの結合で一つの値へ変えない。
use jade_pdf2docx_parser::ParsedTextElement;

/// 同じsizeと正立baseline（どちらにも無ければ字の枠の下端）を持つ数値欄に、解析側と同じ
/// 0.2em以上の語間を保持する。
pub(super) fn needs_separator(
    left: &ParsedTextElement,
    right: &ParsedTextElement,
    gap: f32,
) -> bool {
    let size = left.font_size.min(right.font_size);
    // 回したページなど、どちらにも基線の無い字は、字の枠の下端を基線の代わりにする。
    let (left_y, right_y) = match (left.baseline_y, right.baseline_y) {
        (Some(left_y), Some(right_y)) => (left_y, right_y),
        (None, None) => (
            left.bounds.y0.min(left.bounds.y1),
            right.bounds.y0.min(right.bounds.y1),
        ),
        _ => return false,
    };
    gap.is_finite()
        && left.font_size.is_finite()
        && right.font_size.is_finite()
        && size > 0.
        && (left.font_size - right.font_size).abs() < 0.001
        && left_y.is_finite()
        && right_y.is_finite()
        // 同じ基線で 0.2em 以上離れた数値か、基線が字の大きさの 1/4 以上ずれた（別の行の欄から
        // 同じ行に集めた）同じ大きさの数値。基線のずれた数値は一つの値ではない。
        && (((left_y - right_y).abs() <= size * 0.05 && gap >= size * 0.2)
            || ((left_y - right_y).abs() >= size * 0.25 && gap >= 0.0))
        && !left.text.ends_with(char::is_whitespace)
        && !right.text.starts_with(char::is_whitespace)
        && super::text_row_segments::numeric_pair(last_word(&left.text), first_word(&right.text))
}

/// 文字片の最後の語（空白で区切った末尾。数値欄を並べた文字片の、隣に接する数値）。
fn last_word(text: &str) -> &str {
    text.rsplit(char::is_whitespace).next().unwrap_or(text)
}

/// 文字片の最初の語。
fn first_word(text: &str) -> &str {
    text.split(char::is_whitespace).next().unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jade_pdf2docx_parser::ParsedBounds;

    /// 所有する同じsize・baselineの数値二欄を作る。
    fn field(text: &str) -> ParsedTextElement {
        ParsedTextElement {
            source_background: None,
            fill_stroke_width: None,
            page: 0,
            text: text.into(),
            font_name: None,
            font_size: 10.,
            font_weight: None,
            fill_color: None,
            baseline_y: Some(100.),
            bounds: ParsedBounds {
                x0: 20.,
                x1: 38.,
                y0: 100.,
                y1: 110.,
            },
        }
    }

    /// 非有限・小さいtracking・不明baseline・異なるsize・散文には新しい空白を補わない。
    #[test]
    fn uncertain_numeric_geometry_or_existing_separator_is_not_reinterpreted() {
        let left = field("3");
        let right = field("768");
        assert!(needs_separator(&left, &right, 2.));
        for gap in [1.99, 0., -10., f32::NAN, f32::INFINITY] {
            assert!(!needs_separator(&left, &right, gap));
        }
        for baseline in [None, Some(f32::NAN), Some(101.)] {
            let mut invalid = right.clone();
            invalid.baseline_y = baseline;
            assert!(!needs_separator(&left, &invalid, 5.));
        }
        for size in [0., -10., 6., f32::NAN, f32::INFINITY] {
            let mut invalid = right.clone();
            invalid.font_size = size;
            assert!(!needs_separator(&left, &invalid, 5.));
        }
        for (a, b) in [("3 ", "768"), ("3", " 768"), ("Code", "768"), ("3", "本文")] {
            assert!(!needs_separator(&field(a), &field(b), 5.));
        }
    }

    /// 回したページの基線の無い数値欄は、字の枠の下端がそろえば語間を保つ（官報 0978 の
    /// 「1,553,142,697」と「161,211,699,289」）。
    #[test]
    fn numbers_without_baselines_keep_their_gap_when_bottoms_align() {
        let mut left = field("1,553,142,697");
        let mut right = field("161,211,699,289");
        left.baseline_y = None;
        right.baseline_y = None;
        assert!(needs_separator(&left, &right, 10.));
        // 枠の重なる数値（字の間の空きの無いもの）には補わない。
        assert!(!needs_separator(&left, &right, -1.));
    }

    /// 基線のずれた同じ大きさの数値は、近くても一つの値にしない（官報 0520 の「527」と、4pt 下の
    /// 「11」）。重なった字には補わない。
    #[test]
    fn numbers_on_different_baselines_are_kept_apart() {
        let left = field("527");
        let mut right = field("11");
        right.baseline_y = right.baseline_y.map(|y| y - 4.);
        assert!(needs_separator(&left, &right, 2.));
        assert!(!needs_separator(&left, &right, -1.));
    }

    /// 数値欄を並べた文字片どうしは、接する語が数値なら語間を保つ（官報 0788 の
    /// 「…2,212,725,569」と「2,913,468,760 …」）。末尾が語でない文字片には補わない。
    #[test]
    fn fragments_of_several_numbers_keep_the_gap_between_touching_numbers() {
        let left = field("文部科学省7,726,609,065 700,743,191 2,212,725,569");
        let right = field("2,913,468,760 4,813,140,304 37.7");
        assert!(needs_separator(&left, &right, 5.));
        assert!(!needs_separator(&field("合計 文部科学省"), &right, 5.));
    }
}
