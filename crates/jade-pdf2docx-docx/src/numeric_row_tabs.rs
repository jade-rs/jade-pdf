//! 罫線のない数表の行で、離れた欄を原本の横位置のタブへ置く。
use super::*;
use docx_rs::TabValueType;

/// 欄の間とみなす、字の大きさに対する空隙の倍率。
const CELL_GAP_EMS: f32 = 1.5;
/// 数値の欄と隣の欄を分ける、字の大きさに対する空隙の倍率。
const VALUE_GAP_EMS: f32 = 0.15;
/// 均等割付の見出しの字の間とみなす空隙の上限（字の大きさに対する倍率）。
const SPREAD_GAP_EMS: f32 = 6.0;
/// 一つの run の見出しを均等割付とみなす、字の間の空きの下限（字の大きさに対する倍率）。
const MIN_SPREAD_GAP_EMS: f32 = 0.1;
/// 数表の行とみなす、数値の欄の最小の数。
const MIN_NUMERIC_CELLS: usize = 2;
/// 罫線のない数表のページとみなす、数表の行の最小の数。
const MIN_NUMBER_ROWS: usize = 3;
/// 同じ数値の列とみなす、右端のずれの上限（pt）。
pub(super) const COLUMN_EDGE_PT: f32 = 1.5;
/// 文字片の右端を罫線の位置とみなす、ずれの上限（pt）。
const RULE_EDGE_PT: f32 = 0.6;
/// 半em送りの金額とみなす、字の送りの和と原本の幅の差の上限（字の大きさに対する倍率）。
const HALF_EM_TOLERANCE_EMS: f32 = 0.1;
/// セルの金額が右の罫線にかかってよい長さ（pt）。
const RULE_OVERHANG_PT: f32 = 1.0;
/// 見積もりの字幅が前の欄に食い込んでよい長さの上限（字の大きさに対する倍率）。Word は食い込む
/// 分だけ欄を右へ押す。
const MAX_OVERLAP_EMS: f32 = 0.5;

/// 欄の値の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value {
    /// 数値と、数値の代わりの「－」。
    Number,
    /// 数値から離れた、減の印。
    Sign,
    /// 見出しなどの字。
    Text,
}

/// 行の中の一つの欄。runの範囲と原本の左右端を持つ。
struct Cell {
    first_run: usize,
    x0: f32,
    x1: f32,
    value: Value,
    /// 組んだときの見積もり幅（pt）。
    width: f32,
}

/// 数表の行を、数値は右タブ、ほかは左タブで組む。均等割付の見出しの字は、続けて検索できるように
/// タブではなく字間で離す。
///
/// `table_page`（[`is_table_page`]）なら、欄の間の狭い行と見出しの行も置く。そうでないページでは、
/// 1.5 字より離れた数値の欄が二つ以上ある行と、見出しと離れた金額だけの行を置く（本文の「3 768」は変えない）。
pub(super) fn paragraph(
    line: &StructuredTextLine,
    origin_twips: f64,
    end_twips: f64,
    table_page: bool,
    rules: &[f32],
) -> Option<Paragraph> {
    let spans = unclipped(line, spans(line)?, rules);
    let cells = if table_page {
        number_cells(line, &spans).or_else(|| heading_cells(line, &spans))
    } else {
        wide_number_cells(line, &spans).or_else(|| amount_cells(line, &spans))
    }?;
    compose(
        line,
        &spans,
        &cells,
        (origin_twips, end_twips),
        Setting::Body,
    )
}

/// 欄の run の書式の決め方。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Setting {
    /// 本文の行。
    Body,
    /// 罫線のある表のセルの行。半em送りの金額は、隣のセルの金額と同じ字体で組む。
    Cell,
}

impl Setting {
    /// run を組む。
    fn run(self, run: &StructuredTextRun) -> Run {
        match self {
            Self::Body => docx_run_from_structured_run(run),
            Self::Cell => native_table_text::cell_run(run),
        }
    }
}

/// 数値の欄 `cell` の `runs` が、半emの数字と四分emの区切り（と全角の減の印）を原本の幅に並べたものか。
fn is_half_em_amount(runs: &[StructuredTextRun], cell: &Cell) -> bool {
    let mut ems = 0.;
    for c in runs.iter().flat_map(|run| run.text.trim().chars()) {
        ems += match c {
            '0'..='9' => 0.5,
            ',' | '.' => 0.25,
            '△' | '▲' | '－' => 1.,
            _ => return false,
        };
    }
    let size = runs[0].style.font_size;
    runs.iter().all(|run| run.style.font_size == size)
        && (cell.x1 - cell.x0 - ems * size).abs() <= HALF_EM_TOLERANCE_EMS * size
}

