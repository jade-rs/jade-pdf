//! 縦書きのページ（回した座標）で、行の幅の向きに半行ほどずれた文字片を同じ行の続きとみない。
//!
//! 行の中に 2 行で割って組んだ字（割注の「金融庁／農林水産省」、官報 1235・1229）や、4 行に
//! 積んだ省名（官報 0787・0788）は、行の幅の半分ずつずれて並ぶ。座標の表の「前」「後」のように
//! 上下 2 行にまたがる字（官報 0551・0771・0339）も、二つの行の間に置かれる。どれも中心は
//! 隣の行の幅の中に入るので、行の幅の中に中心があるかだけで続きを選ぶと、ずれた字が行の字と
//! 交互につながる（「…件（令和五年農林水産省」「前ＢＡＤ三〇・七〇〜」）。
//!
//! 約物（句読点・括弧）の外接矩形は字の枠の隅に寄るので中心がずれて見えるが、字の枠を全部
//! 占める字どうしの中心は、同じ行なら行の幅の中央にそろう。
use super::*;

/// 字の枠を全部占める文字片とみる、行の幅の向きの大きさの下限（字の大きさ比）。
/// 約物の外接矩形はこれより小さい。
const FULL_BOX_RATIO: f32 = 0.8;

/// 字の枠を全部占める二つの文字片を同じ行とみる、行の幅の向きの中心のずれの上限
/// （字の大きさ比）。割注や 2 行にまたがる字のずれは約 0.5。欧文の字の上に別に描いたアクセント
/// （官報 0541 の「Í」）は約 0.3 ずれる。
const MAX_CENTER_SHIFT_RATIO: f32 = 0.4;

/// 割注の中の字どうしの間の上限（字の大きさ比）。字間を空けた省名（「厚　生　省、」）は約 1 字空く。
const SPACED_GAP_RATIO: f32 = 1.5;

/// 字の枠を全部占める文字片 `base` と `candidate`（字の大きさ `size`）の中心が、行の幅の向き
/// （回した座標の y）に半行ほどずれていて、同じ行の字とみなせないか。どちらかが約物のような
/// 小さな文字片なら判定しない（false）。
pub(crate) fn off_line(base: &ParsedBounds, candidate: &ParsedBounds, size: f32) -> bool {
    let center = |bounds: &ParsedBounds| (bounds.y0 + bounds.y1) / 2.0;
    full(base, size)
        && full(candidate, size)
        && (center(base) - center(candidate)).abs() > MAX_CENTER_SHIFT_RATIO * size
}

/// 文字片 `bounds` が字の枠を行の幅の向きに全部占めるか（字の大きさ `size`）。
fn full(bounds: &ParsedBounds, size: f32) -> bool {
    bounds.y1 - bounds.y0 >= FULL_BOX_RATIO * size
}

