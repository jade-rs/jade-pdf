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
