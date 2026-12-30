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

/// 割注の片側の中心から、外側の隣の行の中心までの下限（字の大きさ比）。表のセルの中で行間を空けずに
/// 続く行は、字の大きさの送り（1.0）で並ぶ。
const SOLID_PITCH_RATIO: f32 = 1.1;

/// 行の初めの割注の右の行と左の行の始まりのずれの上限（字の大きさ比）。片側の始めの括弧
/// （官報 1320 の「「カジノ管理委員会…」」）で約 1.1 ずれる。
const NOTE_START_RATIO: f32 = 1.5;

/// 行の初めの割注に続く行の字とみる、字面の行の幅の向きの大きさの下限（字の大きさ比）。続く字は
/// 「告示第一号」「に、」などの和字で、字面は約 0.9 以上。座標の表の全角の欧字（「Ｃ」）は約 0.8 で、
/// 2 行に組んだ見出し（「変更前／後別」）の後の表の字（官報 0551）。
const FOLLOWER_BOX_RATIO: f32 = 0.85;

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

/// 行の字 `host`（外接矩形と字の大きさ）の直後に 2 行に割って組んだ字（割注・連名の省名）があれば、
/// その文字片を読む順に返す。`candidates` は `host` の後に始まり、行の幅から字の大きさ 1 つ分までの所に
/// 中心がある文字片。
///
/// 割注は行の中央の字（`host` と中心のそろう字）が次に始まる所までの、半行ずれた文字片で、
/// 行の両側（回した座標の y の上下）に字があり、後に行の中央の字が続く。原本の右の行（回した座標の y の大きい側）を
/// 先に、行の中は字の順に読む。片側にしか字が無いもの（2 行にまたがる「前」など）は割注では
/// ないので None。字間を空けて組んだ側（「総　務　省」）は、反対側の長さに合わせて並ぶ。
/// 割注の字は行の字 `style` と同じ大きさ・書体・色（[`same_face`]）。
/// `max_gap` は `host` と割注の始まり、割注の字どうしの間の上限。
pub(crate) fn split_note(
    elements: &[ParsedTextElement],
    (host_bounds, style): (ParsedBounds, &ParsedTextElement),
    candidates: &[usize],
    max_gap: f32,
) -> Option<Vec<usize>> {
    let font_size = style.font_size;
    let size = font_size.max(1.0);
    let bounds = |index: usize| elements[index].bounds;
    let center = |index: usize| (bounds(index).y0 + bounds(index).y1) / 2.0;
    let host_center = (host_bounds.y0 + host_bounds.y1) / 2.0;
    // 約物や縦書きの長音記号（「サイバー」の「ー」）は字の枠を占めないので、割注の終わりを
    // 決めない。
    let end = candidates
        .iter()
        .filter(|&&index| {
            full(&bounds(index), size)
                && !off_line(&host_bounds, &bounds(index), size)
                && (host_bounds.y0..=host_bounds.y1).contains(&center(index))
        })
        .map(|&index| bounds(index).x0)
        .fold(f32::INFINITY, f32::min);
    // 割注の後には行の中央の字が続く。続かないもの（2 行にまたがる「前」の後に、上下の行の字が
    // それぞれ続く座標の表）は割注ではない。
    if !end.is_finite() {
        return None;
    }
    let usable = |index: usize| {
        bounds(index).x0 < end
            && (elements[index].font_size - font_size).abs() <= 0.25
            && same_face(&elements[index], style)
    };
    let mut off = candidates
        .iter()
        .copied()
        .filter(|&index| {
            usable(index)
                && off_line(&host_bounds, &bounds(index), size)
                && (center(index) - host_center).abs() <= 0.6 * size
        })
        .collect::<Vec<_>>();
    off.sort_by(|&a, &b| bounds(a).x0.total_cmp(&bounds(b).x0));
    // 割注の始まりは行の字に続く。割注の中の字は、反対側の長さに合わせて字間を空けることがある。
    let mut reach = host_bounds.x1;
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
                && !(host_bounds.y0..=host_bounds.y1).contains(&center(index))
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

/// 行の中の割注 `note`（[`split_note`]）の外側に、字の大きさの送りで続けて積んだ行の文字片を加え、右の
/// 行から読む順に並べ直す。
///
/// 官報は 4 つの行に割った連名の省名を、行の字を中央にして積む（「（昭和五十五年［総理府、…／厚生省、…／
/// 運輸省、…／建設省］令第一号）」、官報 0785・0787・0788）。割注は中央の 2 行だけなので、外側の行は
/// 別の段落になり、省名の順が崩れて下の行に重なっていた。外側の行とみるのは、割注と始まりがそろい、割注の
/// 終わりより先へ出ず、行の字 `host` の側に同じ行の字が無いもの（割注の前から続く本文の行ではないもの）。
pub(crate) fn with_stacked_rows(
    elements: &[ParsedTextElement],
    (host, style): (ParsedBounds, &ParsedTextElement),
    note: Vec<usize>,
    pool: &[usize],
) -> Vec<usize> {
    let size = style.font_size.max(1.0);
    let center = |bounds: &ParsedBounds| (bounds.y0 + bounds.y1) / 2.0;
    let (start, end) = note
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(x0, x1), &index| {
            let bounds = &elements[index].bounds;
            (x0.min(bounds.x0), x1.max(bounds.x1))
        });
    let middle = center(&host);
    let mut rows = vec![note];
    for side in [1.0, -1.0] {
        // 割注の側の行から外へ、字の大きさの送りで続く行。
        for step in 1..=MAX_STACKED_ROWS {
            let row_center = middle + side * (0.5 + step as f32) * size;
            let on_row = |bounds: &ParsedBounds| {
                (center(bounds) - row_center).abs() <= STACKED_ROW_SHIFT_RATIO * size
            };
            let mut row = Vec::new();
            let mut row_start = f32::INFINITY;
            let mut alone = true;
            for &index in pool {
                let bounds = &elements[index].bounds;
                if !on_row(bounds) || bounds.x1 <= host.x0 {
                    continue;
                }
                let inside = bounds.x0 >= start - 0.5 * size && bounds.x1 <= end + 0.5 * size;
                if inside
                    && (elements[index].font_size - style.font_size).abs() <= 0.25
                    && same_face(&elements[index], style)
                {
                    row.push(index);
                    row_start = row_start.min(bounds.x0);
                } else if bounds.x0 < end + size {
                    alone = false;
                }
            }
            if !alone || row.is_empty() || (row_start - start).abs() > 0.5 * size {
                break;
            }
            row.sort_by(|&a, &b| elements[a].bounds.x0.total_cmp(&elements[b].bounds.x0));
            let at = if side > 0.0 { 0 } else { rows.len() };
            rows.insert(at, row);
        }
    }
    rows.into_iter().flatten().collect()
}