/// 罫線のある表のセルの行のうち、見出しと離れた金額、または離れた数値の並ぶ行を、[`paragraph`] と
/// 同じく原本の位置のタブで組む。`left` と `right` はセルの左右端（pt）、`table` はセルの行が数表の行か
/// （[`is_table_page`]）。タブの位置はセルの左端から測る。
pub(super) fn cell_paragraph(
    line: &StructuredTextLine,
    left: f32,
    right: f32,
    table: bool,
) -> Option<Paragraph> {
    let twips = |points: f32| f64::from(points) * 20.;
    let spans = unclipped(line, spans(line)?, &[right]);
    let cells = if table {
        number_cells(line, &spans).or_else(|| heading_cells(line, &spans))
    } else {
        wide_number_cells(line, &spans).or_else(|| amount_cells(line, &spans))
    }?;
    compose(
        line,
        &spans,
        &cells,
        (twips(left), twips(right + RULE_OVERHANG_PT)),
        Setting::Cell,
    )
}

/// 数表のページの、数値の欄が並ばない行（表の見出しの行など）の欄。離れた欄も均等割付の字も無い行は
/// `None`。
fn heading_cells(line: &StructuredTextLine, spans: &[(f32, f32)]) -> Option<Vec<Cell>> {
    // 見出しと最初の数値だけで分かれた行（1161 の「歳 出 1,107,811,516」）は、数値を右タブに置く。
    let close = cells(&line.runs, spans, true);
    let labelled_amount = close.len() > 1
        && close[0].value == Value::Text
        && close[1..].iter().all(|cell| cell.value != Value::Text);
    let cells = if labelled_amount {
        close
    } else {
        cells(&line.runs, spans, false)
    };
    let spread = (0..line.runs.len()).any(|index| {
        spread_gap(&line.runs, spans, index).is_some()
            || inner_spread(&line.runs[index], spans[index]).is_some()
    });
    (cells.len() > 1 || spread).then_some(cells)
}

/// 数表の行が続く、罫線のない数表のページか。数表の行は、最後の数値の右端がそろう。本文の分数の
/// 分子と分母（官報 0699 の「3.8 10」「100 365」）はそろわない。
pub(super) fn is_table_page<'a>(lines: impl Iterator<Item = &'a StructuredTextLine>) -> bool {
    let mut ends = lines
        .filter_map(|line| {
            let cells = number_cells(line, &spans(line)?)?;
            let last = cells.iter().rfind(|cell| cell.value == Value::Number)?;
            Some(last.x1)
        })
        .collect::<Vec<_>>();
    ends.sort_by(f32::total_cmp);
    ends.windows(MIN_NUMBER_ROWS)
        .any(|rows| rows[MIN_NUMBER_ROWS - 1] - rows[0] <= COLUMN_EDGE_PT)
}

/// ページの縦罫線の x。
pub(super) fn rule_edges(parsed: &ParsedDocument, page: usize) -> Vec<f32> {
    vertical_edges(
        parsed
            .graphics
            .iter()
            .filter(|graphic| graphic.page == page),
    )
}

/// 罫線の図形 `graphics` のうち縦罫線の x。
pub(super) fn vertical_edges<'a>(
    graphics: impl IntoIterator<Item = &'a ParsedGraphicElement>,
) -> Vec<f32> {
    graphics
        .into_iter()
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(is_vertical_line)
        .map(|bounds| bounds.x0)
        .collect()
}

/// 右端が縦罫線 `rules`（x）にある見出しの run の右端を、字の幅に戻す。罫線で分けた文字片の矩形は
/// 罫線まで続くので、均等割付の見出しと見分けられない（官報 0694 の「特定救済給付金」）。
fn unclipped(line: &StructuredTextLine, spans: Vec<(f32, f32)>, rules: &[f32]) -> Vec<(f32, f32)> {
    line.runs
        .iter()
        .zip(spans)
        .map(|(run, (x0, x1))| {
            let text = run.text.trim();
            let clipped = rules.iter().any(|rule| (rule - x1).abs() <= RULE_EDGE_PT);
            if clipped && value(text) == Value::Text {
                (x0, x1.min(x0 + estimated_width(run, text, x1 - x0)))
            } else {
                (x0, x1)
            }
        })
        .collect()
}

/// run ごとの原本の左右端。位置や字形を別に合わせた run のある行は `None`。
fn spans(line: &StructuredTextLine) -> Option<Vec<(f32, f32)>> {
    line.runs
        .iter()
        .map(|run| {
            let style = &run.style;
            let rect = style.source_rect?;
            (style.ruby.is_none()
                && style.baseline_offset.is_none()
                && style.placement.is_none()
                && style.source_stretch.is_none()
                && style.font_size.is_finite()
                && style.font_size > 0.)
                .then_some((rect.x0.min(rect.x1), rect.x0.max(rect.x1)))
        })
        .collect()
}

