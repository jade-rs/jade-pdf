//! 縦書きのページの、罫線の無い記録の表（政治団体の届出の一覧など）を表にする。
//!
//! 回した座標では、記録は横の行になり、欄は見出しの語と同じ横の位置に並ぶ。欄の幅に
//! 収まらない値（名称・住所）は次の行へ折り返す。見出しの語の位置で欄を分け、多くの欄に
//! 字のある行を記録の始まり、その間の行を前の記録の折り返しとする。文字片が欄の境を
//! またぐこともあるので、字ごとに位置を見積もって欄に分ける。
use super::*;

/// 見出しと記録の欄の数の下限（4 欄以下の並びは、公告の題と署名の行などと見分けられない）。
const MIN_COLUMNS: usize = 5;
/// 表とみなす記録の数の下限。
const MIN_RECORDS: usize = 3;
/// 見出しの語の字数の上限。
const MAX_LABEL_CHARS: usize = 8;
/// 同じ行とみなす高さの差（字の大きさに対する比）。
const SAME_LINE: f32 = 0.3;
/// 見出しの語を分ける字の間の空き（字の大きさに対する比。見出しの語は 1 字分ほど離れて並ぶ）。
const WORD_GAP: f32 = 0.6;
/// 記録の始まりの行で、欄の境が字の間の空きに当たる割合の下限。
const ALIGNED_BOUNDARY_RATIO: f32 = 0.75;
/// 記録の行で欄の値を分ける空き（字の大きさに対する比）。
const FIELD_GAP: f32 = 0.9;
/// 見出しの折り返しの行の間の空きの上限（字の大きさに対する比）。
const HEADER_LINE_GAP: f32 = 0.5;
/// 表の中で続く行の間の空きの上限（字の大きさに対する比）。
const MAX_LINE_GAP: f32 = 2.5;

/// 位置を見積もった 1 字。
#[derive(Clone)]
pub(super) struct Glyph {
    pub(super) ch: char,
    pub(super) x0: f32,
    pub(super) x1: f32,
    pub(super) y: f32,
    pub(super) top: f32,
    pub(super) bottom: f32,
    pub(super) size: f32,
    /// 字に添えた下線・傍線（文字片の `underline`）。
    pub(super) underline: Option<TextUnderline>,
}

/// 同じ高さの字の並び。
pub(super) struct Line {
    pub(super) glyphs: Vec<Glyph>,
    pub(super) y: f32,
    pub(super) top: f32,
    pub(super) bottom: f32,
    pub(super) size: f32,
}

/// 半角の字か（字の幅を全角の半分と見積もる）。
fn half_width(ch: char) -> bool {
    ch.is_ascii() || ('\u{FF61}'..='\u{FF9F}').contains(&ch)
}

/// 文字片の字ごとの位置を、字の幅の比で見積もる（空白も幅に数えるが字としては出さない）。
pub(super) fn glyphs(text: &ParsedTextElement) -> Vec<Glyph> {
    let bounds = normalized_bounds(text.bounds);
    let units = |ch: char| if half_width(ch) { 0.5 } else { 1.0 };
    let total = text.text.chars().map(units).sum::<f32>();
    if total <= 0.0 || bounds.x1 <= bounds.x0 {
        return Vec::new();
    }
    let unit = (bounds.x1 - bounds.x0) / total;
    let size = if text.font_size.is_finite() && text.font_size > 0.0 {
        text.font_size
    } else {
        bounds.y1 - bounds.y0
    };
    let mut x = bounds.x0;
    let mut out = Vec::new();
    for ch in text.text.chars() {
        let width = units(ch) * unit;
        if !ch.is_whitespace() {
            out.push(Glyph {
                ch,
                x0: x,
                x1: x + width,
                y: (bounds.y0 + bounds.y1) / 2.0,
                top: bounds.y1,
                bottom: bounds.y0,
                size,
                underline: text.underline,
            });
        }
        x += width;
    }
    out
}

