//! 原本の小数座標を変更せず、従来の表推定だけへ整数gridの互換viewを作る。
use std::{cell::OnceCell, collections::BTreeMap};

use super::{ParsedBounds, ParsedDocument, ParsedGraphicElement, normalized_bounds};

#[cfg(test)]
thread_local! {
    /// ページ別の罫線候補や余白を求める際に参照した文書全体の原本罫線数。
    pub(super) static SOURCE_RULE_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 表候補や余白に使う原本罫線を、複数ページのときだけページ別に索引化する。
pub(super) struct PageRules<'a> {
    /// 従来と同じ描画順の罫線と文書のページ情報。
    parsed: &'a ParsedDocument,
    /// 原本への参照を描画順で保持する。
    by_page: OnceCell<BTreeMap<usize, Vec<&'a ParsedGraphicElement>>>,
}

impl<'a> PageRules<'a> {
    /// 呼出側が罫線を必要とする時点まで索引を作らない。
    pub(super) fn new(parsed: &'a ParsedDocument) -> Self {
        Self {
            parsed,
            by_page: OnceCell::new(),
        }
    }

    /// 指定ページだけを投影し、呼出側が変更できる罫線候補を返す。
    pub(super) fn projected(&self, page_number: usize) -> Vec<ParsedGraphicElement> {
        let rules = if self.parsed.page_count <= 1 {
            page(self.parsed, page_number)
        } else {
            merge(self.rules(page_number).iter().copied().cloned().collect())
        };
        // 公告の囲み（二重線の枠）は表の罫線にしない。縦書きのページの、表を囲む横書きの囲みは、
        // 囲みを表にして周りの縦書きの行と混ぜない。
        let vertical = self.parsed.pages.iter().any(|page| {
            page.page_number == page_number && super::vertical_pages::is_vertical(page)
        });
        if vertical {
            super::notice_frames::without_plain_double_frames(rules)
        } else {
            let rules = super::notice_frames::without_double_frames(rules);
            let display = self
                .parsed
                .pages
                .iter()
                .find(|page| page.page_number == page_number)
                .map(super::display_page_size)
                .filter(|(width, height)| width > height);
            match display {
                Some((_, height)) => super::page_cut_frame::without_clipped_ends(rules, height),
                None => rules,
            }
        }
    }

    /// Wordの左余白に使う、指定ページだけの罫線左端。
    pub(super) fn left_x(&self, page_number: usize) -> Option<f32> {
        if self.parsed.page_count <= 1 {
            return left_x(self.parsed, page_number);
        }
        left_x_from_rules(self.rules(page_number).iter().copied())
    }

