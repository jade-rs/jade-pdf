//! 縦書きのページの正誤表（「ページ・段・行・誤・正」）を表にする。
//!
//! 正誤表は外枠を持たず、欄の境は見出しの行と記録のまとまりごとの短い縦罫線（回した座標）だけで
//! 引かれる。見出しの行を分ける 4 本の罫線と同じ横の位置に並ぶ罫線のまとまりを記録の範囲とし、
//! その間の行（訂正する告示などの題）は全欄にまたがる行にする。記録は「ページ」の欄に字のある
//! 行から始まり、記録の高さで切れている欄の境の罫線は、その記録では欄を結合する（誤・正を
//! まとめた「削除する。」など）。
use super::record_tables::{Glyph, Line, glyphs, lines};
use super::*;

/// 見出しの欄の名前。
const FIELDS: [&str; 5] = ["ページ", "段", "行", "誤", "正"];
/// 同じ位置の罫線とみなす差（pt）。
const RULE_TOLERANCE_PT: f32 = 0.5;
/// 細い罫線の太さの上限（pt）。
const THIN_RULE_PT: f32 = 0.5;
/// 欄の境の罫線の長さの下限（pt）。
const MIN_DIVIDER_PT: f32 = 4.0;
/// 同じ誤・正の段落の行の間隔の上限（字の大きさに対する比）。
const PARAGRAPH_GAP: f32 = 1.5;
/// 欧文の語の間とみなす字の間の空き（字の大きさに対する比）。
const WORD_SPACE: f32 = 0.2;
/// 出力する欄の境の罫線の太さ（1/8pt）。
const DIVIDER_EIGHTHS_PT: usize = 3;

/// 縦罫線（回した座標）。
#[derive(Clone, Copy)]
struct Rule {
    x: f32,
    y0: f32,
    y1: f32,
}

impl Rule {
    /// 高さ `y` を罫線が通るか。
    fn spans(&self, y: f32) -> bool {
        self.y0 - RULE_TOLERANCE_PT <= y && y <= self.y1 + RULE_TOLERANCE_PT
    }
}

/// 縦書きのページの正誤表を探す。
pub(super) fn infer(
    source_text: &native_table_text::TableTextSource<'_>,
    page: usize,
) -> Vec<PositionedTable> {
    let parsed = source_text.parsed;
    let Some(source) = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page && vertical_pages::is_vertical(source))
    else {
        return Vec::new();
    };
    let graphics = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page && !graphic.dashed)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .collect::<Vec<_>>();
    let rules = graphics
        .iter()
        .filter(|bounds| {
            bounds.x1 - bounds.x0 <= THIN_RULE_PT && bounds.y1 - bounds.y0 >= MIN_DIVIDER_PT
        })
        .map(|bounds| Rule {
            x: (bounds.x0 + bounds.x1) / 2.0,
            y0: bounds.y0,
            y1: bounds.y1,
        })
        .collect::<Vec<_>>();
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
    for (tier, glyphs) in &tiers {
        let in_tier = |y: f32| vertical_pages::tier_of(source, y) == *tier;
        for header in lines(glyphs.clone()) {
            if squashed(&header) == FIELDS.concat()
                && let Some(table) = table_under(
                    source_text,
                    page,
                    &header,
                    glyphs,
                    &graphics,
                    &rules,
                    in_tier,
                )
            {
                out.push(table);
            }
        }
    }
    out
}

/// 行の字を空白を除いてつなげる。
fn squashed(line: &Line) -> String {
    line.glyphs.iter().map(|glyph| glyph.ch).collect()
}

/// 欄の境 `xs` で字の入る欄の番号。
fn field_of(xs: &[f32], glyph: &Glyph) -> usize {
    let x = (glyph.x0 + glyph.x1) / 2.0;
    xs.iter().filter(|&&divider| divider < x).count()
}

/// 行の字を欄ごとに分けた字の並び。
fn fields(xs: &[f32], rows: &[&Line]) -> Vec<String> {
    let mut cells = vec![String::new(); FIELDS.len()];
    for line in rows {
        for glyph in &line.glyphs {
            cells[field_of(xs, glyph)].push(glyph.ch);
        }
    }
    cells
}

/// 1 件の訂正の行と、記録の高さで引かれている欄の境。
struct Record<'a> {
    lines: Vec<&'a Line>,
    dividers: [bool; 4],
}

