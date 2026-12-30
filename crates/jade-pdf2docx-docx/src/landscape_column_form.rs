//! 横長の二段組で、片段を占める様式図と注記を同じ用紙へ置く。
use super::*;
use landscape_positioned_page::{Plan, line_bounds};

/// 様式図と長い注記が同じ欄の上下どちらかで分かれるページの固定配置。
pub(super) fn plan<'a>(
    parsed: &'a ParsedDocument,
    text: &StructuredTextPage,
    tables: &[PositionedTable],
    page_rules: &table_rule_topology::PageRules<'_>,
) -> Option<Plan<'a>> {
    if tables.iter().any(|table| table.page == text.page) {
        return None;
    }
    let page = landscape_positioned_page::quarter_turn_page(parsed, text.page)?;
    let (width, height) = parsed_page_display_size_points(page);
    let mut images = parsed
        .image_elements
        .iter()
        .enumerate()
        .filter(|(_, image)| image.page == text.page);
    let (first, second) = (images.next()?, images.next()?);
    if images.next().is_some() {
        return None;
    }
    let (background, (index, picture)) = if image_anchor::matches_rotated_background(first.1, page)
    {
        (first.0, second)
    } else if image_anchor::matches_rotated_background(second.1, page) {
        (second.0, first)
    } else {
        return None;
    };
    image_anchor::rotated_form_frame(picture, page)?;
    let b = picture.bounds;
    let divider = column_divider(page_rules.rules(text.page), b, width, height)?;
    let picture_on_left = b.x1 <= divider;
    let column_width = if picture_on_left {
        divider
    } else {
        width - divider
    };
    let picture_width = b.x1 - b.x0;
    let gap = if picture_on_left {
        divider - b.x1
    } else {
        b.x0 - divider
    };
    if picture_width < 0.7 * column_width || !(0. ..=0.05 * column_width).contains(&gap) {
        return None;
    }
    if !notes_beside_picture(&text.lines, b, divider, height) {
        return None;
    }
    let paragraphs = landscape_positioned_page::paragraphs(
        &text.lines,
        width,
        height,
        &numeric_row_tabs::rule_edges(parsed, text.page),
        |bounds| source_image_rows::overlap(bounds, b),
    )?;
    Some(Plan {
        page,
        images: vec![background, index],
        paragraphs,
        tables: Vec::new(),
    })
}

/// 図の高さ全体を含み、用紙の中央にある段の実罫線を一意に確認する。
fn column_divider(
    rules: &[&ParsedGraphicElement],
    picture: ParsedBounds,
    width: f32,
    height: f32,
) -> Option<f32> {
    let mut candidates = rules.iter().filter_map(|rule| {
        let b = normalized_bounds(rule.bounds);
        (!rule.dashed
            && rule.stroke_width.is_finite()
            && rule.stroke_width > 0.
            && b.x1 - b.x0 <= 0.1
            && (width * 0.4..=width * 0.6).contains(&b.x0)
            && b.y1 - b.y0 >= height * 0.65
            && b.y0 <= picture.y0 + 0.5
            && b.y1 >= picture.y1 - 0.5)
            .then_some(b.x0)
    });
    let x = candidates.next()?;
    candidates
        .all(|other| (other - x).abs() <= 0.1)
        .then_some(x)
}

/// 各欄に本文があり、図と同じ欄の長い注記が図の片端だけにまとまることを確かめる。
fn notes_beside_picture(
    lines: &[StructuredTextLine],
    picture: ParsedBounds,
    divider: f32,
    height: f32,
) -> bool {
    let picture_on_left = picture.x1 <= divider;
    let wide = (picture.x1 - picture.x0) / 2.;
    let (mut above, mut below, mut opposite) = (0, 0, 0);
    for line in lines.iter().filter(|line| line.top_y <= height) {
        let b = line_bounds(line);
        if b.x0 < divider && b.x1 > divider {
            return false;
        }
        if b.x1 - b.x0 < wide {
            continue;
        }
        if (b.x1 <= divider) != picture_on_left {
            opposite += 1;
        } else if b.y0 >= picture.y1 {
            above += 1;
        } else if b.y1 <= picture.y0 {
            below += 1;
        } else {
            return false;
        }
    }
    opposite >= 2 && (above >= 2 && below == 0 || below >= 2 && above == 0)
}
