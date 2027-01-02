//! 原本gridへ割り当てた本文を、セルごとの表示行とstyle付き段落へ戻す。
use std::cell::OnceCell;

use super::*;

#[path = "cell_bottom_rule_graze.rs"]
mod bottom_rule_graze;
#[path = "nested_table_captions.rs"]
pub(super) mod captions;
#[path = "nested_table_side_by_side.rs"]
pub(super) mod side_by_side;
#[path = "cell_spanning_amount.rs"]
pub(super) mod spanning_amount;
#[path = "nested_table_stacked.rs"]
pub(super) mod stacked;
#[path = "vertical_label_cells.rs"]
pub(super) mod vertical_label;

#[cfg(test)]
thread_local! {
    /// 罫線表を比較する際に、文書全体の空白font名を選んだ回数。
    static SPACE_FAMILY_SELECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// 表候補のページ選択で読み取った原本文字要素数。
    pub(super) static TABLE_TEXT_SOURCE_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 同じ文書の表候補で、原本文字・空白候補・空白用フォント名を共有する。
pub(super) struct TableTextSource<'a> {
    /// セルの配置と書式を取り出す原本。
    pub(super) parsed: &'a ParsedDocument,
    /// 罫線表と反復列の候補が共有する、ページ別の原本罫線。
    pub(super) rules: table_rule_topology::PageRules<'a>,
    /// 罫線表と反復列の候補が共有する、描画順で索引化した原本文字。
    nonempty_by_page: OnceCell<BTreeMap<usize, Vec<&'a ParsedTextElement>>>,
    /// 描画順を維持したページごとの空白候補。
    spaces: native_spacing::PageSpaces<'a>,
    /// セル復元が必要になった時点で選ぶ、文書全体で衝突しないフォント名。
    space_family: OnceCell<String>,
}

impl<'a> TableTextSource<'a> {
    /// 罫線候補を含む原本の空白を、ページごとに一度だけ索引化する。
    pub(super) fn new(parsed: &'a ParsedDocument) -> Self {
        let spaces = if parsed.graphics.is_empty() {
            native_spacing::PageSpaces::default()
        } else {
            native_spacing::PageSpaces::new(&parsed.text_elements)
        };
        Self {
            parsed,
            rules: table_rule_topology::PageRules::new(parsed),
            nonempty_by_page: OnceCell::new(),
            spaces,
            space_family: OnceCell::new(),
        }
    }

    /// 原本の描画順で、指定ページの空でない文字を返す。
    pub(super) fn nonempty_texts(
        &self,
        page: usize,
    ) -> impl Iterator<Item = &'a ParsedTextElement> + '_ {
        let by_page = self.nonempty_by_page.get_or_init(|| {
            let mut by_page = BTreeMap::<usize, Vec<_>>::new();
            for text in &self.parsed.text_elements {
                #[cfg(test)]
                TABLE_TEXT_SOURCE_VISITS.with(|visits| visits.set(visits.get() + 1));
                if !text.text.trim().is_empty() {
                    by_page.entry(text.page).or_default().push(text);
                }
            }
            by_page
        });
        by_page.get(&page).into_iter().flatten().copied()
    }

    /// 原本のフォント名と照合し、すべての表候補に同じ空白用フォント名を返す。
    fn space_family(&self) -> &str {
        self.space_family.get_or_init(|| {
            #[cfg(test)]
            SPACE_FAMILY_SELECTIONS.with(|count| count.set(count.get() + 1));
            layout_space::family(&self.parsed.embedded_fonts, &self.parsed.text_elements)
        })
    }
}

/// 結合後の一セルについて、原本の原点と表示行を保持する。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cell {
    /// 原本文字の背後の確認済み塗りがセル全体を覆う場合だけ保持するRGB。
    background: Option<[u8; 3]>,
    /// セル左端のPDF座標。
    left: f32,
    /// セル右端。原本の文字が越える場合は一行の水平原点を補正しない。
    right: f32,
    /// セル上端のPDF座標。
    top: f32,
    /// 原本gridが割り当てたセル下端。段落列が収まらないときは旧配置へ戻す。
    bottom: f32,
    /// 原本baselineでまとめた表示行。
    lines: Vec<StructuredTextLine>,
    /// 単一行セルの既存本文と完全に一致する、描画順のstyle付きrun。
    single_line_runs: Vec<StructuredTextRun>,
    /// 複数行の配置が収まらない場合も、旧本文と完全一致するrunの書式は保持する。
    fallback_runs: Vec<StructuredTextRun>,
    /// 原本の数値群で確認した右寄せ。分割済みなら一行でも元の上端と余白を使う。
    logical_row_right_anchor: Option<bool>,
    /// セル左端に対する、表示行ごとに確認済みのタブ位置。
    source_tabs: Option<source_cell_tab_stops::CellTabs>,
    /// 原本の右辺近くに収まる、代替fontを使う混植一行の前進幅。
    fitted_source_width: Option<usize>,
    /// 段の端から内側へ閉じた表に属するセル。
    pub(super) closes_at_tier_edge: bool,
    /// 縦書きのページ（回して組むページ）の表のセル。
    pub(super) on_vertical_page: bool,
}

/// 子表の上下で位置を確認した親セル本文を分ける。
/// 子表と重なる文字は、子表の本文とすべて照合できた場合だけ子表へ委譲する。
pub(super) fn paragraphs_around_nested_table(
    cell: &Cell,
    child: &PositionedTable,
    position_to_source: bool,
) -> Option<(Vec<Paragraph>, Vec<Paragraph>)> {
    let child_bounds = normalized_bounds(child.bounds);
    let mut above = Vec::new();
    let mut inside = String::new();
    let mut below = Vec::new();
    for line in &cell.lines {
        let line_bottom = line.top_y - structured_line_max_font_size(line);
        if line_bottom >= child_bounds.y1 - 1.0 {
            above.push(line);
        } else if line.top_y <= child_bounds.y0 + 1.0 {
            below.push(line);
        } else if line.left_x >= child_bounds.x0 - 1.0
            && line.right_x <= child_bounds.x1 + 1.0
            && line.top_y <= child_bounds.y1 + 1.0
            && line_bottom >= child_bounds.y0 - 1.0
        {
            inside.push_str(&line.text);
        } else {
            return None;
        }
    }
    if !nested_text_matches(child, &inside) {
        return None;
    }
    let positioned = positioned_table_layout_bounds(child);
    if position_to_source
        && positioned.y1 <= cell.top + 1.0
        && positioned.y0 >= cell.bottom - 1.0
        && let (Some(above), Some(below)) = (
            positioned_caption_paragraphs(&above, cell.left, cell.top, Some(positioned.y1)),
            positioned_caption_paragraphs(&below, cell.left, positioned.y0, None),
        )
    {
        return Some((above, below));
    }
    let paragraphs = |lines: Vec<&StructuredTextLine>| {
        lines
            .into_iter()
            .map(|line| {
                paragraph_from_structured_line(line, cell.left, None, None)
                    .line_spacing(LineSpacing::new().before(0).after(0))
            })
            .collect()
    };
    Some((paragraphs(above), paragraphs(below)))
}

/// 子表へ委譲する文字が子表の全文と過不足なく一致するかを確認する。
fn nested_text_matches(child: &PositionedTable, actual: &str) -> bool {
    let expected: String = child
        .table
        .rows
        .iter()
        .flatten()
        .map(String::as_str)
        .collect();
    characters(actual) == characters(&expected)
}

/// 字面位置を確定できるrunだけを子表との照合に使う。
fn source_run_bounds(run: &StructuredTextRun) -> Option<ParsedBounds> {
    let raw = run.style.source_bounds?;
    [raw.x0, raw.x1, raw.y0, raw.y1]
        .iter()
        .all(|v| v.is_finite())
        .then(|| normalized_bounds(raw))
}

/// 同じ高さに並ぶ文字でも、原本の文字矩形と子表の全本文を照合して所有を分ける。
pub(super) fn text_outside_nested_tables(
    cell: &Cell,
    children: &[&PositionedTable],
    landscape: bool,
) -> Option<String> {
    let runs = cell.single_line_runs.iter().chain(&cell.fallback_runs);
    if runs.clone().next().is_none() {
        return None;
    }
    let bounds = children
        .iter()
        .map(|table| normalized_bounds(positioned_table_layout_bounds(table)))
        .collect::<Vec<_>>();
    let mut inside = vec![String::new(); children.len()];
    let mut outside = String::new();
    for run in runs {
        // 縦書きの字は正立baselineを持たないため、原本の字の矩形で所有を確かめる。縦書きの
        // 字の矩形は罫線を数pt越えることがある（官報 0536）ので、中心を含む子表に割り当てる。
        // 割り当ての誤りは、後で子表の全本文との照合で退ける。
        // 横長の用紙に限る。縦書きsectionでは子表の字が切れ、親の本文だけに表示される場合がある。
        let (text, by_center) = match source_run_bounds(run) {
            Some(text) => (text, false),
            None if landscape => (run.style.source_rect.map(normalized_bounds)?, true),
            None => return None,
        };
        let center = ((text.x0 + text.x1) / 2., (text.y0 + text.y1) / 2.);
        let mut owner = None;
        for (index, child) in bounds.iter().enumerate() {
            let contains = if by_center {
                center.0 >= child.x0 - 1.
                    && center.0 <= child.x1 + 1.
                    && center.1 >= child.y0 - 1.
                    && center.1 <= child.y1 + 1.
            } else {
                text.x0 >= child.x0 - 1.
                    && text.x1 <= child.x1 + 1.
                    && text.y0 >= child.y0 - 1.
                    && text.y1 <= child.y1 + 1.
            };
            if contains {
                if owner.replace(index).is_some() {
                    return None;
                }
            } else if !by_center
                && text.x0 < child.x1
                && text.x1 > child.x0
                && text.y0 < child.y1
                && text.y1 > child.y0
            {
                return None;
            }
        }
        owner
            .map_or(&mut outside, |index| &mut inside[index])
            .push_str(&run.text);
    }
    children
        .iter()
        .zip(&inside)
        .all(|(child, actual)| nested_text_matches(child, actual))
        .then_some(outside)
}

/// 親表・子表の原点からの余白を段落で保持し、表示行の文字を増やさない。原本の 1 行を
/// 1 段落にするので、セルの行と同じく行末に余裕を付けて折り返さない（官報 0534）。
fn positioned_caption_paragraphs(
    lines: &[&StructuredTextLine],
    left: f32,
    start: f32,
    next: Option<f32>,
) -> Option<Vec<Paragraph>> {
    let gap =
        |upper: f32, lower: f32| u32::try_from(pdf_points_to_twips((upper - lower).max(0.0))?).ok();
    if lines.is_empty() {
        let mut paragraphs = Vec::new();
        if let Some(end) = next {
            let height = gap(start, end)?;
            if height > 0 {
                let spacing = native_line_pitch::spacing_twips(i32::try_from(height).ok()?, 0, 0)?;
                paragraphs.push(Paragraph::new().size(1).line_spacing(spacing));
            }
        }
        return Some(paragraphs);
    }
    let mut origin = start;
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            // 読みの行は Word・LibreOffice が行を広げるので、その分を原本の行間から引く。
            let before = ruby::reuse_source_space_before(gap(origin, line.top_y)?, &line.runs);
            let height = structured_line_max_font_size(line);
            origin = line.top_y - height;
            let after = if index + 1 == lines.len() {
                next.map_or(Some(0), |end| gap(origin, end))?
            } else {
                0
            };
            let spacing = native_line_pitch::spacing(height, before, after)?;
            Some(with_line_end_slack(
                paragraph_from_structured_line(line, left, None, None).line_spacing(spacing),
                line,
            ))
        })
        .collect()
}

/// 子表のインデントを親セル左端から計算する。
pub(super) fn left(cell: &Cell) -> f32 {
    cell.left
}

/// 字を字の大きさの送り（欧文は半分）で組むと、セルの長さと行の終わりの余裕（1 字）を超え、約物の
/// 詰めを数えてもセルの終わりの罫線に字がかかる行があるか（官報 0498）。
///
/// 原本が約物を詰めた行（「「呉市Ａ」、「東広島市」、」）は字間で詰めて組む。LibreOffice は負の字間を
/// 字の大きさの [`MAX_USED_CONDENSE_EM`] までしか使わないので、詰めはその量までしか数えない。
pub(super) fn has_overlong_line(cell: &Cell) -> bool {
    cell.lines.iter().any(|line| {
        let size = structured_line_max_font_size(line);
        let advances = line
            .text
            .chars()
            .map(|ch| if (ch as u32) < 0x2E80 { 0.5 } else { 1.0 });
        let end = line.left_x + size * advances.sum::<f32>();
        if end - size <= cell.right {
            return false;
        }
        let count = line.text.chars().count();
        let condensed = condensed_to_source(line, cell.right)
            .and_then(|runs| runs.first()?.style.source_spacing)
            .map_or_else(
                || {
                    let halves = vertical_punctuation::halves(&line.text);
                    pdf_font_size_to_half_points(size).map_or(0, |half_points| {
                        vertical_punctuation::half_width_spacing(halves, half_points, count)
                    }) as f32
                },
                |spacing| -spacing as f32,
            );
        // 行の終わりの約物は後ろの半分に字面が無い。
        let blank = if line.text.ends_with(vertical_punctuation::is_closing) {
            0.5 * size
        } else {
            0.0
        };
        let used = (condensed / 20.0).min(MAX_USED_CONDENSE_EM * size);
        end - blank - used * count as f32 > cell.right + CONDENSE_MIN_OVERFLOW_EM * size
    })
}

/// LibreOffice が使う負の字間の上限（字の大きさに対する割合）。
const MAX_USED_CONDENSE_EM: f32 = 1.0 / 6.0;

/// 縦書きのページのセルが、子表を原本の左右の位置のまま収めるか。
pub(super) fn holds_on_vertical_page(cell: &Cell, child: &PositionedTable) -> bool {
    let bounds = normalized_bounds(positioned_table_layout_bounds(child));
    cell.on_vertical_page && bounds.x0 >= cell.left && bounds.x1 <= cell.right + 1.0
}

/// 従来の整数gridを用いるprivate結合回帰の入口を保持する。
#[cfg(test)]
pub(super) fn cells(
    parsed: &ParsedDocument,
    xs: &[i32],
    ys: &[i32],
    texts: &[Vec<Vec<ParsedTextElement>>],
    model: &DocxTableModel,
) -> Vec<Vec<Option<Cell>>> {
    let source = TableTextSource::new(parsed);
    let graphics = projected_graphics_for_cells(&source, texts);
    let rules = body_table_rules::TableRules::new(&graphics, &[]);
    cells_with_geometry(&source, &rules, xs, ys, texts, model, None)
}

/// セル所有は既存整数gridで固定し、確認済み原本境界だけを行内配置へ渡す。
pub(super) fn cells_with_geometry(
    source: &TableTextSource<'_>,
    rules: &body_table_rules::TableRules<'_>,
    xs: &[i32],
    ys: &[i32],
    texts: &[Vec<Vec<ParsedTextElement>>],
    model: &DocxTableModel,
    geometry: Option<&fractional_table_rules::Grid>,
) -> Vec<Vec<Option<Cell>>> {
    cells_impl(
        source,
        rules,
        xs,
        ys,
        texts,
        model,
        GridKind::Ruled(geometry),
    )
}

/// 全非空セルの本文とfontを確認し、未確認の代替字幅を原本の狭い寸法へ押し込まない。
pub(super) fn fractional_geometry_is_safe(
    cells: &[Vec<Option<Cell>>],
    model: &DocxTableModel,
) -> bool {
    cells.len() == model.rows.len()
        && cells.iter().zip(&model.rows).all(|(cells, row)| {
            cells.len() == row.len()
                && cells.iter().zip(row).all(|(cell, source)| {
                    if source.text.trim().is_empty()
                        || source.vertical_merge == Some(DocxVerticalMerge::Continue)
                    {
                        return true;
                    }
                    let Some(cell) = cell else { return false };
                    !cell.lines.is_empty()
                        && line_spacings(cell)
                            .is_some_and(|mut spacings| spacings.all(|s| s.is_some()))
                        && cell.lines.iter().all(|line| {
                            line.runs.iter().all(|run| {
                                run.text.trim().is_empty()
                                    || (run.style.font_embedded
                                        && run.style.embedded_face.is_some())
                                    || compatible_ascii_metrics(run, line, cell)
                            })
                        })
                })
        })
}

/// Standard14 Helveticaの単純ASCII・無変換の文字高だけを既知の代替経路として許す。
fn compatible_ascii_metrics(
    run: &StructuredTextRun,
    line: &StructuredTextLine,
    cell: &Cell,
) -> bool {
    run.style.font_name.as_deref() == Some("Helvetica")
        && untransformed_ascii(run)
        && line.left_x >= cell.left
        && line.right_x <= cell.right
}

/// 既知の代替fontで照合できる、変形なしの単純ASCII字面。
fn untransformed_ascii(run: &StructuredTextRun) -> bool {
    let style = &run.style;
    !style.font_embedded
        && style.fill_stroke_width.is_none()
        && style.font_weight.is_none_or(|weight| weight <= 500)
        && style.font_size.is_finite()
        && style.font_size > 0.
        && (style.font_size * 2.).fract() == 0.
        && run.text.bytes().all(|c| (b' '..=b'~').contains(&c))
}