/// 数値の欄が並ぶ行の欄。離れた（1.5 字）数値の欄が二つ以上あるか、数値の欄どうしが隣り合う行。
/// 「令和 8 年 10 月」のように字と数字が交互に並ぶ本文は `None`。
fn number_cells(line: &StructuredTextLine, spans: &[(f32, f32)]) -> Option<Vec<Cell>> {
    let close = cells(&line.runs, spans, true);
    let neighbours = close
        .windows(2)
        .any(|pair| pair.iter().all(|cell| cell.value != Value::Text));
    if neighbours && count_numbers(&close) >= MIN_NUMERIC_CELLS {
        return Some(close);
    }
    wide_number_cells(line, spans)
}

/// 別々の塗りつぶしの矩形 `fills` の中に、離れて描かれた文字の行を組む。文字が矩形からずれると、
/// 白抜きの文字が読めなくなる。
pub(super) fn filled_paragraph(
    line: &StructuredTextLine,
    origin_twips: f64,
    end_twips: f64,
    fills: &[ParsedBounds],
) -> Option<Paragraph> {
    let spans = spans(line)?;
    let cells = cells(&line.runs, &spans, false);
    let mut used = Vec::new();
    for cell in &cells {
        let rect = line.runs[cell.first_run].style.source_rect?;
        let (x, y) = (
            f32::midpoint(cell.x0, cell.x1),
            f32::midpoint(rect.y0, rect.y1),
        );
        // 後から描いた矩形が上に重なる。
        let fill = fills
            .iter()
            .rposition(|fill| fill.x0 <= x && x <= fill.x1 && fill.y0 <= y && y <= fill.y1);
        if let Some(fill) = fill {
            if used.contains(&fill) {
                return None;
            }
            used.push(fill);
        }
    }
    if used.len() < 2 {
        return None;
    }
    compose(
        line,
        &spans,
        &cells,
        (origin_twips, end_twips),
        Setting::Body,
    )
}

/// 1.5 字より離れた数値の欄が二つ以上ある、左揃えの行の欄。
fn wide_number_cells(line: &StructuredTextLine, spans: &[(f32, f32)]) -> Option<Vec<Cell>> {
    let wide = cells(&line.runs, spans, false);
    (line.alignment == ParagraphAlignment::Left && count_numbers(&wide) >= MIN_NUMERIC_CELLS)
        .then_some(wide)
}

/// 見出しの後に、1.5 字より離れた金額だけが続く行（損益計算書の「材料費 8,108,250」）の欄。
fn amount_cells(line: &StructuredTextLine, spans: &[(f32, f32)]) -> Option<Vec<Cell>> {
    let wide = cells(&line.runs, spans, false);
    let (label, amounts) = wide.split_first()?;
    (label.value == Value::Text
        && !amounts.is_empty()
        && amounts.iter().all(|cell| cell.value != Value::Text))
    .then_some(wide)
}

/// 離れた金額（1.5 字より広い空き）が並ぶ行を、金額ごとの行に分ける。
pub(super) fn split_amounts(line: StructuredTextLine) -> Vec<StructuredTextLine> {
    let Some(spans) = spans(&line) else {
        return vec![line];
    };
    let cells = cells(&line.runs, &spans, false);
    if cells.len() < 2 {
        return vec![line];
    }
    let ends = cells[1..]
        .iter()
        .map(|cell| cell.first_run)
        .chain([line.runs.len()]);
    cells
        .iter()
        .zip(ends)
        .map(|(cell, end)| {
            let mut runs = line.runs[cell.first_run..end].to_vec();
            if let Some(first) = runs.first_mut() {
                first.text = first.text.trim_start().to_owned();
                first.style.synthetic_separator = false;
            }
            StructuredTextLine {
                left_x: cell.x0,
                right_x: cell.x1,
                text: runs.iter().map(|run| run.text.as_str()).collect(),
                runs,
                ..line.clone()
            }
        })
        .collect()
}

/// 数値の欄の数。
fn count_numbers(cells: &[Cell]) -> usize {
    cells
        .iter()
        .filter(|cell| cell.value == Value::Number)
        .count()
}

