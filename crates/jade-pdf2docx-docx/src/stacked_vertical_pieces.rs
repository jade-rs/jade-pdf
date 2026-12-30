//! 横書きのページで、縦に組んだ 1 列が上下の文字片に分かれたもの（長音符だけ別の書体で描いた
//! 「ウォ」「ーターノット」など）を、一つの文字片につなぐ。
//!
//! 横書きのページの字は同じ高さの文字片を横の行として読むので、離れた位置の二つの縦の添え書き
//! （官報 0686 の図の「ウォーターノット」と「ダブルシートベント」）の断片が、高さの順に交互に
//! 混ざる（「ウォダブルシーターノットートベント」）。同じ列で上下に接する縦長の文字片は、一つの
//! 縦の列の続きなので、上から読んだ一つの文字片にする。

use super::*;

/// 縦の列とみなす文字片の縦横比。
const ASPECT: f32 = 1.5;
/// 上下の文字片の間の空きの上限（字の大きさに対する比）。
const MAX_GAP_RATIO: f32 = 0.5;
/// 同じ列とみなす左端・右端のずれの上限（字の大きさに対する比）。
const MAX_SHIFT_RATIO: f32 = 0.25;

/// 空白を除いた字数。
fn chars(text: &ParsedTextElement) -> usize {
    text.text.chars().filter(|ch| !ch.is_whitespace()).count()
}

/// 2 字以上を縦に組んだ文字片か。
fn is_column(text: &ParsedTextElement) -> bool {
    let b = normalized_bounds(text.bounds);
    chars(text) >= 2 && b.y1 - b.y0 >= ASPECT * (b.x1 - b.x0)
}

/// `upper` のすぐ下に同じ列の続きとして `lower` が接しているか。
fn continues(upper: &ParsedTextElement, lower: &ParsedTextElement) -> bool {
    let (a, b) = (
        normalized_bounds(upper.bounds),
        normalized_bounds(lower.bounds),
    );
    let size = upper.font_size.max(lower.font_size).max(1.0);
    let gap = a.y0 - b.y1;
    upper.page == lower.page
        && (upper.font_size - lower.font_size).abs() <= 0.5
        && (a.x0 - b.x0).abs() <= MAX_SHIFT_RATIO * size
        && (a.x1 - b.x1).abs() <= MAX_SHIFT_RATIO * size
        && gap >= -MAX_SHIFT_RATIO * size
        && gap <= MAX_GAP_RATIO * size
}

/// 上下の文字片の間を横切る横罫線があるか（縦書きの表の別々のセル）。
fn divided(graphics: &[ParsedGraphicElement], upper: &ParsedBounds, lower: &ParsedBounds) -> bool {
    graphics.iter().any(|graphic| {
        let g = normalized_bounds(graphic.bounds);
        is_horizontal_line(&g)
            && g.y0 <= upper.y0 + 0.5
            && g.y0 >= lower.y1 - 0.5
            && g.x0 < upper.x1
            && g.x1 > upper.x0
    })
}

