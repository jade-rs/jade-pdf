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
    /// もう一方の罫線座標。代表と同じ整数座標なら除かない。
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
        type3_pairs: &[[ParsedGraphicElement; 2]],
    ) -> Self {
        // 両端の二重枠、内側の境界一つ、外枠を閉じる交差線二本が必要。
        if graphics.len() < 7 && type3_pairs.is_empty() {
            return Self::default();
        }
        let axes = [false, true].map(|vertical| {
            detect(parsed, page, graphics, vertical, table_text)
                .or_else(|| detect_type3_pair(page, graphics, vertical, table_text, type3_pairs))
        });
        if axes.iter().any(Option::is_some) {
            graphics.retain(|graphic| {
                [false, true].into_iter().all(|vertical| {
                    axes[usize::from(vertical)].as_ref().is_none_or(|rules| {
                        axis(graphic.bounds, vertical).is_none_or(|(fixed, span)| {
                            rules.span != span.map(|v| v as i32)
                                || rules
                                    .pairs
                                    .binary_search_by_key(&(fixed as i32), |p| p.remove)
                                    .ok()
                                    .is_none_or(|index| {
                                        rules.pairs[index].keep == rules.pairs[index].remove
                                    })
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

/// 整数gridの閉じた表で両端の二重罫線を確認し、内側の二重罫線も同じ太さと間隔かを確かめる。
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
    // 同じ区間を持つ平行線は固定座標の順に並んでいる。離れた単線は別の境界として残す。
    let mut pair_starts = vec![0usize];
    let mut count = 2;
    let mut previous = second;
    let mut outer = [first, second];
    for (fixed, ends) in parallel {
        if ends != span || fixed <= previous {
            return None;
        }
        if fixed - previous <= 3. {
            if pair_starts.last().is_some_and(|start| start + 2 == count) {
                return None;
            }
            pair_starts.push(count - 1);
            outer = [previous, fixed];
        }
        previous = fixed;
        count += 1;
    }
    // 二重罫線は少なくとも両外枠にあり、その間に独立した境界が必要。
    if count < 5 || pair_starts.last().is_none_or(|start| start + 2 != count) {
        return None;
    }
    // 単線が混じる表では、内側の狭い帯が独立した行かどうかは確定できない。
    if pair_starts.len() * 2 != count {
        pair_starts.truncate(1);
        pair_starts.push(count - 2);
    }
    let joins = perpendicular_joins(graphics, vertical, span)?;
    if ![first, second].contains(&joins[0]) || !outer.contains(&joins[1]) {
        return None;
    }

    let mut raw = Vec::with_capacity(count);
    for graphic in parsed.graphics.iter().filter(|g| g.page == page) {
        let Some((fixed, ends)) = axis(normalized_bounds(graphic.bounds), vertical) else {
            continue;
        };
        if !fixed.is_finite() || ends.map(f32::round) != span {
            return None;
        }
        raw.push((fixed, graphic.stroke_width, graphic.dashed));
    }
    if raw.len() != count {
        return None;
    }
    raw.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let width = raw[0].1;
    let rail_distance = raw[1].0 - raw[0].0;
    let gap = rail_distance - width;
    if !(0.25..=1.5).contains(&width) || !(width * 0.5..=width * 2.).contains(&gap) {
        return None;
    }
    let mut pairs = Vec::with_capacity(pair_starts.len());
    for start in pair_starts {
        let (a, wa, a_dashed) = raw[start];
        let (b, wb, b_dashed) = raw[start + 1];
        let band = [a, b];
        if a_dashed
            || b_dashed
            || ![wa, wb].iter().all(|w| (0.25..=1.5).contains(w))
            || (wa - width).abs() > 0.01
            || (wb - width).abs() > 0.01
            || (b - a - rail_distance).abs() > 0.01
        {
            return None;
        }
        let a = a.round() as i32;
        let b = b.round() as i32;
        let keep_second = if start == 0 {
            joins[0] as i32 == b
        } else {
            start + 2 == count && joins[1] as i32 == b
        };
        let (keep, remove) = if keep_second { (b, a) } else { (a, b) };
        pairs.push(Pair { keep, remove, band });
    }
    if has_text_between(page, vertical, span, &pairs, table_text) {
        return None;
    }
    Some(AxisRules {
        span: span.map(|v| v as i32),
        pairs,
        size: NonZeroU8::new(table_border_size_for_pdf_rule(width) as u8)?,
    })
}

/// 表の外側を閉じる直交線の、共通する二つの終端を確かめる。
fn perpendicular_joins(
    graphics: &[ParsedGraphicElement],
    vertical: bool,
    span: [f32; 2],
) -> Option<[f32; 2]> {
    let mut crosses = graphics.iter().filter_map(|g| axis(g.bounds, !vertical));
    let (cross_start, joins) = crosses.next()?;
    let mut cross_end = cross_start;
    for (fixed, ends) in crosses {
        if ends != joins {
            return None;
        }
        cross_end = fixed;
    }
    // 二重の直交線が元の区間より外側にあっても、3pt以内のものだけを許す。
    ((span[0] - 3. ..=span[0]).contains(&cross_start)
        && (span[1]..=span[1] + 3.).contains(&cross_end))
    .then_some(joins)
}

/// 一つの字形の二本なら、反復していない表中央の罫線でも同じ境界を描いたことを確認する。
fn detect_type3_pair(
    page: usize,
    graphics: &[ParsedGraphicElement],
    vertical: bool,
    table_text: &native_table_text::TableTextSource<'_>,
    type3_pairs: &[[ParsedGraphicElement; 2]],
) -> Option<AxisRules> {
    let mut candidates = type3_pairs.iter().filter_map(|[first, second]| {
        let (a, first_span) = axis(normalized_bounds(first.bounds), vertical)?;
        let (b, second_span) = axis(normalized_bounds(second.bounds), vertical)?;
        let width = first.stroke_width;
        let gap = (a - b).abs() - width;
        let span = first_span.map(f32::round);
        (span == second_span.map(f32::round)
            && (0.25..=1.5).contains(&width)
            && (width - second.stroke_width).abs() <= 0.01
            && (width * 0.5..=width * 2.).contains(&gap))
        .then_some(([a.min(b), a.max(b)], span, width))
    });
    let (band, span, width) = candidates.next()?;
    let [first, second] = band.map(f32::round);
    if candidates.next().is_some() || !(0. ..=3.).contains(&(second - first)) {
        return None;
    }

    let mut parallel = graphics.iter().filter_map(|g| axis(g.bounds, vertical));
    let (low, extent) = parallel.next()?;
    if extent != span || low >= first {
        return None;
    }
    let mut high = low;
    let mut rail_count = 0;
    for (fixed, extent) in parallel {
        if extent != span || (first < fixed && fixed < second) {
            return None;
        }
        rail_count += usize::from(fixed == first || fixed == second);
        high = fixed;
    }
    let expected_rails = 1 + usize::from(first != second);
    if rail_count != expected_rails
        || high <= second
        || perpendicular_joins(graphics, vertical, span)? != [low, high]
    {
        return None;
    }

    let pair = Pair {
        keep: first as i32,
        remove: second as i32,
        band,
    };
    if has_text_between(
        page,
        vertical,
        span,
        std::slice::from_ref(&pair),
        table_text,
    ) {
        return None;
    }
    Some(AxisRules {
        span: span.map(|v| v as i32),
        pairs: vec![pair],
        size: NonZeroU8::new(table_border_size_for_pdf_rule(width) as u8)?,
    })
}

/// 原本文字のある狭いセルを保持するため、候補帯と文字範囲の重なりを確認する。
fn has_text_between(
    page: usize,
    vertical: bool,
    span: [f32; 2],
    pairs: &[Pair],
    table_text: &native_table_text::TableTextSource<'_>,
) -> bool {
    table_text.nonempty_texts(page).any(|text| {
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
    })
}
