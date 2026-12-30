//! 縦書きのページの段と段の間に原本が引いた区切りの罫線を、Word の段組みの境界線
//! （`w:cols w:sep="1"`）として出す。
//!
//! 縦書きの section では段組みの段が上下の段になり、段の境界線は段と段の間の横の線になる。
//! 原本の区切りの罫線は段を分けるのに使うだけで DOCX には残らなかった。境界線は section の
//! すべての段の間に引かれるので、すべての境に原本の罫線があるページだけに付ける。

use super::{
    JOINED_SEPARATOR_SPAN, MAX_SEPARATOR_THICKNESS, band_height, normalized_bounds, tier_count,
    tier_of,
};
use crate::{ParsedDocument, ParsedPage};

/// 縦書きの section の段の範囲と、段の間の区切りの罫線（回した座標、pt）。
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SectionTiers {
    /// 段の左右の範囲（回した座標の x。原本の上の段から順）。
    pub(crate) spans: Vec<(f32, f32)>,
    /// 段の境ごとの区切りの罫線の x。すべての境に罫線があるときだけ `spans.len() - 1` 個、
    /// そうでなければ空。
    pub(crate) rules: Vec<f32>,
}

impl From<Vec<(f32, f32)>> for SectionTiers {
    /// 区切りの罫線の無い段の範囲。
    fn from(spans: Vec<(f32, f32)>) -> Self {
        Self {
            spans,
            rules: Vec::new(),
        }
    }
}

/// 罫線が段の字の範囲からはみ出してよい距離（pt）。
const TEXT_SLACK_PT: f32 = 0.5;
/// 同じ位置の罫線の切れ端とみなす x の差（pt）。
const SAME_X_PT: f32 = 0.5;

/// 段に積んだページ `page` の、段の境ごとの区切りの罫線の x（回した座標）。
///
/// 区切りの罫線は、前の段の字の終わりと次の段の字の始まりの間にある、段の高さの大半を通る
/// 細い実線（切れ端はつないで測る）。一つの境でも罫線が無ければ空を返す。
pub(crate) fn boundary_rules(
    parsed: &ParsedDocument,
    page: &ParsedPage,
    text_tiers: &[(f32, f32)],
) -> Vec<f32> {
    if text_tiers.len() < 2 || text_tiers.len() != tier_count(page) {
        return Vec::new();
    }
    let span = JOINED_SEPARATOR_SPAN * band_height(page);
    // 細い縦の実線（x、段、長さ）。
    let mut pieces: Vec<(f32, usize, f32)> = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page.page_number && !graphic.dashed)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(|bounds| bounds.x1 - bounds.x0 <= MAX_SEPARATOR_THICKNESS)
        .map(|bounds| {
            (
                (bounds.x0 + bounds.x1) / 2.0,
                tier_of(page, (bounds.y0 + bounds.y1) / 2.0),
                bounds.y1 - bounds.y0,
            )
        })
        .filter(|(x, _, length)| x.is_finite() && length.is_finite())
        .collect();
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut lines: Vec<(f32, usize, f32)> = Vec::new();
    for (x, tier, length) in pieces {
        match lines.last_mut() {
            Some(last) if last.1 == tier && x - last.0 <= SAME_X_PT => last.2 += length,
            _ => lines.push((x, tier, length)),
        }
    }
    let mut rules = Vec::new();
    for pair in text_tiers.windows(2) {
        let (end, start) = (pair[0].1, pair[1].0);
        let Some(&(x, ..)) = lines.iter().find(|(x, _, length)| {
            *length >= span && *x >= end - TEXT_SLACK_PT && *x <= start + TEXT_SLACK_PT
        }) else {
            return Vec::new();
        };
        rules.push(x);
    }
    rules
}

/// 縦書きの section の段間の上限（pt。[`super::MAX_COLUMN_SPACE_TWIPS`] と同じ）。
const COLUMN_SPACE_PT: f32 = 2.0;
/// 境界線を原本の罫線の位置とみなす距離の上限（pt）。官報の段は罫線の両側に 4pt ずつ空け、
/// 段間は次の段の字の直前に置くので、境界線は罫線の 3pt 後ろに来る。
const RULE_TOLERANCE_PT: f32 = 4.0;

/// 段の範囲 `spans` のまま引く境界線（段間の真ん中）が、どの境でも原本の区切りの罫線 `rules`
/// の近くに来るなら罫線を返し、一つでも離れるなら空を返す。
///
/// 段の範囲は変えない。前の段を罫線の位置で終えると、LibreOffice の字送りが原本より長い行
/// （縦中横の数字など）が折り返し、段があふれる（官報 0151 は 2.25pt 縮めてページが増えた）。
pub(crate) fn place(spans: &[(f32, f32)], rules: Vec<f32>) -> Vec<f32> {
    if rules.len() + 1 != spans.len() {
        return Vec::new();
    }
    let near = rules.iter().zip(spans.windows(2)).all(|(&rule, pair)| {
        // [`super::section_with_columns`] と同じく、段間は次の段の始まりの直前に置く。
        let space = (pair[1].0 - pair[0].1).clamp(0.0, COLUMN_SPACE_PT);
        (pair[1].0 - space / 2.0 - rule).abs() <= RULE_TOLERANCE_PT
    });
    if near { rules } else { Vec::new() }
}

