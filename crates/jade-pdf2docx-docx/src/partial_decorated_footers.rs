//! 単一spanの既知基線・連番・書式・原点がそろう先頭ページだけ、原文のままfooterへ移す。
use super::*;

/// 本文から移動する元の行と、別途確認した原本基線。
pub(super) struct Candidate {
    /// 元のsource page番号。
    pub(super) page: usize,
    /// 所有判定に使う未加工の行。clip後のtopも書き換えない。
    pub(super) line: StructuredTextLine,
    /// 明示水平書字と描画行列で確認した基線。従来経路は従来の原点計算を使う。
    pub(super) baseline: Option<f32>,
    /// 単一spanの一意な原本所有と既知基線から確認できた場合だけ保持する行高。
    pub(super) line_height: Option<i32>,
}

/// 一組の連番で固定する書式と原点。
struct Reference {
    /// 最初の原本番号。
    number: u32,
    /// 表示ページ幅。
    width: f32,
    /// 表示ページ高。
    height: f32,
    /// 原本基線。
    baseline: f32,
    /// ページ中央からの差。
    center_offset: f32,
    /// 実際にWordへ出力するrun書式。
    properties: Vec<u8>,
}

/// 最大32ページの全体を照合し、未知・途中欠番・別候補では一つも移動しない。
pub(super) fn select(parsed: &ParsedDocument, pages: &[StructuredTextPage]) -> Vec<Candidate> {
    recover(parsed, pages).unwrap_or_default()
}

/// 三つ以上の先頭連番と無番号の末尾だけを許し、全出現が確認できたときに返す。
fn recover(parsed: &ParsedDocument, pages: &[StructuredTextPage]) -> Option<Vec<Candidate>> {
    if !(3..=32).contains(&parsed.page_count)
        || pages.len() != parsed.page_count
        || parsed.pages.len() != parsed.page_count
        || parsed
            .pages
            .iter()
            .enumerate()
            .any(|(i, p)| p.page_number != i)
        || pages.iter().enumerate().any(|(i, p)| p.page != i)
        || pages
            .iter()
            .any(|p| source_prose_columns::has_dense_rows(parsed, p))
    {
        return None;
    }
    let mut reference: Option<Reference> = None;
    let mut result = Vec::new();
    let mut suffix = false;
    for (index, page) in pages.iter().enumerate() {
        let geometry = &parsed.pages[index];
        if geometry.rotation.rem_euclid(360) != 0 || parsed_page_size_twips(geometry).is_none() {
            return None;
        }
        let (width, height) = parsed_page_display_size_points(geometry);
        let mut matches = page.lines.iter().filter_map(|line| {
            number(&line.text)
                .filter(|_| in_footer_area(line, width, height))
                .map(|n| (line, n))
        });
        let Some((line, number)) = matches.next() else {
            if parsed.text_elements.iter().any(|text| {
                text.page == page.page
                    && number(&text.text).is_some()
                    && (!text.bounds.y1.is_finite() || text.bounds.y1 <= height * 0.06)
            }) {
                return None;
            }
            suffix = true;
            continue;
        };
        if suffix || matches.next().is_some() {
            return None;
        }
        let (baseline, line_height) = confirmed_baseline(parsed, page.page, line)?;
        let center_offset = (line.left_x + line.right_x) / 2. - width / 2.;
        let properties = docx_run_from_structured_run(&line.runs[0])
            .run_property
            .build();
        if let Some(first) = &reference {
            if first.number.checked_add(u32::try_from(index).ok()?) != Some(number)
                || first.properties != properties
                || (first.width - width).abs() > 0.05
                || (first.height - height).abs() > 0.05
                || (first.baseline - baseline).abs() > 0.1
                || (first.center_offset - center_offset).abs() > 0.5
            {
                return None;
            }
        } else {
            reference = Some(Reference {
                number,
                width,
                height,
                baseline,
                center_offset,
                properties,
            });
        }
        result.push(Candidate {
            page: page.page,
            line: line.clone(),
            baseline: Some(baseline),
            line_height,
        });
    }
    (result.len() >= 3).then_some(result)
}

/// 記号・空白・全角数字を正規化せず、ASCII hyphenで挟まれた正の整数だけを読む。
fn number(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('-')?.strip_suffix('-')?;
    if digits.is_empty()
        || digits.len() > 10
        || digits.starts_with('0')
        || !digits.bytes().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    digits.parse().ok()
}