/// 全罫線が独立した閉じた枠と確認済みのセルでは、枠を下線とせず小さい添字行を復元する。
pub(super) fn boxed_cells(
    source: &TableTextSource<'_>,
    xs: &[i32],
    ys: &[i32],
    texts: &[Vec<Vec<ParsedTextElement>>],
    model: &DocxTableModel,
) -> Vec<Vec<Option<Cell>>> {
    let graphics = projected_graphics_for_cells(source, texts);
    let rules = body_table_rules::TableRules::new(&graphics, &[]);
    cells_impl(source, &rules, xs, ys, texts, model, GridKind::ClosedBoxes)
}

/// 罫線候補を直接受け取らない閉枠経路でも、元ページの線幅を維持する。
fn projected_graphics_for_cells(
    source: &TableTextSource<'_>,
    texts: &[Vec<Vec<ParsedTextElement>>],
) -> Vec<ParsedGraphicElement> {
    texts
        .iter()
        .flatten()
        .flatten()
        .next()
        .map(|text| source.rules.projected(text.page))
        .unwrap_or_default()
}

/// 原本の枠の種類と、罫線gridでのみ確認できる端数座標。
enum GridKind<'a> {
    /// 共通の罫線を持つgrid。計測できた場合は端数座標を用いる。
    Ruled(Option<&'a fractional_table_rules::Grid>),
    /// 独立した閉じた枠の反復。
    ClosedBoxes,
}

/// 元のgridに従うセル復元を共有し、添字の復元は呼出側の確認済み範囲に限定する。
fn cells_impl(
    source: &TableTextSource<'_>,
    rules: &body_table_rules::TableRules<'_>,
    xs: &[i32],
    ys: &[i32],
    texts: &[Vec<Vec<ParsedTextElement>>],
    model: &DocxTableModel,
    grid: GridKind<'_>,
) -> Vec<Vec<Option<Cell>>> {
    let (closed_boxes, geometry) = match grid {
        GridKind::Ruled(geometry) => (false, geometry),
        GridKind::ClosedBoxes => (true, None),
    };
    let parsed = source.parsed;
    let family = source.space_family();
    let page = texts
        .iter()
        .flatten()
        .flatten()
        .next()
        .map(|text| text.page);
    // 添字復元を許す呼出元は全graphicが閉じた枠と確認済みであり、枠の下辺は文字下線ではない。
    let styling_graphics = if closed_boxes {
        &[][..]
    } else {
        &rules.page_underlines
    };
    // 一行・複数行・旧配置のいずれも、確認済みgridと同じ端点・高さの線を文字下線にしない。
    let text_graphics = styling_graphics
        .iter()
        .filter(|graphic| !is_grid_border(graphic, xs, ys))
        .cloned()
        .collect::<Vec<_>>();
    let edge_width = rules
        .all
        .iter()
        .filter(|g| {
            Some(g.page) == page
                && is_grid_border(g, xs, ys)
                && g.stroke_width.is_finite()
                && g.stroke_width > 0.
        })
        .map(|g| g.stroke_width)
        .fold(0., f32::max);
    let vertical_page = parsed
        .pages
        .iter()
        .any(|source| Some(source.page_number) == page && vertical_pages::is_vertical(source));
    model
        .rows
        .iter()
        .enumerate()
        .map(|(row_index, row)| {
            let mut col = 0;
            row.iter()
                .map(|cell| {
                    let start = col;
                    col += cell.grid_span.max(1);
                    if cell.vertical_merge == Some(DocxVerticalMerge::Continue) {
                        return None;
                    }
                    let row_span = if cell.vertical_merge == Some(DocxVerticalMerge::Restart) {
                        vertical_merge_row_span(model, row_index, start, model.rows.len())
                    } else {
                        1
                    };
                    // 段落の所有は結合矩形全体。継続先が異なる横幅を持つ不正なモデルでは推測しない。
                    for next in row_index + 1..row_index.checked_add(row_span)? {
                        let continued = docx_model_cell_at_column(model, next, start)?;
                        if continued.grid_span.max(1) != cell.grid_span.max(1) {
                            return None;
                        }
                    }
                    let band = ys.len().checked_sub(row_index + 2)?;
                    let bottom_band = ys
                        .len()
                        .checked_sub(row_index.checked_add(row_span)?.checked_add(1)?)?;
                    let top = geometry.map_or(*ys.get(band + 1)? as f32, |g| g.ys[band + 1]);
                    let bottom =
                        geometry.map_or(*ys.get(bottom_band)? as f32, |g| g.ys[bottom_band]);
                    let left = geometry.map_or(*xs.get(start)? as f32, |g| g.xs[start]);
                    let right = geometry.map_or(*xs.get(col)? as f32, |g| g.xs[col]);
                    let selected = texts
                        .get(row_index..row_index.checked_add(row_span)?)?
                        .iter()
                        .map(|row| row.get(start..col))
                        .collect::<Option<Vec<_>>>()?;
                    let elements = selected
                        .iter()
                        .flat_map(|row| row.iter().flatten())
                        .collect::<Vec<_>>();
                    if cell.text.trim().is_empty() {
                        let background = source_cell_background::empty_color(
                            parsed,
                            page?,
                            ParsedBounds {
                                x0: left,
                                y0: bottom,
                                x1: right,
                                y1: top,
                            },
                            edge_width,
                        )?;
                        return Some(Cell {
                            background: Some(background),
                            left,
                            right,
                            top,
                            bottom,
                            lines: Vec::new(),
                            single_line_runs: Vec::new(),
                            fallback_runs: Vec::new(),
                            logical_row_right_anchor: None,
                            source_tabs: None,
                            fitted_source_width: None,
                            closes_at_tier_edge: false,
                            on_vertical_page: false,
                        });
                    }
                    if elements.is_empty() {
                        return None;
                    }
                    let original = elements.iter().map(|t| t.text.as_str()).collect::<String>();
                    if characters(&original) != characters(&cell.text) {
                        return None;
                    }
                    let background = source_cell_background::color(
                        &elements,
                        ParsedBounds {
                            x0: left,
                            y0: bottom,
                            x1: right,
                            y1: top,
                        },
                        edge_width,
                    );
                    let rows = source_rows(elements, closed_boxes);
                    let row_count = rows.len();
                    let numeric_edges = if !closed_boxes && row_span == 1 && cell.grid_span == 1 {
                        source_cell_tab_stops::numeric_edges(&rows)
                    } else {
                        None
                    };
                    let mut numeric_tabs = numeric_edges
                        .as_ref()
                        .map(|_| Vec::with_capacity(row_count));
                    // 同じ字形・fontでも別断片の位置を混同せず、確認済み行内の基線差だけを渡す。
                    let offsets = rows
                        .iter()
                        .flat_map(|row| row.iter().copied().zip(inline_baseline::offsets(row)))
                        .filter_map(|(element, offset)| {
                            offset.map(|value| (std::ptr::from_ref(element), value))
                        })
                        .collect::<BTreeMap<_, _>>();
                    let single_physical_line =
                        rows.len() == 1 && row_span == 1 && cell.grid_span == 1;
                    let mut source_tabs = None;
                    let lines = rows
                        .into_iter()
                        .filter_map(|row| {
                            let candidates = source.spaces.for_page(row.first()?.page);
                            let mut row = native_spacing::with_interior_spaces(
                                candidates.iter().copied(),
                                row,
                            );
                            row.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
                            let mut line =
                                source_line(row.clone(), &text_graphics, *xs.last()? as f32)?;
                            line.alignment = ParagraphAlignment::Left;
                            // 縦書きのページを回した文字片は、空きが均等かどうかを確かめられない。
                            if vertical_page {
                                for run in &mut line.runs {
                                    run.style.spread_spacing = None;
                                }
                            }
                            mark_embedded_fonts_in_line(&mut line, &parsed.embedded_fonts, family);
                            if single_physical_line && !closed_boxes {
                                source_tabs = source_cell_tab_stops::positions(
                                    &row,
                                    &line,
                                    left,
                                    right,
                                    &parsed.embedded_fonts,
                                )
                                .map(|tabs| {
                                    source_cell_tab_stops::CellTabs {
                                        rows: vec![tabs],
                                        alignment: docx_rs::TabValueType::Left,
                                    }
                                });
                            }
                            if let Some(edges) = numeric_edges.as_ref()
                                && let Some(tabs) = numeric_tabs.as_mut()
                            {
                                if let Some(positions) = source_cell_tab_stops::numeric_positions(
                                    &row,
                                    &line,
                                    left,
                                    right,
                                    &parsed.embedded_fonts,
                                    edges,
                                ) {
                                    tabs.push(positions);
                                } else {
                                    numeric_tabs = None;
                                }
                            }
                            Some(line)
                        })
                        .collect::<Vec<_>>();
                    if let Some(rows) = numeric_tabs.filter(|tabs| tabs.len() == row_count) {
                        source_tabs = Some(source_cell_tab_stops::CellTabs {
                            rows,
                            alignment: docx_rs::TabValueType::Right,
                        });
                    }
                    (!lines.is_empty()
                        && characters(
                            &lines
                                .iter()
                                .map(|line| line.text.as_str())
                                .collect::<String>(),
                        ) == characters(&original)
                        && lines.iter().all(|line| {
                            [line.top_y, line.left_x, line.right_x]
                                .iter()
                                .all(|v| v.is_finite())
                        }))
                    .then(|| Cell {
                        closes_at_tier_edge: false,
                        on_vertical_page: false,
                        background,
                        logical_row_right_anchor: None,
                        fitted_source_width: if single_physical_line && source_tabs.is_none() {
                            fitted_mixed_run_width(&lines[0], left, right)
                        } else {
                            None
                        },
                        source_tabs,
                        left,
                        right,
                        top,
                        bottom,
                        single_line_runs: if closed_boxes && lines.len() == 1 {
                            lines[0].runs.clone()
                        } else if lines.len() == 1 {
                            legacy_runs(
                                parsed,
                                selected.iter().flat_map(|row| row.iter().flatten()),
                                &cell.text,
                                &text_graphics,
                                &offsets,
                            )
                        } else {
                            Vec::new()
                        },
                        fallback_runs: if lines.len() > 1 {
                            legacy_runs(
                                parsed,
                                selected.iter().flat_map(|row| row.iter().flatten()),
                                &cell.text,
                                &text_graphics,
                                &offsets,
                            )
                        } else {
                            Vec::new()
                        },
                        lines,
                    })
                })
                .collect()
        })
        .collect()
}

/// 元の行分割を保ち、確認済み局所基線だけから添字を同じセル内の行へ戻す。
pub(super) fn source_rows(
    mut elements: Vec<&ParsedTextElement>,
    scripts: bool,
) -> Vec<Vec<&ParsedTextElement>> {
    elements.sort_by(|a, b| {
        native_baseline::line_y(b)
            .total_cmp(&native_baseline::line_y(a))
            .then(a.bounds.x0.total_cmp(&b.bounds.x0))
    });
    let mut rows: Vec<Vec<&ParsedTextElement>> = Vec::new();
    for element in elements {
        if let Some(row) = rows.last_mut().filter(|row| {
            (native_baseline::line_y(row[0]) - native_baseline::line_y(element)).abs()
                <= TEXT_ROW_Y_TOLERANCE_PT
        }) {
            row.push(element);
        } else {
            rows.push(vec![element]);
        }
    }
    if scripts {
        inline_script_rows::recover(&mut rows, None);
    }
    rows.retain(|row| !row.is_empty());
    for row in &mut rows {
        row.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
    }
    rows
}

/// 既存のセル文字列と、空白を除いて一致する場合だけ、原本runのstyleを対応させる。
pub(super) fn legacy_runs<'a>(
    parsed: &ParsedDocument,
    selected: impl IntoIterator<Item = &'a ParsedTextElement>,
    expected: &str,
    graphics: &[ParsedGraphicElement],
    offsets: &BTreeMap<*const ParsedTextElement, i32>,
) -> Vec<StructuredTextRun> {
    let mut text = String::new();
    let mut runs = Vec::new();
    let mut previous: Option<&ParsedTextElement> = None;
    let mut vertical_page = None;
    for element in selected {
        // 一つのセルの文字片は同じページにあるので、ページを探すのは一度だけ。
        let vertical = *vertical_page.get_or_insert_with(|| {
            parsed
                .pages
                .iter()
                .any(|page| page.page_number == element.page && vertical_pages::is_vertical(page))
        });
        let start = text.len();
        let fragment = element.text.trim();
        if expected
            .get(start..)
            .is_some_and(|remaining| remaining.starts_with(fragment))
            && previous.is_some_and(|previous| {
                table_monospace_spacing::between(previous, element)
                    == Some(table_monospace_spacing::Spacing::Adjacent)
            })
        {
            text.push_str(fragment);
        } else {
            append_cell_fragment(&mut text, fragment);
        }
        // 一字ずつ別に描いた見出し（官報 0081 の「金　額(千円)」）は、本文に空白が無くても空きを保つ。
        if let Some(spacing) = previous
            .filter(|_| !vertical && text.len() == start + fragment.len())
            .and_then(|previous| crate::spread_labels::between(previous, element))
        {
            crate::spread_labels::space_last_character(&mut runs, spacing);
        }
        previous = Some(element);
        if text.len() == start {
            continue;
        }
        let Some(mut run) = structured_text_runs_from_row(&[element], graphics).pop() else {
            return Vec::new();
        };
        run.text = text[start..].to_string();
        run.style.baseline_offset = offsets.get(&std::ptr::from_ref(element)).copied();
        run.style.font_embedded = run.style.font_name.as_deref().is_some_and(|name| {
            parsed
                .embedded_fonts
                .iter()
                .any(|font| font.font_name == name)
        });
        // 旧本文へ補った区切り空白は、原本の字面にだけある下線を延長しない。
        let gap = run.text.len() - element.text.trim().len();
        if run.style.underline.is_some() && gap > 0 {
            let mut separator = run.clone();
            separator.text = run.text[..gap].to_string();
            separator.style.underline = None;
            separator.style.baseline_offset = None;
            runs.push(separator);
            run.text = element.text.trim().to_string();
        }
        if vertical {
            run.style.spread_spacing = None;
        }
        run.style.source_stretch = table_monospace_spacing::source_stretch(&run, &element.text)
            .or(run.style.source_stretch);
        record_source_accounting_width(&mut run, element);
        runs.push(run);
    }
    // 罫線で分けた文字片は、字の間の空きに空白を補うかどうかがセルの本文と違うことがある
    // （官報 0206 の「な　し」「24時間」）。字の並びが同じなら原本の run を使う。
    if without_inner_spaces(&text) == without_inner_spaces(expected) {
        runs
    } else {
        Vec::new()
    }
}

/// 和文の字の隣の空白を除いた文字列。欧文どうしの間の空白は語の区切りなので残す。
fn without_inner_spaces(text: &str) -> String {
    let chars = text.chars().collect::<Vec<_>>();
    let is_word = |ch: Option<&char>| ch.is_some_and(char::is_ascii);
    chars
        .iter()
        .enumerate()
        .filter(|(index, ch)| {
            !ch.is_whitespace()
                || (is_word(index.checked_sub(1).and_then(|left| chars.get(left)))
                    && is_word(chars.get(index + 1)))
        })
        .map(|(_, ch)| *ch)
        .collect()
}

/// 固定幅セルで右の空きが1/4em以下なら、確認済み混植runの原本前進幅を保持する。
fn fitted_mixed_run_width(line: &StructuredTextLine, left: f32, right: f32) -> Option<usize> {
    let [run] = line.runs.as_slice() else {
        return None;
    };
    let bounds = run.style.source_bounds?;
    if run.style.font_embedded
        || run.style.font_name.is_none()
        || bounds.x0 != line.left_x
        || bounds.x1 != line.right_x
        || bounds.x0 < left
        || !(0.0..=run.style.font_size * 0.25).contains(&(right - bounds.x1))
        || run.text.trim() != run.text
        || !contains_cjk(&run.text)
        || !run.text.bytes().any(|byte| byte.is_ascii_alphanumeric())
    {
        return None;
    }
    pdf_points_to_twips(bounds.x1 - bounds.x0).filter(|width| *width > 0)
}

/// 前進幅を確認した一行だけを整形し、その他のrunには既存の書式を使う。原本の次の行から始まる
/// run の前では改行する（[`crate::joined_source_lines`]）。
fn cell_line_paragraph(runs: &[StructuredTextRun], fitted_width: Option<usize>) -> Paragraph {
    if let (Some(width), [source]) = (fitted_width, runs) {
        return Paragraph::new().add_run(fitted_cell_run(source, width));
    }
    let mut paragraph = Paragraph::new();
    let runs = &with_label_font_dots(runs);
    for (index, run) in runs.iter().enumerate() {
        if index > 0 && crate::joined_source_lines::starts_source_line(&runs[index - 1], run) {
            paragraph = paragraph.add_run(Run::new().add_break(BreakType::TextWrapping));
        }
        paragraph = match crate::spread_labels::split(run) {
            Some(pieces) => pieces.iter().fold(paragraph, |paragraph, piece| {
                paragraph.add_run(cell_run(piece))
            }),
            None => paragraph.add_run(cell_run(run)),
        };
    }
    paragraph
}

/// 帯の見出しの字の大きさの下限（pt）。官報の帯の見出しは 14pt、表の字は 8pt 以下。
const MIN_BAND_HEADING_PT: f32 = 12.0;