/// 欄 `cells` の先頭にタブを、均等割付の字に字間を付けて組む。タブの位置に収まらなければ `None`。
/// `origin_twips` と `end_twips` は、タブを測る左端と、字を置ける右端。`setting` は run の書式の決め方。
fn compose(
    line: &StructuredTextLine,
    spans: &[(f32, f32)],
    cells: &[Cell],
    (origin_twips, end_twips): (f64, f64),
    setting: Setting,
) -> Option<Paragraph> {
    let fitted = |cell: &Cell| is_hiragino(&line.runs[cell.first_run]);
    let mut previous_end = f64::from(cells[0].x0 + cells[0].width) * 20.;
    let mut stops = Vec::new();
    for cell in &cells[1..] {
        let width = match cell.value {
            // [`number_fits`] が原本の幅に詰める。
            Value::Number if fitted(cell) => cell.width.min(cell.x1 - cell.x0),
            _ => cell.width,
        };
        let width = f64::from(width) * 20.;
        let (position, align, start) = if cell.value == Value::Number {
            let end = f64::from(cell.x1) * 20.;
            (end, TabValueType::Right, end - width)
        } else {
            let start = f64::from(cell.x0) * 20.;
            (start, TabValueType::Left, start)
        };
        let relative = (position - origin_twips).round();
        let overlap = previous_end - start;
        let size = f64::from(line.runs[cell.first_run].style.font_size) * 20.;
        if relative <= 0. || overlap > size * f64::from(MAX_OVERLAP_EMS) {
            return None;
        }
        // 前の欄が左タブの位置を越えたら、タブは次の欄まで進むので置かない。
        if previous_end + 1. >= position {
            previous_end += width;
        } else {
            previous_end = start.max(previous_end) + width;
            stops.push((cell.first_run, relative as usize, align));
        }
        if previous_end.max(position) > end_twips {
            return None;
        }
    }
    let mut stops = stops.into_iter().peekable();
    let tabs = (0..line.runs.len())
        .map(|index| stops.next_if(|(first, _, _)| *first == index))
        .collect::<Vec<_>>();
    // 前の run との間が原本の位置で決まる（タブか均等割付の字間の）run の境は、空白を置かない。
    let placed = |index: usize| {
        tabs.get(index).is_some_and(Option::is_some)
            || spread_gap(&line.runs, spans, index).is_some()
    };
    let mut half_em = vec![false; line.runs.len()];
    for (index, cell) in cells.iter().enumerate() {
        let end = cells
            .get(index + 1)
            .map_or(half_em.len(), |next| next.first_run);
        let runs = &line.runs[cell.first_run..end];
        half_em[cell.first_run..end].fill(
            setting == Setting::Cell
                && cell.value == Value::Number
                && runs.iter().all(is_hiragino)
                && is_half_em_amount(runs, cell),
        );
    }
    let mut paragraph = Paragraph::new();
    let mut fits = number_fits(line, spans, cells, &half_em);
    for (index, run) in line.runs.iter().enumerate() {
        let mut run = run.clone();
        if placed(index) {
            run.text = run.text.trim_start().to_owned();
            run.style.synthetic_separator = false;
        }
        if placed(index + 1) {
            run.text.truncate(run.text.trim_end().len());
        }
        if let Some((_, position, align)) = tabs[index] {
            paragraph = source_cell_tab_stops::add_tab(paragraph, position, align);
        }
        let mut last = None;
        if let Some(gap) = spread_gap(&line.runs, spans, index + 1) {
            run.style.source_spacing = Some((gap * 20.).round() as i32);
        } else if let Some(gap) = inner_spread(&run, spans[index]) {
            // 字間は字の後ろに付くので、欄の右端の字には付けない。
            run.text.truncate(run.text.trim_end().len());
            last = run.text.pop().map(|c| StructuredTextRun {
                text: c.into(),
                style: run.style.clone(),
            });
            run.style.source_spacing = Some((gap * 20.).round() as i32);
        } else if let Some(spacing) = fits[index].take() {
            run.style.half_em_digit_spacing = None;
            run.style.source_spacing = Some(spacing);
        }
        if half_em[index] {
            paragraph = native_table_text::half_em_amount_runs(&run)
                .fold(paragraph, |paragraph, run| paragraph.add_run(run));
            continue;
        }
        for run in std::iter::once(&run).chain(&last) {
            paragraph = paragraph.add_run(setting.run(run));
        }
    }
    Some(paragraph)
}

/// 送りの広い字体で組む数値の欄を、原本の欄の幅に詰める run ごとの字間（twips、負）。`half_em` は
/// 半em送りの字体で組む run か。
fn number_fits(
    line: &StructuredTextLine,
    spans: &[(f32, f32)],
    cells: &[Cell],
    half_em: &[bool],
) -> Vec<Option<i32>> {
    let mut fits = vec![None; line.runs.len()];
    for (index, cell) in cells.iter().enumerate() {
        let end = cells
            .get(index + 1)
            .map_or(fits.len(), |next| next.first_run);
        let runs = &line.runs[cell.first_run..end];
        if cell.value != Value::Number || !runs.iter().all(is_hiragino) || half_em[cell.first_run] {
            continue;
        }
        let natural = runs
            .iter()
            .zip(&spans[cell.first_run..end])
            .map(|(run, (x0, x1))| estimated_width(run, run.text.trim(), x1 - x0))
            .sum::<f32>();
        let count = runs
            .iter()
            .map(|run| run.text.trim().chars().count())
            .sum::<usize>();
        // 均等割付の見出しの右端に重なって始まる数値（1161）は、見出しの右から組む。
        let start = match index.checked_sub(1) {
            Some(previous) => cell.x0.max(cells[previous].x1.min(cell.x1 - 1.)),
            None => cell.x0,
        };
        let excess = natural - (cell.x1 - start);
        if excess > 0. {
            fits[cell.first_run..end].fill(Some(-(excess * 20. / count as f32).ceil() as i32));
        }
    }
    fits
}