/// 誤・正を共にする記録の範囲（原本は括弧でまとめ、誤・正を 1 度だけ書く）。
struct Group<'a> {
    start: usize,
    count: usize,
    /// 誤・正の欄の字のある行（上から）。
    corrections: Vec<&'a Line>,
    /// 誤と正の間に罫線があるか（無ければ誤・正を 1 つの欄にまとめる）。
    divided: bool,
}

/// 記録のまとまり。
struct Block<'a> {
    /// 全欄にまたがる題の行。
    title: Vec<&'a Line>,
    records: Vec<Record<'a>>,
    groups: Vec<Group<'a>>,
}

/// 見出しの行 `header` の下の正誤表。
fn table_under(
    source_text: &native_table_text::TableTextSource<'_>,
    page: usize,
    header: &Line,
    glyphs: &[Glyph],
    graphics: &[ParsedBounds],
    rules: &[Rule],
    in_tier: impl Fn(f32) -> bool,
) -> Option<PositionedTable> {
    let size = header.size;
    let (first, last) = (header.glyphs.first()?, header.glyphs.last()?);
    // 見出しの行を 4 本の罫線が分け、各欄に欄の名前がある。
    let mut xs = rules
        .iter()
        .filter(|rule| rule.spans(header.y) && first.x0 < rule.x && rule.x < last.x1)
        .map(|rule| rule.x)
        .collect::<Vec<_>>();
    xs.sort_by(f32::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() <= RULE_TOLERANCE_PT);
    if xs.len() != FIELDS.len() - 1 || fields(&xs, &[header]) != FIELDS {
        return None;
    }
    // 表の左右は、見出しより上で題「正誤」を区切る横罫線の幅。
    let caption = graphics
        .iter()
        .filter(|bounds| {
            bounds.y1 - bounds.y0 <= THIN_RULE_PT
                && bounds.y0 >= header.top - RULE_TOLERANCE_PT
                && in_tier(bounds.y0)
                && bounds.x0 <= first.x0 + RULE_TOLERANCE_PT
                && bounds.x1 >= last.x1 - RULE_TOLERANCE_PT
        })
        .min_by(|a, b| a.y0.total_cmp(&b.y0))?;
    let (left, right) = (caption.x0, caption.x1);
    // 記録のまとまり: 見出しと同じ位置の罫線を、高さの重なりでまとめた範囲（上から）。
    let mut below = rules
        .iter()
        .filter(|rule| {
            rule.y1 < header.bottom
                && in_tier((rule.y0 + rule.y1) / 2.0)
                && xs.iter().any(|x| (rule.x - x).abs() <= RULE_TOLERANCE_PT)
        })
        .copied()
        .collect::<Vec<_>>();
    below.sort_by(|a, b| b.y1.total_cmp(&a.y1));
    let mut spans: Vec<(f32, f32, Vec<Rule>)> = Vec::new();
    for rule in below {
        match spans.last_mut() {
            Some(span) if rule.y1 >= span.0 - RULE_TOLERANCE_PT => {
                span.0 = span.0.min(rule.y0);
                span.2.push(rule);
            }
            _ => spans.push((rule.y0, rule.y1, vec![rule])),
        }
    }
    let bottom_rule = spans.last()?.0;
    // 表の幅の字（隣の段の字は入れない。表の幅の境をまたぐ字があれば表ではない）。
    let inside = glyphs
        .iter()
        .filter(|glyph| glyph.y < header.bottom && glyph.y >= bottom_rule - RULE_TOLERANCE_PT)
        .filter(|glyph| glyph.x1 > left && glyph.x0 < right)
        .cloned()
        .collect::<Vec<_>>();
    if inside
        .iter()
        .any(|glyph| glyph.x0 < left - RULE_TOLERANCE_PT || glyph.x1 > right + size * 0.5)
    {
        return None;
    }
    let rows = lines(inside);
    // 行をまとまりの題と記録の行に分ける。
    let mut titles: Vec<Vec<&Line>> = vec![Vec::new(); spans.len()];
    let mut data: Vec<Vec<&Line>> = vec![Vec::new(); spans.len()];
    for line in &rows {
        if let Some(index) = spans
            .iter()
            .position(|span| span.0 - RULE_TOLERANCE_PT <= line.y && line.y <= span.1)
        {
            data[index].push(line);
        } else {
            let index = spans.iter().position(|span| span.1 < line.y)?;
            titles[index].push(line);
        }
    }
    let mut blocks = Vec::new();
    for ((title, lines), span) in titles.into_iter().zip(data).zip(&spans) {
        blocks.push(block(&xs, &span.2, title, lines)?);
    }
    let (table, underlines, heights) = table_model(&blocks, &xs, header);
    let mut edges = vec![left];
    edges.extend(&xs);
    edges.push(right);
    let widths = edges
        .windows(2)
        .map(|pair| pdf_points_to_twips(pair[1] - pair[0]))
        .collect::<Option<Vec<_>>>()?;
    let bottom = rows
        .iter()
        .map(|line| line.bottom)
        .fold(header.bottom, f32::min);
    let mut model = docx_table_model_from_ocr_table(&table);
    for (row_index, row) in model.rows.iter_mut().enumerate() {
        let title_row = table.spans[row_index][0].col_span == FIELDS.len();
        let mut col = 0;
        for cell in row {
            let end = col + cell.grid_span;
            cell.underline = underlines[row_index][col].clone();
            cell.borders = Some(DocxCellBorders {
                top: false,
                left: !title_row && col > 0,
                bottom: false,
                right: !title_row && end < FIELDS.len(),
                size_eighths_pt: DIVIDER_EIGHTHS_PT,
                diagonal_tl2br: None,
                diagonal_tr2bl: None,
                source_side_sizes: [None; 4],
                source_side_dashes: [false; 4],
                source_side_doubles: [None; 4],
            });
            col = end;
        }
    }
    let bounds = ParsedBounds {
        x0: left,
        y0: bottom,
        x1: right,
        y1: header.top,
    };
    let texts = source_text
        .nonempty_texts(page)
        .filter(|text| {
            let b = normalized_bounds(text.bounds);
            let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
            left <= x && x <= right && bounds.y0 <= y && y <= bounds.y1
        })
        .collect::<Vec<_>>();
    let row_edges = row_edges(&heights).unwrap_or_default();
    let native_cells = native_cells(source_text, &texts, &edges, &row_edges, &model);
    // 行の高さは原本の行の境から取る。表の高さを行の数で割ると、題の長い表が欄からあふれる（官報 0866）。
    let row_heights_twips = row_edges
        .windows(2)
        .rev()
        .map(|pair| (pair[1] - pair[0]) as f32 * 20.0)
        .collect();
    // 欄の名前や字だけの記録など、原本の行で組めないセルも、記録の本文と同じ書体で組む。
    let font_name = main_font(&texts);
    Some(PositionedTable {
        page,
        bounds,
        stroke_width: 0.0,
        font_name,
        font_embedded: false,
        embedded_face: None,
        font_size: Some(size),
        column_widths_twips: widths,
        source_rule_grid: None,
        row_heights_twips,
        legacy_source_grid_row_heights: None,
        source_row_heights_twips: None,
        table,
        cell_underlines: Vec::new(),
        cell_alignments: Vec::new(),
        plain_source_grid: false,
        row_heights_are_minimums: true,
        docx_table: Some(model),
        native_cells,
        source_cell_runs: Vec::new(),
        nested_tables: Vec::new(),
        tier_cut_edges: [None; 2],
        vertical_notice: None,
    })
}

