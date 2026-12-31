//! 縦長のページの柱の日付と号数を、描画ごとの字片に分ける。
//!
//! 官報の柱は「令和」「8」「年」「10」…「日」「金曜日」を、字間を空けて一つの TJ に描くことがある
//! （官報 0642）。つないだ字片のままだと途中の字の位置が残らず、代替フォントの細い数字の分だけ、
//! 後ろの曜日が左へ 29pt ずれる。分けた字片は [`super::running_head_tabs`] が原本の位置に置く。
use super::{
    ParsedBounds, ParsedDocument, ParsedTextElement, SourceCharacterSpacing, WithDrawStarts,
    inner_text_gaps, normalized_bounds, parsed_page_display_size_points, running_head_tabs,
};
use std::collections::BTreeMap;

/// 描画の間の空きとみなす幅の下限（字の大きさとの比）。続けて描いた字は分けない。
const MIN_GAP_EM: f32 = 0.1;

/// 縦長のページの上端の、曜日か号数のある柱の字片を、描画の間の空きごとに分ける。
///
/// 曜日のある字片の無いページは、柱か分からないので分けない。
pub(super) fn split(
    texts: Vec<WithDrawStarts>,
    parsed: &ParsedDocument,
    spacing: &SourceCharacterSpacing,
) -> Vec<WithDrawStarts> {
    // 柱の下端の高さ（縦長のページだけ）。
    let floors = parsed
        .pages
        .iter()
        .filter_map(|page| {
            let (width, height) = parsed_page_display_size_points(page);
            (width <= height).then_some((page.page_number, running_head_tabs::HEAD_RATIO * height))
        })
        .collect::<BTreeMap<_, _>>();
    let in_head = |text: &ParsedTextElement| {
        floors
            .get(&text.page)
            .is_some_and(|floor| normalized_bounds(text.bounds).y0 >= *floor)
    };
    // ページごとの、曜日のある字片の上下の範囲。
    let mut dated = BTreeMap::new();
    for (text, _) in &texts {
        if text.text.contains('曜') && in_head(text) {
            let bounds = normalized_bounds(text.bounds);
            dated.insert(text.page, (bounds.y0, bounds.y1));
        }
    }
    texts
        .into_iter()
        .flat_map(|(text, starts)| {
            let middle = (text.bounds.y0 + text.bounds.y1) / 2.;
            let pieces = dated
                .get(&text.page)
                .filter(|(low, high)| (*low..=*high).contains(&middle))
                .and_then(|_| pieces(&text, starts.as_deref()?, spacing.draw_boxes(&text)?));
            pieces.unwrap_or_else(|| vec![(text, starts)])
        })
        .collect()
}

/// 柱の字片 `text` を、描画の矩形 `boxes`（`starts` と同じ順）の間の空きごとに分けた片。描画の
/// 始まりと矩形の数が合わないか、字の位置が順に並ばない字片は分けない。
fn pieces(
    text: &ParsedTextElement,
    starts: &[(u32, f32)],
    boxes: &[ParsedBounds],
) -> Option<Vec<WithDrawStarts>> {
    if boxes.len() != starts.len() || starts.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        return None;
    }
    let cuts = (1..boxes.len())
        .filter(|&k| boxes[k].x0 - boxes[k - 1].x1 >= MIN_GAP_EM * text.font_size)
        .collect();
    inner_text_gaps::cut(text, starts, boxes, cuts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 日付の一つの字片は、続けて描いた「金曜日」を残して、空きのある描画ごとに分ける。
    #[test]
    fn a_date_drawn_with_gaps_is_cut_at_every_gap() {
        let draw = |x0, x1| ParsedBounds {
            x0,
            y0: 790.4,
            x1,
            y1: 800.4,
        };
        let head = ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: draw(87.5, 232.5),
            font_size: 10.,
            font_name: Some("Mincho".into()),
            fill_color: None,
            text: "令和8年金曜日".into(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        let starts = [(0, 87.5), (2, 110.), (3, 122.5), (4, 202.5), (5, 212.5)];
        let boxes = [
            draw(87.5, 107.5),
            draw(110., 120.),
            draw(122.5, 132.5),
            draw(202.5, 212.5),
            draw(212.5, 232.5),
        ];
        let cut = pieces(&head, &starts, &boxes).unwrap();
        let texts = cut
            .iter()
            .map(|(piece, _)| (piece.text.as_str(), piece.bounds.x0))
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            [
                ("令和", 87.5),
                ("8", 110.),
                ("年", 122.5),
                ("金曜日", 202.5)
            ]
        );
        assert!(pieces(&head, &starts, &boxes[..4]).is_none());
    }
}
