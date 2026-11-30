//! 右端をそろえた疑似コードの注記を、同じ行の編集可能な右タブへ戻す。
use super::*;

const COMMENT_MARKER: char = '▷';
const RIGHT_EDGE_TOLERANCE_PT: f32 = 1.0;

/// 添字を含む行でも、行番号または注記記号の実基線を取得する。
pub(super) fn marker_baseline(text: &str, segment: &TextRowSegment<'_>) -> Option<f32> {
    let text = text.trim_start();
    if !segment.split_from_row || !(text.starts_with(COMMENT_MARKER) || numbered_step(text)) {
        return None;
    }
    segment
        .texts
        .iter()
        .filter(|item| !item.text.trim().is_empty())
        .min_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0))?
        .baseline_y
        .filter(|baseline| baseline.is_finite())
}

/// 数字とコロンで始まり、注記をまだ含まない手順行を判定する。
fn numbered_step(text: &str) -> bool {
    step_prefix(text).is_some() && !text.contains(COMMENT_MARKER)
}

/// 行頭の番号を手順の並びと照合できるようにする。
fn step_prefix(text: &str) -> Option<&str> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    ((1..=3).contains(&digits) && text.as_bytes().get(digits) == Some(&b':'))
        .then(|| &text[..digits])
}

/// 同じ位置で連番と注記を確認できる疑似コードでは、長い手順を折り返さない幅に戻す。
pub(super) fn align_steps(blocks: &mut [StructuredBlock], page_width: f32) {
    for group in blocks.split_mut(|block| {
        let StructuredBlock::Paragraph { line, .. } = block else {
            return true;
        };
        let text = line.text.trim_start();
        step_prefix(text).is_none() && !text.starts_with(COMMENT_MARKER)
    }) {
        if !has_numbered_sequence(group) {
            continue;
        }
        for block in group {
            if let StructuredBlock::Paragraph { line, .. } = block
                && line.alignment == ParagraphAlignment::Center
                && line.right_x - line.left_x >= page_width * 0.6
                && step_prefix(line.text.trim_start()).is_some()
            {
                line.alignment = ParagraphAlignment::Left;
            }
        }
    }
}

/// 左端が近い複数の連番手順と、同じまとまりの注記を確認する。
fn has_numbered_sequence(group: &[StructuredBlock]) -> bool {
    let mut previous = None;
    let mut count = 0;
    let mut has_comment = false;
    let mut left = f32::INFINITY;
    let mut right = f32::NEG_INFINITY;
    for block in group {
        let StructuredBlock::Paragraph { line, .. } = block else {
            return false;
        };
        let text = line.text.trim_start();
        has_comment |= text.contains(COMMENT_MARKER);
        let Some(number) = step_prefix(text).and_then(|prefix| prefix.parse::<u16>().ok()) else {
            continue;
        };
        if number == 0 || previous.is_some_and(|last| last + 1 != number) {
            return false;
        }
        previous = Some(number);
        left = left.min(line.left_x);
        right = right.max(line.left_x);
        count += 1;
    }
    count >= 4 && has_comment && right - left <= 12.
}

/// 数式を含む手順の横に注記があることを原本断片で確認する。
pub(super) fn has_step_and_comment(row: &[&ParsedTextElement]) -> bool {
    row.first()
        .is_some_and(|step| numbered_step(step.text.trim_start()))
        && row
            .iter()
            .any(|text| text.text.trim_start().starts_with(COMMENT_MARKER))
}

/// 物理的に一行と確認した注記の候補。
struct Candidate {
    /// 注記段落の出力順。
    index: usize,
    /// 注記の原本左端。
    left: f32,
    /// 注記を右にそろえる原本座標。
    right: f32,
}

/// 数式や注記が代替fontで広がっても収まる余地のある候補を選ぶ。
fn pair(left: &StructuredBlock, right: &StructuredBlock, page_width: f32) -> Option<(f32, f32)> {
    let (
        StructuredBlock::Paragraph { line: step, .. },
        StructuredBlock::Paragraph { line: note, .. },
    ) = (left, right)
    else {
        return None;
    };
    let delta = (step.algorithm_marker_baseline? - note.algorithm_marker_baseline?).abs();
    let note_width = note.right_x - note.left_x;
    let step_width = step.right_x - step.left_x;
    let gap = note.left_x - step.right_x;
    if delta > 0.5
        || step.alignment != ParagraphAlignment::Left
        || !(note.left_x >= page_width * 0.5 && note.right_x < page_width)
        || !(note_width > 0. && step_width > 0. && gap >= 8. + 0.25 * (step_width + note_width))
        || !numbered_step(step.text.trim_start())
        || !note
            .text
            .trim_start()
            .strip_prefix(COMMENT_MARKER)
            .is_some_and(|text| !text.trim().is_empty())
        || step.runs.iter().chain(&note.runs).any(|run| {
            let style = &run.style;
            style.ruby.is_some()
                || style.source_anchor.is_some()
                || style.placement.is_some()
                || style.source_stretch.is_some()
                || body_fragment_tabs::has_source_fragment_spacing(run)
        })
    {
        return None;
    }
    Some((note.left_x, note.right_x))
}

/// 同じ右端を使い左端がばらつく三行以上から、注記用の右タブ位置を求める。
pub(super) fn positions(
    blocks: &[StructuredBlock],
    origin: f64,
    page_width: f32,
) -> Vec<(usize, usize)> {
    let mut candidates = blocks
        .windows(2)
        .enumerate()
        .filter_map(|(index, blocks)| {
            let (left, right) = pair(&blocks[0], &blocks[1], page_width)?;
            Some(Candidate {
                index: index + 1,
                left,
                right,
            })
        })
        .collect::<Vec<_>>();
    if candidates.len() < 3 {
        return Vec::new();
    }
    candidates.sort_unstable_by(|a, b| a.right.total_cmp(&b.right));
    let mut remaining = candidates.as_slice();
    let mut positions = Vec::new();
    while let Some(first) = remaining.first() {
        let count =
            remaining.partition_point(|row| row.right - first.right <= RIGHT_EDGE_TOLERANCE_PT);
        let (group, rest) = remaining.split_at(count);
        remaining = rest;
        if group.len() < 3 {
            continue;
        }
        let (min, max) = group
            .iter()
            .fold((first.left, first.left), |(min, max), row| {
                (min.min(row.left), max.max(row.left))
            });
        if max - min >= 12. {
            positions.extend(group.iter().filter_map(|row| {
                let position = (f64::from(row.right) * 20. - origin).round();
                (1.0..=f64::from(i32::MAX))
                    .contains(&position)
                    .then_some((row.index, position as usize))
            }));
        }
    }
    positions.sort_unstable_by_key(|(index, _)| *index);
    positions
}