/// 表の行ごとの、上端と下端（回した座標）。
type RowHeights = Vec<(f32, f32)>;

/// 字数の最も多い書体の名前。記録には欧文の書体が混じるので（官報 0898）、共通の書体は無いことがある。
fn main_font(texts: &[&ParsedTextElement]) -> Option<String> {
    let mut counts = BTreeMap::<&str, usize>::new();
    for text in texts {
        if let Some(name) = text.font_name.as_deref() {
            *counts.entry(name).or_default() += text.text.chars().count();
        }
    }
    let (name, _) = counts.into_iter().max_by_key(|(_, count)| *count)?;
    Some(name.to_string())
}

/// 下から上へ並べた行の境。上の行の字の下端と下の行の字の上端の中央に取る。境の上下が入れ替わる表
/// （記録の小さな字が前の記録の高さに入るなど）は `None`。
fn row_edges(heights: &[(f32, f32)]) -> Option<Vec<i32>> {
    // 整数の座標に丸めても字を切らないよう、両端は外側へ取る。
    let mut edges = vec![heights.last()?.1.floor() as i32];
    edges.extend(
        heights
            .windows(2)
            .rev()
            .map(|pair| ((pair[0].1 + pair[1].0) / 2.0).round() as i32),
    );
    edges.push(heights.first()?.0.ceil() as i32);
    edges
        .windows(2)
        .all(|pair| pair[0] < pair[1])
        .then_some(edges)
}