/// 字を高さでまとめ、上の行から並べる。
pub(super) fn lines(mut glyphs: Vec<Glyph>) -> Vec<Line> {
    glyphs.sort_by(|a, b| b.y.total_cmp(&a.y));
    let mut out: Vec<Line> = Vec::new();
    for glyph in glyphs {
        match out.last_mut() {
            Some(line) if (line.y - glyph.y).abs() <= SAME_LINE * glyph.size.max(line.size) => {
                line.top = line.top.max(glyph.top);
                line.bottom = line.bottom.min(glyph.bottom);
                line.size = line.size.max(glyph.size);
                line.glyphs.push(glyph);
            }
            _ => out.push(Line {
                y: glyph.y,
                top: glyph.top,
                bottom: glyph.bottom,
                size: glyph.size,
                glyphs: vec![glyph],
            }),
        }
    }
    for line in &mut out {
        line.glyphs.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    }
    out
}

/// 行を字の間の大きな空きで語に分ける（語の左端・右端・字）。
fn words(line: &Line) -> Vec<(f32, f32, String)> {
    let mut out: Vec<(f32, f32, String)> = Vec::new();
    for glyph in &line.glyphs {
        match out.last_mut() {
            Some(word) if glyph.x0 - word.1 <= WORD_GAP * glyph.size => {
                word.1 = word.1.max(glyph.x1);
                word.2.push(glyph.ch);
            }
            _ => out.push((glyph.x0, glyph.x1, glyph.ch.to_string())),
        }
    }
    out
}

/// 見出しの行か（短く、算用数字の無い語が欄の数だけ並ぶ）。
fn label_line(line: &Line) -> bool {
    let words = words(line);
    !words.is_empty()
        && words.iter().all(|(_, _, text)| {
            // 年月日・住所の区切り（「、」「－」）や算用数字、3 字以上続く漢数字（「三五三」）は
            // 値の字で、見出しの語には無い。
            text.chars().count() <= MAX_LABEL_CHARS
                && !text.chars().any(|ch| {
                    ch.is_ascii_digit() || ('０'..='９').contains(&ch) || "、，－-".contains(ch)
                })
                && !text.chars().collect::<Vec<_>>().windows(3).any(|run| {
                    run.iter()
                        .all(|ch| "〇一二三四五六七八九十百千".contains(*ch))
                })
        })
}

/// 見出しの語の横の範囲を重なりでまとめ、左から並べた欄の範囲にする。
fn columns(header: &[&Line]) -> Vec<(f32, f32)> {
    let mut spans = header
        .iter()
        .flat_map(|line| words(line))
        .map(|(x0, x1, _)| (x0, x1))
        .collect::<Vec<_>>();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let size = header.iter().map(|line| line.size).fold(0.0, f32::max);
    let mut out: Vec<(f32, f32)> = Vec::new();
    for (x0, x1) in spans {
        match out.last_mut() {
            // 別の行の語どうしが重なるときだけ同じ欄にする（同じ行の語は空きで分かれる）。
            Some(column) if x0 < column.1 - 0.1 * size => column.1 = column.1.max(x1),
            _ => out.push((x0, x1)),
        }
    }
    out
}

/// 字の中心が入る欄の番号（欄の間は隣り合う欄の中点で分ける）。
fn column_of(columns: &[(f32, f32)], x: f32) -> usize {
    columns
        .windows(2)
        .position(|pair| x < (pair[0].1 + pair[1].0) / 2.0)
        .unwrap_or(columns.len() - 1)
}

/// 行の字が入る欄の集合。
fn occupied(columns: &[(f32, f32)], line: &Line) -> BTreeSet<usize> {
    line.glyphs
        .iter()
        .map(|glyph| column_of(columns, (glyph.x0 + glyph.x1) / 2.0))
        .collect()
}

