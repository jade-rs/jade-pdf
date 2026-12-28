//! 縦書きのページの、罫線の無い財務諸表の要旨（科目と金額を一行に組んだもの）を表にする。
//!
//! 罫線の無い貸借対照表・損益計算書は、縦の一行に科目と漢数字の金額を組み、金額を行の下端に
//! そろえる（回した座標では行の右端にそろう）。科目と金額の間が空き、金額の右端のそろった行が
//! 続く範囲を、科目と金額の二欄の表にする。間の金額の無い短い行（「資産の部」など）は科目の欄に
//! 置く。
use super::record_tables::{Glyph, Line, glyphs, lines};
use super::*;

/// 表とみなす金額のある行の数の下限。
const MIN_ROWS: usize = 4;
/// 前の段から続く表の頭に置ける区分の名前の行の数。
const MAX_LEAD_LABELS: usize = 2;
/// 段の境で切れた表の、段ごとの金額のある行の数の下限。
const MIN_CUT_ROWS: usize = 2;
/// 金額の右端がそろうとみなす差（字の大きさに対する比）。
const RIGHT_EDGE_RATIO: f32 = 1.0;
/// 科目と金額の間の空きの下限（字の大きさに対する比）。
const GAP_RATIO: f32 = 0.9;
/// 間に置ける金額の無い行（区分の名前）の字数の上限。
const MAX_LABEL_CHARS: usize = 12;
/// 表の中で続く行の間の空きの上限（字の大きさに対する比）。
const MAX_LINE_GAP: f32 = 1.0;

/// 表の前に置かれる財務諸表の題の語。
const STATEMENT_TITLES: [&str; 5] = ["貸借対照表", "損益計算書", "財産目録", "正味財産", "の要旨"];
/// 題を探す、表の前の行の数。
const TITLE_LINES: usize = 4;

/// 漢数字の金額の字。
fn amount_char(ch: char) -> bool {
    "〇一二三四五六七八九、△▲（）()".contains(ch)
}

/// 行を科目と金額に分ける（金額の無い行は科目だけ）。金額は行末の漢数字の並びで、科目との
/// 間が空いていること。
fn split(line: &Line) -> (Vec<&Glyph>, Vec<&Glyph>) {
    let glyphs = &line.glyphs;
    let mut start = glyphs
        .iter()
        .rposition(|glyph| !amount_char(glyph.ch))
        .map_or(0, |index| index + 1);
    // 科目の閉じ括弧（「（うち賞与引当金）」）は科目の字。
    while glyphs
        .get(start)
        .is_some_and(|glyph| matches!(glyph.ch, '）' | ')'))
    {
        start += 1;
    }
    if start == 0 || start == glyphs.len() {
        return (glyphs.iter().collect(), Vec::new());
    }
    let gap = glyphs[start].x0 - glyphs[start - 1].x1;
    let amount = &glyphs[start..];
    if gap < GAP_RATIO * line.size
        || !amount
            .iter()
            .any(|glyph| "〇一二三四五六七八九".contains(glyph.ch))
    {
        return (glyphs.iter().collect(), Vec::new());
    }
    (glyphs[..start].iter().collect(), amount.iter().collect())
}

/// 縦書きのページの、罫線の無い財務諸表の要旨の表。
pub(super) fn infer(parsed: &ParsedDocument, page: usize) -> Vec<PositionedTable> {
    let Some(source) = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page && vertical_pages::is_vertical(source))
    else {
        return Vec::new();
    };
    let mut tiers: BTreeMap<usize, Vec<Glyph>> = BTreeMap::new();
    for text in parsed.text_elements.iter().filter(|text| text.page == page) {
        for glyph in glyphs(text) {
            tiers
                .entry(vertical_pages::tier_of(source, glyph.y))
                .or_default()
                .push(glyph);
        }
    }
    let mut out = Vec::new();
    // 前の段の終わりまで続いた表（段の境で続く表は、次の段の頭から題なしで続く）。
    let mut continued = false;
    for glyphs in tiers.into_values() {
        let lines = lines(glyphs);
        let mut index = 0;
        let mut reached_end = false;
        while index < lines.len() {
            match table_at(page, &lines, index, continued && index == 0) {
                Some((table, end)) => {
                    out.push(table);
                    reached_end = end == lines.len();
                    index = end;
                }
                None => index += 1,
            }
        }
        continued = reached_end;
    }
    out
}