/// `w:cols` の開始タグに、段の境界線を引く `w:sep="1"` を足す。
pub(crate) fn with_separator(cols: &str) -> String {
    match cols.strip_prefix("<w:cols") {
        Some(rest) => format!("<w:cols w:sep=\"1\"{rest}"),
        None => cols.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vertical_pages::MARK;
    use crate::{ParsedBounds, ParsedGraphicElement};

    /// 2 段に積んだ回した座標のページ（1 段の高さ 595pt）。
    fn stacked(graphics: Vec<ParsedGraphicElement>) -> ParsedDocument {
        let mut parsed = crate::vertical_pages::tests::document(Vec::new());
        parsed.pages[0].width = 842.0;
        parsed.pages[0].height = 2.0 * 595.0;
        parsed.pages[0].rotation = MARK + 2 * 360;
        parsed.graphics = graphics;
        parsed
    }

    /// 回した座標の縦の罫線（x、下端、上端）。
    fn rule(x: f32, y0: f32, y1: f32, dashed: bool) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0,
                x1: x,
                y1,
            },
            stroke_width: 0.5,
            dashed,
        }
    }

    /// 段の字の間を段の高さいっぱいに通る罫線を、段の区切りとして返す（官報 0001 の座標）。
    #[test]
    fn a_full_rule_between_the_tiers_is_the_boundary() {
        let text_tiers = [(57.0, 237.0), (245.2, 420.0)];
        let parsed = stacked(vec![rule(241.0, 595.0 + 46.0, 595.0 + 549.0, false)]);
        assert_eq!(
            boundary_rules(&parsed, &parsed.pages[0], &text_tiers),
            vec![241.0]
        );
    }

    /// 切れ端は同じ x でつないで測る。
    #[test]
    fn rule_pieces_at_the_same_x_are_joined() {
        let text_tiers = [(57.0, 237.0), (245.2, 420.0)];
        let parsed = stacked(vec![
            rule(241.0, 595.0 + 46.0, 595.0 + 300.0, false),
            rule(241.2, 595.0 + 320.0, 595.0 + 549.0, false),
        ]);
        assert_eq!(
            boundary_rules(&parsed, &parsed.pages[0], &text_tiers),
            vec![241.0]
        );
    }

    /// 短い線・破線・字の中の線は区切りにしない。
    #[test]
    fn short_dashed_or_inner_rules_are_not_boundaries() {
        let text_tiers = [(57.0, 237.0), (245.2, 420.0)];
        for graphic in [
            rule(241.0, 595.0 + 46.0, 595.0 + 200.0, false),
            rule(241.0, 595.0 + 46.0, 595.0 + 549.0, true),
            rule(200.0, 595.0 + 46.0, 595.0 + 549.0, false),
        ] {
            let parsed = stacked(vec![graphic]);
            assert!(boundary_rules(&parsed, &parsed.pages[0], &text_tiers).is_empty());
        }
    }

    /// 次の段の始まりの直前の段間が罫線の近くにあれば、境界線を引く（官報 0001。境界線は
    /// 244.2pt、罫線は 241pt）。
    #[test]
    fn a_rule_near_the_column_space_is_drawn() {
        let spans = [
            (57.0, 241.0),
            (245.2, 420.6),
            (425.0, 604.6),
            (609.0, 793.0),
        ];
        assert_eq!(
            place(&spans, vec![241.0, 425.0, 609.0]),
            vec![241.0, 425.0, 609.0]
        );
    }

    /// 一つの境でも境界線が罫線から離れるなら、境界線を引かない（官報 0043。罫線は前の段の
    /// 字の際の 425pt、次の段は 438pt から）。
    #[test]
    fn a_rule_far_from_the_column_space_is_not_drawn() {
        let spans = [(57.0, 425.0), (438.0, 793.0)];
        assert!(place(&spans, vec![425.0]).is_empty());
    }

    /// 境界線の印は `w:cols` の開始タグに付ける。
    #[test]
    fn the_separator_goes_on_the_cols_element() {
        assert_eq!(
            with_separator(r#"<w:cols w:num="2" w:space="40" w:equalWidth="0">"#),
            r#"<w:cols w:sep="1" w:num="2" w:space="40" w:equalWidth="0">"#
        );
    }
}