/// 前後の字と違うフォントの中黒だけの run を、前後の字のフォントで組む。
///
/// 官報の帯の見出し「府令・省令」は、ゴシックの字の間の中黒だけが明朝。行の高さを固定した段落で
/// 字面の広いフォントが混ざると行の基線が引かれ、ほかの字が行の中央から 3pt ずれて帯の線にかかる。
/// 埋め込んだフォントには中黒の字形が無いことがあるので変えない。
fn with_label_font_dots(runs: &[StructuredTextRun]) -> Vec<StructuredTextRun> {
    let mut label = runs.to_vec();
    for index in 1..runs.len().saturating_sub(1) {
        let [before, dot, after] = &runs[index - 1..=index + 1] else {
            continue;
        };
        if dot.text.trim() == "・"
            && dot.style.font_size >= MIN_BAND_HEADING_PT
            && before.style.font_name == after.style.font_name
            && [before, after]
                .iter()
                .all(|run| run.style.font_size == dot.style.font_size && !run.style.font_embedded)
            && !dot.style.font_embedded
        {
            label[index].style.font_name = before.style.font_name.clone();
            label[index].style.font_weight = before.style.font_weight;
        }
    }
    label
}

/// 原本で幅を確認したrunを、編集可能な文字とWordの幅指定で表す。
pub(super) fn fitted_cell_run(source: &StructuredTextRun, width: usize) -> Run {
    let mut run = docx_run_from_structured_run(source);
    run.run_property = run.run_property.fit_text(width, None);
    run
}

/// 単一行の文字列と配置を保ち、各runのstyleと原本emの行boxを使う。
pub(super) fn single_line_paragraph(cell: &Cell) -> Option<Paragraph> {
    if cell.single_line_runs.is_empty() {
        return None;
    }
    let height = structured_line_max_font_size(cell.lines.first()?);
    if pdf_points_to_twips(height)? > pdf_points_to_twips(cell.top - cell.bottom)? {
        return None;
    }
    let spacing = native_line_pitch::spacing(height, 0, 0)?;
    if distributed_label(cell).is_some() {
        // 字の間の空白は均等割りの空きなので落とし、均等割りで組む。
        return Some(
            cell_line_paragraph(&without_spaces(&cell.single_line_runs), None)
                .line_spacing(spacing),
        );
    }
    if let Some(paragraph) = single_line(cell)
        .and_then(|line| fallback_accounting_paragraph(line, &cell.single_line_runs, cell.right))
    {
        return Some(paragraph.line_spacing(spacing));
    }
    Some(
        cell_line_paragraph(&cell.single_line_runs, cell.fitted_source_width).line_spacing(spacing),
    )
}

/// 代替fontの送り幅で枠を越える三角記号付きの金額だけを、原本の幅へ詰める。
fn fallback_accounting_paragraph(
    line: &StructuredTextLine,
    runs: &[StructuredTextRun],
    right: f32,
) -> Option<Paragraph> {
    let (sign, amount) = runs.split_first()?;
    if sign
        .style
        .font_name
        .as_deref()
        .map(docx_font_name_from_pdf_font_name)?
        != "Hiragino Mincho ProN"
    {
        return None;
    }
    let size = sign.style.font_size;
    if runs.iter().any(|run| {
        let style = &run.style;
        style.font_embedded
            || style.font_size != size
            || style.source_spacing.is_some()
            || style.source_stretch.is_some()
            || style.placement.is_some()
    }) {
        return None;
    }
    if let Some(paragraph) = measured_mincho_amount_paragraph(line, runs, right, size) {
        return Some(paragraph);
    }
    if amount.is_empty() || !matches!(sign.text.as_str(), "△" | "▲") {
        return None;
    }
    let mut nominal = 1.0;
    let mut digits = 0;
    for run in amount {
        nominal += times_compatible_accounting_advance(run)?;
        digits += run.text.bytes().filter(u8::is_ascii_digit).count();
    }
    let nominal = nominal * (pdf_font_size_to_half_points(size)? as f32 / 2.);
    let available = right - line.left_x;
    let measured = line.right_x - line.left_x;
    if digits < MIN_AMOUNT_CHARS || nominal <= available || measured > available {
        return None;
    }
    let percent = (measured / nominal * 100.).floor();
    (1. ..100.).contains(&percent).then(|| {
        runs.iter().fold(Paragraph::new(), |paragraph, run| {
            paragraph.add_run(cell_run(run).stretch(percent as i32))
        })
    })
}

/// 位置を確かめられなかった一行だけの金額（原本で列の罫線を越えるほど詰めた「△138,768,176」
/// など）を、原本の右端にそろえて組む。数字は半em・区切りは四分emの Times で組み、それでも
/// セルに入らない分だけ字を細くする。既定の余白と左寄せのままでは、金額がセルの中で折り返す。
pub(super) fn unplaced_amount_paragraph(cell: &Cell) -> Option<Paragraph> {
    let [line] = cell.lines.as_slice() else {
        return None;
    };
    let text = line_text(line);
    let body = text.trim().trim_start_matches(['△', '▲']);
    let signed = body.len() != text.trim().len();
    let amount = |text: &str| {
        text.bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b',' | b'.'))
    };
    if body.bytes().filter(u8::is_ascii_digit).count() < MIN_AMOUNT_CHARS || !amount(body) {
        return None;
    }
    let size = line.runs.first()?.style.font_size;
    if !size.is_finite()
        || size <= 0.0
        || line.runs.iter().any(|run| {
            run.style.font_size != size || run.style.font_embedded || run.style.placement.is_some()
        })
    {
        return None;
    }
    let ems = if signed { 1.0 } else { 0.0 }
        + body
            .bytes()
            .map(|byte| if byte.is_ascii_digit() { 0.5 } else { 0.25 })
            .sum::<f32>();
    let nominal = ems * size;
    // 原本の右端（セルを越えるならセルの右端）までに収める。Word の行送りの丸めで最後の字が
    // 次の行へ出ないよう、四分emの余裕を残す。
    let right = line.right_x.min(cell.right);
    let available = right - cell.left - 0.25 * size;
    let percent = (nominal > available).then(|| (available / nominal * 100.).floor() as i32);
    if percent.is_some_and(|percent| percent < 50) {
        return None;
    }
    let right_indent = pdf_points_to_twips(cell.right - right)?;
    // 右にそろえる行の末尾の空白は、その幅だけ金額を原本の右端から左へずらす。
    let mut runs = line.runs.clone();
    if let Some(last) = runs.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    let paragraph = accounting_number_runs(&runs, percent);
    let spacing = native_line_pitch::spacing(size, 0, 0)?;
    Some(
        paragraph
            .align(AlignmentType::Right)
            .indent(None, None, Some(right_indent as i32), None)
            .line_spacing(spacing),
    )
}

/// 原本の右罫線に近い明朝の負額は、代替fontの異なる環境でも同じ行へ収める。
fn measured_mincho_amount_paragraph(
    line: &StructuredTextLine,
    runs: &[StructuredTextRun],
    right: f32,
    size: f32,
) -> Option<Paragraph> {
    let amount = line.text.strip_prefix(|ch| matches!(ch, '△' | '▲'))?;
    let digits = amount.bytes().filter(u8::is_ascii_digit).count();
    if digits < MIN_AMOUNT_CHARS
        || !amount
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b',')
        || !(0.0..=size).contains(&(right - line.right_x))
        || !runs.iter().all(|run| {
            run.style.font_name.as_deref().is_some_and(|name| {
                docx_font_name_from_pdf_font_name(name) == "Hiragino Mincho ProN"
            })
        })
        || runs.iter().map(|run| run.text.as_str()).collect::<String>() != line.text
    {
        return None;
    }
    let em = pdf_font_size_to_half_points(size)? as f32 / 2.;
    let nominal = (1. + digits as f32 * 0.5 + (amount.len() - digits) as f32 * 0.25) * em;
    let available = (right - line.left_x - 0.25 * em).min(line.right_x - line.left_x);
    let percent = (available / nominal * 100.).floor();
    if percent < 50. || !percent.is_finite() {
        return None;
    }
    Some(accounting_number_runs(
        runs,
        (percent < 100.).then_some(percent as i32),
    ))
}

/// 符号と数字を分け、半em数字と四分emの区切りだけをTimesで出す。
fn accounting_number_runs(source_runs: &[StructuredTextRun], percent: Option<i32>) -> Paragraph {
    let runs = source_runs.iter().flat_map(|run| {
        let trimmed = run.text.trim_start_matches(['△', '▲']);
        let split = run.text.len() - trimmed.len();
        [(run, &run.text[..split]), (run, &run.text[split..])]
    });
    let amount = |text: &str| {
        text.bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b',' | b'.'))
    };
    runs.filter(|(_, text)| !text.is_empty())
        .fold(Paragraph::new(), |paragraph, (run, text)| {
            let mut source = run.clone();
            source.text = text.to_string();
            let mut out = cell_run_with_font_fallback(&source);
            if amount(text.trim()) {
                out = out.fonts(run_fonts("Times New Roman"));
            }
            if let Some(percent) = percent {
                out = out.stretch(percent);
            }
            paragraph.add_run(out)
        })
}

/// 右寄せにする金額の字数の下限。
const MIN_AMOUNT_CHARS: usize = 3;

/// 表示行の文字列。
fn line_text(line: &StructuredTextLine) -> String {
    line.runs.iter().map(|run| run.text.as_str()).collect()
}

/// 揃えの判定では、対応する外側の括弧だけを除く。出力文字はそのまま使う。
fn without_outer_parentheses(text: &str) -> &str {
    text.strip_prefix('(')
        .and_then(|text| text.strip_suffix(')'))
        .or_else(|| {
            text.strip_prefix('（')
                .and_then(|text| text.strip_suffix('）'))
        })
        .unwrap_or(text)
}

/// 一行だけのセルの表示行。
/// 一行だけのセルの原本の字列。
pub(super) fn single_line_text(cell: &Cell) -> Option<String> {
    let [line] = cell.lines.as_slice() else {
        return None;
    };
    Some(line_text(line))
}

fn single_line(cell: &Cell) -> Option<&StructuredTextLine> {
    (cell.lines.len() == 1 && !cell.single_line_runs.is_empty()).then(|| &cell.lines[0])
}

/// 数字だけの一行（金額）で、原本の右端からセルの右端までの余白（twips）。
///
/// 金額は右にそろえて組まれる。左端からの字下げで置くと、原本より字幅の広い代替fontでは
/// 右の字がセルからはみ出して折り返す（「259」が「25」と「9」に分かれる）。
fn numeric_right_indent(line: &StructuredTextLine, left: f32, right: f32) -> Option<i32> {
    let text = line_text(line);
    let text = without_outer_parentheses(text.trim());
    let digit = |ch: char| ch.is_ascii_digit() || ('０'..='９').contains(&ch);
    // 3 字以上の金額だけ（2 字の数字は中央にそろえたものが多い）。
    if text.chars().count() < MIN_AMOUNT_CHARS
        || !text.chars().any(digit)
        || !text.chars().all(|ch| {
            digit(ch) || matches!(ch, ',' | '.' | '，' | '．' | '△' | '▲' | '-' | '－' | '%')
        })
    {
        return None;
    }
    let (left_gap, right_gap) = (line.left_x - left, right - line.right_x);
    if !(right_gap >= 0.0 && right_gap < 0.5 * left_gap) {
        return None;
    }
    pdf_points_to_indent_twips(right_gap)
}

/// 字の間を空けてセルの幅に割り付けた見出し（「経 常 費 用」）の、原本の左右の余白（twips）。
///
/// 空白をそのまま組むと、代替fontの空白の幅で行がセルを越えて折り返す。空白を落とし、
/// 原本の範囲に均等割りで組む。
fn distributed_indents(line: &StructuredTextLine, left: f32, right: f32) -> Option<(i32, i32)> {
    let text = line_text(line);
    let words = without_outer_parentheses(text.trim())
        .split(LABEL_SPACES)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>();
    // 中黒は前後の空きが狭く空白を持たないので、その前後の字と分けて数える（「府 令・省 令」）。
    if words.len() < 2
        || !words
            .iter()
            .flat_map(|word| word.split('・'))
            .all(|part| part.chars().count() <= 1 && part.chars().all(|ch| u32::from(ch) >= 0x3000))
    {
        return None;
    }
    let (left_gap, right_gap) = (line.left_x - left, right - line.right_x);
    if left_gap < 0.0 || right_gap < 0.0 {
        return None;
    }
    Some((
        pdf_points_to_indent_twips(left_gap)?,
        pdf_points_to_indent_twips(right_gap)?,
    ))
}

/// 均等割りの見出しの字の間の空き。縦書きのページの見出しは全角の空白で持つ（官報 0141）。
const LABEL_SPACES: [char; 2] = [' ', '\u{3000}'];

/// 均等割りで組む見出しの、空白と字間を落とした run。
fn without_spaces(runs: &[StructuredTextRun]) -> Vec<StructuredTextRun> {
    runs.iter()
        .map(|run| {
            let mut run = run.clone();
            run.text = run.text.replace(LABEL_SPACES, "");
            // 均等割りに原本の字間を重ねると、行が欄の幅を越えて最後の字が隠れる（官報 1158 の「合　計」）。
            run.style.source_spacing = None;
            run.style.spread_spacing = None;
            run
        })
        .filter(|run| !run.text.is_empty())
        .collect()
}

/// 一行のセルの金額の右の余白（[`numeric_right_indent`]）。
pub(super) fn single_line_numeric_right_indent(cell: &Cell) -> Option<i32> {
    numeric_right_indent(single_line(cell)?, cell.left, cell.right)
}

/// 一行のセルの均等割りの見出しの左右の余白（[`distributed_indents`]）。
pub(super) fn distributed_label(cell: &Cell) -> Option<(i32, i32)> {
    distributed_indents(single_line(cell)?, cell.left, cell.right)
}

/// 複数行boxの配置が失敗しても、照合済みの旧本文を原本runと最大em高の一段落へ保つ。
pub(super) fn fallback_paragraph(cell: &Cell) -> Option<Paragraph> {
    if cell.fallback_runs.is_empty() {
        return None;
    }
    let height = cell.fallback_runs.iter().try_fold(0.0f32, |height, run| {
        pdf_font_size_to_half_points(run.style.font_size)?;
        Some(height.max(run.style.font_size))
    })?;
    if pdf_points_to_twips(height)? > pdf_points_to_twips(cell.top - cell.bottom)? {
        return None;
    }
    let spacing = native_line_pitch::spacing(height, 0, 0)?;
    Some(
        cell.fallback_runs
            .iter()
            .fold(Paragraph::new(), |p, run| p.add_run(cell_run(run)))
            .line_spacing(spacing),
    )
}

/// 原点を字面へ移動しないセル行では、共通本文builderがtrimした原文の端の空白を戻す。
fn source_line(
    row: Vec<&ParsedTextElement>,
    graphics: &[ParsedGraphicElement],
    page_width: f32,
) -> Option<StructuredTextLine> {
    let first = (*row.first()?).text.as_str();
    let last = (*row.last()?).text.as_str();
    let prefix = &first[..first.len() - first.trim_start().len()];
    let suffix = &last[last.trim_end().len()..];
    let segment = TextRowSegment {
        texts: row,
        split_from_row: false,
    };
    let mut line = structured_text_line_from_segment(&segment, graphics, page_width)?;
    line.runs.first_mut()?.text.insert_str(0, prefix);
    line.runs.last_mut()?.text.push_str(suffix);
    if line.runs.len() == segment.texts.len() {
        for (run, source) in line.runs.iter_mut().zip(segment.texts) {
            run.style.source_stretch = table_monospace_spacing::source_stretch(run, &source.text)
                .or(run.style.source_stretch);
            record_source_accounting_width(run, source);
        }
    }
    line.text = line.runs.iter().map(|run| run.text.as_str()).collect();
    Some(line)
}

/// 原本と同じ数字・区切りの断片について、縦位置と独立に横幅を記録する。
fn record_source_accounting_width(run: &mut StructuredTextRun, raw: &ParsedTextElement) {
    let text = run.text.as_bytes();
    if run.text == raw.text
        && !text.is_empty()
        // 数字だけ・区切りだけ・数字と区切りの金額のどれでも、原本の幅を記録する。
        && text.iter().all(|b| b.is_ascii_digit() || matches!(b, b',' | b'.'))
        && run
            .style
            .font_name
            .as_deref()
            .is_some_and(|name| docx_font_name_from_pdf_font_name(name) == "Hiragino Mincho ProN")
    {
        let width = raw.bounds.x1 - raw.bounds.x0;
        if width.is_finite() && width > 0. {
            run.style.source_accounting_width = Some(width);
        }
    }
}

/// 表示順の復元を許しつつ、旧モデルにある非空白文字の欠落や重複を検出する。
fn characters(text: &str) -> BTreeMap<char, usize> {
    let mut counts = BTreeMap::new();
    for ch in text.chars().filter(|ch| !ch.is_whitespace()) {
        *counts.entry(ch).or_default() += 1;
    }
    counts
}

/// 同じ物理行にある単一行セルの補正に、実際に配置できる複数行セルを使う。
pub(super) fn multiline_row_anchor(row: &[Option<Cell>]) -> Option<&Cell> {
    row.iter().flatten().find(|cell| {
        cell.lines.len() > 1
            && line_spacings(cell).is_some_and(|mut spacings| spacings.all(|s| s.is_some()))
    })
}

/// 固定高を必要とする子表・結合表や、下罫線が原本ページ下端に近い表を除く。
pub(super) fn has_room_for_editable_rows(table: &PositionedTable, model: &DocxTableModel) -> bool {
    if !table.plain_source_grid
        || !table.nested_tables.is_empty()
        || table.row_heights_twips.len() != model.rows.len()
    {
        return false;
    }
    let bottom_rule = model
        .rows
        .last()
        .into_iter()
        .flatten()
        .filter_map(|cell| cell.borders)
        .filter(|borders| borders.bottom)
        .map(|borders| borders.source_side_sizes[2].unwrap_or(borders.size_eighths_pt))
        .max()
        .unwrap_or(0);
    // 下罫線に加え、次のsectionを始める際の最小行boxも残す。
    positioned_table_layout_bounds(table).y0 >= bottom_rule as f32 / 8.0 + 1.0
}

