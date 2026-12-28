//! 一つの文字片へつないだ描画の間の空きに、別の字が描かれていれば、その空きで分ける。
//!
//! 官報の柱は「令和8年9月30日水曜日」「(号外第」「215」「号)」を一つの TJ に字間を空けて描き、
//! その空きに大きな「官報」を後から描く。決算公告の 2 行の期間の大きな括弧も、括弧の上半分・
//! 下半分の左右を一つの TJ に描き、その間に「自令和…日」「至令和…日」を後から描く。つないだ
//! ままだと空きに描いた字の位置が無く、読み順で「…水曜日(号外第215号)官報」「）至令和…」になる。
use super::{
    ParsedBounds, ParsedTextElement, SourceCharacterSpacing, WithDrawStarts, normalized_bounds,
};

/// 描画の始まりの分かる文字片のうち、描画の間の空きに別の文字片がある文字片を、その空きで分ける。
/// 分けた文字片の描画の始まりも、分けた片の字の位置に合わせて添える。
///
/// 描画の始まりを添えない文字片は分けない。
pub(crate) fn split(
    texts: Vec<WithDrawStarts>,
    spacing: &SourceCharacterSpacing,
) -> Vec<WithDrawStarts> {
    // ページごとの、空白でない字を描いた矩形（描画の矩形の分かる文字片は描画ごと）と文字片の番号。
    // 描画ごとにみるのは、二つの TJ の描画が互いの空きに交互に入る形（期間の括弧の下半分と
    // 「至令和…日」「（単位：千円）」）のため。
    let mut on_page = std::collections::BTreeMap::<usize, Vec<(usize, ParsedBounds)>>::new();
    for (index, (text, starts)) in texts.iter().enumerate() {
        on_page.entry(text.page).or_default().extend(
            drawn(text, starts.as_deref(), spacing.draw_boxes(text))
                .into_iter()
                .map(|bounds| (index, bounds)),
        );
    }
    let mut output = Vec::with_capacity(texts.len());
    for (index, (text, starts)) in texts.into_iter().enumerate() {
        let pieces = starts.as_deref().and_then(|starts| {
            let boxes = spacing.draw_boxes(&text)?;
            let others = on_page
                .get(&text.page)?
                .iter()
                .filter(|(other, _)| *other != index)
                .map(|(_, bounds)| *bounds)
                .collect::<Vec<_>>();
            split_one(&text, starts, boxes, &others)
        });
        match pieces {
            Some(pieces) => output.extend(pieces),
            None => output.push((text, starts)),
        }
    }
    output
}

/// 文字片 `text` の空白でない字を描いた矩形。描画の始まり `starts` と描画の矩形 `boxes` が分かり
/// 数が合えば描画ごと、そうでなければ文字片の矩形。
fn drawn(
    text: &ParsedTextElement,
    starts: Option<&[(u32, f32)]>,
    boxes: Option<&[ParsedBounds]>,
) -> Vec<ParsedBounds> {
    let chars = text.text.chars().collect::<Vec<_>>();
    match starts
        .zip(boxes)
        .filter(|(starts, boxes)| starts.len() == boxes.len())
    {
        Some((starts, boxes)) => boxes
            .iter()
            .enumerate()
            .filter(|&(draw, _)| {
                let from = starts[draw].0 as usize;
                let to = starts
                    .get(draw + 1)
                    .map_or(chars.len(), |next| next.0 as usize);
                chars
                    .get(from..to.min(chars.len()))
                    .is_some_and(|body| body.iter().any(|ch| !ch.is_whitespace()))
            })
            .map(|(_, bounds)| normalized_bounds(*bounds))
            .collect(),
        None if !text.text.trim().is_empty() => vec![normalized_bounds(text.bounds)],
        None => Vec::new(),
    }
}

