//! 縦書きのページの段の中で、縦の行の間に一本だけ引いた仕切りの縦の罫線を選ぶ。
//!
//! 官報の 1 ページ目は、題字の囲みと目次の間に、段の高さの縦の罫線を引く（官報 0076）。表の辺にも
//! 見出しの帯（[`crate::vertical_band_rules`]）にもならず、DOCX に残らなかった。

use crate::page_frame_rules::{AxisRule, lines};
use crate::{ParsedDocument, ParsedPage, normalized_bounds};

/// 仕切りの罫線とみなす長さの下限（pt）。
const MIN_LENGTH_PT: f32 = 90.0;
/// 直交する線が接しているとみなす距離（pt）。
const CONTACT_PT: f32 = 1.5;
/// 上下の端がそろうとみなす差（pt）。
const ALIGNED_PT: f32 = 3.0;
/// 帯・囲み・表の、端のそろう平行な線を探す距離（pt）。
const PARALLEL_REACH_PT: f32 = 40.0;
/// 字が罫線にかかるとみなす、字の範囲への入り（pt）。
const TEXT_CONTACT_PT: f32 = 1.0;

/// 縦長のページ `page` の仕切りの縦の罫線。
///
/// 横の線が接せず横切りもせず、近くに端のそろう平行な線が無く、どの字も横切らない縦の線。
pub(crate) fn dividers(parsed: &ParsedDocument, page: &ParsedPage) -> Vec<AxisRule> {
    let verticals = lines(parsed, page, true);
    let horizontals = lines(parsed, page, false);
    verticals
        .iter()
        .filter(|rule| rule.to - rule.from >= MIN_LENGTH_PT)
        .filter(|rule| {
            !horizontals.iter().any(|other| {
                (rule.from - CONTACT_PT..=rule.to + CONTACT_PT).contains(&other.at)
                    && (other.from - CONTACT_PT..=other.to + CONTACT_PT).contains(&rule.at)
            })
        })
        .filter(|rule| {
            !verticals.iter().any(|other| {
                other != *rule
                    && (other.at - rule.at).abs() < PARALLEL_REACH_PT
                    && (other.from - rule.from).abs() < ALIGNED_PT
                    && (other.to - rule.to).abs() < ALIGNED_PT
            })
        })
        .filter(|rule| {
            !parsed
                .text_elements
                .iter()
                .filter(|text| text.page == page.page_number && !text.text.trim().is_empty())
                .map(|text| normalized_bounds(text.bounds))
                .any(|b| {
                    b.x0 + TEXT_CONTACT_PT < rule.at
                        && rule.at < b.x1 - TEXT_CONTACT_PT
                        && b.y1 > rule.from
                        && b.y0 < rule.to
                })
        })
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ParsedBounds, ParsedGraphicElement};

    /// 行の間に一本だけ引いた縦の線を選び、囲みの辺・帯の対の線・字を横切る線は選ばない。
    #[test]
    fn only_a_lone_vertical_rule_between_lines_is_a_divider() {
        let line = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        };
        let mut parsed = crate::vertical_pages::tests::document(vec![
            crate::vertical_pages::tests::text("題字", 480.0, 610.0, 540.0, 780.0),
            crate::vertical_pages::tests::text("本文", 96.0, 100.0, 104.0, 300.0),
        ]);
        parsed.graphics = vec![
            line(463.5, 605.0, 463.5, 781.0),
            // 端に横の線が接する囲みの辺。
            line(300.0, 605.0, 300.0, 781.0),
            line(300.0, 781.0, 400.0, 781.0),
            // 帯の対の線。
            line(200.0, 605.0, 200.0, 781.0),
            line(220.0, 605.0, 220.0, 781.0),
            // 字を横切る線。
            line(100.0, 100.0, 100.0, 300.0),
        ];
        let found = dividers(&parsed, &parsed.pages[0]);
        assert_eq!(
            found.iter().map(|rule| rule.at).collect::<Vec<_>>(),
            [463.5]
        );
    }
}