/// 原本の行の位置・字の大きさ・書体を持つセル。行の境 `ys`（[`row_edges`]）が無ければ空。
fn native_cells(
    source_text: &native_table_text::TableTextSource<'_>,
    texts: &[&ParsedTextElement],
    edges: &[f32],
    ys: &[i32],
    model: &DocxTableModel,
) -> Vec<Vec<Option<native_table_text::Cell>>> {
    if ys.len() < 2 {
        return Vec::new();
    }
    let xs = edges.iter().map(|x| x.round() as i32).collect::<Vec<_>>();
    let mut cells = vec![vec![Vec::new(); FIELDS.len()]; ys.len() - 1];
    for text in texts {
        let b = normalized_bounds(text.bounds);
        let (x, y) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
        let row = ys[1..ys.len() - 1]
            .iter()
            .filter(|&&boundary| y < boundary as f32)
            .count();
        let field = edges[1..edges.len() - 1]
            .iter()
            .filter(|&&edge| edge < x)
            .count();
        cells[row][field].push((*text).clone());
    }
    native_table_text::cells_with_geometry(
        source_text,
        &body_table_rules::TableRules::new(&[], &[]),
        &xs,
        ys,
        &cells,
        model,
        None,
    )
}

/// 括弧（「」・（）・［］など）が閉じているか。
fn balanced(text: &str) -> bool {
    let mut depth = 0i32;
    for ch in text.chars() {
        if "「『（［〔【｛〈《(".contains(ch) {
            depth += 1;
        } else if "」』）］〕】｝〉》)".contains(ch) {
            depth -= 1;
        }
    }
    depth <= 0
}