/// 文字片 `text` を、描画の矩形 `boxes`（`starts` と同じ順）の間の空きに `others` のどれかが
/// 収まる所で分ける。分けないときは `None`。描画の始まりの字の位置が順に並ばないもの、描画の
/// 矩形と数が合わないものは分けない。
fn split_one(
    text: &ParsedTextElement,
    starts: &[(u32, f32)],
    boxes: &[ParsedBounds],
    others: &[ParsedBounds],
) -> Option<Vec<WithDrawStarts>> {
    if starts.len() < 2
        || boxes.len() != starts.len()
        || starts.windows(2).any(|pair| pair[0].0 >= pair[1].0)
    {
        return None;
    }
    let whole = normalized_bounds(text.bounds);
    let boxes = boxes
        .iter()
        .copied()
        .map(normalized_bounds)
        .collect::<Vec<_>>();
    // 縦に並ぶ文字片（横長のページの左の余白に下から上へ組んだ柱）は、x と y を入れ替えて
    // 横の行と同じく調べる。
    let along = if whole.x1 - whole.x0 < whole.y1 - whole.y0 {
        transposed
    } else {
        std::convert::identity
    };
    let whole_along = along(whole);
    let slack = 0.25 * text.font_size.abs();
    let cuts = (1..boxes.len())
        .filter(|&k| {
            let (left, right) = (along(boxes[k - 1]), along(boxes[k]));
            // 隣り合う描画の間の空き（左から右へ、縦の列は下から上へ並ぶ描画だけ）。
            if right.x0 < left.x1 {
                return false;
            }
            // 空きの中で始まる字（後ろの描画に重なって続く字も。描画を交互に重ねた 2 つの TJ）。
            others.iter().map(|&other| along(other)).any(|other| {
                let middle = (other.y0 + other.y1) / 2.;
                other.x1 > other.x0
                    && other.x0 >= left.x1 - slack
                    && other.x0 <= right.x0 - slack
                    && (whole_along.y0..=whole_along.y1).contains(&middle)
            })
        })
        .collect::<Vec<_>>();
    if cuts.is_empty() {
        return None;
    }
    let chars = text.text.chars().collect::<Vec<_>>();
    let mut pieces = Vec::with_capacity(cuts.len() + 1);
    let mut first = 0usize;
    for end in cuts.into_iter().chain(std::iter::once(starts.len())) {
        let from = usize::try_from(starts[first].0).ok()?;
        let to = match starts.get(end) {
            Some(&(offset, _)) => usize::try_from(offset).ok()?,
            None => chars.len(),
        };
        let body = chars.get(from..to)?;
        let leading = body.iter().take_while(|ch| ch.is_whitespace()).count();
        let trimmed = body.iter().collect::<String>().trim().to_string();
        if !trimmed.is_empty() {
            let bounds = boxes[first..end]
                .iter()
                .copied()
                .reduce(|a, b| ParsedBounds {
                    x0: a.x0.min(b.x0),
                    y0: a.y0.min(b.y0),
                    x1: a.x1.max(b.x1),
                    y1: a.y1.max(b.y1),
                })?;
            // 片の中の描画の始まり（片の字の位置）。描画が一つなら添えない。
            let own = (end - first >= 2).then(|| {
                starts[first..end]
                    .iter()
                    .map(|&(offset, x)| {
                        let at = (offset as usize - from).saturating_sub(leading);
                        (u32::try_from(at).unwrap_or(0), x)
                    })
                    .collect::<Vec<_>>()
            });
            pieces.push((
                ParsedTextElement {
                    bounds,
                    text: trimmed,
                    ..text.clone()
                },
                own,
            ));
        }
        first = end;
    }
    Some(pieces)
}

