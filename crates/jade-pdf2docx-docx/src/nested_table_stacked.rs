//! 縦に並ぶ子表と見出しを、原本の位置と文字の所属を照合して復元する。
use super::*;

/// 回転前の表で、子表の前後にある本文の段落。
pub(crate) struct CaptionGroups<'a> {
    /// 上から順に、子表直前の段落と子表。
    pub(crate) leading: Vec<(Vec<Paragraph>, &'a PositionedTable)>,
    /// 最後の子表より後ろの段落。
    pub(crate) trailing: Vec<Paragraph>,
}

/// 原本で上下に分かれた子表の全本文を照合し、親セルの残りの行を子表の間に置く。
pub(crate) fn layout(
    cell: &Cell,
    children: &[&PositionedTable],
) -> Option<(TableCell, Vec<Paragraph>)> {
    let groups = caption_groups(cell, children)?;
    let mut output = TableCell::new();
    for (before, child) in groups.leading {
        for paragraph in before {
            output = output.add_paragraph(paragraph);
        }
        output = output.add_table(docx_table_from_structured_table(
            child,
            cell.left,
            TablePlacement::Nested,
        ));
    }
    Some((output, groups.trailing))
}

/// 子表の文字と残りの行の所属を照合し、子表を組まずに原本の順で段落を返す。
pub(crate) fn caption_groups<'a>(
    cell: &Cell,
    children: &[&'a PositionedTable],
) -> Option<CaptionGroups<'a>> {
    let mut children = children
        .iter()
        .map(|&child| {
            (
                child,
                normalized_bounds(positioned_table_layout_bounds(child)),
            )
        })
        .collect::<Vec<_>>();
    children.sort_by(|(_, left), (_, right)| right.y1.total_cmp(&left.y1));
    if cell
        .lines
        .windows(2)
        .any(|lines| lines[0].top_y < lines[1].top_y)
    {
        return None;
    }

    let bottom_of = |line: &StructuredTextLine| line.top_y - structured_line_max_font_size(line);
    let mut lines = cell.lines.iter().peekable();
    let mut top = cell.top;
    let mut layout = Vec::with_capacity(children.len());
    for (child, bounds) in children {
        if !(bounds.y1 <= top
            && bounds.y0 >= cell.bottom - 1.
            && bounds.y0 < bounds.y1
            && bounds.x0 >= cell.left - 1.
            && bounds.x1 <= cell.right + 1.
            && bounds.x0 < bounds.x1)
        {
            return None;
        }
        let mut above = Vec::new();
        while let Some(line) = lines.next_if(|line| bottom_of(line) >= bounds.y1 - 1.) {
            above.push(line);
        }
        let mut inside = String::new();
        while let Some(line) = lines.next_if(|line| line.top_y > bounds.y0 + 1.) {
            if !(line.left_x >= bounds.x0 - 1.
                && line.right_x <= bounds.x1 + 1.
                && line.top_y <= bounds.y1 + 1.
                && bottom_of(line) >= bounds.y0 - 1.)
            {
                return None;
            }
            inside.push_str(&line.text);
        }
        if !nested_text_matches(child, &inside) {
            return None;
        }
        let before = positioned_caption_paragraphs(&above, cell.left, top, Some(bounds.y1))?;
        layout.push((before, child));
        top = bounds.y0;
    }

    let trailing = positioned_caption_paragraphs(&lines.collect::<Vec<_>>(), cell.left, top, None)?;
    Some(CaptionGroups {
        leading: layout,
        trailing,
    })
}