/// 数字の送りが半 em より広いヒラギノ明朝で組む run か。
fn is_hiragino(run: &StructuredTextRun) -> bool {
    !run.style.font_embedded
        && run
            .style
            .font_name
            .as_deref()
            .is_some_and(|name| docx_font_name_from_pdf_font_name(name) == "Hiragino Mincho ProN")
}

/// 数値の欄としてつなぐ字の長さの上限（UTF-8 のバイト数）。全角の数字 40 字を超える金額は無い。
/// 長い字の並びを、run をつなぐたびに読み直さないための上限でもある。
const MAX_VALUE_BYTES: usize = 120;

/// 行の run を欄に分ける。`close` なら、数値の欄は字に近い空きでも分ける。
fn cells(runs: &[StructuredTextRun], spans: &[(f32, f32)], close: bool) -> Vec<Cell> {
    let mut cells: Vec<Cell> = Vec::new();
    // 最後の欄の字。桁区切りの「,」は別の run なので、欄の種類はつないだ字で決める。
    let mut text = String::new();
    for (index, (run, &(x0, x1))) in runs.iter().zip(spans).enumerate() {
        let size = run.style.font_size;
        let body = run.text.trim();
        let width = match inner_spread(run, (x0, x1)) {
            Some(_) => x1 - x0,
            None => estimated_width(run, body, x1 - x0),
        };
        if let Some(cell) = cells.last_mut() {
            let gap = x0 - cell.x1;
            let limit = if spread_gap(runs, spans, index).is_some() {
                f32::INFINITY
            } else if close && (cell.value != Value::Text || value(body) != Value::Text) {
                VALUE_GAP_EMS
            } else {
                CELL_GAP_EMS
            };
            if gap <= size * limit {
                text.push_str(body);
                cell.width += gap.max(0.) + width;
                cell.x1 = cell.x1.max(x1);
                cell.value = if text.len() > MAX_VALUE_BYTES {
                    Value::Text
                } else {
                    value(&text)
                };
                continue;
            }
        }
        text = body.to_owned();
        cells.push(Cell {
            first_run: index,
            x0,
            x1,
            value: value(body),
            width,
        });
    }
    cells
}

/// `index` の run と前の run が、均等割付の見出しの続く 1 字ずつなら、その間の空き（pt）。
fn spread_gap(runs: &[StructuredTextRun], spans: &[(f32, f32)], index: usize) -> Option<f32> {
    let single = |run: &StructuredTextRun| {
        let mut chars = run.text.trim().chars();
        chars.next().is_some_and(is_ideographic) && chars.next().is_none()
    };
    let (previous, run) = (runs.get(index.checked_sub(1)?)?, runs.get(index)?);
    let gap = spans[index].0 - spans[index - 1].1;
    (single(previous)
        && single(run)
        && gap > 0.
        && gap <= SPREAD_GAP_EMS * run.style.font_size
        && previous.style.source_spacing.is_none())
    .then_some(gap)
}

/// 一つの run につないだ均等割付の見出しの、字の間の空き（pt）。
fn inner_spread(run: &StructuredTextRun, (x0, x1): (f32, f32)) -> Option<f32> {
    let text = run.text.trim();
    let count = text.chars().count();
    if count < 2 || run.style.source_spacing.is_some() || !text.chars().all(is_ideographic) {
        return None;
    }
    let size = run.style.font_size;
    let gap = (x1 - x0 - count as f32 * size) / (count - 1) as f32;
    (gap > MIN_SPREAD_GAP_EMS * size && gap <= SPREAD_GAP_EMS * size).then_some(gap)
}

/// 見出しに使う和字（漢字・仮名）か。
fn is_ideographic(c: char) -> bool {
    matches!(c, '\u{3005}' | '\u{3041}'..='\u{30fc}' | '\u{3400}'..='\u{9fff}')
}

/// 字の送りを見積もる。原本の送りに字間を合わせた run は原本の幅。
fn estimated_width(run: &StructuredTextRun, text: &str, source: f32) -> f32 {
    let style = &run.style;
    if style.half_em_digit_spacing.is_some() && !is_hiragino(run) {
        return source;
    }
    let hiragino = is_hiragino(run);
    let spacing = style.source_spacing.unwrap_or(0).max(0) as f32 / 20.;
    text.chars()
        .map(|c| {
            let wide = half_em_digits::hiragino_advance(c).filter(|_| hiragino);
            let em = match c {
                _ if wide.is_some() => wide.map_or(1., |(em, _)| em),
                ',' | '.' | ' ' => 0.3,
                '(' | ')' => 0.4,
                c if c.is_ascii() || ('\u{ff61}'..='\u{ff9f}').contains(&c) => 0.5,
                _ => 1.,
            };
            em * style.font_size + spacing
        })
        .sum()
}

