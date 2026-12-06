//! 罫線のない二列の会計表で、原本の金額揃えと分離した符号を保持する。
use super::*;

/// 罫線でなく繰り返す原本座標で照合する、二つの列原点の許容差。
const COLUMN_TOLERANCE: f32 = 2.;

/// 摘要と金額を描いた原本行。独立した符号は金額に付く。
struct Row<'a, 'source> {
    /// 摘要のセル。
    label: &'a TextGridCell<'source>,
    /// 金額セルの最初に別々に置かれた符号。
    sign: Option<&'a TextGridCell<'source>>,
    /// 元の金額（または見出し）のセル。
    value: &'a TextGridCell<'source>,
}

/// 左右の字面と金額の揃えを再現できる会計表だけを採用する。
pub(super) fn infer(
    parsed: &ParsedDocument,
    page: usize,
    cells: &[Vec<TextGridCell<'_>>],
) -> Option<PositionedTable> {
    let sign_count = cells
        .iter()
        .filter(|cells| matches!(cells.as_slice(), [_, sign, _] if detached_sign(&sign.text)))
        .take(2)
        .count();
    if sign_count == 1 {
        return None;
    }
    let mut rows = cells
        .iter()
        .map(|cells| Row::from_cells(cells))
        .collect::<Option<Vec<_>>>()?;
    rows.sort_by(|a, b| b.label.y1.total_cmp(&a.label.y1));
    let header = usize::from(!rows.first()?.has_amount());
    let body = rows.get(header..)?;
    let left = rows.iter().map(|row| row.label.x0).min_by(f32::total_cmp)?;
    let mut value_left = if sign_count == 0 {
        rows.iter().map(|row| row.value.x0).min_by(f32::total_cmp)?
    } else {
        body.iter()
            .filter_map(|row| row.sign.map(|sign| sign.x0))
            .min_by(f32::total_cmp)?
    };
    let right_aligned =
        verified_value_alignment(body)? == ParagraphAlignment::Right && sign_count == 0;
    if !verified_columns(&rows, left, value_left) {
        return None;
    }
    let page_width = parsed
        .pages
        .iter()
        .find(|p| p.page_number == page)
        .map(|p| parsed_page_display_size_points(p).0)?;
    let row_bounds = rows.iter().map(Row::bounds).collect::<Vec<_>>();
    let mut right = value_left;
    let mut label_right = left;
    for (index, row) in rows.iter().enumerate() {
        let label_end = estimated_end(parsed, row.label)?;
        let value_end = estimated_end(parsed, row.value)?;
        if row.sign.is_some_and(|sign| {
            estimated_end(parsed, sign).is_none_or(|end| end + 0.05 >= row.value.x0)
        }) {
            return None;
        }
        if right_aligned && index >= header {
            // 右端を原本に揃えても、代替fontの字面全体が入る列幅を確保する。
            value_left = value_left.min(row.value.x1 - (value_end - row.value.x0) - 0.1);
        }
        label_right = label_right.max(label_end);
        right = right.max(value_end + 0.1);
    }
    if label_right >= value_left {
        return None;
    }
    let (top, bottom) = (row_bounds.first()?.y1, row_bounds.last()?.y0);
    if ![left, right, top, bottom, page_width]
        .iter()
        .all(|v| v.is_finite())
        || left < 0.
        || right > page_width
    {
        return None;
    }
    let widths = [value_left - left, right - value_left]
        .into_iter()
        .map(|width| pdf_points_to_twips(width).filter(|w| *w > 0))
        .collect::<Option<Vec<_>>>()?;
    let heights = row_bounds
        .iter()
        .enumerate()
        .map(|(i, bounds)| {
            let min_height = bounds.y1 - bounds.y0;
            let height = row_bounds
                .get(i + 1)
                .map_or(min_height, |next| bounds.y1 - next.y1);
            pdf_points_to_twips_f32(height).filter(|h| *h > 0. && height >= min_height)
        })
        .collect::<Option<Vec<_>>>()?;
    let mut logical_rows = Vec::with_capacity(rows.len());
    let mut styled_rows = Vec::with_capacity(rows.len());
    for (index, (row, bounds)) in rows.iter().zip(row_bounds).enumerate() {
        let label = &row.label.text;
        let value = row.sign.map_or_else(
            || row.value.text.clone(),
            |sign| format!("{}{}", sign.text, row.value.text),
        );
        let mut fragments =
            Vec::with_capacity(row.value.texts.len() + usize::from(row.sign.is_some()));
        if let Some(sign) = row.sign {
            fragments.extend_from_slice(&sign.texts);
        }
        fragments.extend_from_slice(&row.value.texts);
        let mut value_style = if right_aligned && index >= header {
            text_grid_cell_styles::right_aligned_cell(
                parsed,
                &fragments,
                &value,
                bounds.y1,
                right - row.value.x1,
            )?
        } else {
            text_grid_cell_styles::aligned_accounting_cell(
                parsed,
                &fragments,
                &value,
                bounds.y1,
                value_left,
                row.sign.map(|_| row.value.x0),
            )?
        };
        if row.has_amount() {
            value_style = text_grid_cell_styles::fit_accounting_amount(
                value_style,
                &row.value.texts,
                value_left,
            )?;
        }
        styled_rows.push(vec![
            text_grid_cell_styles::aligned_accounting_cell(
                parsed,
                &row.label.texts,
                label,
                bounds.y1,
                left,
                None,
            )?,
            value_style,
        ]);
        logical_rows.push(vec![label.clone(), value]);
    }
    let table = PositionedTable {
        page,
        bounds: ParsedBounds {
            x0: left,
            y0: bottom,
            x1: right,
            y1: top,
        },
        stroke_width: 0.,
        font_name: None,
        font_embedded: false,
        embedded_face: None,
        font_size: None,
        column_widths_twips: widths,
        source_rule_grid: None,
        row_heights_twips: heights,
        legacy_source_grid_row_heights: None,
        source_row_heights_twips: None,
        table: OcrTable::new(logical_rows),
        cell_underlines: Vec::new(),
        cell_alignments: Vec::new(),
        plain_source_grid: false,
        row_heights_are_minimums: false,
        docx_table: None,
        native_cells: Vec::new(),
        source_cell_runs: styled_rows,
        nested_tables: Vec::new(),
        tier_cut_edges: [None; 2],
        vertical_notice: None,
    };
    text_grid_ownership::preserves(parsed, &table).then_some(table)
}

impl<'a, 'source> Row<'a, 'source> {
    /// 摘要、任意の単独符号、金額の順であることを確認する。
    fn from_cells(cells: &'a [TextGridCell<'source>]) -> Option<Self> {
        let (label, sign, value) = match cells {
            [label, value] => (label, None, value),
            [label, sign, value]
                if detached_sign(&sign.text)
                    && sign.texts.len() == 1
                    && value.texts.len() == 1
                    && amount(&value.text) =>
            {
                (label, Some(sign), value)
            }
            _ => return None,
        };
        if cells.iter().any(|cell| {
            ![cell.x0, cell.x1, cell.y0, cell.y1]
                .iter()
                .all(|v| v.is_finite())
                || cell.x0 >= cell.x1
                || cell.y0 >= cell.y1
        }) {
            return None;
        }
        label
            .text
            .chars()
            .any(char::is_alphabetic)
            .then_some(Self { label, sign, value })
    }

    /// 金額と同じ断片内にある正負符号も、文字を変えずに認識する。
    fn has_amount(&self) -> bool {
        let text = self.value.text.as_str();
        amount(if self.sign.is_none() {
            text.strip_prefix(['-', '+', '−']).unwrap_or(text)
        } else {
            text
        })
    }

    /// 表の行に収める原本の字面の上下端。
    fn bounds(&self) -> ParsedBounds {
        ParsedBounds {
            x0: self.label.x0,
            x1: self.value.x1,
            y0: self.label.y0.min(self.value.y0),
            y1: self.label.y1.max(self.value.y1),
        }
    }
}