/// 行の字 `base` の直後に 2 行に割って組んだ字（割注・連名の省名）があれば、その文字片を読む順に
/// 返す。`candidates` は `base` の後に始まり、行の幅から字の大きさ 1 つ分までの所に中心がある文字片。
///
/// 割注は行の中央の字（`base` と中心のそろう字）が次に始まる所までの、半行ずれた文字片で、
/// 行の両側（回した座標の y の上下）に字があり、後に行の中央の字が続く。原本の右の行（回した座標の y の大きい側）を
/// 先に、行の中は字の順に読む。片側にしか字が無いもの（2 行にまたがる「前」など）は割注では
/// ないので None。字間を空けて組んだ側（「総　務　省」）は、反対側の長さに合わせて並ぶ。
/// `max_gap` は `base` と割注の始まり、割注の字どうしの間の上限。
pub(crate) fn split_note(
    elements: &[ParsedTextElement],
    base: usize,
    candidates: &[usize],
    max_gap: f32,
) -> Option<Vec<usize>> {
    let host = &elements[base];
    let size = host.font_size.max(1.0);
    let bounds = |index: usize| elements[index].bounds;
    let center = |index: usize| (bounds(index).y0 + bounds(index).y1) / 2.0;
    let host_center = (host.bounds.y0 + host.bounds.y1) / 2.0;
    // 約物や縦書きの長音記号（「サイバー」の「ー」）は字の枠を占めないので、割注の終わりを
    // 決めない。
    let end = candidates
        .iter()
        .filter(|&&index| {
            full(&bounds(index), size)
                && !off_line(&host.bounds, &bounds(index), size)
                && (host.bounds.y0..=host.bounds.y1).contains(&center(index))
        })
        .map(|&index| bounds(index).x0)
        .fold(f32::INFINITY, f32::min);
    // 割注の後には行の中央の字が続く。続かないもの（2 行にまたがる「前」の後に、上下の行の字が
    // それぞれ続く座標の表）は割注ではない。
    if !end.is_finite() {
        return None;
    }
    let usable = |index: usize| {
        bounds(index).x0 < end && (elements[index].font_size - host.font_size).abs() <= 0.25
    };
    let mut off = candidates
        .iter()
        .copied()
        .filter(|&index| {
            usable(index)
                && off_line(&host.bounds, &bounds(index), size)
                && (center(index) - host_center).abs() <= 0.6 * size
        })
        .collect::<Vec<_>>();
    off.sort_by(|&a, &b| bounds(a).x0.total_cmp(&bounds(b).x0));
    // 割注の始まりは行の字に続く。割注の中の字は、反対側の長さに合わせて字間を空けることがある。
    let mut reach = host.bounds.x1;
    let mut note = Vec::new();
    for index in off {
        let limit = if note.is_empty() {
            max_gap
        } else {
            max_gap.max(SPACED_GAP_RATIO * size)
        };
        if bounds(index).x0 - reach >= limit {
            break;
        }
        reach = reach.max(bounds(index).x1);
        note.push(index);
    }
    let right = |index: &usize| center(*index) > host_center;
    let extent = |note: &[usize], upper: bool| {
        note.iter()
            .filter(|index| right(index) == upper)
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(x0, x1), &index| {
                (x0.min(bounds(index).x0), x1.max(bounds(index).x1))
            })
    };
    let (upper, lower) = (extent(&note, true), extent(&note, false));
    if upper.0 >= lower.1 || lower.0 >= upper.1 {
        return None;
    }
    // 字の枠を占めない字（「サイバー」の「ー」）は中心が行の幅の外に出ていて、片側の字の並びの
    // 中にあれば、その側の字。
    let small = candidates
        .iter()
        .copied()
        .filter(|&index| {
            let (x0, x1) = if right(&index) { upper } else { lower };
            usable(index)
                && !full(&bounds(index), size)
                && !(host.bounds.y0..=host.bounds.y1).contains(&center(index))
                && bounds(index).x0 >= x0
                && bounds(index).x1 <= x1
        })
        .collect::<Vec<_>>();
    note.extend(small);
    note.sort_by(|a, b| {
        right(b)
            .cmp(&right(a))
            .then(bounds(*a).x0.total_cmp(&bounds(*b).x0))
    });
    Some(note)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(y0: f32, y1: f32) -> ParsedBounds {
        ParsedBounds {
            x0: 0.0,
            y0,
            x1: 8.0,
            y1,
        }
    }

    /// 半行ずれた全角の字は別の行、同じ中心の字と、隅に寄った句点は同じ行の候補のまま。
    #[test]
    fn only_full_boxes_half_a_line_apart_are_off_the_line() {
        assert!(off_line(&bounds(100.0, 108.0), &bounds(104.0, 112.0), 8.0));
        assert!(!off_line(&bounds(100.0, 108.0), &bounds(100.4, 108.0), 8.0));
        // 官報 0541 の「Knattspyrnusamband I」と、上に描いた「´」。
        assert!(!off_line(&bounds(157.1, 165.0), &bounds(159.6, 167.4), 8.0));
        assert!(!off_line(&bounds(100.0, 108.0), &bounds(104.0, 108.0), 8.0));
    }
}