/// 横書きのページの、同じ列で上下に接する縦長の文字片を一つにつなぐ。
pub(super) fn join(parsed: &mut ParsedDocument) {
    let horizontal = parsed
        .pages
        .iter()
        .filter(|page| !vertical_pages::is_vertical(page))
        .map(|page| page.page_number)
        .collect::<BTreeSet<_>>();
    let mut columns = parsed
        .text_elements
        .iter()
        .enumerate()
        .filter(|(_, text)| horizontal.contains(&text.page) && is_column(text))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    if columns.len() < 2 {
        return;
    }
    let bounds = |index: usize| normalized_bounds(parsed.text_elements[index].bounds);
    columns.sort_by(|&a, &b| bounds(b).y1.total_cmp(&bounds(a).y1));
    // 下の文字片の番号から、つなぐ先（いちばん上の文字片）の番号へ。
    let mut head = BTreeMap::<usize, usize>::new();
    let mut tail = BTreeMap::<usize, usize>::new();
    // 上から順の（下の文字片, つなぐ先）。
    let mut joins = Vec::new();
    for (position, &upper) in columns.iter().enumerate() {
        let Some(&lower) = columns[position + 1..].iter().find(|&&lower| {
            !head.contains_key(&lower)
                && continues(&parsed.text_elements[upper], &parsed.text_elements[lower])
        }) else {
            continue;
        };
        let page = parsed.text_elements[upper].page;
        let graphics = parsed
            .graphics
            .iter()
            .filter(|graphic| graphic.page == page)
            .cloned()
            .collect::<Vec<_>>();
        if tail.contains_key(&upper) || divided(&graphics, &bounds(upper), &bounds(lower)) {
            continue;
        }
        let root = head.get(&upper).copied().unwrap_or(upper);
        head.insert(lower, root);
        tail.insert(upper, lower);
        joins.push((lower, root));
    }
    if head.is_empty() {
        return;
    }
    for (lower, root) in joins {
        let piece = parsed.text_elements[lower].clone();
        let target = &mut parsed.text_elements[root];
        let text = format!("{}{}", target.text.trim_end(), piece.text);
        target.text = text;
        let (a, b) = (
            normalized_bounds(target.bounds),
            normalized_bounds(piece.bounds),
        );
        target.bounds = ParsedBounds {
            x0: a.x0.min(b.x0),
            y0: a.y0.min(b.y0),
            x1: a.x1.max(b.x1),
            y1: a.y1.max(b.y1),
        };
    }
    let mut index = 0;
    parsed.text_elements.retain(|_| {
        let keep = !head.contains_key(&index);
        index += 1;
        keep
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `x0` の列の、`y0..y1` を占める 8pt の縦の文字片。
    fn piece(text: &str, x0: f32, y0: f32, y1: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0,
                x1: x0 + 7.5,
                y1,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: text.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// 横書きの 1 ページの文書。
    fn document(text_elements: Vec<ParsedTextElement>) -> ParsedDocument {
        ParsedDocument {
            quality: Default::default(),
            path: "figure.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![jade_pdf2docx_parser::ParsedPage {
                page_number: 0,
                width: 595.0,
                height: 842.0,
                rotation: 0,
            }],
            graphics: Vec::new(),
            fills: Vec::new(),
            source_diagonals: Vec::new(),
            text_elements,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
        }
    }

    /// 官報 0686: 図の左右の縦の添え書きは、上下に分かれた断片を列ごとにつなぐ（高さの順に
    /// 交互に混ざらない）。
    #[test]
    fn split_vertical_captions_join_per_column() {
        let mut parsed = document(vec![
            piece("ダブルシ", 523.0, 711.6, 742.7),
            piece("ートベント ", 523.0, 671.4, 710.2),
            piece("ウォ", 189.0, 727.8, 742.2),
            piece("ーターノット ", 189.0, 679.4, 726.2),
        ]);
        join(&mut parsed);
        let mut texts = parsed
            .text_elements
            .iter()
            .map(|text| text.text.trim().to_string())
            .collect::<Vec<_>>();
        texts.sort();
        assert_eq!(texts, ["ウォーターノット", "ダブルシートベント"]);
    }

    /// 間に横罫線が通る上下の文字片は、別々のセルの字として残す。
    #[test]
    fn a_rule_between_keeps_the_pieces_apart() {
        let mut parsed = document(vec![
            piece("ウォ", 189.0, 727.8, 742.2),
            piece("ーターノット", 189.0, 679.4, 726.2),
        ]);
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 180.0,
                y0: 727.0,
                x1: 200.0,
                y1: 727.0,
            },
            stroke_width: 0.36,
            dashed: false,
        });
        join(&mut parsed);
        assert_eq!(parsed.text_elements.len(), 2);
    }
}