/// 段の終わりまで続いた表の欄の範囲・字の大きさ・記録の行の左端。
type Carried = (Vec<(f32, f32)>, f32, f32);

/// 縦書きのページの段ごとに、見出しのある罫線の無い記録の表を探す。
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
                .extend([glyph]);
        }
    }
    // 前の段の表の欄（段の境で続く記録は、見出しを繰り返さずに次の段の頭から続く）。
    let mut carried: Option<Carried> = None;
    let mut out = Vec::new();
    for glyphs in tiers.into_values() {
        let (tables, last) = tables_in_tier(page, lines(glyphs), carried.take());
        out.extend(tables);
        carried = last;
    }
    out
}
/// 1 段の行から記録の表を探し、段の終わりまで続く表があればその欄も返す。
fn tables_in_tier(
    page: usize,
    lines: Vec<Line>,
    carried: Option<Carried>,
) -> (Vec<PositionedTable>, Option<Carried>) {
    let mut out = Vec::new();
    let mut start = 0;
    let mut floor = 0;
    let mut last = None;
    // 前の段から続く記録は、段の最初の行から前の段の欄で読む。段ごとに字の横の位置がずれる
    // ので、欄は記録の行の左端でそろえる。
    if let Some((columns, size, left)) = carried
        && let Some(first) = lines.first().and_then(|line| line.glyphs.first())
    {
        let dx = first.x0 - left;
        let columns = columns
            .iter()
            .map(|(x0, x1)| (x0 + dx, x1 + dx))
            .collect::<Vec<_>>();
        if let Some((table, end, left)) = records_table(page, &lines, &columns, size, Vec::new(), 0)
        {
            if end == lines.len() {
                last = Some((columns, size, left));
            }
            out.push(table);
            start = end;
            floor = end;
        }
    }
    while start < lines.len() {
        match table_at(page, &lines, start, floor) {
            Some((table, end, (columns, size, left))) => {
                last = (end == lines.len()).then_some((columns, size, left));
                out.push(table);
                start = end;
                floor = end;
            }
            None => start += 1,
        }
    }
    (out, last)
}

/// `start` の行から始まる見出しと記録の表と、表の次の行の番号を返す。
fn table_at(
    page: usize,
    lines: &[Line],
    start: usize,
    floor: usize,
) -> Option<(PositionedTable, usize, Carried)> {
    // 見出し: 続けて並ぶ見出しの行（最初の行に欄の数だけ語がある）。
    if words(&lines[start]).len() < MIN_COLUMNS / 2 || !label_line(&lines[start]) {
        return None;
    }
    let mut header_end = start + 1;
    // 見出しの折り返しの行は前の行にほぼ接する（記録の行と見分ける）。
    let adjoins = |index: usize| {
        lines[index - 1].bottom - lines[index].top <= HEADER_LINE_GAP * lines[index].size
    };
    while header_end < lines.len() && adjoins(header_end) && label_line(&lines[header_end]) {
        header_end += 1;
    }
    // 欄の名前は欄の幅で 2 行以上に折り返す（1 行だけの短い語の並びは署名の行など）。
    if header_end - start < 2 {
        return None;
    }
    // 長い欄の名前は、見出しの最初の行より上の行から始まることがある。
    let mut header_start = start;
    while header_start > floor
        && lines[header_start - 1].bottom - lines[header_start].top
            <= HEADER_LINE_GAP * lines[header_start].size
        && label_line(&lines[header_start - 1])
    {
        header_start -= 1;
    }
    let header = lines[header_start..header_end].iter().collect::<Vec<_>>();
    let columns = columns(&header);
    if columns.len() < MIN_COLUMNS {
        return None;
    }
    // 欄の名前は欄の幅で折り返すので、半分以上の欄で見出しの 2 行以上に字がある（公告の題や
    // 署名を並べた行は 1 行だけ）。
    let wrapped = (0..columns.len())
        .filter(|&col| {
            header
                .iter()
                .filter(|line| occupied(&columns, line).contains(&col))
                .count()
                >= 2
        })
        .count();
    if wrapped * 2 < columns.len() {
        return None;
    }
    let size = header.iter().map(|line| line.size).fold(0.0, f32::max);
    let (table, end, left) = records_table(page, lines, &columns, size, header, header_end)?;
    Some((table, end, (columns, size, left)))
}