/// 実際に出力する上揃えと段落が、元の高さと罫線の内側に収まる行だけを伸ばせるようにする。
pub(super) fn can_grow_multiline_row(
    row: &[DocxTableCellModel],
    native: &[Option<Cell>],
    anchor: &Cell,
    height: f32,
) -> bool {
    native.len() == row.len()
        && row.iter().zip(native).all(|(cell, native)| {
            if cell.text.trim().is_empty() {
                return true;
            }
            let (Some(native), Some(borders)) = (native, cell.borders) else {
                return false;
            };
            let width = |side: usize| {
                borders.source_side_sizes[side].unwrap_or(borders.size_eighths_pt) as f32
            };
            let inner_height = height - (width(0) + width(2)) * 1.25;
            (native.lines.len() > 1 || shares_display_line(native, anchor, 0.0))
                && fits_height_twips(native, inner_height)
                && native.lines.iter().all(|line| {
                    line.left_x >= native.left + width(1) / 8.0
                        && line.right_x <= native.right - width(3) / 8.0
                        && line.runs.iter().all(|run| {
                            run.text.trim().is_empty()
                                || (run.style.font_embedded && run.style.embedded_face.is_some())
                                || (matches!(
                                    run.style.font_name.as_deref(),
                                    Some("Helvetica" | "Courier")
                                ) && untransformed_ascii(run))
                        })
                })
        })
}

/// 欄の端まで組んだ一行の字面が、罫線から計算した欄の端を越えてよい量（pt）。官報 0420 の
/// 「5,563,300円」と官報 0206 の「なし」は、欄の幅いっぱいに組まれて罫線を 0.1〜0.5pt 越える。
const EDGE_SLACK_PT: f32 = 1.0;

/// 同じ行帯内で、単一行の字面とem高が複数行セルの一つの表示行に対応するか照合する。
/// 字面の左右の端は、欄の端を `slack` まで越えてよい。字面の上端も `slack` まで違ってよい
/// （数字の字面は和字より低い。官報 0206 の「1,160」）。
fn shares_display_line(cell: &Cell, anchor: &Cell, slack: f32) -> bool {
    let [line] = cell.lines.as_slice() else {
        return false;
    };
    let line_height = structured_line_max_font_size(line);
    !cell.single_line_runs.is_empty()
        && cell.top == anchor.top
        && cell.bottom == anchor.bottom
        && line.top_y <= cell.top
        && line.left_x >= cell.left - slack
        && line.right_x <= cell.right + slack
        && anchor.lines.iter().any(|other| {
            (line.top_y - other.top_y).abs() <= slack.max(0.25)
                && line_height == structured_line_max_font_size(other)
        })
}

/// セル既定の余白と中央寄せを重ねず、原本の各表示行を編集可能な段落にする。
/// `bottom_rule` はセルの下辺に罫線を描くかどうか。
pub(super) fn table_cell(
    cell: &Cell,
    row_anchor: Option<&Cell>,
    bottom_rule: bool,
) -> Option<TableCell> {
    if cell.lines.is_empty()
        || (cell.lines.len() < 2
            && cell.logical_row_right_anchor.is_none()
            && cell.source_tabs.is_none()
            && !row_anchor.is_some_and(|anchor| shares_display_line(cell, anchor, EDGE_SLACK_PT))
            && cell.lines.first().is_none_or(|line| {
                signed_amount_tab::paragraph(line, cell.left, cell.right)
                    .or_else(|| number_tabs(cell, line, false))
                    .is_none()
            }))
    {
        return None;
    }
    let spacings = line_spacings(cell)?;
    positioned_cell(cell, spacings).or_else(|| {
        tight_cell_spacings(cell, bottom_rule).and_then(|spacings| positioned_cell(cell, spacings))
    })
}

/// 画像が収まり、原本runと同じ順序の表示段落を生成できるセルからだけ行を返す。
pub(super) fn raster_lines(cell: &Cell, bounds: ParsedBounds) -> Option<&[StructuredTextLine]> {
    if cell.lines.len() < 2
        || cell.source_tabs.is_some()
        || cell.logical_row_right_anchor.is_some()
        || bounds.x0 <= cell.left
        || bounds.x1 >= cell.right
        || bounds.y0 <= cell.bottom
        || bounds.y1 >= cell.top
    {
        return None;
    }
    let output = table_cell(cell, None, false)?;
    if output.children.len() != cell.lines.len()
        || output.children.iter().zip(&cell.lines).any(|(paragraph, line)| {
            !matches!(paragraph, docx_rs::TableCellContent::Paragraph(p) if p.children.len() == line.runs.len())
                || distributed_indents(line, cell.left, cell.right).is_some()
        })
    {
        return None;
    }
    Some(&cell.lines)
}

/// 原本で約物を半角に詰めて組んだ行（括弧・読点の多い行や、行末の追い込みで単独の読点を詰めた
/// 行）は、全角で送ると原本の行の長さを超えて欄の中で折り返し、後ろの行を隠す（官報 0498・0315 の
/// 縦書きの表）。超える分を字間で詰め、原本の行の
/// 長さに収める。字の位置を決めた run や字間を測った run の行は扱わない。
fn condensed_to_source(line: &StructuredTextLine, right: f32) -> Option<Vec<StructuredTextRun>> {
    let font_size = line.runs.first()?.style.font_size;
    condensed_beyond(line, right, CONDENSE_MIN_OVERFLOW_EM * font_size)
}

/// [`condensed_to_source`] と同じく行を詰める。約物の詰めを適用した長さが `right` を
/// `min_overflow`（pt）より多く越える行だけを扱う。
pub(super) fn condensed_beyond(
    line: &StructuredTextLine,
    right: f32,
    min_overflow: f32,
) -> Option<Vec<StructuredTextRun>> {
    let font_size = line.runs.first()?.style.font_size;
    let half_points = pdf_font_size_to_half_points(font_size)?;
    let mut count = 0;
    for run in &line.runs {
        if run.style.font_size != font_size
            || run.style.placement.is_some()
            || run.style.source_spacing.is_some()
            || run.style.synthetic_separator
            || run.style.source_stretch.is_some()
            || run.style.baseline_offset.is_some()
            || run.style.ruby.is_some()
        {
            return None;
        }
        // 縦中横の英数字（「1086」）は 1 字の枠に組むので、全角 1 字と数える。
        let mut inside = false;
        for ch in run.text.chars() {
            match ch {
                '\u{FDD0}' => {
                    inside = true;
                    count += 1;
                }
                '\u{FDD1}' => inside = false,
                _ if inside => {}
                // 条や項の番号の後の全角の空白（原本の 1 字の空き）は全角 1 字を送る（官報 0349）。
                '\u{3000}' => count += 1,
                // 縦中横にしない欧文の字送りは、全角の字数から測れない。
                _ if (ch as u32) < 0x2E80 || ch.is_whitespace() => return None,
                _ => count += 1,
            }
        }
    }
    let halves = vertical_punctuation::halves(&line.text);
    // 連なりの無い単独の約物も、行末の追い込みで半角に詰められる（官報 0315 の市町村の一覧）。
    // 約物の無い行の短さは、詰めの根拠にしない。
    if !vertical_punctuation::has_mark(&line.text) || count < 2 {
        return None;
    }
    let width = line.right_x - line.left_x;
    let excess = count as f32 * font_size - width;
    if !(width > 0.0 && excess > CONDENSE_MIN_EXCESS_EM * font_size) {
        return None;
    }
    let per_char = (excess / count as f32 * 20.0).ceil() as usize;
    let usual_spacing = vertical_punctuation::half_width_spacing(halves, half_points, count);
    let usual_advance = count as f32 * (half_points as f32 / 2.0 - usual_spacing as f32 / 20.0);
    let available = right - line.left_x;
    if !(available > 0.0 && usual_advance - available > min_overflow)
        || per_char < usual_spacing
        || per_char > (CONDENSE_MAX_EM * font_size * 20.0) as usize
    {
        return None;
    }
    let per_char = i32::try_from(per_char).ok()?;
    Some(
        line.runs
            .iter()
            .cloned()
            .map(|mut run| {
                run.style.source_spacing = Some(-per_char);
                run
            })
            .collect(),
    )
}

/// 詰める行とみる、全角で送った長さが原本の行の長さを超える量の下限（字の大きさに対する割合）。
const CONDENSE_MIN_EXCESS_EM: f32 = 0.5;
/// 既存の約物詰めを適用した後も、字面の測定差を超えてあふれる量の下限。
const CONDENSE_MIN_OVERFLOW_EM: f32 = 0.25;
/// 一字あたりに詰める字間の上限（字の大きさに対する割合）。
const CONDENSE_MAX_EM: f32 = 0.3;

/// 確認済み行間を使って、セル内の各表示行を編集可能な段落にする。
fn positioned_cell(
    cell: &Cell,
    spacings: impl Iterator<Item = Option<(u32, i32)>>,
) -> Option<TableCell> {
    let mut out = TableCell::new().vertical_align(VAlignType::Top);
    out.property = out
        .property
        .margin_top(0, WidthType::Dxa)
        .margin_bottom(0, WidthType::Dxa)
        .margin_left(0, WidthType::Dxa)
        .margin_right(0, WidthType::Dxa);
    let right_anchors = cell
        .logical_row_right_anchor
        .map(|right| vec![right])
        .unwrap_or_else(|| {
            native_numeric_alignment::right_anchors(&cell.lines, cell.left, cell.right)
        });
    let number_rows = numeric_row_tabs::is_table_page(cell.lines.iter());
    for (index, (line, spacing)) in cell.lines.iter().zip(spacings).enumerate() {
        let (before, height) = spacing?;
        // 読みの行の分は、セルの最初の行でも上の空きから引く（官報 0062 の「愛花」）。
        let before = ruby::reuse_source_space_before(before, &line.runs);
        let spacing = native_line_pitch::spacing_twips(height, before, 0)?;
        let distributed = cell
            .source_tabs
            .is_none()
            .then(|| distributed_indents(line, cell.left, cell.right))
            .flatten();
        let signed_amount = (cell.source_tabs.is_none() && distributed.is_none())
            .then(|| signed_amount_tab::paragraph(line, cell.left, cell.right))
            .flatten();
        let signed_amount = signed_amount.or_else(|| {
            (cell.source_tabs.is_none() && distributed.is_none())
                .then(|| number_tabs(cell, line, number_rows))
                .flatten()
        });
        let signed = signed_amount.is_some();
        let paragraph = cell
            .source_tabs
            .as_ref()
            .and_then(|tabs| {
                Some(source_cell_tab_stops::aligned_paragraph(
                    &line.runs,
                    tabs.rows.get(index)?,
                    tabs.alignment,
                ))
            })
            .or(signed_amount)
            .unwrap_or_else(|| {
                if distributed.is_some() {
                    cell_line_paragraph(&without_spaces(&line.runs), None)
                } else {
                    fallback_accounting_paragraph(line, &line.runs, cell.right).unwrap_or_else(
                        || {
                            let condensed = (cell.on_vertical_page
                                && cell.fitted_source_width.is_none())
                            .then(|| condensed_to_source(line, cell.right))
                            .flatten();
                            cell_line_paragraph(
                                condensed.as_deref().unwrap_or(&line.runs),
                                cell.fitted_source_width,
                            )
                        },
                    )
                }
            });
        let mut paragraph = position_structured_paragraph(paragraph, line, cell.left, None, None)
            .line_spacing(spacing);
        let numeric_right = cell
            .source_tabs
            .is_none()
            .then(|| numeric_right_indent(line, cell.left, cell.right))
            .flatten();
        if signed {
            paragraph = with_line_end_slack(paragraph, line);
        } else if right_anchors[index] && cell.source_tabs.is_none() {
            let right = pdf_points_to_indent_twips(cell.right - line.right_x)?;
            paragraph =
                paragraph
                    .align(AlignmentType::Right)
                    .indent(Some(0), None, Some(right), None);
        } else if let Some(right) = numeric_right {
            paragraph =
                paragraph
                    .align(AlignmentType::Right)
                    .indent(Some(0), None, Some(right), None);
        } else if let Some((left, right)) = distributed {
            paragraph = paragraph.align(AlignmentType::Distribute).indent(
                Some(left),
                None,
                Some(right),
                None,
            );
        } else if cell.closes_at_tier_edge
            && cell.source_tabs.is_none()
            && cell.fitted_source_width.is_none()
            && let Some(left) = punctuation_fit_indent(line, cell.left, cell.right)
        {
            paragraph = paragraph.indent(Some(left), None, Some(0), None);
        } else if cell.source_tabs.is_none() {
            paragraph = with_line_end_slack(paragraph, line);
        }
        out = out.add_paragraph(paragraph);
    }
    Some(out)
}

/// セルの中の、見出しと離れた金額や離れた数値の行を、原本の位置のタブで組む。回して組む縦書きの
/// ページの行は字の送りの向きが違うので扱わない。
fn number_tabs(cell: &Cell, line: &StructuredTextLine, number_rows: bool) -> Option<Paragraph> {
    if cell.on_vertical_page {
        return None;
    }
    numeric_row_tabs::cell_paragraph(line, cell.left, cell.right, number_rows)
}

/// 原本の 1 行を 1 段落にしたセルの行は、折り返さない。描画側の字幅や和欧文間の空きの差で行が
/// セルの長さをわずかに超えると、最後の字が次の行へ折り返して後ろの行をセルの外へ押し出す
/// （官報 0315 の「0140102の項、0140103の項、」、0689 の「北緯35度12分47秒東経139度…」）。
/// 左揃えの行の終わりの字下げを負にして、わずかな超過を折り返さずに組む。余裕は 1 字分に、
/// 和文と欧文数字の境目ごとの四分アキを足した長さ。
pub(super) fn with_line_end_slack(paragraph: Paragraph, line: &StructuredTextLine) -> Paragraph {
    let boundaries = script_boundaries(&line.text).min(MAX_SLACK_BOUNDARIES);
    with_line_end_ems(paragraph, line, 1.0 + 0.25 * boundaries as f32)
}

/// 左揃えの行の終わりの字下げを `ems` 字分だけ負にして、わずかな超過を折り返さずに組む。
pub(super) fn with_line_end_ems(
    mut paragraph: Paragraph,
    line: &StructuredTextLine,
    ems: f32,
) -> Paragraph {
    let Some(slack) = line
        .runs
        .first()
        .and_then(|run| pdf_points_to_indent_twips(ems * run.style.font_size))
    else {
        return paragraph;
    };
    if !matches!(line.alignment, ParagraphAlignment::Left) || paragraph.property.alignment.is_some()
    {
        return paragraph;
    }
    match &mut paragraph.property.indent {
        Some(indent) if indent.end.unwrap_or(0) == 0 => indent.end = Some(-slack),
        Some(_) => {}
        None => paragraph = paragraph.indent(None, None, Some(-slack), None),
    }
    paragraph
}

/// 行の終わりの余裕に数える、和欧文の境目の数の上限。これより多い行があふれるのは境目の空きの
/// ためではないので、折り返して見えるままにする（官報 0077 の縦中横の数字の並ぶ行）。
const MAX_SLACK_BOUNDARIES: usize = 12;