/// まとまりの行を記録に分ける。
fn block<'a>(
    xs: &[f32],
    rules: &[Rule],
    title: Vec<&'a Line>,
    lines: Vec<&'a Line>,
) -> Option<Block<'a>> {
    let field = |glyph: &Glyph| field_of(xs, glyph);
    let corrects = |line: &Line| line.glyphs.iter().any(|glyph| field(glyph) >= 3);
    // 「ページ」の欄に字のある行が記録の始まり。
    let starts = lines
        .iter()
        .map(|line| line.glyphs.iter().any(|glyph| field(glyph) == 0))
        .collect::<Vec<_>>();
    let first_start = starts.iter().position(|start| *start)?;
    // 行の属する記録（小さな字の「終りから」などは記録の始まりの行より少し上に並ぶ）。
    let mut owner = vec![0usize; lines.len()];
    let mut count = 0usize;
    for (index, line) in lines.iter().enumerate() {
        if starts[index] {
            count += 1;
            owner[index] = count - 1;
            continue;
        }
        let current = count.saturating_sub(1);
        owner[index] = if index < first_start || line.glyphs.iter().any(|glyph| field(glyph) < 3) {
            current
        } else {
            // 誤・正の欄だけの行は、高さの重なる次の記録の始まりの行があればその記録の字。
            let next = (index + 1..lines.len()).find(|&other| starts[other]);
            if next.is_some_and(|next| line.bottom < lines[next].top) {
                count
            } else {
                current
            }
        };
    }
    let mut records: Vec<Vec<&Line>> = vec![Vec::new(); count];
    for (index, line) in lines.iter().enumerate() {
        records[owner[index].min(count - 1)].push(line);
    }
    // 記録の高さで欄の境の罫線が通るか（通らない境の欄は結合する）。
    let dividers = |record: &[&Line]| {
        let start = record[0].y;
        let mut out = [false; 4];
        for (index, x) in xs.iter().enumerate() {
            out[index] = rules
                .iter()
                .any(|rule| (rule.x - x).abs() <= RULE_TOLERANCE_PT && rule.spans(start));
        }
        out
    };
    let records = records
        .into_iter()
        .map(|mut lines| {
            lines.sort_by(|a, b| b.y.total_cmp(&a.y));
            let dividers = dividers(&lines);
            Record { lines, dividers }
        })
        .collect::<Vec<_>>();
    // 誤・正の段落: 字送りで続く誤・正の行。前の段落の括弧が閉じていれば、記録の始まりの行で
    // 次の段落になる（括弧でまとめた記録の誤・正は、記録の境をまたいで続けて書かれる）。
    let mut paragraphs: Vec<(Vec<usize>, String, f32)> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if !corrects(line) {
            continue;
        }
        let text = line
            .glyphs
            .iter()
            .filter(|glyph| field(glyph) >= 3)
            .map(|glyph| glyph.ch)
            .collect::<String>();
        let joins = paragraphs.last().is_some_and(|(members, so_far, _)| {
            let previous = lines[*members.last().unwrap_or(&index)];
            previous.y - line.y <= PARAGRAPH_GAP * line.size.max(previous.size)
                && !(starts[index] && balanced(so_far))
        });
        if joins && let Some(last) = paragraphs.last_mut() {
            last.0.push(index);
            last.1.push_str(&text);
        } else {
            paragraphs.push((vec![index], text, line.y));
        }
    }
    // 同じ段落の行を持つ記録は誤・正を共にする。
    let mut groups: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    for (members, _, _) in &paragraphs {
        let first = members
            .iter()
            .map(|&index| owner[index].min(count - 1))
            .min()?;
        let last = members
            .iter()
            .map(|&index| owner[index].min(count - 1))
            .max()?;
        match groups.last_mut() {
            Some(group) if group.0 + group.1 > first => {
                group.1 = group.1.max(last + 1 - group.0);
                group.2.extend(members);
            }
            _ => groups.push((first, last + 1 - first, members.clone())),
        }
    }
    // 誤・正の無い記録は、前後の段落のうち高さの近いほうと誤・正を共にする（原本は括弧で
    // まとめた記録の中ほどに 1 度だけ書く）。
    let center = |members: &[usize]| {
        members.iter().map(|&index| lines[index].y).sum::<f32>() / members.len().max(1) as f32
    };
    let mut index = 0;
    let mut joined: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    while index < count {
        if let Some(position) = groups.iter().position(|group| group.0 == index) {
            joined.push(groups[position].clone());
            index += groups[position].1;
            continue;
        }
        let y = records[index].lines[0].y;
        let before = joined.last();
        let after = groups.iter().find(|group| group.0 > index);
        let forward = match (before, after) {
            (Some(before), Some(after)) => {
                (center(&after.2) - y).abs() < (center(&before.2) - y).abs()
            }
            (None, Some(_)) => true,
            _ => false,
        };
        if forward && let Some(position) = groups.iter().position(|group| group.0 > index) {
            let group = &mut groups[position];
            group.1 += group.0 - index;
            group.0 = index;
            continue;
        }
        match joined.last_mut() {
            Some(last) if last.0 + last.1 == index => last.1 += 1,
            _ => joined.push((index, 1, Vec::new())),
        }
        index += 1;
    }
    let groups = joined
        .into_iter()
        .map(|(start, count, mut members)| {
            members.sort_unstable();
            members.dedup();
            let corrections = members
                .iter()
                .map(|&index| lines[index])
                .collect::<Vec<_>>();
            let divided = members
                .first()
                .map_or(records[start].dividers[3], |&index| {
                    records[owner[index].min(records.len() - 1)].dividers[3]
                });
            Group {
                start,
                count,
                corrections,
                divided,
            }
        })
        .collect();
    Some(Block {
        title,
        records,
        groups,
    })
}

/// 字と、その字に添えた線。
type MarkedChar = (char, Option<TextUnderline>);

