//! 横書きのページの中の縦書きの公告（決算公告の囲みの横の合併公告など）を、読む順の横の行に
//! 組み直す。
//!
//! ページ全体が縦書きなら [`vertical_pages::rotate`] がページを回す。横書きのページに縦書きの
//! 公告が混ざると、縦の字の列が同じ高さの横の行として読まれ、列をまたいで字が混ざる。縦の字の
//! 列が集まった範囲（横の字の無い範囲）だけを、その範囲の中で回す（右の列から上の行に、列の
//! 上の字から行の左に置く）。範囲の外接矩形は変えないので、ほかの字や表とは重ならない。

use super::*;

/// 縦の字の列とみなす文字片の縦横比。
const ASPECT: f32 = 1.5;
/// 同じ公告の隣の列とみなす列の間の空き（字の大きさに対する比）。
const COLUMN_GAP_RATIO: f32 = 1.5;
/// 組み直す範囲の縦の字の列の数と字数の下限。
const MIN_COLUMNS: usize = 3;
const MIN_CHARS: usize = 20;
/// 範囲の中にあれば組み直さない、横の字の文字片の字数。
const HORIZONTAL_CHARS: usize = 3;

fn chars(text: &ParsedTextElement) -> usize {
    text.text.chars().filter(|ch| !ch.is_whitespace()).count()
}

/// 横書きのページ（ページ全体を回さないページ）の縦書きの範囲を組み直す。
pub(super) fn transpose(parsed: &mut ParsedDocument) {
    let pages = parsed
        .pages
        .iter()
        .filter(|page| !vertical_pages::is_vertical(page))
        .map(|page| page.page_number)
        .collect::<Vec<_>>();
    for page in pages {
        for block in blocks(parsed, page) {
            transpose_block(parsed, &block);
        }
    }
}

/// 縦の字の列が集まった範囲と、その範囲に中心のある文字片の番号。
struct Block {
    bounds: ParsedBounds,
    members: Vec<usize>,
}

fn blocks(parsed: &ParsedDocument, page: usize) -> Vec<Block> {
    let columns = parsed
        .text_elements
        .iter()
        .enumerate()
        .filter(|(_, text)| text.page == page && chars(text) >= 2)
        .filter(|(_, text)| {
            let b = normalized_bounds(text.bounds);
            b.y1 - b.y0 >= ASPECT * (b.x1 - b.x0)
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    // 隣り合い、高さの重なる縦の列をまとめる。
    let mut group = (0..columns.len()).collect::<Vec<_>>();
    fn root(group: &mut [usize], index: usize) -> usize {
        let mut index = index;
        while group[index] != index {
            group[index] = group[group[index]];
            index = group[index];
        }
        index
    }
    for a in 0..columns.len() {
        for b in a + 1..columns.len() {
            let (ta, tb) = (
                &parsed.text_elements[columns[a]],
                &parsed.text_elements[columns[b]],
            );
            let (ba, bb) = (normalized_bounds(ta.bounds), normalized_bounds(tb.bounds));
            let size = ta.font_size.max(tb.font_size).max(1.0);
            let gap = (bb.x0 - ba.x1).max(ba.x0 - bb.x1);
            if gap <= COLUMN_GAP_RATIO * size && ba.y0 < bb.y1 && bb.y0 < ba.y1 {
                let (ra, rb) = (root(&mut group, a), root(&mut group, b));
                group[ra] = rb;
            }
        }
    }
    let mut clusters = BTreeMap::<usize, Vec<usize>>::new();
    for (index, column) in columns.iter().enumerate() {
        let r = root(&mut group, index);
        clusters.entry(r).or_default().push(*column);
    }
    let mut out = Vec::new();
    for members in clusters.into_values() {
        if members.len() < MIN_COLUMNS
            || members
                .iter()
                .map(|&index| chars(&parsed.text_elements[index]))
                .sum::<usize>()
                < MIN_CHARS
        {
            continue;
        }
        let bounds = members
            .iter()
            .map(|&index| normalized_bounds(parsed.text_elements[index].bounds))
            .reduce(|a, b| ParsedBounds {
                x0: a.x0.min(b.x0),
                y0: a.y0.min(b.y0),
                x1: a.x1.max(b.x1),
                y1: a.y1.max(b.y1),
            });
        let Some(bounds) = bounds else { continue };
        let inside = parsed
            .text_elements
            .iter()
            .enumerate()
            .filter(|(_, text)| text.page == page && chars(text) > 0)
            .filter(|(_, text)| {
                let b = normalized_bounds(text.bounds);
                let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
                x > bounds.x0 && x < bounds.x1 && y > bounds.y0 && y < bounds.y1
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        // 範囲の中に横の字の文字片（横書きの行）があれば、縦書きだけの範囲ではない。
        let horizontal = inside.iter().any(|&index| {
            let text = &parsed.text_elements[index];
            let b = normalized_bounds(text.bounds);
            chars(text) >= HORIZONTAL_CHARS && b.x1 - b.x0 >= ASPECT * (b.y1 - b.y0)
        });
        if !horizontal {
            out.push(Block {
                bounds,
                members: inside,
            });
        }
    }
    out
}

/// 範囲の中の文字片を、範囲の外接矩形の中で回す（右の列を上の行に、列の上端を行の左端に）。
fn transpose_block(parsed: &mut ParsedDocument, block: &Block) {
    let b = block.bounds;
    let (width, height) = (b.x1 - b.x0, b.y1 - b.y0);
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let (sx, sy) = (width / height, height / width);
    for &index in &block.members {
        let text = &mut parsed.text_elements[index];
        let f = normalized_bounds(text.bounds);
        text.bounds = ParsedBounds {
            x0: b.x0 + (b.y1 - f.y1) * sx,
            x1: b.x0 + (b.y1 - f.y0) * sx,
            y0: b.y0 + (f.x0 - b.x0) * sy,
            y1: b.y0 + (f.x1 - b.x0) * sy,
        };
        text.baseline_y = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(body: &str, x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedTextElement {
        ParsedTextElement {
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    fn document(text_elements: Vec<ParsedTextElement>) -> ParsedDocument {
        ParsedDocument {
            quality: Default::default(),
            path: "mixed.pdf".into(),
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
            text_elements,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        }
    }

    /// 横書きのページの縦の字の列は、右の列が上の行になるよう範囲の中で組み直す。横の行は
    /// そのまま。
    #[test]
    fn vertical_columns_on_a_horizontal_page_become_rows() {
        let mut parsed = document(vec![
            text("左記会社は合併して", 500.0, 600.0, 508.0, 672.0),
            text("を承継して存続し乙", 488.0, 600.0, 496.0, 672.0),
            text("この合併に対し異議", 476.0, 600.0, 484.0, 672.0),
            text("第 20 期決算公告", 60.0, 700.0, 160.0, 708.0),
        ]);
        transpose(&mut parsed);
        let top = |index: usize| normalized_bounds(parsed.text_elements[index].bounds).y1;
        let left = |index: usize| normalized_bounds(parsed.text_elements[index].bounds).x0;
        // 右の列ほど上の行、どの行も範囲の左端から始まる。
        assert!(top(0) > top(1) && top(1) > top(2));
        assert!((left(0) - left(1)).abs() < 0.01 && (left(0) - 476.0).abs() < 0.01);
        // 範囲の外の横書きの行は動かない。
        assert_eq!(parsed.text_elements[3].bounds.x0, 60.0);
    }
}
