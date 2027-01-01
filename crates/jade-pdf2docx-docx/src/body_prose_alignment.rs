//! 同じ左端で折り返す散文が、左右対称の幅だけで中央揃えにならないようにする。
use super::*;

/// 左端がそろう複数の長い行と短い終端行がある、一段の本文だけを補正する。
pub(super) fn align(blocks: &mut [StructuredBlock], origin: f32, page_width: f32) {
    let at_left_margin =
        |line: &StructuredTextLine| !line.split_from_row && (line.left_x - origin).abs() <= 3.;
    let long_prose = |line: &StructuredTextLine| {
        line.alignment == ParagraphAlignment::Center
            && line.right_x - line.left_x >= page_width * 0.6
            && at_left_margin(line)
            && line.text.chars().take(65).count() == 65
            && line
                .text
                .split_whitespace()
                .filter(|word| word.chars().any(char::is_alphabetic))
                .take(8)
                .count()
                == 8
    };
    let mut long_lines = 0;
    let mut short_end = false;
    for block in blocks.iter() {
        let StructuredBlock::Paragraph { line, .. } = block else {
            return;
        };
        long_lines += usize::from(long_prose(line));
        short_end |= line.alignment == ParagraphAlignment::Left
            && at_left_margin(line)
            && line.right_x - line.left_x < page_width * 0.35
            && line.text.trim_end().ends_with(['.', '。'])
            && line
                .text
                .chars()
                .filter(|ch| ch.is_alphabetic())
                .take(3)
                .count()
                == 3;
    }
    if long_lines < 3 || !short_end {
        return;
    }
    for block in blocks {
        if let StructuredBlock::Paragraph { line, .. } = block
            && long_prose(line)
        {
            line.alignment = ParagraphAlignment::Left;
        }
    }
}

/// 左端のそろう行が続くとき、中央揃えにせず左端の位置で組む。
///
/// 紙面での位置は変わらず、右側の余白が残るので、字幅の広い代わりのフォントでも折り返さない。
pub(super) fn align_shared_left(blocks: &mut [StructuredBlock]) {
    let left = |block: &StructuredBlock| match block {
        StructuredBlock::Paragraph { line, .. }
            if !line.split_from_row && line.alignment != ParagraphAlignment::Right =>
        {
            Some(line.left_x)
        }
        _ => None,
    };
    let shared = |first: Option<f32>, second: Option<f32>| {
        first
            .zip(second)
            .is_some_and(|(first, second)| (first - second).abs() <= 1.)
    };
    let lefts: Vec<_> = blocks.iter().map(left).collect();
    for (index, block) in blocks.iter_mut().enumerate() {
        let previous = index.checked_sub(1).and_then(|index| lefts[index]);
        let next = lefts.get(index + 1).copied().flatten();
        if let StructuredBlock::Paragraph { line, .. } = block
            && line.alignment == ParagraphAlignment::Center
            && (shared(previous, lefts[index]) || shared(lefts[index], next))
        {
            line.alignment = ParagraphAlignment::Left;
        }
    }
}
