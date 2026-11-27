//! 原本の字形と字幅を保ち、確認した行box用の別名TrueTypeを生成する。
use jade_pdf2docx_parser::ParsedEmbeddedFont;

/// 原本のascent/descentにそろえた、文書内だけで使うfontと縦寸法。
#[derive(Debug)]
pub(super) struct Normalized {
    /// 元のfontと区別するfamily名と、glyph/hint/advanceを保ったprogram。
    pub(super) font: ParsedEmbeddedFont,
    /// 一emを分ける正の原本ascent。
    pub(super) ascent: i16,
    /// 一emを分ける非正の原本descent。
    pub(super) descent: i16,
    /// 原本の一emのfont単位数。
    pub(super) units: u16,
}

/// 実際に使う輪郭・権利・生成容量を確認できる候補だけを、元fontとは別名で返す。
pub(super) fn normalize(
    _font: &ParsedEmbeddedFont,
    _text: &str,
    _family: &str,
    _limit: usize,
) -> Option<Normalized> {
    None
}

#[cfg(test)]
#[path = "source_cell_font_metrics_tests.rs"]
mod tests;
