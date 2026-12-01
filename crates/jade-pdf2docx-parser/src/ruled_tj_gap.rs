//! 実測TJ断片の間を隔てる、可視性を確認した縦罫線だけを結合の境界にする。
use crate::{
    ParsedBounds, ParsedGraphicElement, ParsedSourceDiagonal, ParsedTextElement,
    decode::DecodeBudget,
};
use std::cell::OnceCell;

/// 漢字の見出しでは、一em未満の間隔でも物理的な罫線を照合する。
pub(super) fn candidate_gap(previous: &str, current: &str, gap: f32, size: f32) -> bool {
    gap >= size
        || (gap >= size * 0.5
            && previous
                .chars()
                .next_back()
                .is_some_and(|ch| matches!(ch, '\u{3400}'..='\u{9fff}'))
            && current
                .chars()
                .next()
                .is_some_and(|ch| matches!(ch, '\u{3400}'..='\u{9fff}')))
}

/// 通常ページの既存描画を借用し、実際に分離候補が見つかった時だけ可視性を照合する。
pub(super) struct Rules<'a> {
    /// 追加解析を避けるための、旧graphicsの候補。
    legacy: &'a [ParsedGraphicElement],
    /// 同じページのResourceを解決する展開済みmetadata。
    source: &'a [u8],
    /// 原本ページ番号。
    page: usize,
    /// Contents配列を描画順に連結した原本文字列。
    content: &'a [u8],
    /// 同じページの透明度・clip・後続遮蔽を一度だけ検査した内部縦線。
    verified: OnceCell<Option<Vec<ParsedSourceDiagonal>>>,
}

impl<'a> Rules<'a> {
    /// 借用だけで作り、候補のない文字抽出の容量やResource解決を増やさない。
    pub(super) fn new(
        legacy: &'a [ParsedGraphicElement],
        source: &'a [u8],
        page: usize,
        content: &'a [u8],
    ) -> Self {
        Self {
            legacy,
            source,
            page,
            content,
            verified: OnceCell::new(),
        }
    }

    /// 未確認の旧罫線は候補選択に限り、実描画の根拠が揃った同ページの線だけで分離する。
    pub(super) fn separates(
        &self,
        budget: &DecodeBudget,
        previous: &ParsedTextElement,
        current: ParsedBounds,
        baseline: f32,
    ) -> bool {
        let left = previous.bounds;
        if previous.page != self.page
            || ![left.x0, left.x1, current.x0, current.x1, baseline]
                .into_iter()
                .all(f32::is_finite)
            || left.x0 >= left.x1
            || current.x0 >= current.x1
            || left.x1 >= current.x0
            || previous.baseline_y.is_none()
            || !crate::text_baseline::compatible(previous.baseline_y, Some(baseline))
        {
            return false;
        }
        let mut candidate = false;
        for rule in self.legacy {
            if budget.is_stopped() {
                return false;
            }
            if rule.page == self.page
                && !rule.dashed
                && between(
                    left.x1,
                    current.x0,
                    baseline,
                    rule.bounds,
                    rule.stroke_width,
                )
            {
                candidate = true;
                break;
            }
        }
        if !candidate {
            return false;
        }
        let Some(rules) = self.verified.get_or_init(|| {
            super::source_diagonals::vertical_rules(budget, self.source, self.page, self.content)
        }) else {
            return false;
        };
        for rule in rules {
            if budget.is_stopped() {
                return false;
            }
            let bounds = ParsedBounds {
                x0: rule.start[0],
                x1: rule.end[0],
                y0: rule.start[1],
                y1: rule.end[1],
            };
            if between(left.x1, current.x0, baseline, bounds, rule.stroke_width) {
                return true;
            }
        }
        false
    }
}

/// 原本のstroke全幅が両文字矩形の間に収まり、同じbaselineを縦に跨ぐか確認する。
fn between(left: f32, right: f32, baseline: f32, b: ParsedBounds, width: f32) -> bool {
    [b.x0, b.x1, b.y0, b.y1, width]
        .into_iter()
        .all(f32::is_finite)
        && width > 0.
        && b.x0 == b.x1
        && left < b.x0 - width * 0.5
        && b.x0 + width * 0.5 < right
        && b.y0.min(b.y1) < baseline
        && baseline < b.y0.max(b.y1)
}