/// 金額の左右どちらに原本の列位置が繰り返すかを確認する。
fn verified_value_alignment(body: &[Row<'_, '_>]) -> Option<ParagraphAlignment> {
    let first = body.first()?;
    if body.len() < 3 || !body.iter().all(Row::has_amount) {
        return None;
    }
    if body
        .iter()
        .all(|row| (row.value.x0 - first.value.x0).abs() <= COLUMN_TOLERANCE)
    {
        Some(ParagraphAlignment::Left)
    } else if body
        .iter()
        .all(|row| (row.value.x1 - first.value.x1).abs() <= COLUMN_TOLERANCE)
    {
        Some(ParagraphAlignment::Right)
    } else {
        None
    }
}

/// 摘要と金額を分け、独立した符号は金額と同じ原本行でだけ扱う。
fn verified_columns(rows: &[Row<'_, '_>], left: f32, value_left: f32) -> bool {
    rows.iter().all(|row| {
        row.label.x0 - left <= COLUMN_TOLERANCE
            && row.value.x0 >= value_left
            && row.sign.is_none_or(|sign| {
                sign.x0 - value_left <= COLUMN_TOLERANCE
                    && (native_baseline::line_y(sign.texts[0])
                        - native_baseline::line_y(row.value.texts[0]))
                    .abs()
                        <= 1.
            })
    })
}