/// 行ごとに字を欄へ分ける（`dividers` の無い境の欄は左の欄へまとめ、行ごとに続ける）。
fn merged_fields(
    xs: &[f32],
    lines: &[&Line],
    dividers: [bool; 4],
    range: std::ops::Range<usize>,
) -> (Vec<Vec<MarkedChar>>, Vec<usize>) {
    let mut root = (0..FIELDS.len()).collect::<Vec<_>>();
    let mut spans = vec![1usize; FIELDS.len()];
    for divider in 0..FIELDS.len() - 1 {
        if !dividers[divider] {
            root[divider + 1] = root[divider];
            spans[root[divider]] += 1;
            spans[divider + 1] = 0;
        }
    }
    let mut cells = vec![Vec::new(); FIELDS.len()];
    for line in lines {
        let mut previous: Option<&Glyph> = None;
        for glyph in &line.glyphs {
            let field = field_of(xs, glyph);
            if !range.contains(&field) {
                continue;
            }
            let cell = &mut cells[root[field]];
            // 欧文の語の間の空き（原本の空白）は空白に戻す。
            if let Some(previous) = previous
                && previous.ch.is_ascii_alphanumeric()
                && glyph.ch.is_ascii_alphanumeric()
                && glyph.x0 - previous.x1 >= WORD_SPACE * glyph.size
                && field_of(xs, previous) == field
            {
                // 線の続く語の間の空白にも線を引く。
                let line = glyph
                    .underline
                    .filter(|_| previous.underline == glyph.underline);
                cell.push((' ', line));
            }
            cell.push((glyph.ch, glyph.underline));
            previous = Some(glyph);
        }
    }
    (cells, spans)
}

