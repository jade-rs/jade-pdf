//! 一つの囲みに上下・左右へ並ぶ公告と表を、一段ずつの区画に切り分ける。
use super::*;

/// 区画に置く公告・表・字の範囲が、切る位置を越えてよい距離（pt）。
const CUT_TOLERANCE: f32 = 1.5;
/// 囲みの中の仕切り線とみなす、区画の辺に対する長さの下限。
const SEPARATOR_RATIO: f32 = 0.9;

/// 一つの囲みで組んでみる区画の数の上限。組めない区画のある囲みで、切る順の組み合わせを試し尽くさない。
const MAX_ATTEMPTS: usize = 256;

/// 囲みを切り分けるときに分断しない要素。
pub(super) struct Contents<'a> {
    /// 表と縦書きの公告の範囲。
    pub(super) blocks: &'a [ParsedBounds],
    /// 空白でない字の範囲。
    pub(super) texts: &'a [ParsedBounds],
    /// 囲みの中の横の実線の y 座標と x の範囲。
    pub(super) rules: &'a [ParsedBounds],
}

/// 区画 `cell` を `build` が組める大きさまで切り分け、組んだ結果を並べて返す。
///
/// そのまま組めない区画は、幅いっぱいの仕切り線、上の表・公告のすぐ下、左の表・公告のすぐ右の順に、
/// 表・公告・字のどれも横切らない位置で二つに切る。どう切っても組めないか、[`MAX_ATTEMPTS`] 回で組めなければ
/// `None`。
pub(super) fn split<T>(
    cell: ParsedBounds,
    contents: &Contents<'_>,
    build: &mut dyn FnMut(ParsedBounds) -> Option<T>,
) -> Option<Vec<T>> {
    let mut attempts = MAX_ATTEMPTS;
    split_within(cell, contents, build, &mut attempts)
}

/// 残り `attempts` 回までで [`split`] する。
fn split_within<T>(
    cell: ParsedBounds,
    contents: &Contents<'_>,
    build: &mut dyn FnMut(ParsedBounds) -> Option<T>,
    attempts: &mut usize,
) -> Option<Vec<T>> {
    *attempts = attempts.checked_sub(1)?;
    if let Some(built) = build(cell) {
        return Some(vec![built]);
    }
    cuts(cell, contents)
        .into_iter()
        .find_map(|(first, second)| {
            let mut built = split_within(first, contents, build, attempts)?;
            built.extend(split_within(second, contents, build, attempts)?);
            Some(built)
        })
}