/// `start` の行から始まる科目と金額の行の並び（金額のある行から始まる）を表にする。
fn table_at(
    page: usize,
    lines: &[Line],
    start: usize,
    continued: bool,
) -> Option<(PositionedTable, usize)> {
    let (_, first_amount) = split(&lines[start]);
    let right = match first_amount.last() {
        Some(last) => last.x1,
        // 前の段から続く表は、区分の名前の行から始まることがある。
        None if continued => lines
            .iter()
            .take(MAX_LEAD_LABELS + 1)
            .find_map(|line| split(line).1.last().map(|glyph| glyph.x1))?,
        None => return None,
    };
    let size = lines[start].size;
    // 表の前の区分の名前の行（「資産の部」）も表に入れる。
    let mut begin = start;
    while begin > 0 {
        let previous = &lines[begin - 1];
        let (_, amount) = split(previous);
        if !amount.is_empty()
            || previous.glyphs.len() > MAX_LABEL_CHARS
            || previous.bottom - lines[begin].top > MAX_LINE_GAP * size
        {
            break;
        }
        // 区分の名前は表の中ほどに字下げして置く（表題の「貸借対照表の要旨」は除く）。
        let text = previous
            .glyphs
            .iter()
            .map(|glyph| glyph.ch)
            .collect::<String>();
        if !text.ends_with("の部") {
            break;
        }
        begin -= 1;
    }
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut amounts = 0;
    let mut end = begin;
    let mut left = f32::INFINITY;
    while end < lines.len() {
        let line = &lines[end];
        if end > begin && lines[end - 1].bottom - line.top > MAX_LINE_GAP * size {
            break;
        }
        let (item, amount) = split(line);
        if let Some(last) = amount.last() {
            if (last.x1 - right).abs() > RIGHT_EDGE_RATIO * size {
                break;
            }
            amounts += 1;
        } else if end >= start && line.glyphs.len() > MAX_LABEL_CHARS {
            // 金額の無い長い行（本文）で表は終わる。
            break;
        }
        left = left.min(line.glyphs.first().map_or(f32::INFINITY, |glyph| glyph.x0));
        rows.push((
            item.iter().map(|glyph| glyph.ch).collect(),
            amount.iter().map(|glyph| glyph.ch).collect(),
        ));
        end += 1;
    }
    // 金額の無い行で終わる分は表の外。
    while rows.last().is_some_and(|row| row.1.is_empty()) {
        rows.pop();
        end -= 1;
    }
    // 財務諸表の要旨の題（「貸借対照表の要旨」「損益計算書」など）のすぐ後の並びか、前の段から
    // 続く並びだけ。段の境で切れた並びは短くてもよい。
    let titled = lines[begin.saturating_sub(TITLE_LINES)..begin]
        .iter()
        .any(|line| {
            let text = line.glyphs.iter().map(|glyph| glyph.ch).collect::<String>();
            STATEMENT_TITLES.iter().any(|title| text.contains(title))
        });
    let continues = continued && begin == 0;
    let least = if (titled && end == lines.len()) || continues {
        MIN_CUT_ROWS
    } else {
        MIN_ROWS
    };
    if !(titled || continues) || amounts < least {
        return None;
    }
    let amount_left = lines[begin..end]
        .iter()
        .filter_map(|line| split(line).1.first().map(|glyph| glyph.x0))
        .fold(f32::INFINITY, f32::min);
    let top = lines[begin].top;
    let bottom = lines[end - 1].bottom;
    let edges = [left, amount_left - 0.5 * size, right + 0.5 * size];
    let widths = edges
        .windows(2)
        .map(|pair| pdf_points_to_twips(pair[1] - pair[0]))
        .collect::<Option<Vec<_>>>()?;
    let table = OcrTable::new(
        rows.into_iter()
            .map(|(item, amount)| vec![item, amount])
            .collect(),
    );
    let mut model = docx_table_model_from_ocr_table(&table);
    for (index, cell) in model.rows.iter_mut().flatten().enumerate() {
        cell.borders = Some(DocxCellBorders {
            top: false,
            left: false,
            bottom: false,
            right: false,
            size_eighths_pt: 0,
            diagonal_tl2br: None,
            diagonal_tr2bl: None,
            source_side_sizes: [None; 4],
            source_side_dashes: [false; 4],
            source_side_doubles: [None; 4],
        });
        if index % 2 == 1 {
            cell.alignment = ParagraphAlignment::Right;
        }
    }
    Some((
        PositionedTable {
            page,
            bounds: ParsedBounds {
                x0: left,
                y0: bottom,
                x1: edges[2],
                y1: top,
            },
            stroke_width: 0.0,
            font_name: None,
            font_embedded: false,
            embedded_face: None,
            font_size: Some(size),
            column_widths_twips: widths,
            source_rule_grid: None,
            row_heights_twips: Vec::new(),
            legacy_source_grid_row_heights: None,
            source_row_heights_twips: None,
            table,
            cell_underlines: Vec::new(),
            cell_alignments: Vec::new(),
            plain_source_grid: false,
            row_heights_are_minimums: true,
            docx_table: Some(model),
            native_cells: Vec::new(),
            source_cell_runs: Vec::new(),
            nested_tables: Vec::new(),
            tier_cut_edges: [None; 2],
            vertical_notice: None,
        },
        end,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 回した座標の文字片。
    fn text(body: &str, x0: f32, y: f32, x1: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0: y,
                x1,
                y1: y + 7.7,
            },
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
            path: "statement.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".to_string(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![jade_pdf2docx_parser::ParsedPage {
                page_number: 0,
                width: 842.0,
                height: 595.0,
                rotation: vertical_pages::MARK + 360,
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

    /// 題の後の科目と右端にそろった漢数字の金額の行を二欄の表にし、区分の名前の行も入れる。
    #[test]
    fn unruled_statement_lines_become_a_table() {
        let mut texts = vec![
            text("貸借対照表の要旨", 85.0, 520.0, 149.0),
            text("資産の部", 93.0, 510.0, 125.0),
        ];
        for (index, (item, amount)) in [
            ("流動資産", "七〇、五〇四"),
            ("固定資産", "一、六〇九"),
            ("合計", "七二、一一四"),
            ("流動負債", "三九、八二〇"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 500.0 - 10.0 * index as f32;
            let width = 8.0 * amount.chars().count() as f32;
            texts.push(text(
                item,
                61.0,
                y,
                61.0 + 8.0 * item.chars().count() as f32,
            ));
            texts.push(text(amount, 236.0 - width, y, 236.0));
        }
        let tables = infer(&document(texts), 0);
        assert_eq!(tables.len(), 1);
        assert_eq!(
            tables[0].table.rows,
            vec![
                vec!["資産の部", ""],
                vec!["流動資産", "七〇、五〇四"],
                vec!["固定資産", "一、六〇九"],
                vec!["合計", "七二、一一四"],
                vec!["流動負債", "三九、八二〇"],
            ]
        );
    }

    /// 財務諸表の題の無い、数字で終わる行の並び（道路の幅員の表など）は表にしない。
    #[test]
    fn untitled_number_lines_are_not_a_statement() {
        let mut texts = vec![text("道路の区域", 85.0, 520.0, 125.0)];
        for index in 0..5 {
            let y = 500.0 - 10.0 * index as f32;
            texts.push(text("最大幅員", 61.0, y, 93.0));
            texts.push(text("一一二", 212.0, y, 236.0));
        }
        assert!(infer(&document(texts), 0).is_empty());
    }
}
