//! 本文の行分割で末尾注記があふれる場合、余分な空白を原本の位置まで戻す。
use super::*;

/// 単一段の本文に限り、末尾の独立した領域を原本上端からの距離に合わせる。
pub(super) fn correction(
    blocks: &[StructuredBlock],
    page_height: f32,
    margin: &PageMargin,
) -> Option<(usize, u32)> {
    let height = i64::try_from(pdf_points_to_twips(page_height)?).ok()?;
    let bottom = height.checked_sub(i64::from(margin.bottom))?;
    let top = i64::from(margin.top);
    if !(0..bottom).contains(&top) || bottom > height {
        return None;
    }

    // 原本の下端側だけを調べ、通常の行間や中間の段落を候補に含めない。
    let (prior, gap) = blocks
        .windows(2)
        .enumerate()
        .rev()
        .take_while(|(_, pair)| pair[1].top_y() <= page_height * 0.25)
        .find_map(|(index, pair)| {
            let [
                StructuredBlock::Paragraph { line: previous, .. },
                StructuredBlock::Paragraph { line: next, .. },
            ] = pair
            else {
                return None;
            };
            let gap = pdf_vertical_blank_gap_twips(Some(previous), next)?;
            (i64::from(gap) >= height / 4).then_some((index, gap))
        })?;
    let target = i64::try_from(pdf_points_to_twips(
        page_height - blocks[prior + 1].top_y(),
    )?)
    .ok()?;

    let mut flow = top;
    let mut previous = None;
    let mut replacement = None;
    for (index, block) in blocks.iter().enumerate() {
        let StructuredBlock::Paragraph { line, .. } = block else {
            return None;
        };
        let pitch = i64::from(native_line_pitch::height_twips(
            structured_line_max_font_size(line),
        )?);
        if !line.top_y.is_finite()
            || line.top_y > page_height
            || f64::from(line.top_y) * 20. < pitch as f64
        {
            return None;
        }
        let before = pdf_vertical_blank_gap_twips(previous, line).unwrap_or(0);
        if index == prior + 1 {
            replacement = u32::try_from(target - flow).ok();
        }
        flow = flow.checked_add(i64::from(before) + pitch)?;
        previous = Some(line);
    }
    let before = replacement?;
    let reclaimed = gap.checked_sub(before)?;
    (flow > bottom && flow - i64::from(reclaimed) <= bottom).then_some((prior + 1, before))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 断片分割で増えた行高を、下端の独立した注記の前だけで吸収する。
    #[test]
    fn source_gap_only_shrinks_when_the_emitted_flow_overflows() {
        let blocks = [750., 400., 400., 400., 400., 400., 400., 400., 70., 50.]
            .into_iter()
            .enumerate()
            .map(|(flow_index, top_y)| StructuredBlock::Paragraph {
                top_y,
                flow_index,
                tabs: None,
                line: StructuredTextLine {
                    top_y,
                    left_x: 40.,
                    right_x: 100.,
                    alignment: ParagraphAlignment::Left,
                    runs: vec![StructuredTextRun {
                        text: "source".into(),
                        style: StructuredTextStyle {
                            font_size: 10.,
                            ..Default::default()
                        },
                    }],
                    tab_baseline: None,
                    algorithm_marker_baseline: None,
                    split_from_row: false,
                    text: "source".into(),
                },
            })
            .collect::<Vec<_>>();
        assert_eq!(
            correction(&blocks, 800., &PageMargin::new().top(800).bottom(0)),
            Some((8, 5400))
        );
        assert_eq!(
            correction(&blocks, 800., &PageMargin::new().top(400).bottom(0)),
            None
        );
    }
}