/// 積んだ行（[`with_stacked_rows`]）をつないで段 `(start, end)` より長くなった行の文字片 `line` を、
/// 段の終わりで 2 行に分け、続きの文字片を返す。段に収まれば None。
///
/// 描画側の折り返しに任せると後の行が 1 行分ずれる。積んだ行は本文の行の上下に 1 行ずつ場所を取って
/// いたので、2 行を行の中央の上下に半行ずつずらして置けば、前後の行は原本の位置に残る（官報 0787）。
pub(crate) fn split_at_line_end(
    line: &mut ParsedTextElement,
    (start, end): (f32, f32),
) -> Option<ParsedTextElement> {
    let size = line.font_size.max(1.0);
    let chars = line.text.trim_end().chars().collect::<Vec<_>>();
    let mut fit = ((end - line.bounds.x0) / size + 0.25).floor() as usize;
    if chars.len() <= fit
        || chars
            .iter()
            .copied()
            .any(vertical_punctuation::is_tate_mark)
    {
        return None;
    }
    // 行の初めに終わりの約物を置かない。
    while fit > 1 && vertical_punctuation::is_closing(chars[fit]) {
        fit -= 1;
    }
    let mut next = line.clone();
    line.text = chars[..fit].iter().collect();
    next.text = chars[fit..].iter().collect();
    line.bounds.x1 = line.bounds.x0 + fit as f32 * size;
    next.bounds.x0 = start;
    next.bounds.x1 = start + (chars.len() - fit) as f32 * size;
    line.bounds.y0 += 0.5 * size;
    line.bounds.y1 += 0.5 * size;
    next.bounds.y0 -= 0.5 * size;
    next.bounds.y1 -= 0.5 * size;
    Some(next)
}