/// 見出しの行・まとまりの題の行・記録の行を並べた表と、セルごとの字に添えた線、行の上端と下端。
fn table_model(
    blocks: &[Block<'_>],
    xs: &[f32],
    header: &Line,
) -> (
    OcrTable,
    Vec<Vec<Option<cell_underline::CellUnderline>>>,
    RowHeights,
) {
    // 行の字の上端と下端。
    let extent = |lines: &[&Line]| {
        lines
            .iter()
            .fold((f32::NEG_INFINITY, f32::INFINITY), |range, line| {
                (range.0.max(line.top), range.1.min(line.bottom))
            })
    };
    let mut heights = vec![(header.top, header.bottom)];
    let single = OcrCellSpan::single();
    let mut rows = vec![
        FIELDS
            .iter()
            .map(|field| field.chars().map(|ch| (ch, None)).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
    ];
    let mut spans = vec![vec![single; FIELDS.len()]];
    for block in blocks {
        if !block.title.is_empty() {
            let mut row = vec![Vec::new(); FIELDS.len()];
            row[0] = block
                .title
                .iter()
                .flat_map(|line| line.glyphs.iter().map(|glyph| (glyph.ch, glyph.underline)))
                .collect();
            rows.push(row);
            heights.push(extent(&block.title));
            let mut span = vec![single; FIELDS.len()];
            span[0].col_span = FIELDS.len();
            spans.push(span);
        }
        for group in &block.groups {
            for index in group.start..group.start + group.count {
                let record = &block.records[index];
                let mut dividers = record.dividers;
                // 誤・正の結合は共にする範囲の最初の行だけ（下の行のマスはその結合に含まれる）。
                dividers[3] = group.divided || index != group.start;
                let (mut cells, widths) = merged_fields(xs, &record.lines, dividers, 0..3);
                if index == group.start {
                    let (corrections, _) = merged_fields(xs, &group.corrections, dividers, 3..5);
                    cells[3] = corrections[3].clone();
                    cells[4] = corrections[4].clone();
                }
                let mut span = vec![single; FIELDS.len()];
                for (field, width) in widths.iter().enumerate() {
                    span[field].col_span = (*width).max(1);
                }
                if index == group.start && group.count > 1 {
                    span[3].row_span = group.count;
                    if dividers[3] {
                        span[4].row_span = group.count;
                    }
                }
                rows.push(cells);
                heights.push(extent(&record.lines));
                spans.push(span);
            }
        }
    }
    let underlines = rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| cell_underline::CellUnderline::from_chars(cell))
                .collect()
        })
        .collect();
    let rows = rows
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|cell| cell.into_iter().map(|(ch, _)| ch).collect())
                .collect()
        })
        .collect();
    (OcrTable::with_spans(rows, spans), underlines, heights)
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    /// 回した座標の文字片（字の大きさ 8pt）。
    fn text(body: &str, x0: f32, x1: f32, y0: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0,
                x1,
                y1: y0 + 8.0,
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

    /// 罫線（細い矩形）。
    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    /// 欄の境の 4 本の縦罫線。
    fn dividers(y0: f32, y1: f32) -> Vec<ParsedGraphicElement> {
        [637.5, 650.5, 675.5, 732.5]
            .into_iter()
            .map(|x| rule(x, y0, x, y1))
            .collect()
    }

    /// 縦書きとして回した 1 段のページ。
    fn document(
        text_elements: Vec<ParsedTextElement>,
        graphics: Vec<ParsedGraphicElement>,
    ) -> ParsedDocument {
        ParsedDocument {
            quality: Default::default(),
            path: "errata.pdf".into(),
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
            graphics,
            fills: Vec::new(),
            text_elements,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        }
    }

    /// 1 ページ目の正誤表。
    fn find(parsed: &ParsedDocument) -> Vec<PositionedTable> {
        infer(&native_table_text::TableTextSource::new(parsed), 0)
    }

    /// 題と誤・正は、原本の書体と行の送りで、原本の行のまま組む（官報 0898）。
    #[test]
    fn errata_cells_keep_the_source_font_and_line_pitch() {
        let mut texts = vec![
            text("ページ", 614.0, 637.0, 204.0),
            text("段", 640.0, 648.0, 204.0),
            text("行", 658.0, 666.0, 204.0),
            text("誤", 700.0, 708.0, 204.0),
            text("正", 756.0, 764.0, 204.0),
            text("令和八年四月八日公布規則", 621.0, 717.0, 185.0),
            text("（原稿誤り）", 613.0, 660.0, 175.0),
            text("一八九", 614.0, 637.0, 150.0),
            text("下", 640.0, 648.0, 150.0),
            text("三", 658.0, 666.0, 150.0),
            text("旧", 690.0, 698.0, 150.0),
            text("新", 740.0, 748.0, 150.0),
        ];
        for text in &mut texts {
            text.font_name = Some("DFHSMinchoRPro6N-W3".into());
        }
        // 欧文の書体が混じっても、ほかの字は本文の書体のまま。
        texts.push(ParsedTextElement {
            font_name: Some("MFRoman".into()),
            ..text("A", 700.0, 708.0, 150.0)
        });
        let mut graphics = vec![rule(613.0, 237.0, 789.0, 237.0)];
        graphics.extend(dividers(200.0, 216.0));
        graphics.extend(dividers(140.0, 165.0));
        let tables = find(&document(texts, graphics));
        let xml = String::from_utf8(
            docx_table_from_structured_table(&tables[0], 613.0, TablePlacement::Inline).build(),
        )
        .unwrap();
        assert_eq!(
            xml.matches("<w:t ").count() - 1,
            xml.matches(r#"w:eastAsia="Hiragino Mincho ProN""#).count(),
            "{xml}"
        );
        // 題の 2 行は、送り 10pt の別の段落。
        // 行の高さは原本の行の境から取り、題の行は見出しの行より高い。
        assert_eq!(tables[0].row_heights_twips.len(), 3);
        assert!(tables[0].row_heights_twips[1] > 1.5 * tables[0].row_heights_twips[0]);
        let title = xml.split("<w:tr>").nth(2).unwrap();
        assert_eq!(title.matches("<w:p ").count(), 2, "{title}");
        assert!(!title.contains("公布規則（原稿誤り）"), "{title}");
    }

    /// 見出しの行の短い罫線で欄を分け、題の行は全欄にまたがり、括弧でまとめた記録は誤・正を共にする。
    #[test]
    fn errata_records_split_at_short_dividers() {
        let texts = vec![
            text("ページ", 614.0, 637.0, 204.0),
            text("段", 640.0, 648.0, 204.0),
            text("行", 658.0, 666.0, 204.0),
            text("誤", 700.0, 708.0, 204.0),
            text("正", 756.0, 764.0, 204.0),
            text("令和八年四月八日公布規則", 621.0, 717.0, 185.0),
            text("（原稿誤り）", 613.0, 660.0, 175.0),
            text("一八九", 614.0, 637.0, 150.0),
            text("下", 640.0, 648.0, 150.0),
            text("三", 658.0, 666.0, 150.0),
            text("旧", 690.0, 698.0, 150.0),
            text("新", 740.0, 748.0, 150.0),
            text("〃", 622.0, 630.0, 135.0),
            text("〃", 640.0, 648.0, 135.0),
            text("四", 658.0, 666.0, 135.0),
            text("甲", 690.0, 698.0, 124.0),
            text("乙", 740.0, 748.0, 124.0),
            text("〃", 622.0, 630.0, 113.0),
            text("上", 640.0, 648.0, 113.0),
            text("五", 658.0, 666.0, 113.0),
        ];
        let mut graphics = vec![
            rule(613.0, 237.0, 789.0, 237.0),
            rule(613.0, 220.0, 789.0, 220.0),
        ];
        graphics.extend(dividers(200.0, 216.0));
        graphics.extend(dividers(100.0, 165.0));
        let tables = find(&document(texts, graphics));
        assert_eq!(tables.len(), 1);
        let table = &tables[0].table;
        assert_eq!(
            table.rows,
            vec![
                vec!["ページ", "段", "行", "誤", "正"],
                vec!["令和八年四月八日公布規則（原稿誤り）", "", "", "", ""],
                vec!["一八九", "下", "三", "旧", "新"],
                vec!["〃", "〃", "四", "甲", "乙"],
                vec!["〃", "上", "五", "", ""],
            ]
        );
        assert_eq!(table.spans[1][0].col_span, 5);
        assert_eq!(table.spans[3][3].row_span, 2);
        assert_eq!(table.spans[3][4].row_span, 2);
    }

    /// 誤・正の欄の字に添えた傍線は、添えた字だけの下線として線の本数のまま表に出る
    /// （官報 0233 の「、次のいずれか」は「、」を除いて傍線を引く）。
    #[test]
    fn side_lines_in_corrections_reach_their_characters() {
        let underlined = |body, x0, x1, y0, line| ParsedTextElement {
            underline: Some(line),
            ..text(body, x0, x1, y0)
        };
        let texts = vec![
            text("ページ", 614.0, 637.0, 204.0),
            text("段", 640.0, 648.0, 204.0),
            text("行", 658.0, 666.0, 204.0),
            text("誤", 700.0, 708.0, 204.0),
            text("正", 756.0, 764.0, 204.0),
            text("一八九", 614.0, 637.0, 150.0),
            text("下", 640.0, 648.0, 150.0),
            text("三", 658.0, 666.0, 150.0),
            text("、", 682.0, 690.0, 150.0),
            underlined("旧", 690.0, 698.0, 150.0, TextUnderline::Single),
            underlined("新", 740.0, 748.0, 150.0, TextUnderline::Double),
        ];
        let mut graphics = vec![rule(613.0, 237.0, 789.0, 237.0)];
        graphics.extend(dividers(200.0, 216.0));
        graphics.extend(dividers(140.0, 165.0));
        let tables = find(&document(texts, graphics));
        assert_eq!(tables.len(), 1);
        let xml = String::from_utf8(
            docx_table_from_structured_table(&tables[0], 613.0, TablePlacement::Inline).build(),
        )
        .unwrap();
        assert_eq!(
            runs(&xml)
                .into_iter()
                .filter(|(text, _)| ["、", "旧", "新"].contains(&text.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("、".to_string(), None),
                ("旧".to_string(), Some("single".to_string())),
                ("新".to_string(), Some("double".to_string())),
            ]
        );
    }

    /// 表の XML の run ごとの本文と下線の種類。
    fn runs(xml: &str) -> Vec<(String, Option<String>)> {
        xml.split("<w:r>")
            .skip(1)
            .filter_map(|run| {
                let run = run.split("</w:r>").next()?;
                let text = run.split("<w:t").nth(1)?.split_once('>')?.1;
                let text = text.split("</w:t>").next()?.to_string();
                let line = run
                    .split("<w:u w:val=\"")
                    .nth(1)
                    .and_then(|rest| rest.split('"').next())
                    .map(str::to_string);
                Some((text, line))
            })
            .collect()
    }

    /// 欄の境の罫線の無い行（見出しの行の罫線が無い）は正誤表にしない。
    #[test]
    fn header_without_dividers_is_not_an_errata_table() {
        let texts = vec![
            text("ページ", 614.0, 637.0, 204.0),
            text("段", 640.0, 648.0, 204.0),
            text("行", 658.0, 666.0, 204.0),
            text("誤", 700.0, 708.0, 204.0),
            text("正", 756.0, 764.0, 204.0),
            text("一八九", 614.0, 637.0, 150.0),
        ];
        let graphics = vec![rule(613.0, 220.0, 789.0, 220.0)];
        assert!(find(&document(texts, graphics)).is_empty());
    }
}
