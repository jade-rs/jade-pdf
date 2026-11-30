//! 同じ間隔で反復する二重罫線を、閉じた表の一つの論理境界として扱う。
use std::num::NonZeroU8;

use super::{
    ParsedBounds, ParsedDocument, ParsedGraphicElement, native_table_text, normalized_bounds,
    table_border_size_for_pdf_rule,
};

/// 同じ全幅または全高を覆う、確認済みの二重罫線。
#[derive(Default)]
pub(super) struct DoubleRules {
    /// 水平および垂直の罫線群。
    axes: [Option<AxisRules>; 2],
}

/// 同じ区間・間隔・太さを持つ、閉じた表の一方向の二重罫線。
struct AxisRules {
    /// 二つの外側の交差罫線と共有する区間。
    span: [i32; 2],
    /// 代表する論理境界と、余分な行や列を作るもう一方の線。
    pairs: Vec<Pair>,
    /// Wordが二重罫線の各線に指定する線幅。
    size: NonZeroU8,
}

/// 一つのセル境界として扱う二本の線。
struct Pair {
    /// 整数gridに残す実在の罫線座標。
    keep: i32,
    /// 表構造から除くもう一方の罫線座標。
    remove: i32,
    /// 原本文字の有無を確認する二本の固定座標。
    band: [f32; 2],
}

impl DoubleRules {
    /// 原本の線幅と隙間を照合できる場合だけ、表推定用の罫線を絞る。
    pub(super) fn collapse(
        parsed: &ParsedDocument,
        page: usize,
        table_text: &native_table_text::TableTextSource<'_>,
        graphics: &mut Vec<ParsedGraphicElement>,
    ) -> Self {
        // 少なくとも反復する三組と、閉じた外枠の交差線二本が必要。
        if graphics.len() < 8 {
            return Self::default();
        }
        let axes =
            [false, true].map(|vertical| detect(parsed, page, graphics, vertical, table_text));
        if axes.iter().any(Option::is_some) {
            graphics.retain(|graphic| {
                [false, true].into_iter().all(|vertical| {
                    axes[usize::from(vertical)].as_ref().is_none_or(|rules| {
                        axis(graphic.bounds, vertical).is_none_or(|(fixed, span)| {
                            rules.span != span.map(|v| v as i32)
                                || rules
                                    .pairs
                                    .binary_search_by_key(&(fixed as i32), |p| p.remove)
                                    .is_err()
                        })
                    })
                })
            });
        }
        Self { axes }
    }

    /// セル辺を最後まで覆う二重罫線の幅を、Wordの1/8pt単位で返す。
    pub(super) fn size(
        &self,
        vertical: bool,
        fixed: i32,
        start: i32,
        end: i32,
    ) -> Option<NonZeroU8> {
        let rules = self.axes[usize::from(vertical)].as_ref()?;
        (rules.span[0] <= start
            && end <= rules.span[1]
            && rules.pairs.binary_search_by_key(&fixed, |p| p.keep).is_ok())
        .then_some(rules.size)
    }
}

/// 指定方向の実在の線分を、固定座標と正規化した区間へ分ける。
fn axis(bounds: ParsedBounds, vertical: bool) -> Option<(f32, [f32; 2])> {
    if vertical {
        (bounds.x0 == bounds.x1 && bounds.y0 < bounds.y1)
            .then_some((bounds.x0, [bounds.y0, bounds.y1]))
    } else {
        (bounds.y0 == bounds.y1 && bounds.x0 < bounds.x1)
            .then_some((bounds.y0, [bounds.x0, bounds.x1]))
    }
}

/// 整数grid上の閉じた表で、すべての平行境界が二本ずつ反復していることを確かめる。
fn detect(
    parsed: &ParsedDocument,
    page: usize,
    graphics: &[ParsedGraphicElement],
    vertical: bool,
    table_text: &native_table_text::TableTextSource<'_>,
) -> Option<AxisRules> {
    let mut parallel = graphics.iter().filter_map(|g| axis(g.bounds, vertical));
    let (first, span) = parallel.next()?;
    let (second, second_span) = parallel.next()?;
    let distance = second - first;
    if !(1. ..=3.).contains(&distance) || span != second_span {
        return None;
    }
    // 同じ区間を持つ平行線は固定座標の順に並んでいる。
    let mut outer = [first, second];
    let mut count = 2;
    while let Some((a, a_span)) = parallel.next() {
        let (b, b_span) = parallel.next()?;
        if span != a_span || span != b_span || a - outer[1] <= 3. || !(1. ..=3.).contains(&(b - a))
        {
            return None;
        }
        outer = [a, b];
        count += 2;
    }
    if count < 6 {
        return None;
    }
    let mut crosses = graphics.iter().filter_map(|g| axis(g.bounds, !vertical));
    let (cross_start, joins) = crosses.next()?;
    let mut cross_end = cross_start;
    for (fixed, ends) in crosses {
        if ends != joins {
            return None;
        }
        cross_end = fixed;
    }
    // 交差線は両端を閉じ、同じ罫線上で終端する。二重の交差線の外側は最大3pt離れる。
    if cross_start > span[0]
        || cross_start < span[0] - 3.
        || cross_end < span[1]
        || cross_end > span[1] + 3.
        || ![first, second].contains(&joins[0])
        || !outer.contains(&joins[1])
    {
        return None;
    }

    let mut raw = Vec::with_capacity(count);
    for graphic in parsed.graphics.iter().filter(|g| g.page == page) {
        let Some((fixed, ends)) = axis(normalized_bounds(graphic.bounds), vertical) else {
            continue;
        };
        let width = graphic.stroke_width;
        if !fixed.is_finite()
            || ends.map(f32::round) != span
            || !(0.25..=1.5).contains(&width)
            || graphic.dashed
        {
            return None;
        }
        raw.push((fixed, width));
    }
    if raw.len() != count {
        return None;
    }
    raw.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let width = raw[0].1;
    let rail_distance = raw[1].0 - raw[0].0;
    let gap = rail_distance - width;
    if gap < width * 0.5 || gap > width * 2. {
        return None;
    }
    let mut pairs = Vec::with_capacity(count / 2);
    for (index, rails) in raw.chunks_exact(2).enumerate() {
        let [(a, wa), (b, wb)] = [rails[0], rails[1]];
        let band = [a, b];
        if (wa - width).abs() > 0.01
            || (wb - width).abs() > 0.01
            || (b - a - rail_distance).abs() > 0.01
        {
            return None;
        }
        let a = a.round() as i32;
        let b = b.round() as i32;
        let keep_second = if index == 0 {
            joins[0] as i32 == b
        } else {
            index + 1 == count / 2 && joins[1] as i32 == b
        };
        let (keep, remove) = if keep_second { (b, a) } else { (a, b) };
        pairs.push(Pair { keep, remove, band });
    }
    // 原本文字がある狭いセルの可能性を除く。候補帯は固定座標順に走査する。
    if table_text.nonempty_texts(page).any(|text| {
        let b = normalized_bounds(text.bounds);
        let (lo, hi, start, end) = if vertical {
            (b.x0, b.x1, b.y0, b.y1)
        } else {
            (b.y0, b.y1, b.x0, b.x1)
        };
        if end <= span[0] || start >= span[1] {
            return false;
        }
        let next = pairs.partition_point(|pair| pair.band[1] <= lo);
        pairs.get(next).is_some_and(|pair| pair.band[0] < hi)
    }) {
        return None;
    }
    Some(AxisRules {
        span: span.map(|v| v as i32),
        pairs,
        size: NonZeroU8::new(table_border_size_for_pdf_rule(width) as u8)?,
    })
}