/// 割注の外側に積む行の、片側の数の上限。
const MAX_STACKED_ROWS: usize = 2;

/// 積んだ行の中心の、字の大きさの送りからのずれの上限（字の大きさ比）。本文の行送りは約 1.3 で、
/// 割注の隣の本文の行は 1.8 以上離れる。
const STACKED_ROW_SHIFT_RATIO: f32 = 0.2;

/// 文字片 `piece` が `style` と同じ書体（subset の印「ABCDEF+」を除いた名前）・色・傍線か。
/// 傍線の違う字は、run を分けるために一つの文字片へつながない。
fn same_face(piece: &ParsedTextElement, style: &ParsedTextElement) -> bool {
    piece.fill_color == style.fill_color
        && piece.underline == style.underline
        && piece.font_name.as_deref().map(inline_ruby::family)
            == style.font_name.as_deref().map(inline_ruby::family)
}

/// 行の初めに割注（連名の省名を含む）があるとき、その右の行の最初の文字片 `base` から、割注の文字片を
/// 読む順に並べたものと、割注の後に続く行の中央の字を返す。`pool` は `base` と同じ段でまだつないで
/// いない文字片。
///
/// 回した座標の y の大きい字から順につなぐので、割注の右の行は、前にある行の字（「〇」など）や
/// 割注の後の行の字より先に来る。右の行の字から見ると、行の字は半行ずれていて続きにならず、
/// 割注の左の行の字は行の初めが同じで続きにならない。行の字の中心を行の幅とする仮の行の字を
/// 右の行の始まりに置き、[`split_note`] で割注を読む。
///
/// 次のものは割注ではないので None。右の行と左の行の始まりが [`NOTE_START_RATIO`] より離れるもの
/// （行の字の下に字の大きさの送りで続く、行の途中から始まる隣の行）。割注の後の字が割注の終わりから `max_gap` 以内に始まらないもの
/// （表の上下の行と、その先の別のセルの字）。割注の外側に、字の大きさの送りで隣の行が続くもの
/// （行間を空けずに組んだ表のセルの 2 行、官報 0067）。後に続く字が字面の小さい欧字のもの（[`FOLLOWER_BOX_RATIO`]）。
pub(crate) fn leading_note(
    elements: &[ParsedTextElement],
    base: usize,
    pool: &[usize],
    max_gap: f32,
) -> Option<(Vec<usize>, usize)> {
    let first = &elements[base];
    let size = first.font_size.max(1.0);
    let center = |bounds: &ParsedBounds| (bounds.y0 + bounds.y1) / 2.0;
    let same_size = |index: usize| (elements[index].font_size - first.font_size).abs() <= 0.25;
    if !full(&first.bounds, size) {
        return None;
    }
    // 割注の後の行の字は、右の行の字より半行左（回した座標の y の小さい側）に中心がある。
    let follower = pool
        .iter()
        .copied()
        .filter(|&index| {
            let bounds = &elements[index].bounds;
            index != base
                && same_size(index)
                && bounds.y1 - bounds.y0 >= FOLLOWER_BOX_RATIO * size
                && bounds.x0 > first.bounds.x0
                && off_line(&first.bounds, bounds, size)
                && center(&first.bounds) > center(bounds)
                && center(&first.bounds) - center(bounds) <= 0.6 * size
        })
        .min_by(|&a, &b| elements[a].bounds.x0.total_cmp(&elements[b].bounds.x0))?;
    let line = elements[follower].bounds;
    let host = ParsedBounds {
        x0: first.bounds.x0,
        x1: first.bounds.x0,
        ..line
    };
    let candidates = pool
        .iter()
        .copied()
        .filter(|&index| {
            let bounds = &elements[index].bounds;
            let middle = center(bounds);
            bounds.x0 >= host.x1 - 0.75 * size
                && bounds.x1 > host.x1
                && middle >= line.y0 - size
                && middle <= line.y1 + size
                && bounds.y1 - bounds.y0 <= line.y1 - line.y0 + 0.3 * size
        })
        .collect::<Vec<_>>();
    let note = split_note(elements, (host, first), &candidates, max_gap)?;
    let (start, end) = note
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(x0, x1), &index| {
            (
                x0.min(elements[index].bounds.x0),
                x1.max(elements[index].bounds.x1),
            )
        });
    // 割注の両側の外は行間を空けて隣の行が来る。字の大きさの送りで行が続くもの（表のセルの 2 行と、
    // 隣のセルの半行ずれた行、官報 0067）は割注ではない。
    let (lowest, highest) =
        note.iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(y0, y1), &index| {
                let middle = center(&elements[index].bounds);
                (y0.min(middle), y1.max(middle))
            });
    let outside = pool
        .iter()
        .copied()
        .filter(|&index| {
            let bounds = &elements[index].bounds;
            !note.contains(&index) && full(bounds, size) && bounds.x0 < end && bounds.x1 > start
        })
        .map(|index| {
            let middle = center(&elements[index].bounds);
            if middle < lowest {
                lowest - middle
            } else if middle > highest {
                middle - highest
            } else {
                f32::INFINITY
            }
        })
        .fold(f32::INFINITY, f32::min);
    // 割注の右の行と左の行は割注の始まりからそろって始まる。片側が行の途中から始まるもの（行の字の
    // 下に続く隣の行）は割注ではない。
    let side_start = |upper: bool| {
        note.iter()
            .filter(|&&index| (center(&elements[index].bounds) > center(&line)) == upper)
            .map(|&index| elements[index].bounds.x0)
            .fold(f32::INFINITY, f32::min)
    };
    (note.contains(&base)
        && (side_start(true) - side_start(false)).abs() <= NOTE_START_RATIO * size
        && outside > SOLID_PITCH_RATIO * size
        && (-0.75 * size..max_gap).contains(&(line.x0 - end)))
    .then_some((note, follower))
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

    /// 段より長くなった行は、段の終わりで 2 行に分けて、元の行の上下に半行ずつずらす。行の初めに
    /// 終わりの約物は置かない。段に収まる行は分けない。
    #[test]
    fn a_line_longer_than_the_tier_is_split_around_its_place() {
        let mut line = ParsedTextElement {
            text: "一二三四五六、八九".into(),
            font_size: 8.0,
            bounds: ParsedBounds {
                x0: 16.0,
                x1: 88.0,
                ..bounds(100.0, 108.0)
            },
            ..vertical_pages::tests::text("", 0.0, 0.0, 0.0, 0.0)
        };
        assert_eq!(split_at_line_end(&mut line.clone(), (0.0, 88.0)), None);
        let next = split_at_line_end(&mut line, (0.0, 64.0)).unwrap();
        assert_eq!(
            (line.text.as_str(), next.text.as_str()),
            ("一二三四五", "六、八九")
        );
        assert_eq!((line.bounds.x1, line.bounds.y0), (56.0, 104.0));
        assert_eq!((next.bounds.x0, next.bounds.y0), (0.0, 96.0));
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