    /// 描画順を維持した指定ページの原本罫線を返す。
    pub(super) fn rules(&self, page_number: usize) -> &[&'a ParsedGraphicElement] {
        self.by_page
            .get_or_init(|| {
                let mut pages = BTreeMap::<usize, Vec<_>>::new();
                for rule in original_rules(self.parsed) {
                    pages.entry(rule.page).or_default().push(rule);
                }
                pages
            })
            .get(&page_number)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

/// 原本にある全ページの罫線を描画順で読む。
fn original_rules(parsed: &ParsedDocument) -> impl Iterator<Item = &ParsedGraphicElement> + Clone {
    parsed.graphics.iter().inspect(|_| {
        #[cfg(test)]
        SOURCE_RULE_VISITS.with(|visits| visits.set(visits.get() + 1));
    })
}

/// 向き・ページ・固定座標・区間端を整数へ正規化した比較キー。
fn key(line: &ParsedGraphicElement) -> (bool, usize, i32, i32, i32) {
    let b = line.bounds;
    if b.y0 == b.y1 {
        (false, line.page, b.y0 as i32, b.x0 as i32, b.x1 as i32)
    } else {
        (true, line.page, b.x0 as i32, b.y0 as i32, b.y1 as i32)
    }
}

/// 正規化して整数gridへ投影し、軸に平行な空でない罫線だけを返す。
fn projected_bounds(line: &ParsedGraphicElement) -> Option<ParsedBounds> {
    let raw = normalized_bounds(line.bounds);
    if ![raw.x0, raw.y0, raw.x1, raw.y1, line.stroke_width]
        .iter()
        .all(|v| v.is_finite())
    {
        return None;
    }
    let round = |value: f32| (value.round() as i32) as f32;
    let bounds = ParsedBounds {
        x0: round(raw.x0),
        x1: round(raw.x1),
        y0: round(raw.y0),
        y1: round(raw.y1),
    };
    let horizontal = bounds.y0 == bounds.y1 && bounds.x0 != bounds.x1;
    let vertical = bounds.x0 == bounds.x1 && bounds.y0 != bounds.y1;
    (horizontal || vertical).then_some(bounds)
}

/// 元配列のslotだけで軸・ページごとに連続区間を結合する。
pub(super) fn merge(mut lines: Vec<ParsedGraphicElement>) -> Vec<ParsedGraphicElement> {
    lines.retain_mut(|line| {
        if let Some(bounds) = projected_bounds(line) {
            line.bounds = bounds;
            true
        } else {
            false
        }
    });
    lines.sort_unstable_by_key(key);
    let mut written = 0usize;
    for read in 0..lines.len() {
        let current = lines[read].clone();
        let (axis, page, fixed, start, end) = key(&current);
        if written > 0 {
            let previous = &mut lines[written - 1];
            let (old_axis, old_page, old_fixed, _, old_end) = key(previous);
            if (axis, page, fixed) == (old_axis, old_page, old_fixed)
                && i64::from(start) <= i64::from(old_end) + 1
            {
                if axis {
                    previous.bounds.y1 = old_end.max(end) as f32;
                } else {
                    previous.bounds.x1 = old_end.max(end) as f32;
                }
                previous.stroke_width = previous.stroke_width.max(current.stroke_width);
                continue;
            }
        }
        lines[written] = current;
        written += 1;
    }
    lines.truncate(written);
    lines.sort_unstable_by(|a, b| {
        a.page
            .cmp(&b.page)
            .then(a.bounds.x0.total_cmp(&b.bounds.x0))
            .then(a.bounds.y0.total_cmp(&b.bounds.y0))
            .then(a.bounds.x1.total_cmp(&b.bounds.x1))
            .then(a.bounds.y1.total_cmp(&b.bounds.y1))
    });
    lines
}

/// 一ページの罫線を従来と同じ整数gridへ投影し、元のParsedDocumentを変更しない。
pub(super) fn page(parsed: &ParsedDocument, page: usize) -> Vec<ParsedGraphicElement> {
    merge(
        original_rules(parsed)
            .filter(|g| g.page == page)
            .cloned()
            .collect(),
    )
}

/// ページの非負の罫線左端。非負の区間は結合しても全体の左端が変わらない。
pub(super) fn left_x(parsed: &ParsedDocument, page_number: usize) -> Option<f32> {
    left_x_from_rules(original_rules(parsed).filter(|g| g.page == page_number))
}

/// 負の罫線があるときは、連結後に非負となる区間だけを余白計算に使う。
fn left_x_from_rules<'a>(
    rules: impl Iterator<Item = &'a ParsedGraphicElement> + Clone,
) -> Option<f32> {
    let mut left = None::<f32>;
    for bounds in rules.clone().filter_map(projected_bounds) {
        if bounds.x0 < 0.0 {
            // 負側とつながる区間は結合後に左余白の候補から外れる。
            return merge(rules.cloned().collect())
                .into_iter()
                .map(|g| g.bounds.x0)
                .filter(|x| *x >= 0.0)
                .reduce(f32::min);
        }
        left = Some(left.map_or(bounds.x0, |current| current.min(bounds.x0)));
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_grid_selection_tests::source;
    use proptest::prelude::*;

    /// 指定した座標を持つ罫線を使って結合の影響を確認する。
    fn rule(page: usize, x0: f32, x1: f32, y0: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page,
            bounds: ParsedBounds { x0, x1, y0, y1 },
            stroke_width: 0.25,
            dashed: false,
        }
    }

    /// 負の罫線につながる正の区間は、単独では非負でも左余白に使わない。
    #[test]
    fn rule_joining_negative_coordinates_is_excluded() {
        let mut parsed = source();
        parsed.graphics = vec![
            rule(0, -8.0, 1.0, 6.0, 6.0),
            rule(0, 1.0, 12.0, 6.0, 6.0),
            rule(0, 20.0, 30.0, 10.0, 10.0),
            rule(1, 2.0, 12.0, 7.0, 7.0),
        ];
        assert_eq!(left_x(&parsed, 0), Some(20.0));
        assert_eq!(left_x(&parsed, 1), Some(2.0));
        assert_eq!(left_x(&parsed, 2), None);
    }

    proptest! {
        /// 部分罫線や無効な座標を含め、従来の結合後に求める左端と一致する。
        #[test]
        fn left_edge_matches_projected_rules(
            graphics in prop::collection::vec(
                (0..3_usize, -30..120_i16, -30..120_i16, -30..120_i16,
                 -30..120_i16, 0..3_u8, any::<bool>()),
                0..64,
            ),
            offset in prop_oneof![Just(0.0), Just(20.0)],
        ) {
            let mut parsed = source();
            parsed.graphics = graphics.into_iter().map(|(page, x0, x1, y0, y1, axis, valid)| {
                let x = |i| offset + f32::from(i) / 4.0;
                let y = |i| f32::from(i) / 4.0;
                let mut line = rule(
                    page,
                    x(x0),
                    x(if axis == 1 { x0 } else { x1 }),
                    y(y0),
                    y(if axis == 0 { y0 } else { y1 }),
                );
                if !valid {
                    line.stroke_width = f32::NAN;
                }
                line
            }).collect();
            for number in 0..3 {
                let expected = page(&parsed, number)
                    .into_iter()
                    .map(|g| g.bounds.x0)
                    .filter(|x| *x >= 0.0)
                    .reduce(f32::min);
                prop_assert_eq!(left_x(&parsed, number), expected);
            }
        }
    }
}
