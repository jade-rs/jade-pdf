//! 水平に分割した原本行を、実段組のない本文で編集可能な行へ戻す。
use super::*;
use docx_rs::TabValueType;

/// 後続断片のrun番号と原本の横位置を持つタブ。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Stops {
    /// (run番号, section原点からの位置, 揃え方) の並び。
    positions: Vec<(usize, usize, TabValueType)>,
    /// 最後の断片の占有右端。
    right: f64,
    /// 折り返しが必要な場合も同じ欄へそろえる、末尾のタブ座標。
    continuation: Option<i32>,
}

impl Stops {
    /// 最後の欄が折り返す可能性がある場合だけ、二行目以降の左端を返す。
    pub(super) fn continuation_position(&self) -> Option<i32> {
        self.continuation
    }

    /// 原本の各runと後続断片用のWordタブを段落へ出す。
    pub(super) fn paragraph(self, line: &StructuredTextLine) -> Paragraph {
        let mut stops = self.positions.into_iter().peekable();
        let mut paragraph = Paragraph::new();
        for (index, run) in line.runs.iter().enumerate() {
            if let Some((_, position, align)) = stops.next_if(|(run, _, _)| *run == index) {
                paragraph = source_cell_tab_stops::add_tab(paragraph, position, align);
            }
            paragraph = paragraph.add_run(docx_run_from_structured_run(run));
        }
        paragraph
    }
}

/// Wordの半point以内に収まる、元の断片の基線範囲。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Baseline {
    /// 原本基線の下端。
    low: f32,
    /// 原本基線の上端。
    high: f32,
}

impl Baseline {
    /// 一つの入力要素に対応する有限な実基線を取得する。
    fn from_text(text: &ParsedTextElement) -> Option<Self> {
        let y = text.baseline_y.filter(|y| y.is_finite())?;
        Some(Self { low: y, high: y })
    }

    /// 全断片を合わせた基線差を確認し、隣接する差だけの連鎖を防ぐ。
    pub(super) fn join(self, other: Self) -> Option<Self> {
        let low = self.low.min(other.low);
        let high = self.high.max(other.high);
        (high - low <= 0.5).then_some(Self { low, high })
    }
}

/// 一断片内の既知基線をまとめ、離れた行を同じタブ行とみなさない。
pub(super) fn baseline(texts: &[&ParsedTextElement]) -> Option<Baseline> {
    let (first, rest) = texts.split_first()?;
    rest.iter()
        .try_fold(Baseline::from_text(first)?, |span, text| {
            span.join(Baseline::from_text(text)?)
        })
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
    let mut right_tabs = algorithm_comment_tabs::positions(blocks, origin, width)
        .into_iter()
        .peekable();
    let mut widths = body_tab_font_width::Widths::new(fonts);
    let mut count = 0;
    for index in 0..blocks.len() {
        if count > 0 {
            let (before, rest) = blocks.split_at_mut(index);
            if let Some((_, position)) = right_tabs.next_if(|(row, _)| *row == index)
                && merge_positioned_tab(
                    &mut before[count - 1],
                    &mut rest[0],
                    position,
                    TabValueType::Right,
                )
            {
                continue;
            }
            if merge(
                &mut before[count - 1],
                &mut rest[0],
                origin,
                limit,
                &mut widths,
            ) {
                continue;
            }
        }
        blocks.swap(count, index);
        count += 1;
    }
    count
}

/// 横書きの段で、同じ高さに離れて置かれた本文断片を一行にする。
pub(super) fn combine_shared_rows(
    blocks: &mut [StructuredBlock],
    origin_x: f32,
    width: f32,
    fonts: &[ParsedEmbeddedFont],
) -> usize {
    let (Some(origin), Some(limit)) = (
        super::pdf_points_to_indent_twips(origin_x).map(f64::from),
        super::pdf_points_to_twips(width).map(|width| width as f64),
    ) else {
        return blocks.len();
    };
    let mut widths = body_tab_font_width::Widths::new(fonts);
    let mut count = 0;
    for index in 0..blocks.len() {
        if count > 0 {
            let (before, remaining) = blocks.split_at_mut(index);
            let left = &mut before[count - 1];
            let right = &mut remaining[0];
            if let Some(stop) = shared_row_stop(left, right, origin, limit, &mut widths)
                && merge_positioned_tab(left, right, stop, TabValueType::Left)
            {
                continue;
            }
        }
        blocks.swap(count, index);
        count += 1;
    }
    count
}