/// x と y を入れ替えた矩形（縦に並ぶ描画を横の行として調べる）。
fn transposed(bounds: ParsedBounds) -> ParsedBounds {
    ParsedBounds {
        x0: bounds.y0,
        y0: bounds.x0,
        x1: bounds.y1,
        y1: bounds.x1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 描画の始まり（字の位置と表示座標の左端）。
    type Starts = Vec<(u32, f32)>;

    fn bounds(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedBounds {
        ParsedBounds { x0, y0, x1, y1 }
    }

    fn element(text: &str, bounds: ParsedBounds, font_size: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds,
            font_size,
            font_name: Some("Mincho".into()),
            fill_color: None,
            text: text.into(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 横書きの描画の矩形（y は柱の行）。
    fn draw(x0: f32, x1: f32) -> ParsedBounds {
        bounds(x0, 790.4, x1, 800.4)
    }

    /// 官報 0485 の柱。「水曜日」と「(号外第」の間の空きに「官報」が描かれる。
    fn running_head() -> (ParsedTextElement, Starts, Vec<ParsedBounds>) {
        let head = element(
            "令和8年9月30日水曜日(号外第215号)",
            bounds(87.5, 790.4, 477.5, 800.4),
            10.,
        );
        let starts = vec![
            (0, 87.5),
            (2, 110.0),
            (3, 122.5),
            (4, 135.0),
            (5, 147.5),
            (6, 160.0),
            (8, 182.5),
            (9, 202.5),
            (12, 392.5),
            (16, 430.0),
            (19, 462.5),
        ];
        let boxes = vec![
            draw(87.5, 107.5),
            draw(110.0, 115.0),
            draw(122.5, 132.5),
            draw(135.0, 140.0),
            draw(147.5, 157.5),
            draw(160.0, 170.0),
            draw(182.5, 192.5),
            draw(202.5, 232.5),
            draw(392.5, 427.5),
            draw(430.0, 445.0),
            draw(462.5, 477.5),
        ];
        (head, starts, boxes)
    }

    fn texts(pieces: &[(ParsedTextElement, Option<Starts>)]) -> Vec<&str> {
        pieces
            .iter()
            .map(|(piece, _)| piece.text.as_str())
            .collect()
    }

    #[test]
    fn running_head_splits_where_the_title_is_drawn_into_its_gap() {
        let (head, starts, boxes) = running_head();
        let title = bounds(267.5, 790.7, 327.5, 802.7);
        let pieces = split_one(&head, &starts, &boxes, &[title]).unwrap();
        assert_eq!(texts(&pieces), ["令和8年9月30日水曜日", "(号外第215号)"]);
        assert_eq!(pieces[0].0.bounds, bounds(87.5, 790.4, 232.5, 800.4));
        assert_eq!(pieces[1].0.bounds, bounds(392.5, 790.4, 477.5, 800.4));
        // 後ろの片の描画の始まりは、片の中の字の位置にする。
        assert_eq!(
            pieces[1].1.as_deref(),
            Some(&[(0, 392.5), (4, 430.0), (7, 462.5)][..])
        );
        assert_eq!(pieces[0].1.as_ref().map(Vec::len), Some(8));
    }

    #[test]
    fn running_head_stays_whole_without_text_in_its_gap() {
        let (head, starts, boxes) = running_head();
        // 別の行の字、描画に重なる字は空きの字ではない。
        let other_line = bounds(267.5, 760.0, 327.5, 770.0);
        let over_glyphs = bounds(205.0, 790.4, 300.0, 800.4);
        assert!(split_one(&head, &starts, &boxes, &[other_line, over_glyphs]).is_none());
    }

    /// 官報 0000 の 2 行の期間の大きな括弧の下半分。左右の半分の間に「至令和８年３月31日」。
    #[test]
    fn period_bracket_halves_split_around_the_period() {
        let lower = element("\u{EAEE}\u{EAF0}", bounds(617.0, 392.5, 713.0, 400.5), 8.);
        let starts = [(0, 617.0), (1, 705.0)];
        let boxes = [
            bounds(617.0, 392.5, 625.0, 400.5),
            bounds(705.0, 392.5, 713.0, 400.5),
        ];
        // 「至…31日（単位：千円）」は右の半分に重なって後ろまで続く（右の半分は「31日」と「（単位」の間）。
        let period = bounds(625.0, 392.5, 785.0, 400.5);
        let pieces = split_one(&lower, &starts, &boxes, &[period]).unwrap();
        assert_eq!(texts(&pieces), ["\u{EAEE}", "\u{EAF0}"]);
        assert_eq!(pieces[1].0.bounds, boxes[1]);
        assert_eq!(pieces[1].1, None);
    }

    /// 描画の始まりと描画の矩形の数が合わない文字片は、文字片の矩形を描いた矩形とする。
    #[test]
    fn draws_without_a_start_each_fall_back_to_the_whole_piece() {
        let piece = element("官報", bounds(0.0, 0.0, 20.0, 10.0), 10.);
        let boxes = [bounds(0.0, 0.0, 10.0, 10.0), bounds(10.0, 0.0, 20.0, 10.0)];
        assert_eq!(
            drawn(&piece, Some(&[(0, 0.0)]), Some(&boxes)),
            [bounds(0.0, 0.0, 20.0, 10.0)]
        );
    }

    /// 描画の始まりの字の位置が前へ戻る（順に並ばない）文字片は分けない。
    #[test]
    fn draw_starts_out_of_order_do_not_split() {
        let piece = element("令和8年官報号外", bounds(0.0, 0.0, 80.0, 10.0), 10.);
        let starts = [(4, 0.0), (2, 20.0), (6, 60.0)];
        let boxes = [
            bounds(0.0, 0.0, 10.0, 10.0),
            bounds(20.0, 0.0, 30.0, 10.0),
            bounds(60.0, 0.0, 80.0, 10.0),
        ];
        let title = bounds(40.0, 0.0, 55.0, 10.0);
        assert!(split_one(&piece, &starts, &boxes, &[title]).is_none());
    }

    /// 横長のページの柱は、表示座標で下から上へ描く（官報 0914）。「日」と「第」の間の空きに
    /// 描いた「官報」で分ける。
    #[test]
    fn vertical_run_splits_where_the_title_is_drawn_into_its_gap() {
        let head = element(
            "令和8年8月19日水曜日第1771号",
            bounds(41.6, 87.5, 51.6, 457.5),
            10.,
        );
        let column = |y0: f32, y1: f32| bounds(41.6, y0, 51.6, y1);
        let starts = [
            (0, 41.6),
            (2, 41.6),
            (3, 41.6),
            (4, 41.6),
            (5, 41.6),
            (6, 41.6),
            (8, 41.6),
            (9, 41.6),
            (12, 41.6),
            (13, 41.6),
            (17, 41.6),
        ];
        let boxes = [
            column(87.5, 107.5),
            column(110.0, 120.0),
            column(122.5, 132.5),
            column(135.0, 145.0),
            column(147.5, 157.5),
            column(160.0, 180.0),
            column(182.5, 192.5),
            column(202.5, 232.5),
            column(392.5, 402.5),
            column(405.0, 445.0),
            column(447.5, 457.5),
        ];
        let title = bounds(39.3, 267.5, 51.3, 327.5);
        let pieces = split_one(&head, &starts, &boxes, &[title]).unwrap();
        assert_eq!(texts(&pieces), ["令和8年8月19日水曜日", "第1771号"]);
        assert_eq!(pieces[0].0.bounds, column(87.5, 232.5));
        assert_eq!(pieces[1].0.bounds, column(392.5, 457.5));
        // 列の外（本文の段）の字は空きの字ではない。
        let body = bounds(61.0, 267.5, 237.0, 275.5);
        assert!(split_one(&head, &starts, &boxes, &[body]).is_none());
    }
}