/// 下端6%・中央付近の単一runに限定し、未知寸法や大きな本文を候補にしない。
fn in_footer_area(line: &StructuredTextLine, width: f32, height: f32) -> bool {
    let em = structured_line_max_font_size(line);
    [width, height, em, line.top_y, line.left_x, line.right_x]
        .iter()
        .all(|v| v.is_finite())
        && width > 0.
        && height > 0.
        && em > 0.
        && em <= 32.
        && line.runs.len() == 1
        && line.runs[0].text == line.text
        && line.alignment == ParagraphAlignment::Center
        && line.top_y > em
        && line.top_y <= height * 0.06
        && line.left_x >= 0.
        && line.left_x < line.right_x
        && line.right_x <= width
        && ((line.left_x + line.right_x) / 2. - width / 2.).abs() <= em
}

/// 元の単一spanへの一意な所属と正立基線を確認し、別の塗りや同じ高さの本文を横切らない。
fn confirmed_baseline(
    parsed: &ParsedDocument,
    page: usize,
    line: &StructuredTextLine,
) -> Option<(f32, Option<i32>)> {
    let mut matches = parsed.text_elements.iter().filter(|text| {
        text.page == page
            && text.text == line.text
            && (text.bounds.x0 - line.left_x).abs() <= 0.001
            && (text.bounds.x1 - line.right_x).abs() <= 0.001
            && (text.bounds.y1 - line.top_y).abs() <= 0.001
            && (text.font_size - line.runs[0].style.font_size).abs() <= 0.001
            && text.font_name == line.runs[0].style.font_name
    });
    let source = matches.next()?;
    let baseline = source.baseline_y?;
    if matches.next().is_some()
        || !baseline.is_finite()
        || source.source_background.is_some()
        || source.fill_stroke_width.is_some()
        || ![
            source.bounds.x0,
            source.bounds.x1,
            source.bounds.y0,
            source.bounds.y1,
        ]
        .iter()
        .all(|v| v.is_finite())
        || baseline < source.bounds.y0 - 0.001
        || baseline > source.bounds.y1
        || source.bounds.y1 <= source.bounds.y0
        || parsed.text_elements.iter().any(|other| {
            other.page == page
                && !std::ptr::eq(other, source)
                && !other.text.trim().is_empty()
                && other.bounds.y0 <= source.bounds.y1
                && other.bounds.y1 >= source.bounds.y0
        })
        || parsed
            .graphics
            .iter()
            .filter(|g| g.page == page)
            .map(|g| g.bounds)
            .chain(
                parsed
                    .image_elements
                    .iter()
                    .filter(|i| i.page == page)
                    .map(|i| i.bounds),
            )
            .any(|b| overlaps(b, source.bounds))
        || parsed
            .source_diagonals
            .iter()
            .any(|diagonal| diagonal.page == page && diagonal_overlaps(diagonal, source.bounds))
    {
        return None;
    }
    Some((
        baseline,
        footer_line_pitch::confirmed_single_span_height(source, &line.runs[0]),
    ))
}

/// 非有限のpaint範囲を安全な空白と扱わず、向きをそろえた外接範囲の交差を確認する。
fn overlaps(paint: ParsedBounds, text: ParsedBounds) -> bool {
    if [paint.x0, paint.y0, paint.x1, paint.y1]
        .iter()
        .any(|v| !v.is_finite())
    {
        return true;
    }
    let paint = normalized_bounds(paint);
    paint.x0 <= text.x1 && paint.x1 >= text.x0 && paint.y0 <= text.y1 && paint.y1 >= text.y0
}

/// 確認済み対角線の端点と実線幅の余裕も、文字だけを移す前の遮蔽判定へ含める。
fn diagonal_overlaps(
    diagonal: &jade_pdf2docx_parser::ParsedSourceDiagonal,
    text: ParsedBounds,
) -> bool {
    if diagonal
        .start
        .iter()
        .chain(&diagonal.end)
        .any(|v| !v.is_finite())
        || !diagonal.stroke_width.is_finite()
        || diagonal.stroke_width <= 0.
    {
        return true;
    }
    let padding = diagonal.stroke_width + 0.001;
    overlaps(
        ParsedBounds {
            x0: diagonal.start[0].min(diagonal.end[0]) - padding,
            y0: diagonal.start[1].min(diagonal.end[1]) - padding,
            x1: diagonal.start[0].max(diagonal.end[0]) + padding,
            y1: diagonal.start[1].max(diagonal.end[1]) + padding,
        },
        text,
    )
}