/// 字形の上端と行高が近く、代替fontでも互いの欄へはみ出さない断片のタブ位置を返す。
fn shared_row_stop(
    left: &StructuredBlock,
    right: &StructuredBlock,
    origin: f64,
    limit: f64,
    widths: &mut body_tab_font_width::Widths<'_>,
) -> Option<usize> {
    let (
        StructuredBlock::Paragraph {
            line: left,
            tabs: None,
            ..
        },
        StructuredBlock::Paragraph {
            line: right,
            tabs: None,
            ..
        },
    ) = (left, right)
    else {
        return None;
    };
    let height = native_line_pitch::height_twips(structured_line_max_font_size(left))?;
    let left_start = (f64::from(left.left_x) * 20.).round();
    let stop = (f64::from(right.left_x) * 20. - origin).round();
    let contains_body = |line: &StructuredTextLine| {
        line.text.chars().any(char::is_alphanumeric) && !super::is_amount_text(&line.text)
    };
    // 引用符だけの断片や表の脇の記号は、元の段落位置に残す。
    if (left.top_y - right.top_y).abs() > 0.35
        || height != native_line_pitch::height_twips(structured_line_max_font_size(right))?
        || left_start < origin
        || left.right_x + 0.5 >= right.left_x
        || !(1.0..=f64::from(i32::MAX)).contains(&stop)
        || !contains_body(left)
        || !contains_body(right)
    {
        return None;
    }
    let target = origin + stop;
    (occupied_end(left, left_start, widths, true)? + 1. < target
        && occupied_end(right, target, widths, true)? + 1. <= limit)
        .then_some(stop as usize)
}

/// 次の断片が明示タブと用紙幅の内側に収まる場合にだけ連結する。
fn merge(
    left: &mut StructuredBlock,
    right: &mut StructuredBlock,
    origin: f64,
    limit: f64,
    widths: &mut body_tab_font_width::Widths<'_>,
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
    let Some(baseline) = left
        .tab_baseline
        .zip(right.tab_baseline)
        .and_then(|(a, b)| a.join(b))
    else {
        return false;
    };
    if left.right_x + 0.5 >= right.left_x {
        return false;
    }
    let position = (f64::from(right.left_x) * 20. - origin).round();
    if !(1.0..=f64::from(i32::MAX)).contains(&position) {
        return false;
    }
    let target = origin + position;
    let left_end = if let Some(stops) = tabs.as_ref() {
        if stops.continuation.is_some() {
            return false;
        }
        Some(stops.right)
    } else {
        occupied_end(left, (f64::from(left.left_x) * 20.).round(), widths, false)
    };
    let Some(right_end) = occupied_end(right, target, widths, false) else {
        return false;
    };
    if left_end.is_none_or(|end| end + 1. >= target) {
        return false;
    }
    let continuation = if right_end + 1. > limit {
        // 折り返した場合、段落が独立していたときと同じ横位置と行高を使う。
        if left.alignment != ParagraphAlignment::Left
            || right.alignment != ParagraphAlignment::Left
            || structured_line_max_font_size(left) != structured_line_max_font_size(right)
            || f64::from(right.right_x) * 20. + 1. > limit
        {
            return false;
        }
        Some(position as i32)
    } else {
        None
    };
    let stops = tabs.get_or_insert_with(|| Stops {
        positions: Vec::new(),
        right: right_end,
        continuation,
    });
    stops
        .positions
        .push((left.runs.len(), position as usize, TabValueType::Left));
    stops.right = right_end;
    stops.continuation = continuation;
    left.tab_baseline = Some(baseline);
    append_line(left, right, top_y);
    true
}

/// 確定した原本位置に断片を置き、さらに別の欄が後ろへ連結されないようにする。
pub(super) fn merge_positioned_tab(
    left: &mut StructuredBlock,
    right: &mut StructuredBlock,
    position: usize,
    alignment: TabValueType,
) -> bool {
    let (
        StructuredBlock::Paragraph {
            line: left,
            top_y,
            tabs: tabs @ None,
            ..
        },
        StructuredBlock::Paragraph { line: right, .. },
    ) = (left, right)
    else {
        return false;
    };
    *tabs = Some(Stops {
        positions: vec![(left.runs.len(), position, alignment)],
        right: f64::from(right.right_x) * 20.,
        continuation: None,
    });
    left.tab_baseline = None;
    append_line(left, right, top_y);
    true
}

