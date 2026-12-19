//! 横に並べた二表の外側の表で、子表の上の見出しの行を子表と同じセルに組む（決算公告の囲みで
//! 縦書きの公告の横に並ぶ社名や「貸借対照表の要旨」。官報 0954）。
use super::*;

/// 外側の表のセルの範囲（`bounds`）に、子表の上に組む見出しの行だけを持つセル。
pub(crate) fn cell(lines: Vec<StructuredTextLine>, bounds: ParsedBounds) -> Cell {
    Cell {
        background: None,
        left: bounds.x0,
        right: bounds.x1,
        top: bounds.y1,
        bottom: bounds.y0,
        lines,
        single_line_runs: Vec::new(),
        fallback_runs: Vec::new(),
        logical_row_right_anchor: None,
        source_tabs: None,
        fitted_source_width: None,
        closes_at_tier_edge: false,
        on_vertical_page: false,
    }
}

/// セルの行がすべて子表の上にあれば、セルの上端から原本の位置に行を組み、その下に子表を置く。
pub(crate) fn layout(
    cell: &Cell,
    child: &PositionedTable,
) -> Option<(Vec<Paragraph>, Table, Vec<Paragraph>)> {
    let top = normalized_bounds(child.bounds).y1;
    if cell.lines.is_empty()
        || cell
            .lines
            .iter()
            .any(|line| line.top_y - structured_line_max_font_size(line) < top - 1.0)
    {
        return None;
    }
    // 中央・右寄せの行の寄せの幅はページの余白から測るので、セルの中では原本の左端に置く。
    let lines = cell
        .lines
        .iter()
        .map(|line| StructuredTextLine {
            alignment: ParagraphAlignment::Left,
            ..line.clone()
        })
        .collect::<Vec<_>>();
    let lines = lines.iter().collect::<Vec<_>>();
    let before = positioned_caption_paragraphs(&lines, cell.left, cell.top, Some(top))?;
    let table = docx_table_from_structured_table(child, cell.left, TablePlacement::Nested);
    Some((before, table, Vec::new()))
}