/// 金額の符号として扱う文字だけを、その原本の字形のまま認識する。
fn detached_sign(value: &str) -> bool {
    matches!(value, "-" | "+" | "−" | "△" | "▲")
}

/// 数字・桁区切り・小数点を含む金額を認識し、孤立した符号や説明は対象外にする。
fn amount(value: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit());
    let whole = match value.split_once('.') {
        Some((whole, fraction)) if digits(fraction) => whole,
        Some(_) => return false,
        None => value,
    };
    let mut groups = whole.split(',');
    let first = groups.next().unwrap_or_default();
    digits(first)
        && (!whole.contains(',') || first.len() <= 3)
        && groups.all(|group| group.len() == 3 && digits(group))
}

/// Wordの標準代替fontで、セルやタブを越えない保守的な水平方向の到達位置を返す。
fn estimated_end(parsed: &ParsedDocument, cell: &TextGridCell<'_>) -> Option<f32> {
    let name = cell.texts.first()?.font_name.as_deref()?;
    if let Some(font) = parsed
        .embedded_fonts
        .iter()
        .find(|font| font.font_name == name)
    {
        return embedded_end(cell, font);
    }
    let size = cell.texts.iter().try_fold(0_f32, |max_size, text| {
        let name = text.font_name.as_deref()?;
        if parsed
            .embedded_fonts
            .iter()
            .any(|font| font.font_name == name)
        {
            return None;
        }
        let em = match name {
            // Courier Newの等幅600/1000emにfont unitの丸め余地を持たせる。
            "Courier" | "Courier-Bold" | "Courier-Oblique" | "Courier-BoldOblique" => 0.61,
            "Helvetica"
            | "Helvetica-Bold"
            | "Helvetica-Oblique"
            | "Helvetica-BoldOblique"
            | "Times-Roman"
            | "Times-Bold"
            | "Times-Italic"
            | "Times-BoldItalic" => 1.,
            _ => return None,
        };
        (text.font_size.is_finite()
            && text.font_size > 0.
            && text
                .text
                .chars()
                .all(|c| c.is_ascii_graphic() || c == ' ' || c == '−'))
        .then_some(max_size.max(text.font_size * em))
    })?;
    Some(
        cell.x1
            .max(cell.x0 + size * cell.text.chars().count() as f32),
    )
}

/// 同じ埋め込みfaceのcmapとadvanceから、和文摘要や三角符号の到達位置を確認する。
fn embedded_end(cell: &TextGridCell<'_>, font: &ParsedEmbeddedFont) -> Option<f32> {
    let size = cell.texts.iter().try_fold(0, |size, text| {
        if text.font_name.as_deref() != Some(font.font_name.as_str())
            || text.fill_stroke_width.is_some()
        {
            return None;
        }
        Some(size.max(pdf_font_size_to_half_points(text.font_size)?))
    })?;
    let advance = source_cell_tab_stops::simple_advance(&font.bytes, &cell.text)?;
    let end = cell.x0 + (advance * size as f64 / 2.) as f32;
    end.is_finite().then(|| cell.x1.max(end))
}

#[cfg(test)]
#[path = "accounting_triangle_tests.rs"]
mod triangle_tests;
