//! 水平に分割した原本行を、実段組のない本文で編集可能な行へ戻す。
use super::*;

/// 後続断片のrun番号と原本の横位置を持つタブ。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Stops {
    /// (run番号, section原点からの位置) の並び。
    positions: Vec<(usize, usize)>,
    /// 最後の断片の占有右端。
    right: f64,
}

impl Stops {
    /// 原本の各runと後続断片用のWordタブを段落へ出す。
    pub(super) fn paragraph(self, line: &StructuredTextLine) -> Paragraph {
        let mut stops = self.positions.into_iter().peekable();
        let mut paragraph = Paragraph::new();
        for (index, run) in line.runs.iter().enumerate() {
            if let Some((_, position)) = stops.next_if(|(run, _)| *run == index) {
                paragraph = source_cell_tab_stops::add_tab(
                    paragraph,
                    position,
                    docx_rs::TabValueType::Left,
                );
            }
            paragraph = paragraph.add_run(docx_run_from_structured_run(run));
        }
        paragraph
    }
}

/// 一つの断片に属す全要素のbaselineが一致することを確認する。
pub(super) fn baseline(texts: &[&ParsedTextElement]) -> Option<f32> {
    let anchor = texts.first()?.baseline_y?;
    if !anchor.is_finite() {
        return None;
    }
    texts
        .iter()
        .all(|text| text.baseline_y.is_some_and(|y| (y - anchor).abs() <= 0.1))
        .then_some(anchor)
}

/// 表・画像・異なるbaselineをまたがず、連続する本文断片だけをまとめる。
pub(super) fn combine(
    blocks: &mut [StructuredBlock],
    origin: f32,
    width: f32,
    fonts: &[ParsedEmbeddedFont],
) -> usize {
    let (Some(origin), Some(limit)) = (
        pdf_points_to_indent_twips(origin).map(f64::from),
        pdf_points_to_twips(width).map(|width| width as f64),
    ) else {
        return blocks.len();
    };
    let mut count = 0;
    for index in 0..blocks.len() {
        if count > 0 {
            let (before, rest) = blocks.split_at_mut(index);
            if merge(&mut before[count - 1], &mut rest[0], origin, limit, fonts) {
                continue;
            }
        }
        blocks.swap(count, index);
        count += 1;
    }
    count
}

/// 次の断片が明示タブと用紙幅の内側に収まる場合にだけ連結する。
fn merge(
    left: &mut StructuredBlock,
    right: &mut StructuredBlock,
    origin: f64,
    limit: f64,
    fonts: &[ParsedEmbeddedFont],
) -> bool {
    let (
        StructuredBlock::Paragraph {
            line: left,
            top_y,
            tabs,
            ..
        },
        StructuredBlock::Paragraph { line: right, .. },
    ) = (left, right)
    else {
        return false;
    };
    let Some((left_baseline, right_baseline)) = left.tab_baseline.zip(right.tab_baseline) else {
        return false;
    };
    if (left_baseline - right_baseline).abs() > 0.1 || left.right_x + 0.5 >= right.left_x {
        return false;
    }
    let position = (f64::from(right.left_x) * 20. - origin).round();
    if !(1.0..=f64::from(i32::MAX)).contains(&position) {
        return false;
    }
    let target = origin + position;
    let left_end = if let Some(stops) = tabs.as_ref() {
        Some(stops.right)
    } else {
        occupied_end(left, (f64::from(left.left_x) * 20.).round(), fonts)
    };
    let Some(right_end) = occupied_end(right, target, fonts) else {
        return false;
    };
    if left_end.is_none_or(|end| end + 1. >= target) || right_end + 1. > limit {
        return false;
    }
    let stops = tabs.get_or_insert_with(|| Stops {
        positions: Vec::new(),
        right: right_end,
    });
    stops.positions.push((left.runs.len(), position as usize));
    stops.right = right_end;
    left.runs.append(&mut right.runs);
    left.text.push_str(&right.text);
    left.right_x = right.right_x;
    left.top_y = left.top_y.max(right.top_y);
    left.alignment = ParagraphAlignment::Left;
    *top_y = left.top_y;
    true
}

/// 確定済みの書式から行の占有幅を保守的に見積もり、収まりを確認する。
fn occupied_end(
    line: &StructuredTextLine,
    origin: f64,
    fonts: &[ParsedEmbeddedFont],
) -> Option<f64> {
    let mut end = origin;
    for run in &line.runs {
        let style = &run.style;
        if style.ruby.is_some()
            || style.baseline_offset.is_some()
            || style.placement.is_some()
            || style.source_stretch.is_some()
        {
            return None;
        }
        let em = pdf_font_size_to_half_points(style.font_size)? as f64 * 10.;
        let glyphs = run.text.chars().count() as f64;
        let advance = if style.font_embedded {
            let font = fonts
                .iter()
                .find(|font| Some(font.font_name.as_str()) == style.font_name.as_deref())?;
            source_cell_tab_stops::simple_advance(&font.bytes, &run.text)?
        } else {
            if !run
                .text
                .chars()
                .all(|c| matches!(c, ' '..='~' | '\u{00a0}'..='\u{00ff}'))
            {
                return None;
            }
            // Courierの等幅を除き、欧文の代替字幅を一字一emで見積もる。
            glyphs
                * if style.font_name.as_deref() == Some("Courier") {
                    0.6
                } else {
                    1.0
                }
        };
        end += advance * em + glyphs * f64::from(style.source_spacing.unwrap_or(0).max(0));
    }
    let source_end = f64::from(line.right_x) * 20.;
    (end.is_finite() && source_end.is_finite()).then_some(end.max(source_end))
}
