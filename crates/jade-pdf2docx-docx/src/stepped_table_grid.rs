//! 下辺を共有する階段状の罫線表を、実際の辺を保つ格子に戻す。
use super::*;

/// 丸め・連続した線分の投影を吸収する幅（pt）。
const EDGE_SLACK: f32 = 1.0;

/// 左側のセルが上へ順に欠ける三角形の料金表を、元の罫線だけで確認する。
pub(super) fn detect(
    horizontal: &[ParsedBounds],
    vertical: &[ParsedBounds],
) -> Option<(Vec<i32>, Vec<i32>)> {
    if horizontal.len() != vertical.len() || !(4..=24).contains(&horizontal.len()) {
        return None;
    }
    let near = |a: f32, b: f32| (a - b).abs() <= EDGE_SLACK;
    let mut levels = horizontal.to_vec();
    levels.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    let bottom = levels[0].y0;
    let right = levels[0].x1;
    if !near(levels[0].x0, levels[1].x0)
        || !levels.iter().all(|line| near(line.x1, right))
        || levels
            .windows(2)
            .any(|pair| pair[1].y0 - pair[0].y0 <= 2. * EDGE_SLACK)
        || levels[1..]
            .windows(2)
            .any(|pair| pair[1].x0 - pair[0].x0 <= 2. * EDGE_SLACK)
        || right - levels.last()?.x0 <= 2. * EDGE_SLACK
    {
        return None;
    }

    let mut uprights = vertical.to_vec();
    uprights.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    let (end, steps) = uprights.split_last()?;
    if !near(end.x0, right)
        || !near(end.y0, bottom)
        || !near(end.y1, levels.last()?.y0)
        || steps.iter().zip(&levels[1..]).any(|(line, level)| {
            !near(line.x0, level.x0) || !near(line.y0, bottom) || !near(line.y1, level.y0)
        })
    {
        return None;
    }
    let xs = uprights.iter().map(|line| line.x0.round() as i32).collect();
    let ys = levels.iter().map(|line| line.y0.round() as i32).collect();
    Some((xs, ys))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 罫線を幅や高さのある原本の線分として作る。
    fn bounds(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedBounds {
        ParsedBounds { x0, y0, x1, y1 }
    }

    /// 下辺へ届く階段の各段を採り、浮いた縦線を表とみなさない。
    #[test]
    fn each_outline_step_must_join_the_same_bottom() {
        let horizontal = [
            bounds(31., 20., 151., 20.),
            bounds(31., 32., 151., 32.),
            bounds(71., 44., 151., 44.),
            bounds(111., 56., 151., 56.),
        ];
        let mut vertical = [
            bounds(31., 20., 31., 32.),
            bounds(71., 20., 71., 44.),
            bounds(111., 20., 111., 56.),
            bounds(151., 20., 151., 56.),
        ];
        assert_eq!(
            detect(&horizontal, &vertical),
            Some((vec![31, 71, 111, 151], vec![20, 32, 44, 56]))
        );
        vertical[1].y0 = 23.;
        assert!(detect(&horizontal, &vertical).is_none());
    }
}
