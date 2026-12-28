//! 横長ページの欄内で、罫線が終わった高さから下の本文を全幅に戻す。
use super::*;

/// 罫線の交点の許容誤差（pt）。
const JOINT_SLACK: f32 = 0.75;

/// 段をまたぐ本文より上に罫線で囲んだ段があるとき、その下辺で上下に分ける。
pub(super) fn split(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    tables: &[PositionedTable],
    edges: &[f32],
    range: Option<BandRange>,
    crossings: &[(f32, f32, f32, f32)],
) -> Option<BandLayout> {
    let range = range?;
    let source = parsed
        .pages
        .iter()
        .find(|source| source.page_number == page.page)?;
    if !matches!(source.rotation.rem_euclid(360), 90 | 270)
        || !range.x1.is_finite()
        || tables
            .iter()
            .any(|table| table.page == page.page && range.holds_table(&table.bounds))
    {
        return None;
    }
    let left = range.x0.max(range.left);
    let rules = parsed
        .graphics
        .iter()
        .filter(|rule| rule.page == page.page && !rule.dashed)
        .map(|rule| normalized_bounds(rule.bounds))
        .collect::<Vec<_>>();
    let crossed_edges = edges
        .iter()
        .copied()
        .filter(|&edge| {
            crossings
                .iter()
                .any(|&(x0, x1, _, _)| edge > x0 + 1. && edge < x1 - 1.)
        })
        .collect::<Vec<_>>();
    if crossed_edges.is_empty() {
        return None;
    }
    for base in rules.iter().filter(|rule| {
        rule.y1 - rule.y0 <= JOINT_SLACK
            && (rule.x0 - left).abs() <= PARTIAL_EDGE_CLUSTER_PT
            && (range.x1 - rule.x1).abs() <= PARTIAL_EDGE_CLUSTER_PT
            && rule.y0 > range.y0
            && rule.y0 < range.y1
    }) {
        let cut = base.y0;
        let begins_at_base = |x: f32| {
            rules.iter().any(|rule| {
                (rule.x0 - x).abs() <= JOINT_SLACK
                    && rule.x1 - rule.x0 <= JOINT_SLACK
                    && (rule.y0 - cut).abs() <= JOINT_SLACK
                    && rule.y1 - cut >= 0.25 * (range.y1 - cut)
            })
        };
        if ![base.x0, base.x1].into_iter().all(begins_at_base)
            || !crossed_edges
                .iter()
                .all(|&edge| edge > base.x0 + 1. && edge < base.x1 - 1. && begins_at_base(edge))
        {
            continue;
        }
        if (range.y1 - cut - BAND_VERTICAL_OVERLAP_PT).abs() <= JOINT_SLACK
            && let [edge] = edges
            && let Some(layout) = paired_prose_below_note(parsed, page, tables, *edge, range)
        {
            return Some(layout);
        }
        if crossings.iter().any(|&(_, _, top, _)| top >= cut) {
            continue;
        }
        let Some((upper, below)) = parts_at(page, tables, Some(range), cut) else {
            continue;
        };
        if upper.is_empty() || below.is_empty() {
            continue;
        }
        let upper_page = sub_page(page, &upper);
        let Some(layout) = band_columns(
            parsed,
            &upper_page,
            tables,
            edges,
            Some(BandRange { y0: cut, ..range }),
        )
        .filter(|layout| layout.below.is_empty() && layout.split.is_none()) else {
            continue;
        };
        return Some(BandLayout {
            above: layout.above.iter().map(|&index| upper[index]).collect(),
            below,
            bottom: cut,
            split: Some(cut),
            ..layout
        });
    }
    None
}

/// 罫線直下の全幅注記に続く左右の本文は、同じ高さに並ぶ行で二段を確認する。
fn paired_prose_below_note(
    parsed: &ParsedDocument,
    page: &StructuredTextPage,
    tables: &[PositionedTable],
    edge: f32,
    range: BandRange,
) -> Option<BandLayout> {
    let cut = page
        .lines
        .iter()
        .filter(|line| line.left_x < edge - 1. && line.right_x > edge + 1.)
        .map(|line| line.top_y - structured_line_max_font_size(line) - SPLIT_SLACK_PT)
        .reduce(f32::min)?;
    let (mut above, lower) = parts_at(page, tables, Some(range), cut)?;
    let lower_page = sub_page(page, &lower);
    let pairs = lower_page
        .lines
        .iter()
        .filter(|line| {
            line.right_x <= edge + 1.
                && lower_page.lines.iter().any(|right| {
                    right.left_x >= edge - 1. && (line.top_y - right.top_y).abs() <= SPLIT_SLACK_PT
                })
        })
        .count();
    if pairs < 3 {
        return None;
    }
    let layout = band_columns(
        parsed,
        &lower_page,
        tables,
        &[edge],
        Some(BandRange { y1: cut, ..range }),
    )
    .filter(|layout| layout.below.is_empty() && layout.split.is_none())?;
    above.extend(layout.above.iter().map(|&index| lower[index]));
    let source_note = Some(note_lines(page, &above));
    Some(BandLayout {
        above,
        source_note,
        ..layout
    })
}