/// 数値の欄の字か。数値の代わりの「－」も数値の欄とする。
pub(super) fn is_number(text: &str) -> bool {
    value(text) == Value::Number
}

/// 欄の字の種類。
fn value(text: &str) -> Value {
    match text.trim() {
        "△" | "▲" => Value::Sign,
        "－" | "―" | "—" | "-" | "−" => Value::Number,
        body if numeric_value(body) => Value::Number,
        _ => Value::Text,
    }
}

/// 数字を含み、数字・桁区切り・符号・括弧だけからなる欄の値。
fn numeric_value(text: &str) -> bool {
    let body = text.trim();
    let digit = |c: char| c.is_ascii_digit() || ('０'..='９').contains(&c);
    body.chars().any(digit)
        && body.chars().all(|c| {
            digit(c)
                || c.is_whitespace()
                || matches!(
                    c,
                    ',' | '，'
                        | '.'
                        | '．'
                        | '△'
                        | '▲'
                        | '-'
                        | '－'
                        | '('
                        | ')'
                        | '（'
                        | '）'
                        | '%'
                        | '％'
                )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    /// 色の違う 1 字ずつの長い数字の並びは、つなぐたびに全体を読み直さない。数値の欄とも扱わない。
    #[test]
    fn a_very_long_run_of_digits_is_not_a_number_cell() {
        let count = 200_000;
        let runs = (0..count)
            .map(|index| run("1", index as f32 * 4., index as f32 * 4. + 4., false))
            .collect::<Vec<_>>();
        let spans = (0..count)
            .map(|index| (index as f32 * 4., index as f32 * 4. + 4.))
            .collect::<Vec<_>>();
        let cells = cells(&runs, &spans, false);
        assert_eq!(cells.len(), 1);
        assert!(cells[0].value == Value::Text);
    }

    fn run(text: &str, x0: f32, x1: f32, separator: bool) -> StructuredTextRun {
        StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_size: 8.,
                source_rect: Some(ParsedBounds {
                    x0,
                    y0: 100.,
                    x1,
                    y1: 108.,
                }),
                synthetic_separator: separator,
                ..StructuredTextStyle::default()
            },
        }
    }

    fn line(runs: Vec<StructuredTextRun>) -> StructuredTextLine {
        StructuredTextLine {
            top_y: 100.,
            left_x: runs[0].style.source_rect.unwrap().x0,
            right_x: runs.last().unwrap().style.source_rect.unwrap().x1,
            alignment: ParagraphAlignment::Left,
            text: runs.iter().map(|run| run.text.as_str()).collect(),
            runs,
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
        }
    }

    fn xml(paragraph: Paragraph) -> String {
        String::from_utf8(paragraph.build()).unwrap()
    }

    #[test]
    fn numbers_of_a_ruleless_table_row_go_to_right_tabs_at_their_source_ends() {
        let row = line(vec![
            run("割引料等", 40., 72., false),
            run(" 692", 150., 162., true),
            run(" 579", 210., 222., true),
            run(" 1,985", 270., 290., true),
        ]);
        let paragraph = xml(paragraph(&row, 800., 16_000., false, &[]).unwrap());
        for end in [162., 222., 290.] {
            let position = (end * 20. - 800.) as usize;
            assert!(
                paragraph.contains(&format!(r#"<w:tab w:val="right" w:pos="{position}""#)),
                "{paragraph}"
            );
        }
        assert!(!paragraph.contains("> 692<"), "{paragraph}");
    }

    #[test]
    fn prose_with_a_few_numbers_keeps_its_runs() {
        let row = line(vec![
            run("令和8年", 40., 72., false),
            run(" 9月", 150., 162., true),
            run(" 2日", 210., 222., true),
        ]);
        assert!(paragraph(&row, 800., 16_000., false, &[]).is_none());
    }

    /// 官報 0809: 欄の間が 1 字ほどの行も、数値は原本の右端のタブに、離れた減の印は左端のタブに
    /// 置く。均等割付の見出しは字間で離し、続けて検索できる。
    #[test]
    fn close_number_columns_keep_their_source_ends() {
        let row = line(vec![
            run("租", 93., 101., false),
            run(" 税", 189., 197., true),
            run("87,439", 203., 227., false),
            run("24", 239., 247., false),
            run(",", 244., 252., false),
            run("960 ", 249., 263., false),
            run("△", 268., 276., false),
            run(" 7,440", 283., 303., true),
            run(" －", 331., 339., true),
        ]);
        let mut row = row;
        row.runs[1].style.source_rect.as_mut().unwrap().x0 = 141.;
        row.runs[1].style.source_rect.as_mut().unwrap().x1 = 149.;
        let xml = xml(paragraph(&row, 0., 16_000., true, &[]).unwrap());
        for (kind, x) in [
            ("right", 227.),
            ("right", 263.),
            ("left", 268.),
            ("right", 303.),
            ("right", 339.),
        ] {
            let position = (x * 20.) as usize;
            assert!(
                xml.contains(&format!(r#"<w:tab w:val="{kind}" w:pos="{position}""#)),
                "{kind} {x}: {xml}"
            );
        }
        // 「租」の後の空きは 40pt の字間。
        assert!(xml.contains(r#"<w:spacing w:val="800""#), "{xml}");
        assert!(xml.contains(">税<"), "{xml}");
    }

    /// 官報 0319: 一つの run につないだ均等割付の見出し「官 業 収 入」を原本の幅に広げる。
    #[test]
    fn a_label_spread_inside_one_run_keeps_its_source_width() {
        let row = line(vec![
            run("官業収入", 69., 131., false),
            run("54,375", 133., 173., false),
            run("4,093", 197., 217., false),
        ]);
        let xml = xml(paragraph(&row, 1_380., 16_000., true, &[]).unwrap());
        // (62 - 4 * 8) / 3 = 10pt。右端の字には字間を付けない。
        assert_eq!(xml.matches(r#"<w:spacing w:val="200""#).count(), 1, "{xml}");
        assert!(xml.contains(">官業収<") && xml.contains(">入<"), "{xml}");
    }

    /// 官報 0319: ヒラギノ明朝の数字は原本の半 em より広いので、桁の多い数値を欄の幅に詰める。
    #[test]
    fn long_amounts_are_fitted_to_their_source_columns() {
        let mut row = line(vec![
            run("歳入", 445., 485., false),
            run("51,307,459,118", 489., 541., false),
            run("6,031,270,448", 551., 597., false),
        ]);
        for run in &mut row.runs {
            run.style.font_name = Some("RyuminPro-Light".into());
        }
        assert!(row.runs.iter().all(is_hiragino));
        let xml = xml(paragraph(&row, 8_900., 16_000., true, &[]).unwrap());
        // (11 * 0.588 + 3 * 0.314) * 8 - 52 = 7.3pt を 14 字で、4.7pt を 13 字で詰める。
        assert!(xml.contains(r#"<w:spacing w:val="-11""#), "{xml}");
        assert_eq!(xml.matches(r#"w:val="right""#).count(), 2, "{xml}");
    }

    /// 官報 0809 の見出しの行。離れた欄は左タブに、一つの描画の中で離した「入 支」は字間で置く。
    #[test]
    fn heading_cells_keep_their_source_starts() {
        let row = line(vec![
            run("収", 209., 217., false),
            run("入支 ", 233., 253., false),
            run("収", 325., 333., false),
            run("計", 653., 661., false),
        ]);
        let xml = xml(paragraph(&row, 4_180., 16_000., true, &[]).unwrap());
        // 「入支」は 4pt の字間、離れた欄は左タブ。
        for x in [233., 325., 653.] {
            let position = (x * 20. - 4_180.) as usize;
            assert!(
                xml.contains(&format!(r#"<w:tab w:val="left" w:pos="{position}""#)),
                "{x}: {xml}"
            );
        }
        assert!(xml.contains(r#"<w:spacing w:val="80""#), "{xml}");
        let prose = line(vec![
            run("備考", 40., 56., false),
            run("一", 58., 66., false),
        ]);
        assert!(paragraph(&prose, 800., 16_000., true, &[]).is_none());
    }

    /// 数表のページでなければ、本文の「3 768」の空白を保つ。
    #[test]
    fn close_numbers_outside_a_table_page_keep_their_space() {
        let row = line(vec![run("3", 20., 23., false), run(" 768", 28., 37., true)]);
        assert!(paragraph(&row, 400., 12_000., false, &[]).is_none());
        assert!(paragraph(&row, 400., 12_000., true, &[]).is_some());
    }

    /// 字と数字が交互に並ぶ本文は、数字の前後に空きがあってもタブにしない。
    #[test]
    fn prose_with_spaced_digits_keeps_its_runs() {
        let row = line(vec![
            run("令和", 40., 56., false),
            run("8", 60., 64., false),
            run("年", 68., 76., false),
            run("10", 80., 88., false),
            run("月", 92., 100., false),
        ]);
        assert!(paragraph(&row, 800., 16_000., true, &[]).is_none());
    }

    #[test]
    fn columns_too_close_for_their_text_are_not_tabbed() {
        let row = line(vec![
            run("計", 40., 48., false),
            run(" 12,345,678", 70., 80., true),
            run(" 1", 95., 99., true),
            run(" 2", 120., 124., true),
        ]);
        assert!(paragraph(&row, 800., 16_000., true, &[]).is_none());
    }

    /// 官報 1053: 科目の行に付ける「3,221,159 3,221,159」は、金額ごとの右端を保つ。
    #[test]
    fn amounts_in_separate_columns_are_split() {
        let amounts = split_amounts(line(vec![
            run("3,221,159", 249., 284., false),
            run(" 3,221,159", 313., 348., true),
        ]));
        let ends = amounts
            .iter()
            .map(|line| (line.text.as_str(), line.right_x))
            .collect::<Vec<_>>();
        assert_eq!(ends, [("3,221,159", 284.), ("3,221,159", 348.)]);
        // 印は金額と続ける。
        let signed = line(vec![
            run("△", 306., 314., false),
            run(" 272", 320., 335., true),
        ]);
        assert_eq!(split_amounts(signed).len(), 1);
    }

    /// 別々の塗りの中の文字だけを、それぞれの左端に置く。
    #[test]
    fn texts_in_separate_fills_keep_their_positions() {
        let row = line(vec![
            run("グレー", 97., 127., false),
            run(" ブルー", 208., 238., true),
        ]);
        let y = f32::midpoint(
            row.runs[0].style.source_rect.unwrap().y0,
            row.runs[0].style.source_rect.unwrap().y1,
        );
        let fill = |x0, x1| ParsedBounds {
            x0,
            x1,
            y0: y - 30.,
            y1: y + 30.,
        };
        let fills = [fill(90., 166.), fill(203., 279.)];
        let document = xml(filled_paragraph(&row, 0., 9000., &fills).unwrap());
        assert!(
            document.contains(r#"<w:tab w:val="left" w:pos="4160" />"#),
            "{document}"
        );
        // 一つの塗りの中の文字と、塗りの外の文字は変えない。
        assert!(filled_paragraph(&row, 0., 9000., &[fill(90., 279.)]).is_none());
        assert!(filled_paragraph(&row, 0., 9000., &fills[..1]).is_none());
    }

    /// 官報 1053: 数表の行の無いページでも、見出しと離れた金額だけの行は金額を右端にそろえる。
    #[test]
    fn a_labelled_amount_goes_to_a_right_tab() {
        let row = line(vec![
            run("材料費", 97., 121., false),
            run(" 8,108,250", 205., 241., true),
        ]);
        let document = xml(paragraph(&row, 0., 9000., false, &[]).unwrap());
        assert!(document.contains(r#"<w:tab w:val="right" w:pos="4820" />"#));
        // 罫線まで続く見出しの矩形（1218 の「構築物」）は、均等割付とみなさない。
        let clipped = line(vec![
            run("構築物", 97., 150., false),
            run(" 8,108,250", 205., 241., true),
        ]);
        let document = xml(paragraph(&clipped, 0., 9000., false, &[150.]).unwrap());
        assert!(document.contains("構築物"));
        let near = line(vec![
            run("昭和", 97., 113., false),
            run("48", 115., 123., false),
        ]);
        assert!(paragraph(&near, 0., 9000., false, &[]).is_none());
    }

    /// 官報 1123: 罫線のある表のセルの金額は、セルの左端から測った原本の右端のタブに置き、半em送りの
    /// 数字は隣のセルと同じ Times で、詰めずに組む。
    #[test]
    fn a_labelled_amount_in_a_cell_keeps_its_source_end_in_times() {
        let mut row = line(vec![
            run("無級地", 280., 304., false),
            run("0.0020", 530., 552., true),
        ]);
        row.runs[1].style.font_name = Some("RyuminPro-Light".into());
        row.runs[1].style.half_em_digit_spacing = Some(-6);
        let document = xml(cell_paragraph(&row, 270., 553., false).unwrap());
        assert!(
            document.contains(r#"<w:tab w:val="right" w:pos="5640" />"#),
            "{document}"
        );
        assert!(
            document.contains(r#"w:ascii="Times New Roman""#),
            "{document}"
        );
        assert!(!document.contains(r#"<w:spacing w:val="-6""#), "{document}");
        // 見出しだけの行は、いままでどおり run のまま組む。
        let label = line(vec![run("無級地", 280., 304., false)]);
        assert!(cell_paragraph(&label, 270., 553., false).is_none());
    }

    /// 官報 0699: 本文の分数の行は、右端がそろわないので数表の行としない。
    #[test]
    fn a_table_page_has_a_column_of_last_numbers() {
        let rows = |ends: [f32; 3]| {
            ends.map(|end| {
                line(vec![
                    run("3.8", 180., 192., false),
                    run(" 10", end - 8., end, true),
                ])
            })
        };
        assert!(is_table_page(rows([221., 222., 221.5]).iter()));
        assert!(!is_table_page(rows([221., 228., 235.]).iter()));
    }
}