/// 和文の字と欧文の英数字が隣り合う所の数。縦中横の英数字（官報 0077 の「1086」）は 1 字の枠に
/// 組むので、和文の字として数える。
fn script_boundaries(text: &str) -> usize {
    let mut inside = false;
    let classes = text
        .chars()
        .map(|ch| {
            match ch {
                '\u{FDD0}' => inside = true,
                '\u{FDD1}' => inside = false,
                _ => {}
            }
            if inside || (ch as u32) >= 0x2E80 {
                Some(true)
            } else if ch.is_ascii_alphanumeric() {
                Some(false)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    classes
        .windows(2)
        .filter(|pair| matches!((pair[0], pair[1]), (Some(a), Some(b)) if a != b))
        .count()
}

/// 罫線に近い和文行の末尾の句読点が折り返す場合、元の字下げから必要な分だけ引く。
fn punctuation_fit_indent(line: &StructuredTextLine, left: f32, right: f32) -> Option<i32> {
    let [run] = line.runs.as_slice() else {
        return None;
    };
    let text = run.text.as_str();
    let style = &run.style;
    let em = style.font_size;
    if !matches!(line.alignment, ParagraphAlignment::Left)
        || !matches!(text.chars().next_back(), Some('、' | '。'))
        || style.placement.is_some()
        || style.source_spacing.is_some()
        || style.source_stretch.is_some()
        || style.ruby.is_some()
        || (line.right_x - right).abs() > em / 2.0
        || !text.chars().all(|ch| matches!(ch, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ff01}'..='\u{ff60}'))
    {
        return None;
    }

    // 罫線ちょうどの送り幅でも折り返すため、末尾に1ptの空きを残す。
    let fitted_left = right - text.chars().count() as f32 * em - 1.0;
    (fitted_left >= left && fitted_left < line.left_x)
        .then(|| pdf_points_to_indent_twips(fitted_left - left))
        .flatten()
}

/// 原本セルでも既存の代替字幅を使い、埋め込みfontと確定した字形配置は上書きしない。
pub(super) fn cell_run(source: &StructuredTextRun) -> Run {
    let run = cell_run_with_font_fallback(source);
    if let Some(stretch) = mixed_mincho_amount_stretch(source, run.run_property.bold.as_ref()) {
        return run.stretch(stretch);
    }
    run
}

/// 半emの数字と四分emの区切りの金額の run を、送りの等しい Times で組む。頭の減の印は元の字体で
/// 別の run にする。
pub(super) fn half_em_amount_runs(source: &StructuredTextRun) -> impl Iterator<Item = Run> {
    let body = source
        .text
        .trim_start_matches(|c| is_minus_sign(c) || c == '－');
    let (sign, body) = source.text.split_at(source.text.len() - body.len());
    [(sign, false), (body, true)]
        .into_iter()
        .filter(|(text, _)| !text.is_empty())
        .map(|(text, times)| {
            let mut run = source.clone();
            run.text = text.to_owned();
            // Times の数字は半em送りなので、代替の字体の詰めは付けない。
            run.style.half_em_digit_spacing = None;
            let run = docx_run_from_structured_run(&run);
            if times {
                run.fonts(run_fonts("Times New Roman"))
            } else {
                run
            }
        })
        .collect::<Vec<_>>()
        .into_iter()
}

/// 数字と区切り専用の代替字形と既に確認した幅だけを適用する。
fn cell_run_with_font_fallback(source: &StructuredTextRun) -> Run {
    let mut run = docx_run_from_structured_run(source);
    if has_times_compatible_accounting_advance(source) {
        return run.fonts(run_fonts("Times New Roman"));
    }
    // 原本の横倍率（source_stretch）は docx_run_from_structured_run が付ける。
    if !source.style.font_embedded
        && source.style.placement.is_none()
        && source.style.source_stretch.is_none()
        && let Some(stretch) = source
            .style
            .font_name
            .as_deref()
            .and_then(docx_font_stretch_from_pdf_font_name)
    {
        run = run.stretch(stretch);
    }
    run
}

/// 原本の金額の幅と、半em数字・四分em区切りの和との差の許容（字の大きさに対する比）。
const AMOUNT_WIDTH_TOLERANCE_EMS: f32 = 0.075;

/// 字形や基線を変更せず、半em数字と四分em区切りを含む明朝の金額を原本の幅に収める。
fn mixed_mincho_amount_stretch(
    run: &StructuredTextRun,
    bold: Option<&docx_rs::Bold>,
) -> Option<i32> {
    let style = &run.style;
    let measured = style
        .source_accounting_width
        .or_else(|| style.source_bounds.map(|bounds| bounds.x1 - bounds.x0))?;
    if !measured.is_finite()
        || style.font_embedded
        || style.placement.is_some()
        || style.source_stretch.is_some()
        || style.source_spacing.is_some()
        || !style.font_size.is_finite()
        || style.font_size <= 0.
    {
        return None;
    }
    let mut digits = 0;
    let mut separators = 0;
    for byte in run.text.bytes() {
        match byte {
            b'0'..=b'9' => digits += 1,
            b',' | b'.' => separators += 1,
            _ => return None,
        }
    }
    if digits == 0
        || separators == 0
        // 原本の金額の幅は、半emの数字・四分emの区切りの和から字の大きさの 0.075 倍（8pt で
        // 0.6pt）までずれる（官報 0324 の「39,370,265,581」は 50.5pt）。
        || (measured - style.font_size * (0.5 * digits as f32 + 0.25 * separators as f32)).abs()
            > AMOUNT_WIDTH_TOLERANCE_EMS * style.font_size
        || docx_font_name_from_pdf_font_name(style.font_name.as_deref()?) != "Hiragino Mincho ProN"
    {
        return None;
    }
    // ヒラギノ明朝ProNのhmtxは、W3で数字588・区切り314、W6で数字614・区切り320（1000 units/em）。
    let (digit, separator) = if bold == Some(&docx_rs::Bold::new()) {
        (0.614, 0.320)
    } else {
        (0.588, 0.314)
    };
    let natural = style.font_size * (digit * digits as f32 + separator * separators as f32);
    let percent = (100. * measured / natural).round() as i32;
    (1..100).contains(&percent).then_some(percent)
}

/// ゴシックの原本で半em送りの数字・四分em送りの区切りを Noto Sans CJK JP で出すときの横倍率
/// （%）。Noto の数字は 0.555em・区切りは 0.278em と原本より広く、詰まった金額がセルの中で
/// 折り返すので、原本の送りまで細くする。字間で詰めると、LibreOffice は run の最後の字を
/// 詰めないので、3 桁ごとに run の切れる金額の最後の桁が次の行へ折り返し、固定の高さの行に
/// 隠れる（官報 0207 の「20,133,824」）。
pub(super) fn noto_accounting_stretch(run: &StructuredTextRun) -> Option<i32> {
    let style = &run.style;
    let name = style.font_name.as_deref()?;
    if docx_font_name_from_pdf_font_name(name) != "Noto Sans CJK JP"
        || run.text.is_empty()
        || style.font_embedded
        || style.placement.is_some()
        || style.source_stretch.is_some()
        || style.source_spacing.is_some()
        || !style.font_size.is_finite()
        || style.font_size <= 0.0
    {
        return None;
    }
    let (source, noto) = if run.text.bytes().all(|byte| byte.is_ascii_digit()) {
        (0.5, 0.555)
    } else if run.text.bytes().all(|byte| matches!(byte, b',' | b'.')) {
        (0.25, 0.278)
    } else {
        return None;
    };
    // 鉄道数字のフォント（MFGothicRailwayNum）は字形として半em送りなので、測れなくてもよい。
    let family = name.rsplit_once('+').map_or(name, |(_, family)| family);
    let measured = style
        .source_accounting_width
        .or_else(|| style.source_bounds.map(|bounds| bounds.x1 - bounds.x0));
    if measured.is_none() && !(family == "MFGothicRailwayNum" && source == 0.5) {
        return None;
    }
    let expected = style.font_size * run.text.len() as f32 * source;
    measured
        .is_none_or(|width| (width - expected).abs() <= 0.025)
        .then(|| (100.0 * source / noto).floor() as i32)
}

/// Timesと標準送りが一致する、未埋め込みの会計用数字・区切りだけを照合する。
fn has_times_compatible_accounting_advance(run: &StructuredTextRun) -> bool {
    times_compatible_accounting_advance(run).is_some()
}

/// 数字用フォントの、半emの数字と四分emの区切りを一つのrunに組んだ金額（「2,360,160」）も
/// Timesと標準送りが一致するか照合する。縦書きの本文の行で使う（表のセルの行の高さでは、
/// Timesの読点が下の行に隠れる。官報 0250）。
pub(super) fn has_times_compatible_amount_advance(run: &StructuredTextRun) -> bool {
    accounting_advance(run, true).is_some()
}

/// 確認済み会計runの標準前進幅をem単位で返す。
fn times_compatible_accounting_advance(run: &StructuredTextRun) -> Option<f32> {
    accounting_advance(run, false)
}

/// 確認済み会計runの標準前進幅をem単位で返す。`mixed` なら数字用フォントの数字と区切りの
/// 混じったrunも照合する。
fn accounting_advance(run: &StructuredTextRun, mixed: bool) -> Option<f32> {
    let style = &run.style;
    let name = style.font_name.as_deref()?;
    let family = match name.split_once('+') {
        Some((prefix, family))
            if prefix.len() == 6 && prefix.bytes().all(|byte| byte.is_ascii_uppercase()) =>
        {
            family
        }
        Some(_) => return None,
        None => name,
    };
    // Type0 font の BaseFont は CIDFont 名と CMap 名をつなぐ（官報 0243 の「MFRoman-Identity-H」）。
    let family = ["-Identity-H", "-Identity-V"]
        .iter()
        .find_map(|cmap| family.strip_suffix(cmap))
        .unwrap_or(family);
    // 隣のセルの字との空きを末尾に持つ run（官報 0215 の「167 」）は、空白を除いて照合する。
    // 右揃えの行の末尾の空白は行の長さに数えない。
    let text = run.text.trim_end_matches(' ');
    let digits = text.bytes().all(|byte| byte.is_ascii_digit());
    let separators = text.bytes().all(|byte| matches!(byte, b',' | b'.'));
    // 明朝の原本の数字は半em・区切りは四分em送りが多いが、代わりのヒラギノ明朝の数字は半emより広い。
    let measured = style
        .source_accounting_width
        .or_else(|| style.source_bounds.map(|bounds| bounds.x1 - bounds.x0));
    let mincho =
        measured.is_some() && docx_font_name_from_pdf_font_name(name) == "Hiragino Mincho ProN";
    // 数字用フォントの金額（「2,360,160」）は、半emの数字と四分emの区切りを一つのrunで組む。
    let railway_amount = || {
        text.bytes()
            .map(|byte| match byte {
                b'0'..=b'9' => Some(0.5),
                b',' | b'.' => Some(0.25),
                _ => None,
            })
            .sum::<Option<f32>>()
            .map(|width| width / text.len().max(1) as f32)
    };
    let advance = match family {
        "MFMingRailwayNum" if digits => 0.5,
        "MFMingRailwayNum" if mixed && railway_amount().is_some() => railway_amount()?,
        "MFRoman" if separators => 0.25,
        _ if mincho && digits => 0.5,
        _ if mincho && separators => 0.25,
        _ => return None,
    };
    if text.is_empty()
        || style.font_embedded
        || style.placement.is_some()
        || style.source_stretch.is_some()
        || style.source_spacing.is_some()
        || !style.font_size.is_finite()
        || style.font_size <= 0.0
    {
        return None;
    }
    let width = text.len() as f32 * advance;
    let expected = style.font_size * width;
    // native解析のboundsは字面なので、前進幅として確認できた場合だけ標準送りと比較する。
    measured
        .is_none_or(|width| (width - expected).abs() <= 0.025)
        .then_some(width)
}

#[cfg(test)]
mod unplaced_amount_tests {
    use super::*;
    use docx_rs::BuildXML;

    fn cell(left: f32, right: f32, line_right: f32, text: &str) -> Cell {
        let run = StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_name: Some("DFHSMinchoRPro6N-W3".into()),
                font_size: 8.0,
                ..StructuredTextStyle::default()
            },
        };
        Cell {
            background: None,
            left,
            right,
            top: 300.0,
            bottom: 290.0,
            lines: vec![StructuredTextLine {
                top_y: 299.0,
                left_x: line_right - 48.0,
                right_x: line_right,
                alignment: ParagraphAlignment::Left,
                runs: vec![run],
                split_from_row: false,
                text: text.into(),
                tab_baseline: None,
                algorithm_marker_baseline: None,
            }],
            single_line_runs: Vec::new(),
            fallback_runs: Vec::new(),
            logical_row_right_anchor: None,
            source_tabs: None,
            fitted_source_width: None,
            closes_at_tier_edge: false,
            on_vertical_page: false,
        }
    }

    /// 官報 0420：欄の幅いっぱいの一行「5,563,300円」は、字面が罫線を少し越えても、隣のセルの
    /// 一行目と同じ高さに組む（中央に寄せない）。1pt より多く越える行は寄せたまま。
    #[test]
    fn a_line_filling_its_column_stays_on_the_first_display_line() {
        let mut anchor = cell(610.0, 690.0, 680.0, "内容量がで");
        let mut second = anchor.lines[0].clone();
        second.top_y -= 14.0;
        anchor.lines.push(second);
        anchor.bottom = 200.0;
        let placed = |line_right: f32| {
            let mut amount = cell(523.0, 602.4, line_right, "五五六万円");
            amount.bottom = 200.0;
            amount.lines[0].top_y -= 0.6;
            amount.single_line_runs = amount.lines[0].runs.clone();
            table_cell(&amount, Some(&anchor), false).is_some()
        };
        assert!(placed(602.8));
        assert!(!placed(604.0));
    }

    /// 官報 0325：一行だけのセルでも、欄の左の印と右端の金額（「△　　416,432」）は、セルの
    /// 余白を 0 にして、印の後ろの右揃えのタブで金額を原本の右端に置く。
    #[test]
    fn a_single_line_sign_and_amount_keep_apart() {
        let mut signed = cell(282.5, 339.5, 339.0, "△");
        let mut amount = signed.lines[0].runs[0].clone();
        signed.lines[0].runs[0].style.source_rect = Some(ParsedBounds {
            x0: 281.0,
            y0: 290.0,
            x1: 289.0,
            y1: 298.0,
        });
        amount.text = "839,236,580".into();
        amount.style.source_rect = Some(ParsedBounds {
            x0: 299.0,
            y0: 290.0,
            x1: 339.0,
            y1: 298.0,
        });
        signed.lines[0].runs.push(amount);
        signed.lines[0].text = "△839,236,580".into();
        signed.lines[0].left_x = 281.0;
        let out = table_cell(&signed, None, false).unwrap();
        let xml = String::from_utf8(docx_rs::BuildXML::build(&out)).unwrap();
        assert!(
            xml.contains(r#"<w:tab w:val="right" w:pos="1130" />"#),
            "{xml}"
        );
        assert!(xml.contains(r#"<w:left w:w="0" w:type="dxa" />"#), "{xml}");
    }

    /// 官報 0624：8 字で 64pt 送る「その他の資産合計」は、65pt のセルの左の空き 21 twips を
    /// 行末に 1pt の残る 0 まで詰める。右に十分空いた行と欧文の行の左の空きは変えない。
    #[test]
    fn single_lines_near_the_cell_edge_give_up_their_left_gap() {
        let mut label = cell(55.0, 120.0, 119.028, "その他の資産合計");
        label.lines[0].left_x = 56.068;
        assert_eq!(indent_leaving_end_room(21, 1300, &label.lines[0]), 0);
        let mut short = cell(55.0, 120.0, 111.004, "その他の資産");
        short.lines[0].left_x = 56.068;
        assert_eq!(indent_leaving_end_room(21, 1300, &short.lines[0]), 21);
        let latin = cell(0.0, 30.0, 29.7, "Detail A");
        assert_eq!(indent_leaving_end_room(100, 600, &latin.lines[0]), 100);
    }

    /// 原本で列の罫線を越える金額（官報 1216 の「△138,768,176」）は、符号を分けて数字を
    /// Times にし、セルに入るだけ字を細くして右にそろえる。
    #[test]
    fn overflowing_amount_is_split_narrowed_and_right_aligned() {
        let xml = String::from_utf8(
            unplaced_amount_paragraph(&cell(100.0, 145.0, 147.0, "△138,768,176"))
                .unwrap()
                .build(),
        )
        .unwrap();
        assert!(xml.contains(">△</w:t>"), "{xml}");
        assert!(xml.contains(">138,768,176</w:t>"), "{xml}");
        assert!(xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
        // (45 - 2) / 48 = 89%。
        assert!(xml.contains(r#"<w:w w:val="89" />"#), "{xml}");
        assert!(xml.contains(r#"<w:jc w:val="right" />"#), "{xml}");
    }

    /// 罫線のそばの読点が折り返さず、通常の本文行の字下げは変わらない。
    #[test]
    fn positioned_prose_keeps_trailing_punctuation_inside_the_cell() {
        let render = |text, closes_at_tier_edge| {
            let mut source = cell(100.0, 150.0, 153.0, text);
            source.closes_at_tier_edge = closes_at_tier_edge;
            String::from_utf8(
                positioned_cell(&source, [Some((0, 160))].into_iter())
                    .unwrap()
                    .build(),
            )
            .unwrap()
        };
        let punctuation = render("法令の本文、", true);
        assert!(punctuation.contains(r#"w:left="20""#), "{punctuation}");
        let ordinary = render("法令の本文語", true);
        assert!(ordinary.contains(r#"w:left="100""#), "{ordinary}");
        let unmodified = render("法令の本文、", false);
        assert!(unmodified.contains(r#"w:left="100""#), "{unmodified}");
    }

    /// 回転して閉じた表では、実測した最後の列送りを原本の組版幅に残す。
    #[test]
    fn a_closed_vertical_cell_reserves_its_final_source_pitch() {
        let mut source = cell(100.0, 200.0, 150.0, "本文");
        source.bottom = 270.0;
        let mut second = source.lines[0].clone();
        second.top_y -= 11.0;
        source.lines.push(second);
        assert_eq!(continued_cell_min_width(&source), None);
        source.closes_at_tier_edge = true;
        // 先頭から2列のemの末端までが20pt、最後の列送りが11pt。
        assert_eq!(continued_cell_min_width(&source), Some(31.0));
    }

    /// セルに収まる金額は細くせず、原本の右の空きを右の字下げに残す。
    #[test]
    fn fitting_amount_keeps_the_source_right_padding() {
        let xml = String::from_utf8(
            unplaced_amount_paragraph(&cell(100.0, 200.0, 190.0, "1,850,229"))
                .unwrap()
                .build(),
        )
        .unwrap();
        assert!(!xml.contains("<w:w "), "{xml}");
        assert!(xml.contains(r#"w:right="200""#), "{xml}");
        // 金額でない字は扱わない。
        assert!(unplaced_amount_paragraph(&cell(100.0, 200.0, 190.0, "合計")).is_none());
    }
}

#[cfg(test)]
mod noto_accounting_stretch_tests {
    use super::*;

    fn run(text: &str, font: &str, width: Option<f32>) -> StructuredTextRun {
        StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_name: Some(font.into()),
                font_size: 8.0,
                source_bounds: width.map(|width| ParsedBounds {
                    x0: 100.0,
                    y0: 200.0,
                    x1: 100.0 + width,
                    y1: 208.0,
                }),
                ..StructuredTextStyle::default()
            },
        }
    }

    /// ゴシックの鉄道数字（官報 0189 の貸借対照表）は、Noto の 0.555em から原本の半emまで
    /// 細くする。字間は使わない（LibreOffice が run の最後の字を詰めない）。
    #[test]
    fn railway_digits_in_noto_are_tightened_to_half_em() {
        let digits = run("891", "ONCMNP+MFGothicRailwayNum", None);
        assert_eq!(noto_accounting_stretch(&digits), Some(90));
        let xml = String::from_utf8(docx_rs::BuildXML::build(&cell_run(&digits))).unwrap();
        assert!(xml.contains(r#"<w:w w:val="90" />"#), "{xml}");
        assert!(!xml.contains("<w:spacing"), "{xml}");
        // 測った送りが半emでない数字や、数字以外の字は詰めない。
        let wide = run("891", "ONCMNP+MFGothicRailwayNum", Some(14.0));
        assert_eq!(noto_accounting_stretch(&wide), None);
        let words = run("合計", "ONCMNP+MFGothicRailwayNum", None);
        assert_eq!(noto_accounting_stretch(&words), None);
        // 明朝（ヒラギノ明朝で出す字）は対象外。
        let mincho = run("891", "DFHSMinchoRPro6N-W3", Some(12.0));
        assert_eq!(noto_accounting_stretch(&mincho), None);
    }
}

#[cfg(test)]
mod fallback_width_tests {
    use super::*;
    use docx_rs::BuildXML;
    use std::io::{Cursor, Read};

    /// 共通run builderを実際のWord XMLへ通し、幅の重複・上書きを検査する。
    fn output(embedded: bool, placement: Option<positioned_type1::Placement>) -> String {
        let source = StructuredTextRun {
            text: "Owned".into(),
            style: StructuredTextStyle {
                font_name: Some("MS-PGothic".into()),
                font_embedded: embedded,
                placement,
                ..StructuredTextStyle::default()
            },
        };
        let bytes = pack_docx_to_bytes(
            Docx::new().add_paragraph(Paragraph::new().add_run(cell_run(&source))),
            &[],
        )
        .unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut text = String::new();
        zip.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    }

    /// 確認済み埋め込みfontには、代替family用の補正を適用しない。
    #[test]
    fn embedded_source_font_does_not_gain_fallback_stretch() {
        assert!(!output(true, None).contains("<w:w "));
    }

    /// 明示のglyph幅・字間は代替字幅の92%で上書きしない。
    #[test]
    fn verified_glyph_placement_is_not_overwritten() {
        let xml = output(
            false,
            Some(positioned_type1::Placement {
                stretch: 83,
                spacing: 7,
                logical_space: false,
            }),
        );
        assert!(xml.contains("<w:w w:val=\"83\""));
        assert!(!xml.contains("<w:w w:val=\"92\""));
        assert!(xml.contains("<w:spacing w:val=\"7\""));
    }

    /// 数字と区切りが一つの明朝runを、カンマの字形を維持して原本の幅に収める。
    #[test]
    fn mixed_mincho_amount_keeps_the_font_at_the_measured_width() {
        let run = |width: f32| StructuredTextRun {
            text: "19,253,329".into(),
            style: StructuredTextStyle {
                font_name: Some("DFHSMinchoRPro6N-W3-Identity-H".into()),
                font_size: 8.0,
                source_accounting_width: Some(width),
                ..StructuredTextStyle::default()
            },
        };
        // 8 字 × 4pt + 2 字 × 2pt = 36pt。
        let xml = |width| String::from_utf8(cell_run(&run(width)).build()).unwrap();
        let measured = xml(36.0);
        assert!(
            measured.contains(r#"w:ascii="Hiragino Mincho ProN""#),
            "{measured}"
        );
        assert!(measured.contains(r#"<w:w w:val="84""#), "{measured}");
        assert!(!xml(40.0).contains("<w:w w:val="));
        // 原本の幅が 0.5pt 広い金額（官報 0324 の 50.5pt の「39,370,265,581」）も詰める。
        assert!(xml(36.5).contains(r#"<w:w w:val="86""#), "{}", xml(36.5));
        let mut bold = run(36.0);
        bold.style.font_weight = Some(700);
        let bold_xml = String::from_utf8(cell_run(&bold).build()).unwrap();
        assert!(bold_xml.contains(r#"<w:w w:val="81""#), "{bold_xml}");
        let mut tiny = run(0.02);
        tiny.style.font_size = 0.001;
        assert_eq!(mixed_mincho_amount_stretch(&tiny, None), None);
    }

    /// 別のフォントに使う混在金額の幅を記録しても、ゴシックの既定の半em詰めを変えない。
    #[test]
    fn measuring_mincho_does_not_change_the_noto_digit_stretch() {
        let mut parsed = source_grid_selection_tests::source();
        let raw = &mut parsed.text_elements[0];
        raw.text = "891".into();
        raw.font_name = Some("ONCMNP+MFGothicRailwayNum".into());
        raw.font_size = 8.0;
        raw.baseline_y = None;
        raw.bounds.x1 = raw.bounds.x0 + 13.;
        let mut run = StructuredTextRun {
            text: raw.text.clone(),
            style: StructuredTextStyle {
                font_name: raw.font_name.clone(),
                font_size: raw.font_size,
                ..Default::default()
            },
        };
        let stretch = noto_accounting_stretch(&run);
        assert_eq!(stretch, Some(90));
        record_source_accounting_width(&mut run, raw);
        assert_eq!(noto_accounting_stretch(&run), stretch);
    }

    /// Timesで出す既存の符号付き金額には、ヒラギノ明朝の幅補正を重ねない。
    #[test]
    fn signed_times_amount_does_not_receive_the_mincho_scale() {
        let amount = StructuredTextRun {
            text: "19,253,329".into(),
            style: StructuredTextStyle {
                font_name: Some("DFHSMinchoRPro6N-W3".into()),
                font_size: 8.,
                source_accounting_width: Some(36.),
                ..Default::default()
            },
        };
        let xml = String::from_utf8(accounting_number_runs(&[amount], None).build()).unwrap();
        assert!(xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
        assert!(!xml.contains("<w:w w:val="), "{xml}");
    }

    /// 明朝の原本で半em送りの数字と四分em送りの区切りは、ヒラギノ明朝（数字が半emより広い）
    /// ではなく同じ送りの Times で出す（官報 1216 の財務表で、金額がセルの中で折り返していた）。
    #[test]
    fn mincho_amounts_with_half_em_digits_use_times() {
        let run = |text: &str, width: f32| StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_name: Some("ABCDEF+DFHSMinchoRPro6N-W3".into()),
                font_size: 8.0,
                source_bounds: Some(ParsedBounds {
                    x0: 100.0,
                    y0: 200.0,
                    x1: 100.0 + width,
                    y1: 208.0,
                }),
                ..StructuredTextStyle::default()
            },
        };
        let font = |run: &StructuredTextRun| String::from_utf8(cell_run(run).build()).unwrap();
        assert!(font(&run("139", 12.0)).contains(r#"w:ascii="Times New Roman""#));
        assert!(font(&run(",", 2.0)).contains(r#"w:ascii="Times New Roman""#));
        // 送りが半emでない数字や、数字以外の字はそのまま。
        assert!(!font(&run("139", 14.0)).contains("Times New Roman"));
        let mut unmeasured = run("139", 12.0);
        unmeasured.style.source_bounds = None;
        assert!(!font(&unmeasured).contains("Times New Roman"));
        assert!(!font(&run("合計", 16.0)).contains("Times New Roman"));
    }

    /// 縦位置を確認できない原本でも、同じ数値断片の横幅を測って代替fontを選ぶ。
    #[test]
    fn mincho_digit_styling_preserves_the_raw_cell_advance() {
        let mut parsed = source_grid_selection_tests::source();
        let raw = &mut parsed.text_elements[0];
        raw.text = "139".into();
        raw.font_name = Some("DFHSMinchoRPro6N-W3".into());
        raw.font_size = 8.0;
        raw.baseline_y = None;
        raw.bounds.x1 = raw.bounds.x0 + 12.0;
        let raw = &parsed.text_elements[0];
        let line = source_line(vec![raw], &[], 200.0).unwrap();
        let legacy = legacy_runs(&parsed, [raw], "139", &[], &BTreeMap::new());
        for run in [&line.runs[0], &legacy[0]] {
            let xml = String::from_utf8(cell_run(run).build()).unwrap();
            assert!(xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
        }
    }

    /// 罫線で分けた「な」と「し」は、セルの本文に空白が無くても、空きを保った原本の run で組む
    /// （官報 0206）。字の並びが違うセルは使わない。
    #[test]
    fn separately_drawn_characters_match_the_cell_text_without_spaces() {
        let mut parsed = source_grid_selection_tests::source();
        parsed.text_elements.truncate(1);
        let mut left = parsed.text_elements[0].clone();
        left.font_size = 8.0;
        left.text = "な ".into();
        left.bounds.x1 = left.bounds.x0 + 8.0;
        let mut right = left.clone();
        right.text = "し".into();
        right.bounds.x0 += 16.0;
        right.bounds.x1 += 16.0;
        let runs = |expected| {
            legacy_runs(&parsed, [&left, &right], expected, &[], &BTreeMap::new())
                .into_iter()
                .map(|run| run.text)
                .collect::<String>()
        };
        assert_eq!(runs("なし").replace(' ', ""), "なし");
        assert_eq!(runs("しな"), "");
    }

    /// 原本の半em数字と四分emの区切りを、同じ送り幅の代替fontで出力する。
    #[test]
    fn accounting_cell_fallback_matches_the_measured_advance() {
        for (text, name, width, embedded, expected) in [
            (
                "613",
                "MKLOHO+MFMingRailwayNum",
                None,
                false,
                "Times New Roman",
            ),
            (",", "MFRoman", None, false, "Times New Roman"),
            (
                "613",
                "MFMingRailwayNum",
                Some(14.0),
                false,
                "MFMingRailwayNum",
            ),
            (
                "613",
                "MFMingRailwayNum",
                Some(12.0),
                true,
                "MFMingRailwayNum",
            ),
            ("X", "MFRoman", Some(2.0), false, "Times New Roman"),
        ] {
            let source = StructuredTextRun {
                text: text.into(),
                style: StructuredTextStyle {
                    font_name: Some(name.into()),
                    font_size: 8.0,
                    font_embedded: embedded,
                    source_bounds: width.map(|width| ParsedBounds {
                        x0: 100.0,
                        y0: 200.0,
                        x1: 100.0 + width,
                        y1: 208.0,
                    }),
                    ..StructuredTextStyle::default()
                },
            };
            let xml = String::from_utf8(cell_run(&source).build()).unwrap();
            assert!(xml.contains(&format!(r#"w:ascii="{expected}""#)), "{xml}");
            assert!(xml.contains(&format!(">{text}</w:t>")), "{xml}");
        }
    }

    /// 官報 0243 の貸借対照表の金額は、Type0 font の BaseFont（CIDFont 名と CMap 名を
    /// つないだ「MFMingRailwayNum-Identity-H」「MFRoman-Identity-H」）で組まれている。CMap 名を
    /// 除いた字体名で照合し、送りの同じ Times で出す。名前のまま残すと描画側が 0.65em の数字で
    /// 代用し、金額がセルの幅を超えて最後の桁が隠れる。
    #[test]
    fn accounting_fonts_named_with_their_cmap_use_times() {
        for (text, name) in [
            ("543", "MFMingRailwayNum-Identity-H"),
            (",", "MFRoman-Identity-H"),
            ("543", "ABCDEF+MFMingRailwayNum-Identity-V"),
        ] {
            let source = StructuredTextRun {
                text: text.into(),
                style: StructuredTextStyle {
                    font_name: Some(name.into()),
                    font_size: 8.0,
                    ..StructuredTextStyle::default()
                },
            };
            let xml = String::from_utf8(cell_run(&source).build()).unwrap();
            assert!(
                xml.contains(r#"w:ascii="Times New Roman""#),
                "{name}: {xml}"
            );
        }
    }

    /// 官報 0215 の「72,496,167」の最後の「167」は、隣のセルの「固定負債」との空きを末尾の空白に
    /// 持つ。空白は金額の字ではないので、数字の run として照合して Times で出す。
    #[test]
    fn accounting_digits_followed_by_a_separator_space_use_times() {
        let source = StructuredTextRun {
            text: "167 ".into(),
            style: StructuredTextStyle {
                font_name: Some("MFMingRailwayNum".into()),
                font_size: 8.0,
                source_bounds: Some(ParsedBounds {
                    x0: 315.5,
                    y0: 319.5,
                    x1: 327.5,
                    y1: 327.7,
                }),
                ..StructuredTextStyle::default()
            },
        };
        let xml = String::from_utf8(cell_run(&source).build()).unwrap();
        assert!(xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
    }

    /// 代替字幅で折り返す金額は原本の幅へ詰め、十分な空きがある場合は既存幅で組む。
    #[test]
    fn fallback_accounting_stretch_only_for_an_amount_that_overflows() {
        let runs = [
            ("△", "DFHSMinchoRPro6N-W3"),
            ("127", "MFMingRailwayNum"),
            (",", "MFRoman"),
            ("103", "MFMingRailwayNum"),
            (",", "MFRoman"),
            ("370", "MFMingRailwayNum"),
        ]
        .into_iter()
        .map(|(text, name)| StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_name: Some(name.into()),
                font_size: 8.0,
                ..StructuredTextStyle::default()
            },
        })
        .collect();
        let line = StructuredTextLine {
            top_y: 200.0,
            left_x: 326.25,
            right_x: 371.858,
            alignment: ParagraphAlignment::Left,
            runs,
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
            text: "△127,103,370".into(),
        };
        let paragraph = fallback_accounting_paragraph(&line, &line.runs, 373.0).unwrap();
        let xml = String::from_utf8(paragraph.build()).unwrap();
        assert_eq!(xml.matches(r#"<w:w w:val="95""#).count(), line.runs.len());
        assert!(fallback_accounting_paragraph(&line, &line.runs, 380.0).is_none());
    }

    /// 符号と数字を一つの明朝runにした金額も、枠内で原本の一行を保つ。
    #[test]
    fn a_single_mincho_amount_uses_the_measured_width_in_a_narrow_cell() {
        let text = "△74,391,105,436";
        let bounds = ParsedBounds {
            x0: 347.0,
            x1: 409.0,
            y0: 430.0,
            y1: 438.0,
        };
        let line = StructuredTextLine {
            top_y: bounds.y1,
            left_x: bounds.x0,
            right_x: bounds.x1,
            alignment: ParagraphAlignment::Left,
            runs: vec![StructuredTextRun {
                text: text.into(),
                style: StructuredTextStyle {
                    font_name: Some("DFHSMinchoRPro6N-W3".into()),
                    font_size: 8.0,
                    ..StructuredTextStyle::default()
                },
            }],
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
            text: text.into(),
        };
        let paragraph = fallback_accounting_paragraph(&line, &line.runs, 413.0).unwrap();
        let xml = String::from_utf8(paragraph.build()).unwrap();
        assert!(xml.contains(">△</w:t>"), "{xml}");
        assert!(xml.contains(">74,391,105,436</w:t>"), "{xml}");
        assert!(xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
        assert!(fallback_accounting_paragraph(&line, &line.runs, 420.0).is_none());

        let mut split = line;
        let mut amount = split.runs[0].clone();
        split.runs[0].text = "△".into();
        amount.text = "2,500,000,000".into();
        split.runs.push(amount);
        split.text = "△2,500,000,000".into();
        let paragraph = fallback_accounting_paragraph(&split, &split.runs, 413.0).unwrap();
        let xml = String::from_utf8(paragraph.build()).unwrap();
        assert!(xml.contains(">2,500,000,000</w:t>"), "{xml}");
        assert!(xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
    }
}

/// 原本と全文照合したセルの背景色を、Wordセルの最終構築へ渡す。
pub(super) fn background(cell: &Cell) -> Option<[u8; 3]> {
    cell.background
}

/// 容量検査と累積丸めを、段落IDを生成しない遅延iteratorとして実際のbuilderと共有する。
fn line_spacings(cell: &Cell) -> Option<impl Iterator<Item = Option<(u32, i32)>> + '_> {
    let capacity = u64::try_from(pdf_points_to_twips(cell.top - cell.bottom)?).ok()?;
    Some(line_spacings_with_capacity(cell, capacity))
}

/// 罫線中心の補正後も原本段落が収まるか、実際の出力と同じ累積丸めで確認する。
pub(super) fn fits_height_twips(cell: &Cell, height: f32) -> bool {
    height.is_finite()
        && height > 0.
        && height <= i32::MAX as f32
        && line_spacings_with_capacity(cell, height as u64).all(|spacing| spacing.is_some())
}

/// 縦書きへ戻す続き表の、最後の表示列を収めるための物理幅（pt）。
pub(super) fn continued_cell_min_width(cell: &Cell) -> Option<f32> {
    if !cell.closes_at_tier_edge || cell.lines.len() < 2 {
        return None;
    }
    let (before, height, occupied) =
        line_boxes(cell).try_fold(None, |_, spacing| spacing.map(Some))??;
    // 回転後は読込側の縦書き用行高で再配置されるため、最後の列送りを使って末尾の余裕を取る。
    Some((occupied as f32 + before as f32 + height as f32) / 20.0)
}

/// セルの原点を保ち、呼出元が確認した容量で行間iteratorを作る。
fn line_spacings_with_capacity(
    cell: &Cell,
    capacity: u64,
) -> impl Iterator<Item = Option<(u32, i32)>> + '_ {
    line_boxes(cell).map(move |line| {
        let (before, height, used) = line?;
        (used <= capacity).then_some((before, height))
    })
}

/// 行の前余白・高さ・セル上端からの累積末端を丸めて返す。
fn line_boxes(cell: &Cell) -> impl Iterator<Item = Option<(u32, i32, u64)>> + '_ {
    let mut rounding = cell_line_rounding::Accumulator::default();
    let mut previous_bottom = cell.top;
    // 前の行の箱に重なって始まる行（波括弧の見出し「10種地」は、二つの行の間に組む。官報 1123）の、
    // 原本より下がった長さ。後の行の前余白から引いて原本の位置へ戻す。
    let mut behind = 0.0f32;
    cell.lines.iter().map(move |line| {
        let gap = previous_bottom - line.top_y;
        let before = (gap - behind).max(0.0);
        behind = (behind - gap).max(0.0);
        let height = structured_line_max_font_size(line);
        let metrics = rounding.line(before, height)?;
        previous_bottom = line.top_y - height;
        Some(metrics)
    })
}

/// 原本行がセル内にあり、行高の積み重ねが1pt以内であふれる場合だけ先頭余白を詰める。
/// `bottom_rule` のセルと、金額の欄を持つセル（次のページへ続く官報 1128 の「150,000人を超える数
/// 0.93」）は、下端に触れる最後の行もセル内とみなす。
fn tight_cell_spacings(
    cell: &Cell,
    bottom_rule: bool,
) -> Option<impl Iterator<Item = Option<(u32, i32)>>> {
    let amounts = cell
        .lines
        .iter()
        .any(|line| number_tabs(cell, line, false).is_some());
    if cell.lines.len() < 2
        || !cell
            .lines
            .iter()
            .all(|line| bottom_rule_graze::line_inside(cell, line, bottom_rule || amounts))
    {
        return None;
    }
    let capacity = u64::try_from(pdf_points_to_twips(cell.top - cell.bottom)?).ok()?;
    let mut boxes = line_boxes(cell)
        .map(|line| line.map(|(before, height, _)| (before, height)))
        .collect::<Option<Vec<_>>>()?;
    let used = line_boxes(cell).last()??.2;
    let mut excess = u32::try_from(used.checked_sub(capacity)?).ok()?;
    if excess == 0 {
        return None;
    }
    if excess <= 20 && excess <= boxes[0].0 {
        boxes[0].0 -= excess;
    } else if amounts && excess <= AMOUNT_EXCESS_TWIPS {
        // 波括弧の見出しが最後の二行の間にあるセル（官報 1125）は、近い行間から順に詰める。
        for (before, _) in boxes.iter_mut().rev() {
            let taken = excess.min(*before);
            *before -= taken;
            excess -= taken;
        }
        if excess > 0 {
            return None;
        }
    } else {
        return None;
    }
    Some(boxes.into_iter().map(Some))
}

/// 金額の欄を持つセルの行間から詰めてよい、行の積み重ねのあふれの上限（twips）。
const AMOUNT_EXCESS_TWIPS: u32 = 120;

/// 原本の行boxが中央から半emを超えて離れ、上下罫線内に収まる一行の前余白を返す。
pub(super) fn single_line_vertical_spacing(
    cell: &Cell,
    borders: DocxCellBorders,
) -> Option<LineSpacing> {
    let [line] = cell.lines.as_slice() else {
        return None;
    };
    // ページで切れて続く表のセルは、切れた側の辺が無い（官報 1218）。
    if !borders.top && !borders.bottom {
        return None;
    }
    let height = structured_line_max_font_size(line);
    let gap = cell.top - line.top_y;
    let capacity = cell.top - cell.bottom;
    // fontの原本外接枠とWordの行boxには差がある。中央に近い場合は従来の中央揃えを使う。
    let centered_gap = (capacity - height) * 0.5;
    if gap < 0. || (centered_gap - gap).abs() <= height * 0.5 {
        return None;
    }
    // 上下の罫線幅は1/8pt。セルの内側から見た半幅ぶんをそれぞれ予約する。
    let size = |drawn: bool, side: usize| {
        if drawn {
            borders.source_side_sizes[side].unwrap_or(borders.size_eighths_pt)
        } else {
            0
        }
    };
    let sides = size(borders.top, 0) + size(borders.bottom, 2);
    let border_twips = (sides as u64 * 5).div_ceil(4);
    let capacity = u64::try_from(pdf_points_to_twips(capacity)?).ok()?;
    let inner = capacity.checked_sub(border_twips)?;
    let (before, height) = line_spacings_with_capacity(cell, inner).next().flatten()?;
    native_line_pitch::spacing_twips(height, before, 0)
}

/// style対応を確認済みの一行だけ、既存段落を作り直さず水平原点の相対量を返す。
pub(super) fn single_line_horizontal_indent(cell: &Cell) -> Option<i32> {
    if cell.lines.len() != 1 || cell.single_line_runs.is_empty() {
        return None;
    }
    let line = &cell.lines[0];
    if !line.right_x.is_finite() || line.right_x > cell.right || line.right_x < line.left_x {
        return None;
    }
    pdf_points_to_indent_twips(line.left_x - cell.left)
}

/// Wordが罫線中心より内側に確保する左右半幅を引き、原本一行に必要な幅を残す。
pub(super) fn single_line_fitted_indent(cell: &Cell, model: &DocxTableCellModel) -> Option<i32> {
    let indent = single_line_horizontal_indent(cell)?;
    let Some(fitted) = indent_inside_cell_rules(cell, model, indent as usize) else {
        return Some(match (model.width_twips, cell.lines.first()) {
            (Some(width), Some(line)) => indent_leaving_end_room(indent, width, line),
            _ => indent,
        });
    };
    i32::try_from(fitted).ok()
}

/// 和文の字は字面より広い 1 字分を送る。原本でセルの右端の近くまで組んだ和文の行（官報 0624 の
/// 「その他の資産合計」：字面 62.96pt、8 字で 64pt を 65pt のセルの左から 1.05pt の所に組む）は、
/// 原本の左の空きを保つと最後の字が折り返し、行の高さの外へ隠れる。和文の字の送りの和と行末の
/// 1pt がセルに収まるよう、左の空き `indent`（twips）から引く。字面が送りより広い行は変えない。
fn indent_leaving_end_room(indent: i32, width_twips: usize, line: &StructuredTextLine) -> i32 {
    let (Some(run), Ok(width)) = (line.runs.first(), i32::try_from(width_twips)) else {
        return indent;
    };
    let ink = line.right_x - line.left_x;
    let wide = line
        .text
        .trim_end()
        .chars()
        .filter(|ch| *ch as u32 >= 0x2E80)
        .count();
    let advance = wide as f32 * run.style.font_size;
    if advance <= ink {
        return indent;
    }
    indent.min((width - (advance * 20.0).ceil() as i32 - 20).max(0))
}

/// 書式と幅が確認済みで、罫線の占める分だけ詰めれば収まる一行を補正する。
fn indent_inside_cell_rules(
    cell: &Cell,
    model: &DocxTableCellModel,
    indent: usize,
) -> Option<usize> {
    let borders = model.borders?;
    let rule_size = |present, edge: usize| {
        if present {
            borders.source_side_sizes[edge].unwrap_or(borders.size_eighths_pt)
        } else {
            0
        }
    };
    // 1/8ptをtwipに直し、セル内へ入る左右の半幅を合計する。
    let rule_twips = ((rule_size(borders.left, 1) + rule_size(borders.right, 3)) * 5).div_ceil(4);
    if rule_twips == 0 {
        return None;
    }
    let line = cell.lines.first()?;
    let from = f64::from(line.left_x);
    let to = f64::from(line.right_x);
    let text_twips = ((to - from) * 20.).ceil() as usize;
    let available = model
        .width_twips?
        .checked_sub(rule_twips)?
        .checked_sub(text_twips)?;
    let excess = indent.checked_sub(available)?;
    if excess == 0 || excess > rule_twips {
        return None;
    }
    line.runs
        .iter()
        .all(|run| {
            run.text.trim().is_empty()
                || (run.style.source_bounds.is_some()
                    && ((run.style.font_embedded && run.style.embedded_face.is_some())
                        || compatible_ascii_metrics(run, line, cell)))
        })
        .then_some(available)
}

#[cfg(test)]
#[path = "cell_amount_lines_tests.rs"]
mod cell_amount_lines_tests;

#[cfg(test)]
#[path = "native_table_merge_tests.rs"]
mod merged_tests;

/// 同じ原本の全体・部分候補で共通の空白font名を選び直さない。
#[cfg(test)]
#[test]
fn table_inference_selects_the_space_family_once() {
    let parsed = source_grid_selection_tests::source();
    SPACE_FAMILY_SELECTIONS.with(|count| count.set(0));
    let tables = infer_positioned_tables_from_pdf_graphics(&parsed);
    assert_eq!(tables.len(), 1);
    assert_eq!(SPACE_FAMILY_SELECTIONS.with(std::cell::Cell::get), 1);
}

#[path = "native_table_logical_rows.rs"]
mod logical_rows;

/// 原本の罫線を維持し、確認できた本文の反復行だけを編集可能なWord行へ分ける。
pub(super) fn refine_logical_rows(table: PositionedTable) -> PositionedTable {
    logical_rows::refine(table)
}

/// 別々に量子化する横辺・縦辺の端点差は1ptまで、高さは従来の半point以内でgridと照合する。
fn is_grid_border(graphic: &ParsedGraphicElement, xs: &[i32], ys: &[i32]) -> bool {
    let b = normalized_bounds(graphic.bounds);
    [b.x0, b.x1, b.y0, b.y1].iter().all(|v| v.is_finite())
        && is_horizontal_line(&b)
        && xs.iter().any(|x| (b.x0 - *x as f32).abs() <= 1.0)
        && xs.iter().any(|x| (b.x1 - *x as f32).abs() <= 1.0)
        && ys.iter().any(|y| (b.y0 - *y as f32).abs() <= 0.5)
}

#[cfg(test)]
mod cell_line_alignment_tests {
    use super::*;
    use std::io::{Cursor, Read};

    fn line(text: &str, left_x: f32, right_x: f32) -> StructuredTextLine {
        StructuredTextLine {
            top_y: 100.0,
            left_x,
            right_x,
            alignment: ParagraphAlignment::Left,
            runs: vec![StructuredTextRun {
                text: text.to_string(),
                style: Default::default(),
            }],
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
            text: text.to_string(),
        }
    }

    /// 原本に読み一行分の空きがあるときだけ、ルビが占める高さを段落前余白から引く。子表や
    /// 浮かせた表のセルも同じ（官報 0894 の子表の「小葉の鋸歯」）。
    #[test]
    fn positioned_ruby_reuses_the_space_above_its_source_line() {
        let annotated = format!(
            "{}東京{}とうきょう{}",
            ruby::ANCHOR,
            ruby::SEPARATOR,
            ruby::TERMINATOR
        );
        let at = |text, top_y| {
            let mut line = line(text, 15.0, 50.0);
            line.top_y = top_y;
            line.runs[0].style.font_size = 8.0;
            line
        };
        let cell = Cell {
            background: None,
            left: 10.0,
            right: 100.0,
            top: 108.0,
            bottom: 52.0,
            lines: vec![
                at("表の本文", 108.0),
                at(&annotated, 95.0),
                at(&annotated, 85.0),
                at("次の本文", 72.0),
            ],
            single_line_runs: Vec::new(),
            fallback_runs: Vec::new(),
            logical_row_right_anchor: None,
            source_tabs: None,
            fitted_source_width: None,
            closes_at_tier_edge: false,
            on_vertical_page: false,
        };
        let native = table_cell(&cell, None, true).unwrap();
        let table = Table::new(vec![TableRow::new(vec![native])]);
        let bytes = pack_docx_to_bytes(Docx::new().add_table(table), &[]).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        zip.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        for (before, rule) in [(20, "atLeast"), (40, "atLeast"), (100, "exact")] {
            let spacing = format!(
                r#"<w:spacing w:before="{before}" w:after="0" w:line="160" w:lineRule="{rule}""#
            );
            assert!(xml.contains(&spacing), "missing {spacing}: {xml}");
        }
        assert_eq!(xml.matches("<w:ruby>").count(), 2);
    }

    /// 子表の前後に原本の位置で置く行も、読みの行の高さを原本の行間から引く（官報 0420 の
    /// 「組換え帯状疱疹ワクチン」）。引かないと読みの分だけ行が下がり、枠が用紙の下へ出る。
    #[test]
    fn caption_ruby_reuses_the_space_above_its_source_line() {
        let annotated = format!(
            "{}疱疹{}ほうしん{}",
            ruby::ANCHOR,
            ruby::SEPARATOR,
            ruby::TERMINATOR
        );
        let at = |text: &str, top_y| {
            let mut line = line(text, 15.0, 50.0);
            line.top_y = top_y;
            line.runs[0].style.font_size = 8.0;
            line
        };
        let lines = [at("（略）", 100.0), at(&annotated, 85.0)];
        let refs = lines.iter().collect::<Vec<_>>();
        let paragraphs = positioned_caption_paragraphs(&refs, 10.0, 100.0, None).unwrap();
        let docx = paragraphs
            .into_iter()
            .fold(Docx::new(), |docx, paragraph| docx.add_paragraph(paragraph));
        let bytes = pack_docx_to_bytes(docx, &[]).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        zip.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        // 原本の行間 7pt（140 twip）から読みの 4pt（80 twip）を引く。
        assert!(xml.contains(r#"<w:spacing w:before="60""#), "{xml}");
        assert!(!xml.contains(r#"<w:spacing w:before="140""#), "{xml}");
    }

    /// セルの最初の行の読みも、行の上の空きに収める（官報 0062 の「愛花」）。引かないと、行が読みの
    /// 分だけ下がる。
    #[test]
    fn ruby_on_the_first_line_of_a_cell_reuses_the_space_above() {
        let annotated = format!(
            "{}愛花{}あいか{}",
            ruby::ANCHOR,
            ruby::SEPARATOR,
            ruby::TERMINATOR
        );
        let mut first = line(&annotated, 14.0, 40.0);
        first.runs[0].style.font_size = 8.0;
        let cell = Cell {
            background: None,
            left: 10.0,
            right: 80.0,
            top: 100.0,
            bottom: 60.0,
            lines: vec![first],
            single_line_runs: Vec::new(),
            fallback_runs: Vec::new(),
            logical_row_right_anchor: None,
            source_tabs: None,
            fitted_source_width: None,
            closes_at_tier_edge: false,
            on_vertical_page: true,
        };
        let native = positioned_cell(&cell, [Some((156, 160))].into_iter()).unwrap();
        let table = Table::new(vec![TableRow::new(vec![native])]);
        let xml = String::from_utf8(docx_rs::BuildXML::build(&table)).unwrap();
        assert!(xml.contains(r#"w:before="76""#), "{xml}");
    }

    /// 右に寄った金額は、原本の右の余白で右寄せにする（官報 0769 の「259」）。左に寄った
    /// 数字や字の混ざる行は字下げのまま。
    #[test]
    fn right_side_amounts_are_right_aligned() {
        assert_eq!(
            numeric_right_indent(&line("259", 190.0, 202.0), 166.0, 204.0),
            Some(40)
        );
        assert_eq!(
            numeric_right_indent(&line("△1,200", 180.0, 202.0), 166.0, 204.0),
            Some(40)
        );
        assert_eq!(
            numeric_right_indent(&line("259", 168.0, 180.0), 166.0, 204.0),
            None
        );
        assert_eq!(
            numeric_right_indent(&line("259円", 190.0, 202.0), 166.0, 204.0),
            None
        );
    }

    /// 括弧付きの会計金額も、原本で右に揃うときはセル内の右端を保つ。
    #[test]
    fn parenthesized_amounts_keep_their_right_anchor() {
        assert_eq!(
            numeric_right_indent(&line("(464,258)", 170.0, 202.0), 152.0, 204.0),
            Some(40)
        );
        assert_eq!(
            numeric_right_indent(&line("（464,258）", 170.0, 202.0), 152.0, 204.0),
            Some(40)
        );
        assert_eq!(
            numeric_right_indent(&line("(464,258", 170.0, 202.0), 152.0, 204.0),
            None
        );
    }

    /// 見出しの左右の括弧は、中央の和文を均等配置するための空白と区別する。
    #[test]
    fn parenthesized_spaced_labels_keep_one_source_line() {
        let label = line("(う ち 当 期 純 損 失) ", 75.0, 131.0);
        assert_eq!(distributed_indents(&label, 70.0, 135.0), Some((100, 80)));
        assert_eq!(without_spaces(&label.runs)[0].text, "(うち当期純損失)");
    }

    /// 字の間を空けて割り付けた見出しは、空白を落として原本の範囲に均等割りで組む
    /// （官報 0333 の「流 動 資 産」）。
    #[test]
    fn spaced_labels_are_distributed_over_their_source_extent() {
        let label = line("流 動 資 産 ", 72.75, 160.75);
        assert_eq!(distributed_indents(&label, 70.0, 172.0), Some((55, 225)));
        assert_eq!(
            distributed_indents(&line("投資その他の資産", 80.0, 144.0), 70.0, 172.0),
            None
        );
        assert_eq!(
            distributed_indents(&line("合計 額", 80.0, 144.0), 70.0, 172.0),
            None
        );
        let mut spaced = label.runs.clone();
        spaced[0].style.source_spacing = Some(160);
        spaced[0].style.spread_spacing = Some(160);
        let runs = without_spaces(&spaced);
        assert_eq!(runs[0].text, "流動資産");
        assert_eq!(runs[0].style.source_spacing, None);
        assert_eq!(runs[0].style.spread_spacing, None);
    }

    /// 縦書きのページの対照表の見出しは、字の間の空きを全角の空白で持つ（官報 0141 の
    /// 「改　正　後」）。半角の空白と同じく、空白を落として原本の範囲に均等割りで組む。
    #[test]
    fn ideographic_spaced_labels_are_distributed_over_their_source_extent() {
        let label = line("改\u{3000}正\u{3000}後", 227.6, 266.9);
        assert_eq!(distributed_indents(&label, 70.0, 425.0), Some((3152, 3162)));
        assert_eq!(without_spaces(&label.runs)[0].text, "改正後");
    }

    /// 見出しの中黒だけが明朝で、前後の字がゴシックなら、中黒も前後の字のフォントで組む（官報 0762・
    /// 1184）。前後のフォントが違う中黒と、
    /// 表の小さい字の中黒は変えない。
    #[test]
    fn a_middle_dot_takes_the_font_of_the_label() {
        let (gothic, mincho) = ("DFHSGothicRPro6N-W5", "DFHSMinchoRPro6N-W3");
        let run = |text: &str, font: &str, weight: u16| {
            let mut run = line(text, 120.4, 260.4).runs.remove(0);
            run.style.font_name = Some(font.into());
            run.style.font_weight = Some(weight);
            run.style.font_size = 14.0;
            run
        };
        let dot = run("・", mincho, 300);
        let label = [
            run("府令", gothic, 500),
            dot.clone(),
            run("省令", gothic, 500),
        ];
        let runs = with_label_font_dots(&label);
        assert_eq!(runs.len(), 3);
        assert!(runs.iter().all(|run| run.style == label[0].style));
        let mixed = [
            run("府令", gothic, 500),
            dot.clone(),
            run("省令", mincho, 300),
        ];
        assert_eq!(with_label_font_dots(&mixed)[1], dot);
        let mut small = label.clone();
        for run in &mut small {
            run.style.font_size = 8.0;
        }
        assert_eq!(with_label_font_dots(&small), small);
    }

    /// 中黒の前後は字の間より狭く、空白を持たない（官報 0762 の帯の見出し「府　令・省　令」）。
    /// 中黒も 1 字と数えて均等割りで組む。空きの無い「資産・負債」や「令・省」は割り付けない。
    #[test]
    fn labels_joined_by_a_middle_dot_are_distributed() {
        let label = line("府\u{3000}令・省\u{3000}令", 120.4, 260.4);
        assert_eq!(distributed_indents(&label, 70.0, 310.0), Some((1008, 992)));
        assert_eq!(without_spaces(&label.runs)[0].text, "府令・省令");
        for text in ["令・省", "資産・負債", "資産・負 債"] {
            assert_eq!(
                distributed_indents(&line(text, 80.0, 144.0), 70.0, 172.0),
                None
            );
        }
    }
}

#[cfg(test)]
mod condensed_line_tests {
    use super::*;

    /// 指定した原本文字と字面の幅をもつ縦書きの行を作る。
    fn line(text: &str, width: f32) -> StructuredTextLine {
        StructuredTextLine {
            top_y: 200.0,
            left_x: 100.0,
            right_x: 100.0 + width,
            alignment: ParagraphAlignment::Left,
            runs: vec![StructuredTextRun {
                text: text.into(),
                style: StructuredTextStyle {
                    font_size: 8.0,
                    ..StructuredTextStyle::default()
                },
            }],
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
            text: text.into(),
        }
    }

    /// 約物を半角に詰めた原本の行（官報 0498 の縦書きの表）は、全角で送った長さとの差を字間で
    /// 詰める。全角で送っても原本の長さに収まる行は詰めない。
    #[test]
    fn lines_set_with_half_width_punctuation_are_condensed_to_the_source_width() {
        // 17 字を全角で送ると 136pt、原本の字面は 112.68pt、セルの残り幅は 116.75pt。
        let runs = condensed_to_source(&line("「呉市Ａ」、「東広島市」、「福山交", 112.68), 216.75)
            .unwrap();
        assert_eq!(runs[0].style.source_spacing, Some(-28));
        assert!(condensed_to_source(&line("法令の本文語", 48.0), 219.0).is_none());
    }

    /// 座標の行と、全角で送ってもセルに収まる単独の読点の行は詰めない。
    #[test]
    fn source_condensing_skips_coordinates_and_lines_that_fit() {
        assert!(condensed_to_source(&line("137°55′10.4971″", 55.0), 219.0).is_none());
        assert!(condensed_to_source(&line("東の町、西の町", 48.0), 219.0).is_none());
    }

    /// 縦中横の数字（官報 0077 の「1086」）は全角 1 字と数えて、読点を詰めた原本の長さに収める。
    #[test]
    fn tate_chu_yoko_numbers_count_as_one_em() {
        let text = "\u{FDD0}1098\u{FDD1}、\u{FDD0}1099\u{FDD1}、\u{FDD0}1101\u{FDD1}から\u{FDD0}1103\u{FDD1}まで、";
        // 4 つの数字と 7 字で 11 字分（88pt）。読点 3 つを半角に詰めた原本は 76pt。
        let runs = condensed_to_source(&line(text, 76.0), 178.0).unwrap();
        assert_eq!(runs[0].style.source_spacing, Some(-22));
    }

    /// 行末の追い込みで単独の読点を半角に詰めた行（官報 0315：28 字を 27 字分の欄に組む）は、
    /// 約物の連なりが無くても原本の長さに詰める。約物の無い行は詰めない。
    #[test]
    fn lone_commas_squeezed_at_the_line_end_are_condensed() {
        let text = "市、東京都武蔵村山市、神奈川県南足柄市、神奈川県綾瀬市、";
        // 28 字を全角で送ると 224pt、原本の字面は 218.72pt、セルの残り幅は 219.47pt。
        let runs = condensed_to_source(&line(text, 218.72), 319.47).unwrap();
        assert_eq!(runs[0].style.source_spacing, Some(-4));
        let plain = "市東京都武蔵村山市東神奈川県南足柄市東神奈川県綾瀬市東東";
        assert!(condensed_to_source(&line(plain, 218.72), 319.47).is_none());
    }

    /// 原本の字面から求めた調整が通常の約物詰めより弱ければ、従来の詰めを使う。
    #[test]
    fn source_condensing_does_not_weaken_existing_punctuation_spacing() {
        assert!(
            condensed_to_source(&line("「呉市Ａ」、「東広島市」、「福山交", 130.0), 219.0)
                .is_none()
        );
    }

    /// セルの左揃えの行は、終わりの字下げを 1 字分と和欧文の境目ごとの四分アキだけ負にして
    /// 折り返さない。右揃えの行と、終わりの字下げを持つ行は変えない。
    #[test]
    fn cell_lines_get_end_slack_for_one_em_and_their_script_boundaries() {
        let indent = |paragraph: Paragraph| paragraph.property.indent.map(|indent| indent.end);
        let plain = line("埼玉県ふじみ野市、埼玉県伊奈町、", 128.0);
        assert_eq!(
            indent(with_line_end_slack(Paragraph::new(), &plain)),
            Some(Some(-160))
        );
        // 「2の」「、0」「3の」の 3 か所。
        let source = line("0140102の項、0140103の項、", 96.0);
        assert_eq!(script_boundaries(&source.text), 3);
        assert_eq!(
            indent(with_line_end_slack(Paragraph::new(), &source)),
            Some(Some(-280))
        );
        let tate = line("\u{FDD0}1098\u{FDD1}、\u{FDD0}1099\u{FDD1}、", 32.0);
        assert_eq!(
            indent(with_line_end_slack(Paragraph::new(), &tate)),
            Some(Some(-160))
        );
        let kept = Paragraph::new().indent(Some(85), None, Some(40), None);
        assert_eq!(indent(with_line_end_slack(kept, &source)), Some(Some(40)));
        let right = Paragraph::new().align(AlignmentType::Right);
        assert_eq!(indent(with_line_end_slack(right, &source)), None);
    }

    /// 官報 0215：原本で「法人税、住民税及び」と「事業税」の 2 行に折り返したセルの段落は、
    /// 原本の行の変わり目で改行する。描画側の折り返しに任せると、行の終わりの余裕で 1 行目に
    /// 「業」まで入り、セルの端で切れる。
    #[test]
    fn cell_paragraphs_break_where_the_source_line_wraps() {
        let rect = |x0, y0, x1, y1| Some(ParsedBounds { x0, y0, x1, y1 });
        let runs = [
            StructuredTextRun {
                text: "法人税、住民税及び".into(),
                style: StructuredTextStyle {
                    source_rect: rect(442.83, 82.818, 498.4272, 88.518),
                    ..StructuredTextStyle::default()
                },
            },
            StructuredTextRun {
                text: "事業税".into(),
                style: StructuredTextStyle {
                    source_rect: rect(442.734, 76.842, 460.7424, 82.344),
                    ..StructuredTextStyle::default()
                },
            },
        ];
        let xml =
            String::from_utf8(docx_rs::BuildXML::build(&cell_line_paragraph(&runs, None))).unwrap();
        let wrap = xml.find("<w:br").expect("source line break");
        assert!(
            xml.find("及び").unwrap() < wrap && wrap < xml.find("事業税").unwrap(),
            "{xml}"
        );
    }

    /// 官報 0534：子表の上下に原本の位置で置くセルの行も、1 行を 1 段落にした行なので、
    /// 和欧文の境目の空きで最後の字が折り返さないよう、終わりの字下げを負にする。
    #[test]
    fn lines_around_a_nested_table_get_end_slack() {
        let source = line(
            "基本法（平成26年法律第104号）第25条第１項第２号に掲げられたサイバー",
            300.0,
        );
        let paragraphs =
            positioned_caption_paragraphs(&[&source], 0.0, source.top_y, None).unwrap();
        let end = paragraphs[0]
            .property
            .indent
            .as_ref()
            .and_then(|indent| indent.end);
        // 1 字と、「成2」「6年」「第1」「4号」「第2」「5条」の 6 か所の四分アキ。
        assert_eq!(end, Some(-400));
    }

    /// 従来の約物詰めでセル内に収まる表示行の字間は変えない。
    #[test]
    fn source_condensing_only_changes_lines_that_overflow_after_normal_spacing() {
        let measured = line("「呉市Ａ」、「東広島市」、「福山交", 112.0);
        assert!(condensed_to_source(&measured, 222.0).is_none());
        assert!(condensed_to_source(&measured, 219.0).is_none());
        assert!(condensed_to_source(&measured, 215.0).is_some());
    }
}

#[cfg(test)]
mod vertical_nested_text_tests {
    use super::*;

    fn run(text: &str, x0: f32, y0: f32) -> StructuredTextRun {
        StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_size: 8.0,
                source_rect: Some(ParsedBounds {
                    x0,
                    y0,
                    x1: x0 + 8.0,
                    y1: y0 + 8.0,
                }),
                ..StructuredTextStyle::default()
            },
        }
    }

    fn child() -> PositionedTable {
        PositionedTable {
            page: 0,
            bounds: ParsedBounds {
                x0: 100.,
                y0: 100.,
                x1: 200.,
                y1: 200.,
            },
            stroke_width: 0.5,
            font_name: None,
            font_embedded: false,
            embedded_face: None,
            font_size: Some(8.),
            column_widths_twips: vec![1000; 2],
            source_rule_grid: None,
            row_heights_twips: vec![2000.],
            legacy_source_grid_row_heights: None,
            source_row_heights_twips: None,
            table: OcrTable::new(vec![vec!["略".into(), "新設".into()]]),
            cell_underlines: vec![vec![None; 2]],
            cell_alignments: vec![vec![ParagraphAlignment::Left; 2]],
            plain_source_grid: false,
            row_heights_are_minimums: false,
            docx_table: None,
            native_cells: vec![vec![None; 2]],
            source_cell_runs: Vec::new(),
            nested_tables: Vec::new(),
            tier_cut_edges: [None; 2],
            vertical_notice: None,
        }
    }

    /// 字の無いセルは表の既定の上余白を持たない。Word と LibreOffice は行の中の最大の上余白を
    /// 行の全部のセルに使うので、余白が残ると同じ行の字が下がり、行の下で切れる（官報 0330 の
    /// 「賞与引当金」の行）。
    #[test]
    fn blank_cells_do_not_push_down_the_text_in_their_row() {
        use docx_rs::BuildXML;
        let mut table = child();
        table.table = OcrTable::new(vec![vec!["賞与引当金".into(), String::new()]]);
        let output = docx_table_from_structured_table(&table, 100., TablePlacement::Inline);
        let xml = String::from_utf8(output.build()).unwrap();
        let blank = xml.rsplit("<w:tc>").next().unwrap();
        assert!(blank.contains(r#"<w:tcMar><w:top w:w="0""#), "{blank}");
    }

    /// 縦書きのページの字は正立baselineを持たない（官報 1096 の対照表）。原本の字の矩形で
    /// 子表の字を除き、親セルに子表の本文を重ねて出さない。
    #[test]
    fn landscape_nested_tables_claim_vertical_source_text() {
        let cell = Cell {
            background: None,
            left: 50.,
            right: 250.,
            top: 260.,
            bottom: 50.,
            lines: Vec::new(),
            single_line_runs: vec![
                run("別表", 220., 230.),
                run("略", 120., 150.),
                // 字の矩形が子表の罫線を越えても、中心が子表の中にあれば子表の字とみる。
                run("新設", 196., 150.),
            ],
            fallback_runs: Vec::new(),
            logical_row_right_anchor: None,
            source_tabs: None,
            fitted_source_width: None,
            closes_at_tier_edge: false,
            on_vertical_page: true,
        };
        let child = child();
        assert_eq!(
            text_outside_nested_tables(&cell, &[&child], true).as_deref(),
            Some("別表")
        );
        assert_eq!(text_outside_nested_tables(&cell, &[&child], false), None);
    }

    /// 縦書きのページの対照表の子表は、行の高さが分からなくても、セルに収まるなら原本の左端
    /// （用紙の上では親の罫線から下がった位置）に置く。セルからはみ出る子表と横書きのページの
    /// 子表は動かさない（官報 0111・0776）。
    #[test]
    fn a_nested_table_on_a_vertical_page_keeps_its_inset() {
        use docx_rs::BuildXML;
        let xml = |right: f32, vertical: bool| {
            let mut parent = child();
            parent.bounds = ParsedBounds {
                x0: 50.,
                y0: 50.,
                x1: right,
                y1: 260.,
            };
            parent.column_widths_twips = vec![(20. * (right - 50.)) as usize];
            parent.row_heights_twips = Vec::new();
            parent.table = OcrTable::new(vec![vec![String::new()]]);
            parent.cell_underlines = vec![vec![None]];
            parent.cell_alignments = vec![vec![ParagraphAlignment::Left]];
            parent.native_cells = vec![vec![Some(Cell {
                background: None,
                left: 50.,
                right,
                top: 260.,
                bottom: 50.,
                lines: vec![StructuredTextLine {
                    top_y: 150.,
                    left_x: 110.,
                    right_x: 190.,
                    alignment: ParagraphAlignment::Left,
                    runs: vec![run("略新設", 110., 150.)],
                    split_from_row: false,
                    text: "略新設".into(),
                    tab_baseline: None,
                    algorithm_marker_baseline: None,
                }],
                single_line_runs: Vec::new(),
                fallback_runs: Vec::new(),
                logical_row_right_anchor: None,
                source_tabs: None,
                fitted_source_width: None,
                closes_at_tier_edge: false,
                on_vertical_page: vertical,
            })]];
            parent.nested_tables = vec![child()];
            let table = docx_table_from_structured_table(&parent, 50., TablePlacement::Inline);
            let xml = String::from_utf8(table.build()).unwrap();
            xml.rsplit("<w:tbl>").next().unwrap().to_string()
        };
        let inset = r#"<w:tblInd w:w="1000""#;
        assert!(xml(250., true).contains(inset));
        assert!(!xml(190., true).contains(inset));
        assert!(!xml(250., false).contains(inset));
    }

    /// 行の終わりの余裕に入る行は長すぎず、原本が約物を詰めた行は長すぎる（官報 0498）。
    #[test]
    fn a_line_past_the_cell_and_its_slack_is_overlong() {
        let cell = |text: &str| Cell {
            background: None,
            left: 100.,
            right: 180.,
            top: 260.,
            bottom: 50.,
            lines: vec![StructuredTextLine {
                top_y: 150.,
                left_x: 104.,
                right_x: 178.,
                alignment: ParagraphAlignment::Left,
                runs: vec![run(text, 104., 150.)],
                split_from_row: false,
                text: text.into(),
                tab_baseline: None,
                algorithm_marker_baseline: None,
            }],
            single_line_runs: Vec::new(),
            fallback_runs: Vec::new(),
            logical_row_right_anchor: None,
            source_tabs: None,
            fitted_source_width: None,
            closes_at_tier_edge: false,
            on_vertical_page: true,
        };
        assert!(!has_overlong_line(&cell("「福山交通圏」、「")));
        assert!(!has_overlong_line(&cell("2026年10月1日から")));
        assert!(has_overlong_line(&cell("「呉市」、「津山市」、「")));
        // 約物を詰めると、行の終わりの約物の空きまででセルに収まる。
        assert!(!has_overlong_line(&cell("「呉市」、「津山市」、")));
    }
}