/// 断片のテキストと書式を元の順番で連結し、両方を覆う位置を残す。
fn append_line(left: &mut StructuredTextLine, right: &mut StructuredTextLine, top_y: &mut f32) {
    left.runs.append(&mut right.runs);
    left.text.push_str(&right.text);
    left.right_x = right.right_x;
    left.top_y = left.top_y.max(right.top_y);
    left.alignment = ParagraphAlignment::Left;
    *top_y = left.top_y;
}

/// 確定済みの書式から行の占有幅を保守的に見積もり、収まりを確認する。
fn occupied_end(
    line: &StructuredTextLine,
    origin: f64,
    widths: &mut body_tab_font_width::Widths<'_>,
    allow_fullwidth: bool,
) -> Option<f64> {
    let mut end = origin;
    for run in &line.runs {
        let style = &run.style;
        if style.ruby.is_some()
            || style.baseline_offset.is_some()
            || style.placement.is_some()
            || style.source_stretch.is_some()
            // 段落内の和文断片が持つ位置を、新しい欄間タブで上書きしない。
            || body_fragment_tabs::has_source_fragment_spacing(run)
        {
            return None;
        }
        let em = pdf_font_size_to_half_points(style.font_size)? as f64 * 10.;
        let glyphs = run.text.chars().count() as f64;
        let advance = if style.font_embedded {
            widths.advance(style.font_name.as_deref()?, &run.text)?
        } else {
            if !run.text.chars().all(|c| {
                matches!(c, ' '..='~' | '\u{00a0}'..='\u{00ff}')
                    || (allow_fullwidth
                        && (c == '\u{3000}' || super::body_fragment_tabs::is_fullwidth_cjk(c)))
            }) {
                return None;
            }
            // 実際にWordへ出す代替familyを判定し、Courier Newには丸めを含む等幅上限を使う。
            let courier = style
                .font_name
                .as_deref()
                .is_some_and(|name| docx_font_name_from_pdf_font_name(name) == "Courier New");
            glyphs * if courier { 0.601 } else { 1.0 }
        };
        end += advance * em + glyphs * f64::from(style.source_spacing.unwrap_or(0).max(0));
    }
    let source_end = f64::from(line.right_x) * 20.;
    (end.is_finite() && source_end.is_finite()).then_some(end.max(source_end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StructuredTextStyle;

    /// 原本から揃った字形上端と左右位置だけが復元された本文段落を作る。
    fn paragraph(text: &str, x: f32) -> StructuredBlock {
        StructuredBlock::Paragraph {
            top_y: 400.,
            flow_index: 0,
            tabs: None,
            line: StructuredTextLine {
                top_y: 400.,
                left_x: x,
                right_x: x + text.chars().count() as f32 * 8.,
                alignment: ParagraphAlignment::Left,
                runs: vec![StructuredTextRun {
                    text: text.into(),
                    style: StructuredTextStyle {
                        font_size: 8.,
                        ..Default::default()
                    },
                }],
                tab_baseline: None,
                algorithm_marker_baseline: None,
                split_from_row: false,
                text: text.into(),
            },
        }
    }

    /// 段内の和文を原本の位置で一行にし、引用符だけの段落は独立させる。
    #[test]
    fn band_rows_keep_the_text_positions_and_leave_quote_markers_apart() {
        let mut paired = [paragraph("令和八年", 40.), paragraph("農林水産大臣", 180.)];
        assert_eq!(combine_shared_rows(&mut paired, 32., 260., &[]), 1);
        let StructuredBlock::Paragraph {
            line,
            tabs: Some(tabs),
            ..
        } = &paired[0]
        else {
            panic!("両方の断片を持つタブ付き段落が必要");
        };
        assert_eq!(line.text, "令和八年農林水産大臣");
        assert_eq!(tabs.positions, [(1, 2960, TabValueType::Left)]);

        let mut markers = [paragraph("「", 40.), paragraph("「", 180.)];
        assert_eq!(combine_shared_rows(&mut markers, 32., 260., &[]), 2);
    }
}