/// 区画 `cell` を二つに切る候補（上と下、または左と右）。
fn cuts(cell: ParsedBounds, contents: &Contents<'_>) -> Vec<(ParsedBounds, ParsedBounds)> {
    let inside = |items: &[ParsedBounds]| {
        items
            .iter()
            .copied()
            .filter(|&item| owns(cell, item))
            .collect::<Vec<_>>()
    };
    let (blocks, texts) = (inside(contents.blocks), inside(contents.texts));
    let width = cell.x1 - cell.x0;
    let ruled = contents
        .rules
        .iter()
        .filter(|rule| owns(cell, **rule) && rule.x1 - rule.x0 >= SEPARATOR_RATIO * width)
        .map(|rule| rule.y0);
    // 表・公告の下端と、その下で最も高い字・表・公告の上端との中央。
    let below = blocks.iter().filter_map(|block| {
        blocks
            .iter()
            .chain(&texts)
            .filter(|item| f32::midpoint(item.y0, item.y1) < block.y0)
            .map(|item| item.y1)
            .reduce(f32::max)
            .map(|next| f32::midpoint(block.y0, next).min(block.y0))
    });
    let beside = blocks.iter().filter_map(|block| {
        blocks
            .iter()
            .chain(&texts)
            .filter(|item| f32::midpoint(item.x0, item.x1) > block.x1)
            .map(|item| item.x0)
            .reduce(f32::min)
            .map(|next| f32::midpoint(block.x1, next).max(block.x1))
    });
    // 両側に表か公告があり、どの要素も切らない位置だけを使う。
    let divides = |at: f32, span: fn(&ParsedBounds) -> (f32, f32)| {
        let sides = blocks
            .iter()
            .map(|block| {
                let (start, end) = span(block);
                f32::midpoint(start, end) > at
            })
            .collect::<Vec<_>>();
        sides.contains(&true)
            && sides.contains(&false)
            && !blocks.iter().chain(&texts).any(|item| {
                let (start, end) = span(item);
                start < at - CUT_TOLERANCE && end > at + CUT_TOLERANCE
            })
    };
    let rows = ruled
        .chain(below)
        .filter(|&y| divides(y, |b| (b.y0, b.y1)))
        .map(|y| {
            (
                ParsedBounds { y0: y, ..cell },
                ParsedBounds { y1: y, ..cell },
            )
        });
    let columns = beside.filter(|&x| divides(x, |b| (b.x0, b.x1))).map(|x| {
        (
            ParsedBounds { x1: x, ..cell },
            ParsedBounds { x0: x, ..cell },
        )
    });
    // 切る位置に乗る表は両側の区画に入り、区画が小さくならないので、表を分け切る位置だけを使う。
    let count = |cell: ParsedBounds| blocks.iter().filter(|block| owns(cell, **block)).count();
    rows.chain(columns)
        .filter(|&(first, second)| {
            let (first, second) = (count(first), count(second));
            first > 0 && second > 0 && first + second == blocks.len()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 範囲。
    fn area(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedBounds {
        ParsedBounds { x0, y0, x1, y1 }
    }

    /// 官報 0754 の形（左に縦に長い表、右に公告と表の二段）を、要素が一つずつの区画に切る。
    /// 字を横切らないと切れない配置は組まない。
    #[test]
    fn mixed_columns_are_cut_without_crossing_any_item() {
        let cell = area(0., 0., 300., 300.);
        let blocks = [
            area(10., 10., 140., 220.),
            area(160., 160., 290., 290.),
            area(160., 10., 290., 100.),
        ];
        let mut texts = vec![area(170., 110., 280., 120.), area(20., 240., 130., 250.)];
        let count = |cell: ParsedBounds| blocks.iter().filter(|block| owns(cell, **block)).count();
        let run = |texts: &[ParsedBounds]| {
            split(
                cell,
                &Contents {
                    blocks: &blocks,
                    texts,
                    rules: &[],
                },
                &mut |cell| (count(cell) == 1).then_some(cell),
            )
        };
        let cells = run(&texts).expect("三つの区画に切れる");
        assert_eq!(cells.len(), 3);
        let lower = cells
            .iter()
            .find(|cell| owns(**cell, blocks[2]))
            .expect("右下の表の区画");
        assert!(lower.y1 > 120., "見出しは下の表と同じ区画に入る");
        texts.push(area(100., 130., 200., 140.));
        assert!(run(&texts).is_none());
    }

    /// 仕切り線の上に乗る低い表は、上下のどちらの区画にも入る。区画の小さくならない切り方を繰り返さず、
    /// ほかの位置で切る。
    #[test]
    fn a_block_on_a_separator_does_not_repeat_the_same_cut() {
        let blocks = [
            area(10., 99., 140., 101.),
            area(10., 160., 140., 220.),
            area(10., 240., 140., 280.),
        ];
        let cells = split(
            area(0., 0., 300., 300.),
            &Contents {
                blocks: &blocks,
                texts: &[],
                rules: &[area(5., 100., 295., 100.)],
            },
            &mut |cell| {
                (blocks.iter().filter(|block| owns(cell, **block)).count() == 1).then_some(cell)
            },
        )
        .expect("表と表の間で切れる");
        assert_eq!(cells.len(), 3);
    }

    /// 組めない表の並びでは、切る順の組み合わせを試し尽くす前にあきらめる。
    #[test]
    fn an_unbuildable_row_of_blocks_is_given_up_early() {
        let blocks = (0..12)
            .map(|index| {
                let x = 20. * index as f32;
                area(x + 2., 10., x + 18., 90.)
            })
            .collect::<Vec<_>>();
        let mut attempts = 0;
        let cells = split::<()>(
            area(0., 0., 240., 100.),
            &Contents {
                blocks: &blocks,
                texts: &[],
                rules: &[],
            },
            &mut |_| {
                attempts += 1;
                None
            },
        );
        assert!(cells.is_none());
        assert!(attempts <= 256, "{attempts}");
    }
}
