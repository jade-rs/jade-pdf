//! 調査月と公表日の四つの欄を、原本の実測文字と縦罫線から分離する。
use super::*;

/// 原本の単純cmapと実測前進幅で確認できる備考の小さい字詰めをWordへ渡す。
pub(crate) fn remark_spacing(
    parsed: &ParsedDocument,
    run: &StructuredTextRun,
    left: f32,
    right: f32,
) -> Option<i32> {
    let style = &run.style;
    if !run.text.starts_with('※')
        || !style.font_embedded
        || style.synthetic_separator
        || style.placement.is_some()
        || style.source_spacing.is_some()
    {
        return None;
    }
    let bounds = style.source_bounds?;
    if bounds.x0 < left || bounds.x1 > right || bounds.x1 <= bounds.x0 {
        return None;
    }
    let name = style.font_name.as_deref()?;
    let font = parsed
        .embedded_fonts
        .iter()
        .find(|font| font.font_name == name)?;
    let glyph_gaps = run
        .text
        .chars()
        .count()
        .checked_sub(1)
        .filter(|&gaps| gaps > 0)?;
    let size = pdf_font_size_to_half_points(style.font_size)? as f64 * 0.5;
    let nominal = source_cell_tab_stops::simple_advance(&font.bytes, &run.text)? * size;
    let width = f64::from(bounds.x1) - f64::from(bounds.x0);
    let spacing = ((width - nominal) * 20.0 / glyph_gaps as f64).round();
    (-size * 2.0..=-1.0)
        .contains(&spacing)
        .then_some(spacing as i32)
}

/// 原本に公表予定の列名が揃うページだけで、欠けた交差罫線を検討する。
pub(crate) fn has_source_heading(
    source: &native_table_text::TableTextSource<'_>,
    page: usize,
) -> bool {
    source.nonempty_texts(page).any(|owner| {
        heading_text(&owner.text)
            && source
                .measured_fragments(owner)
                .is_some_and(|parts| parts.len() >= 4)
    })
}

/// 空白を挟んだ一つの原本文字列から、四つの列名を確認する。
fn heading_text(text: &str) -> bool {
    text.len() <= 72
        && text
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .eq("調査月公表日調査月公表日".chars())
}

/// 同じ表の見出しで所属を確かめ、四つの日付欄と任意の備考欄を取り出す。
pub(super) fn cells(
    source: &native_table_text::TableTextSource<'_>,
    spacing: &SourceCharacterSpacing,
    parts: &[ParsedTextElement],
    xs: &[i32],
    ys: &[i32],
) -> Option<Vec<ParsedTextElement>> {
    if source.parsed.text_elements.len() > 8192 {
        return None;
    }
    let first = parts.first()?;
    let row = row_index_for_y(first.baseline_y?, ys)?;
    if row == 0 {
        return None;
    }
    let fields = measured_fields(parts, xs, ys)?;
    if row == 1 {
        return headings(fields.iter().map(|field| field.text.as_str())).then_some(fields);
    }
    let [month, date, other_month, other_date, notes @ ..] = fields.as_slice() else {
        return None;
    };
    if ![month, other_month]
        .into_iter()
        .all(|field| survey_month(&field.text).is_some())
        || ![date, other_date]
            .into_iter()
            .all(|field| release_date(&field.text).is_some())
        || notes
            .iter()
            .any(|field| !field.text.trim_start().starts_with('※'))
    {
        return None;
    }
    source
        .nonempty_texts(first.page)
        .any(|owner| {
            heading_text(&owner.text)
                && owner.baseline_y.and_then(|y| row_index_for_y(y, ys)) == Some(1)
                && spacing
                    .measured_text_fragments(owner)
                    .and_then(|parts| measured_fields(parts, xs, ys))
                    .is_some_and(|fields| headings(fields.iter().map(|field| field.text.as_str())))
        })
        .then_some(fields)
}

/// 同じ基線で実測した字面だけを所属罫線の内側に戻す。
fn measured_fields(
    parts: &[ParsedTextElement],
    xs: &[i32],
    ys: &[i32],
) -> Option<Vec<ParsedTextElement>> {
    let first = parts.first()?;
    let baseline = first.baseline_y?;
    let row = row_index_for_y(baseline, ys)?;
    let mut fields: Vec<ParsedTextElement> = Vec::new();
    let mut space = false;
    for part in parts {
        if part.page != first.page
            || part.baseline_y != Some(baseline)
            || part.font_size != first.font_size
            || part.font_name != first.font_name
            || part.fill_color != first.fill_color
        {
            return None;
        }
        if part.text.trim().is_empty() {
            space = true;
            continue;
        }
        let col = source_numeric_table_pairs::column(part, xs)?;
        if row_index_for_y(part.bounds.y0, ys) != Some(row)
            || row_index_for_y(part.bounds.y1, ys) != Some(row)
        {
            return None;
        }
        if col + 1 == fields.len() {
            let field = fields.last_mut()?;
            if space
                && !field.text.ends_with(char::is_whitespace)
                && !part.text.starts_with(char::is_whitespace)
            {
                field.text.push(' ');
            }
            field.text.push_str(&part.text);
            field.bounds.x0 = field.bounds.x0.min(part.bounds.x0);
            field.bounds.x1 = field.bounds.x1.max(part.bounds.x1);
            field.bounds.y0 = field.bounds.y0.min(part.bounds.y0);
            field.bounds.y1 = field.bounds.y1.max(part.bounds.y1);
        } else if col == fields.len() {
            fields.push(part.clone());
        } else {
            return None;
        }
        space = false;
    }
    Some(fields)
}

/// 同じ日付欄の組が左右に並ぶ見出しを確認する。
pub(crate) fn headings<'a>(fields: impl Iterator<Item = &'a str>) -> bool {
    fields
        .map(str::trim)
        .eq(["調査月", "公表日", "調査月", "公表日"])
}

/// 表記を照合する間だけ全角数字と丸括弧を揃える。
fn normalized_date(value: &str) -> String {
    value
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .map(|ch| match ch {
            '０'..='９' => {
                char::from_u32(u32::from(ch) - u32::from('０') + u32::from('0')).unwrap()
            }
            '（' => '(',
            '）' => ')',
            _ => ch,
        })
        .collect()
}

/// 省略できる四桁の年を確認し、残りの月日を返す。
fn after_year(date: &str) -> Option<&str> {
    if let Some((year, rest)) = date.split_once('年') {
        (year.len() == 4 && year.bytes().all(|ch| ch.is_ascii_digit())).then_some(rest)
    } else {
        Some(date)
    }
}

/// 年月に「分」が付く調査月の書式を照合する。
pub(crate) fn survey_month(value: &str) -> Option<()> {
    let date = normalized_date(value);
    let date = date.strip_suffix('※').unwrap_or(&date);
    month(after_year(date.strip_suffix('分')?)?).map(|_| ())
}

/// 月日と括弧内の曜日を含む公表日の書式を照合する。
pub(crate) fn release_date(value: &str) -> Option<()> {
    let date = normalized_date(value);
    let (date, weekday) = date.strip_suffix(')')?.split_once('(')?;
    if !matches!(weekday, "月" | "火" | "水" | "木" | "金" | "土" | "日") {
        return None;
    }
    let (month_value, day) = after_year(date.strip_suffix('日')?)?.split_once('月')?;
    let month_value = month_value.parse::<u8>().ok()?;
    let day = day.parse::<u8>().ok()?;
    ((1..=12).contains(&month_value) && (1..=31).contains(&day)).then_some(())
}