/// 全幅注記の原本の順を復元し、同じ高さで短い項目記号が離れたときは元の字間を戻す。
fn note_lines(page: &StructuredTextPage, indices: &[usize]) -> Vec<StructuredTextLine> {
    let mut lines = indices
        .iter()
        .map(|&index| &page.lines[index])
        .collect::<Vec<_>>();
    lines.sort_by(|a, b| b.top_y.total_cmp(&a.top_y));
    let mut restored: Vec<StructuredTextLine> = Vec::new();
    for row in lines.chunk_by(|a, b| (a.top_y - b.top_y).abs() <= 0.5) {
        let mut row = row.to_vec();
        row.sort_by(|a, b| a.left_x.total_cmp(&b.left_x));
        for (index, line) in row.into_iter().enumerate() {
            if index != 0
                && let Some(marker) = restored.last_mut()
                && let [run] = marker.runs.as_mut_slice()
                && run.text.chars().count() == 1
                && run.style.ruby.is_none()
                && run.style.placement.is_none()
                && run.style.baseline_offset.is_none()
                && (marker.top_y - line.top_y).abs() <= 0.5
                && (run.style.font_size..=2. * run.style.font_size)
                    .contains(&(line.left_x - marker.left_x))
            {
                let gap = line.left_x - marker.right_x.max(marker.left_x + run.style.font_size);
                run.style.source_spacing = pdf_points_to_indent_twips(gap.max(0.));
                marker.text.push_str(&line.text);
                marker.runs.extend_from_slice(&line.runs);
                marker.right_x = line.right_x;
                marker.top_y = marker.top_y.max(line.top_y);
                continue;
            }
            restored.push(line.clone());
        }
    }
    restored
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 横長の原本にある、閉じた二段の囲みとその外の長い区切り線。
    fn source() -> ParsedDocument {
        let graphics = [
            (70., 182., 412., 182.),
            (70., 182., 70., 548.),
            (241., 182., 241., 548.),
            (412., 182., 412., 548.),
            (425., 46., 425., 548.),
        ]
        .into_iter()
        .map(|(x0, y0, x1, y1)| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.4,
            dashed: false,
        })
        .collect();
        let text_elements = (0..6)
            .flat_map(|row| {
                [80., 260., 438.].map(move |x| {
                    let y = 500. - row as f32 * 17.;
                    ParsedTextElement {
                        horizontal_scale: None,
                        underline: None,
                        page: 0,
                        baseline_y: Some(y),
                        bounds: ParsedBounds {
                            x0: x,
                            x1: x + 50.,
                            y0: y,
                            y1: y + 8.,
                        },
                        text: "欄の本文".into(),
                        font_size: 8.,
                        font_name: None,
                        font_weight: None,
                        fill_color: None,
                        fill_stroke_width: None,
                        source_background: None,
                    }
                })
            })
            .collect();
        ParsedDocument {
            path: "landscape.pdf".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            header: "%PDF-1.7".into(),
            byte_len: 0,
            page_count: 1,
            pages: vec![ParsedPage {
                page_number: 0,
                width: 595.,
                height: 842.,
                rotation: 270,
            }],
            graphics,
            text_elements,
            quality: Default::default(),
            text_preview: String::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            fills: Vec::new(),
            source_diagonals: Vec::new(),
        }
    }

    /// 作図した本文の一行を、その元の座標で置く。
    fn line(text: &str, x0: f32, x1: f32, y: f32) -> StructuredTextLine {
        StructuredTextLine {
            text: text.into(),
            top_y: y,
            left_x: x0,
            right_x: x1,
            alignment: ParagraphAlignment::Left,
            runs: vec![StructuredTextRun {
                text: text.into(),
                style: StructuredTextStyle {
                    font_size: 8.,
                    ..Default::default()
                },
            }],
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
        }
    }

    /// 上の囲みと下の対になった本文を分け、全幅注記を本文の前で原本どおりにつなぐ。
    #[test]
    fn authored_frame_and_paired_prose_bound_the_note() {
        let mut parsed = source();
        assert!(
            column_bands::column_band_edges(&parsed, 0, &[]).contains(&425.),
            "the shorter frame edge must not move the full-height divider"
        );
        let mut lines = vec![
            line("上の左段", 82., 217., 540.),
            line("上の右段", 256., 400., 540.),
            line("一", 63., 71., 168.),
            line("注記の続き", 70., 390., 144.),
            line("全幅の注記", 77., 405., 168.25),
        ];
        for y in [126., 110., 94.] {
            lines.push(line("下の左段", 82., 231., y));
            lines.push(line("下の右段", 256., 400., y));
        }
        let page = StructuredTextPage {
            page: 0,
            lines,
            column_rule_x: None,
            band_split_lines: None,
            landscape_prose: None,
            has_charts: false,
            positioned_report: false,
        };
        let range = BandRange {
            x0: f32::NEG_INFINITY,
            x1: 425.,
            y0: 45.,
            y1: 549.,
            left: 65.,
            flat: false,
        };
        let upper = band_columns(&parsed, &page, &[], &[241.], Some(range)).unwrap();
        assert_eq!(upper.split, Some(182.));
        assert_eq!(upper.bands.len(), 2);
        let lower = sub_page(&page, &upper.below);
        let lower_range = BandRange { y1: 183., ..range };
        let lower_layout = band_columns(&parsed, &lower, &[], &[241.], Some(lower_range)).unwrap();
        assert_eq!(lower_layout.bands.len(), 2);
        assert_eq!(lower_layout.above.len(), 3);
        let note = lower_layout.source_note.unwrap();
        assert_eq!(
            note.iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            ["一全幅の注記", "注記の続き"]
        );
        assert_eq!(note[0].runs[0].style.source_spacing, Some(120));

        parsed.graphics.remove(0);
        assert!(band_columns(&parsed, &page, &[], &[241.], Some(range)).is_none());
        assert!(band_columns(&parsed, &lower, &[], &[241.], Some(lower_range)).is_none());
    }
}