/// 欄の範囲 `columns` で、`first` の行から記録を読んで表にする（`header` が空なら見出しの行は無い）。
fn records_table(
    page: usize,
    lines: &[Line],
    columns: &[(f32, f32)],
    size: f32,
    header: Vec<&Line>,
    first: usize,
) -> Option<(PositionedTable, usize, f32)> {
    let follows = |index: usize| {
        index > 0
            && lines[index - 1].bottom - lines[index].top
                <= MAX_LINE_GAP * lines[index].size.max(lines[index - 1].size)
    };
    let continued = header.is_empty();
    let boundaries = columns
        .windows(2)
        .map(|pair| (pair[0].1 + pair[1].0) / 2.0)
        .collect::<Vec<_>>();
    // 字がまたぐ欄の境の数（本文の行は欄の境をまたいで字が続く）。
    let crossed = |line: &Line| {
        boundaries
            .iter()
            .filter(|&&x| line.glyphs.iter().any(|glyph| glyph.x0 < x && glyph.x1 > x))
            .count()
    };
    let left = columns[0].0 - size;
    let right = columns[columns.len() - 1].1 + size;
    // 記録の始まりの行は多くの欄に字があり、欄の値の間が空く（本文の行は字が続く）。
    let starts_record = |line: &Line, cells: &BTreeSet<usize>| {
        let gaps = line
            .glyphs
            .windows(2)
            .filter(|pair| pair[1].x0 - pair[0].x1 >= FIELD_GAP * line.size)
            .count();
        cells.len() + 1 >= columns.len() && gaps * 2 >= columns.len() - 1
    };
    // 記録: 多くの欄に字のある行から、次のそのような行の前まで。
    let mut header_rows = header;
    let mut records: Vec<Vec<&Line>> = Vec::new();
    let mut end = first;
    while end < lines.len() && (end == first || follows(end)) {
        let line = &lines[end];
        // 欄の外（見出しの語の範囲から 2 字分より外）に字のある行で表は終わる。
        if line.glyphs.iter().any(|glyph| {
            let x = (glyph.x0 + glyph.x1) / 2.0;
            x < left - size || x > right + size
        }) {
            break;
        }
        let cells = occupied(columns, line);
        if starts_record(line, &cells) {
            records.push(vec![line]);
        } else if !records.is_empty() && crossed(line) >= 2 {
            // 欄の境をいくつもまたぐ本文の行（次の項の見出しなど）で表は終わる。
            break;
        } else if let Some(record) = records.last_mut() {
            record.push(line);
        } else if continued {
            // 前の段から続く記録は、段の最初の行から始まる。
            return None;
        } else {
            // 最初の記録より前の行は見出しの続き（「（令和）」など）。
            header_rows.push(line);
        }
        end += 1;
    }
    if records.len() < MIN_RECORDS {
        return None;
    }
    // 記録の欄の境は、どの記録の始まりの行でも字の間の空きに当たる（本文の行の空きは境と
    // そろわない）。
    let (aligned, total) = records
        .iter()
        .map(|record| record[0])
        .flat_map(|line| boundaries.iter().map(move |&x| (line, x)))
        .fold((0usize, 0usize), |(aligned, total), (line, x)| {
            let open = !line.glyphs.iter().any(|glyph| glyph.x0 < x && glyph.x1 > x);
            (aligned + usize::from(open), total + 1)
        });
    if (aligned as f32) < ALIGNED_BOUNDARY_RATIO * total as f32 {
        return None;
    }
    let row_text = |rows: &[&Line]| {
        let mut cells = vec![String::new(); columns.len()];
        for line in rows {
            for glyph in &line.glyphs {
                cells[column_of(columns, (glyph.x0 + glyph.x1) / 2.0)].push(glyph.ch);
            }
        }
        cells
    };
    // どの記録でも字の無い欄があれば、見出しの語の割り付けを誤っている。
    let record_rows = records
        .iter()
        .map(|rows| row_text(rows))
        .collect::<Vec<_>>();
    if (0..columns.len()).any(|col| record_rows.iter().all(|row| row[col].is_empty())) {
        return None;
    }
    // 字ごとに空けて組んだ見出し（「敷　地　の　幅　員」）を 1 字ずつの欄に分けていたら、欄の
    // 位置を取り違えている。
    let mut rows = Vec::new();
    if !continued {
        let header_cells = row_text(&header_rows);
        if header_cells.iter().any(|cell| cell.chars().count() < 2) {
            return None;
        }
        rows.push(header_cells);
    }
    rows.extend(record_rows);
    let top = header_rows
        .iter()
        .chain(records.iter().flatten())
        .map(|line| line.top)
        .fold(f32::NEG_INFINITY, f32::max);
    let bottom = records
        .iter()
        .flatten()
        .map(|line| line.bottom)
        .fold(f32::INFINITY, f32::min);
    let mut edges = vec![left];
    edges.extend(columns.windows(2).map(|pair| (pair[0].1 + pair[1].0) / 2.0));
    edges.push(right);
    let widths = edges
        .windows(2)
        .map(|pair| pdf_points_to_twips(pair[1] - pair[0]))
        .collect::<Option<Vec<_>>>()?;
    let table = OcrTable::new(rows);
    let mut model = docx_table_model_from_ocr_table(&table);
    for cell in model.rows.iter_mut().flatten() {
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
    }
    let positioned = PositionedTable {
        page,
        bounds: ParsedBounds {
            x0: left,
            y0: bottom,
            x1: right,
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
    };
    // 記録の行の左端（次の段へ続くときに欄をそろえる）。
    let record_left = records
        .iter()
        .filter_map(|record| record[0].glyphs.first())
        .map(|glyph| glyph.x0)
        .fold(f32::INFINITY, f32::min);
    Some((positioned, end, record_left))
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

    /// 縦書きとして回した 1 段のページ。
    fn document(text_elements: Vec<ParsedTextElement>) -> ParsedDocument {
        ParsedDocument {
            quality: Default::default(),
            path: "records.pdf".into(),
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

    /// 見出しの欄の位置で記録を分け、折り返した値と欄の境をまたぐ文字片を正しい欄へ入れる。
    #[test]
    fn records_under_a_label_header_become_a_table() {
        let mut texts = vec![
            text("政治団体　　", 65.3, 500.0, 117.3),
            text("代表者　　", 117.3, 500.0, 161.2),
            text("会計責任　　", 161.2, 500.0, 205.4),
            text("主たる事務　", 205.4, 500.0, 253.4),
            text("届出年月日", 300.0, 500.0, 339.0),
            text("の名称　　　　", 66.2, 492.0, 118.2),
            text("の氏名　　", 118.2, 492.0, 161.2),
            text("者の氏名　", 161.2, 492.0, 205.2),
            text("所の所在地", 205.2, 492.0, 244.3),
        ];
        for (index, y) in [470.0, 440.0, 410.0].into_iter().enumerate() {
            texts.extend([
                text("自由民主党　", 61.3, y, 109.6),
                text("西條　", 109.6, y, 133.5),
                text("昌良　", 133.5, y, 157.3),
                // 名前の末尾と住所の先頭が 1 つの文字片になる。
                text("一実茨城県日立　　", 184.2, y, 253.2),
                text(
                    ["八、四、九", "八、四、九", "八、五、一"][index],
                    300.0,
                    y,
                    339.0,
                ),
                text("茨城県衆議　　　　　　　　　　　　　", 61.5, y - 8.0, 205.3),
                text("市会瀬町", 205.3, y - 8.0, 244.6),
            ]);
        }
        let tables = infer(&document(texts), 0);
        let [table] = tables.as_slice() else {
            panic!("{}", tables.len());
        };
        assert_eq!(
            table.table.rows[0],
            vec![
                "政治団体の名称",
                "代表者の氏名",
                "会計責任者の氏名",
                "主たる事務所の所在地",
                "届出年月日"
            ]
        );
        assert_eq!(table.table.rows.len(), 4);
        assert_eq!(
            table.table.rows[1],
            vec![
                "自由民主党茨城県衆議",
                "西條昌良",
                "一実",
                "茨城県日立市会瀬町",
                "八、四、九"
            ]
        );
    }

    /// 段の終わりまで続いた記録は、見出しを繰り返さない次の段の頭からも同じ欄で読む。
    #[test]
    fn records_continue_into_the_next_tier_without_a_header() {
        let header = [
            ("政治団体", 65.3, 100.0),
            ("代表者", 117.3, 141.3),
            ("会計責任", 161.2, 193.2),
            ("主たる事務", 205.4, 245.4),
            ("公職の種類", 253.4, 293.4),
        ];
        let header2 = [
            ("の名称", 66.2, 90.2),
            ("の氏名", 118.2, 142.2),
            ("者の氏名", 161.2, 193.2),
            ("所の所在地", 205.2, 245.2),
            ("（第一号）", 253.4, 293.4),
        ];
        let record = |y: f32, name: &str| {
            vec![
                text(name, 61.3, y, 101.3),
                text("西條昌良", 117.3, y, 149.3),
                text("卯月秀一", 161.2, y, 193.2),
                text("茨城県神栖", 205.5, y, 245.5),
                text("衆議院議員", 253.2, y, 293.2),
            ]
        };
        let mut texts = Vec::new();
        for (body, x0, x1) in header {
            texts.push(text(body, x0, 640.0, x1));
        }
        for (body, x0, x1) in header2 {
            texts.push(text(body, x0, 632.0, x1));
        }
        // 上の段（595〜1190）の記録は段の下端まで、下の段（0〜595）の頭から続く。
        for (index, y) in [620.0, 610.0, 600.0].into_iter().enumerate() {
            texts.extend(record(y, ["甲党", "乙党", "丙党"][index]));
        }
        for (index, y) in [585.0, 575.0, 565.0].into_iter().enumerate() {
            texts.extend(record(y, ["丁党", "戊党", "己党"][index]));
        }
        let mut parsed = document(texts);
        parsed.pages[0].height = 1190.0;
        parsed.pages[0].rotation = vertical_pages::MARK + 720;
        let tables = infer(&parsed, 0);
        let names = tables
            .iter()
            .map(|table| {
                table
                    .table
                    .rows
                    .iter()
                    .map(|row| row[0].clone())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            vec![
                vec!["政治団体の名称", "甲党", "乙党", "丙党"],
                vec!["丁党", "戊党", "己党"],
            ]
        );
    }

    /// 見出しの後に、欄に分かれない本文が続くだけなら表にしない。
    #[test]
    fn prose_after_a_label_line_is_not_a_table() {
        let mut texts = vec![
            text("政治団体　　", 65.3, 500.0, 117.3),
            text("代表者　　", 117.3, 500.0, 161.2),
            text("会計責任　　", 161.2, 500.0, 205.4),
            text("主たる事務　", 205.4, 500.0, 253.4),
        ];
        for y in [480.0, 470.0, 460.0, 450.0] {
            texts.push(text(
                "法第十九条の七第一項第一号に係る国会議員関係政治団体",
                65.3,
                y,
                253.4,
            ));
        }
        assert!(infer(&document(texts), 0).is_empty());
    }
}
