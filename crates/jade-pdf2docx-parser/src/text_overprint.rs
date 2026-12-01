//! 同じ字形をほぼ同一位置へ続けて塗った原本命令を照合する。
use crate::{
    ParsedBounds,
    font_widths::Metrics,
    syntax::{Lexer, Token, number_word},
    text_draws::State,
};
use std::{ops::Range, sync::Arc};

/// 比較に必要な一描画分の根拠。文字列とFontは複製しない。
pub(crate) struct Draw {
    /// Tj operatorの開始位置。
    pub(crate) sequence: usize,
    /// 元のcontentから借りた文字operandの範囲。
    raw: Range<usize>,
    /// 同じresourceから得た計測済みFontの同一性。
    font: *const Metrics,
    /// 合成後の字形行列。
    matrix: [f32; 6],
    /// 原本のサイズ・文字間隔・語間隔。
    spacing: [f32; 3],
    /// 未丸めのDevice色成分。
    fill: (usize, [f32; 4]),
}

/// 片方だけが表示範囲へ入るときに、見える字形を捨てない。
pub(crate) fn inside(bounds: ParsedBounds, frame: [f32; 4]) -> bool {
    bounds.x0 < bounds.x1
        && bounds.y0 < bounds.y1
        && bounds.x0 >= frame[0]
        && bounds.y0 >= frame[1]
        && bounds.x1 <= frame[2]
        && bounds.y1 <= frame[3]
}

impl Draw {
    /// 原本にある測定済み水平字形の、不透明なTjだけを候補へ渡す。
    pub(crate) fn new(
        content: &[u8],
        raw: &[u8],
        sequence: usize,
        matrix: [f32; 6],
        state: &State,
        font: &Arc<Metrics>,
    ) -> Option<Self> {
        if !state.rendering.opaque_fill(state.alpha) || !content.get(sequence..)?.starts_with(b"Tj")
        {
            return None;
        }
        let offset = (raw.as_ptr() as usize).checked_sub(content.as_ptr() as usize)?;
        let span = offset..offset.checked_add(raw.len())?;
        if !std::ptr::eq(content.get(span.clone())?, raw) {
            return None;
        }
        Some(Self {
            sequence,
            raw: span,
            font: Arc::as_ptr(font),
            matrix,
            spacing: [state.size, state.character_spacing, state.word_spacing],
            fill: state.stroke_paint.fill_components()?,
        })
    }

    /// 字形と塗りが同じで、行内の微小な移動だけがある反復描画を確認する。
    pub(crate) fn matches(&self, first: &Self, content: &[u8], font_size: f32) -> bool {
        let tolerance = font_size * 0.02;
        self.font == first.font
            && self.fill == first.fill
            && self.spacing == first.spacing
            && self.matrix[..4] == first.matrix[..4]
            && (self.matrix[4] - first.matrix[4]).abs() <= tolerance
            && (self.matrix[5] - first.matrix[5]).abs() <= tolerance
            && content[self.raw.clone()] == content[first.raw.clone()]
            && content
                .get(first.sequence + 2..self.sequence)
                .is_some_and(only_text_positions)
    }
}

/// 中間に別描画・clip変更・未知operatorがあれば二つの描画を保持する。
fn only_text_positions(content: &[u8]) -> bool {
    let mut lexer = Lexer {
        bytes: content,
        cursor: 0,
    };
    while let Some((token, span)) = lexer.next_spanned() {
        match token {
            Token::Word(
                b"BT" | b"ET" | b"Tf" | b"Tm" | b"Td" | b"TD" | b"T*" | b"TL" | b"g" | b"rg" | b"k",
            )
            | Token::Name(_) => {}
            Token::Word(word) if number_word(word).is_some() => {}
            Token::Other if matches!(content[span.start], b'(' | b'<') => {}
            _ => return false,
        }
    }
    true
}
