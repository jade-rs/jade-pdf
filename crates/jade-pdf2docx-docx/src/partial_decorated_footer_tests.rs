//! 既知基線を持つ先頭の連続したノンブルだけを、無番号の末尾へ継承せず移す。
use super::*;
use proptest::prelude::*;

/// 字面矩形がemより短くても、原本の一意な単一spanと基線を確認した連番は字高を保つ。
#[test]
fn confirmed_clipped_footer_keeps_its_source_line_height() {
    let (parsed, pages) = source(1, 5, 1, 8., 10.687);
    let plan = extract(&parsed, &pages, &SourceCharacterSpacing::default());
    let layout = SectionProperty::default();
    for (page, original) in pages.iter().enumerate().take(5) {
        let chrome = plan.page(page);
        let selected = chrome.footer.as_ref().unwrap();
        assert_eq!(selected.edge_distance_twips, 213);
        assert_eq!(selected.line, original.lines[1]);
        let footer = repeated_footer(chrome, &layout).unwrap();
        let xml = String::from_utf8(footer.build()).unwrap();
        assert!(
            xml.contains("w:line=\"160\""),
            "source8pt footer needs its own line height: {xml}"
        );
        assert!(xml.contains("w:lineRule=\"exact\""));
        assert!(xml.contains(&format!(">-{}-</w:t>", page + 1)));
    }
    assert!(plan.page(5).footer.is_none());
}

/// 所有する単一spanのノンブルと、番号のない末尾ページを持つ解析結果を作る。
fn source(
    first: u32,
    count: usize,
    tail: usize,
    size: f32,
    baseline: f32,
) -> (ParsedDocument, Vec<StructuredTextPage>) {
    let total = count + tail;
    let mut parsed = ParsedDocument {
        quality: Default::default(),
        path: "owned-partial-decorated-footers.pdf".into(),
        byte_len: 1,
        header: "%PDF-1.7".into(),
        version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
        page_count: total,
        pages: (0..total)
            .map(|page_number| ParsedPage {
                page_number,
                width: 612.,
                height: 792.,
                rotation: 0,
            })
            .collect(),
        graphics: Vec::new(),
        source_diagonals: Vec::new(),
        source_table_header_rows: Vec::new(),
        text_elements: Vec::new(),
        image_elements: Vec::new(),
        embedded_fonts: Vec::new(),
        text_preview: String::new(),
    };
    let pages = (0..total)
        .map(|page| {
            let mut lines = vec![StructuredTextLine {
                top_y: 700.,
                left_x: 72.,
                right_x: 150.,
                alignment: ParagraphAlignment::Left,
                runs: vec![StructuredTextRun {
                    text: format!("Body{page}"),
                    style: StructuredTextStyle::default(),
                }],
                tab_baseline: None,
                algorithm_marker_baseline: None,
                split_from_row: false,
                text: format!("Body{page}"),
            }];
            if page < count {
                let text = format!("-{}-", first + page as u32);
                let width = text.len() as f32 * size * 0.5;
                let bounds = ParsedBounds {
                    x0: 306. - width / 2.,
                    x1: 306. + width / 2.,
                    y0: baseline,
                    y1: baseline + size - 0.25,
                };
                parsed.text_elements.push(ParsedTextElement {
                    source_background: None,
                    fill_stroke_width: None,
                    font_weight: Some(400),
                    baseline_y: Some(baseline),
                    page,
                    bounds,
                    font_size: size,
                    font_name: Some("OwnedFooter".into()),
                    fill_color: Some("000000".into()),
                    text: text.clone(),
                });
                lines.push(StructuredTextLine {
                    top_y: bounds.y1,
                    left_x: bounds.x0,
                    right_x: bounds.x1,
                    alignment: ParagraphAlignment::Center,
                    runs: vec![StructuredTextRun {
                        text: text.clone(),
                        style: StructuredTextStyle {
                            font_size: size,
                            font_name: Some("OwnedFooter".into()),
                            font_weight: Some(400),
                            ..Default::default()
                        },
                    }],
                    tab_baseline: None,
                    algorithm_marker_baseline: None,
                    split_from_row: false,
                    text,
                });
            }
            StructuredTextPage {
                page,
                lines,
                column_rule_x: None,
                has_charts: false,
                positioned_report: false,
            }
        })
        .collect();
    (parsed, pages)
}

/// 選択した全ラベルの原文・既知基線を保持し、最後の無番号ページで明示的に解除する。
fn assert_selected(first: u32, count: usize, tail: usize, size: f32, baseline: f32) {
    let (parsed, pages) = source(first, count, tail, size, baseline);
    let plan = extract(&parsed, &pages, &SourceCharacterSpacing::default());
    for (page, original) in pages.iter().enumerate().take(count) {
        let footer = plan
            .page(page)
            .footer
            .as_ref()
            .expect("verified prefix needs its own source footer");
        assert_eq!(
            footer.line, original.lines[1],
            "ownership keeps the original line even when its em box is clipped"
        );
        assert_eq!(
            footer.edge_distance_twips,
            pdf_points_to_floor_twips(baseline).unwrap(),
            "known baseline must not be replaced by clipped top minus em"
        );
    }
    for page in count..count + tail {
        assert!(plan.page(page).footer.is_none());
        assert!(plan.page(page).clear_footer);
    }
    let remaining = remove(pages, &plan);
    assert!(
        remaining
            .iter()
            .all(|p| p.lines.len() == 1 && p.lines[0].text == format!("Body{}", p.page)),
        "every chosen line moves exactly once"
    );
}

/// 5ページの確認済み番号を移し、無番号の第6ページへ最終番号を複製しない。
#[test]
fn verified_five_page_prefix_has_exact_footers_and_trailing_clear() {
    assert_selected(1, 5, 1, 8., 10.6871);
}

/// 途中の欠番・未確認の向き・書式や基線の差・曖昧な所有では一組を昇格しない。
#[test]
fn incomplete_or_unconfirmed_prefixes_keep_all_original_lines() {
    for deviation in 0..9 {
        let (mut parsed, mut pages) = source(1, 5, 1, 8., 10.6871);
        match deviation {
            0 => {
                parsed.text_elements[2].baseline_y = None;
            }
            1 => {
                parsed.text_elements[2].baseline_y = Some(20.);
            }
            2 => {
                pages[2].lines[1].runs[0].style.font_size = 9.;
            }
            3 => {
                pages[2].lines.remove(1);
            }
            4 => {
                parsed.pages[2].rotation = 90;
            }
            5 => {
                let duplicate = parsed.text_elements[2].clone();
                parsed.text_elements.push(duplicate);
            }
            6 => {
                parsed.text_elements[2].text = "-9-".into();
            }
            7 => {
                pages[2].lines[1].left_x += 30.;
                pages[2].lines[1].right_x += 30.;
            }
            8 => {
                parsed.graphics.push(ParsedGraphicElement {
                    page: 2,
                    bounds: parsed.text_elements[2].bounds,
                    stroke_width: 1.,
                    dashed: false,
                });
            }
            _ => unreachable!(),
        }
        let plan = extract(&parsed, &pages, &SourceCharacterSpacing::default());
        assert!(
            (0..6).all(|p| plan.page(p).footer.is_none()),
            "deviation {deviation}"
        );
        assert_eq!(
            remove(pages.clone(), &plan),
            pages,
            "unselected source text must remain"
        );
    }
}

/// 先頭2ページだけの偶然の一致は新しいhyphen連番の根拠にしない。
#[test]
fn fewer_than_three_confirmed_hyphen_labels_do_not_move() {
    for count in [1, 2] {
        let (parsed, pages) = source(1, count, 1, 8., 10.6871);
        let plan = extract(&parsed, &pages, &SourceCharacterSpacing::default());
        assert!((0..count + 1).all(|p| plan.page(p).footer.is_none()));
    }
}

/// 表示するrun本文が行の所有文字と異なるとき、別の番号をfooterへ出力しない。
#[test]
fn mismatched_visible_run_text_blocks_the_whole_prefix() {
    let (parsed, mut pages) = source(1, 5, 1, 8., 10.6871);
    pages[2].lines[1].runs[0].text = "-99-".into();
    let plan = extract(&parsed, &pages, &SourceCharacterSpacing::default());
    assert!((0..6).all(|p| plan.page(p).footer.is_none()));
    assert_eq!(remove(pages.clone(), &plan), pages);
}

/// 最後のラベルが構造化行に現れなくても、原本に存在すれば無番号の末尾とみなさない。
#[test]
fn missing_structured_tail_label_does_not_truncate_the_source_sequence() {
    let (parsed, mut pages) = source(1, 5, 1, 8., 10.6871);
    pages[4].lines.remove(1);
    let plan = extract(&parsed, &pages, &SourceCharacterSpacing::default());
    assert!((0..6).all(|p| plan.page(p).footer.is_none()));
    assert_eq!(remove(pages.clone(), &plan), pages);
}

/// 罫線と別に保存する対角線が重なる場合も、文字だけをfooterへ移して描画順を変えない。
#[test]
fn source_diagonal_paint_blocks_partial_footer_promotion() {
    let (mut parsed, pages) = source(1, 5, 1, 8., 10.6871);
    let bounds = parsed.text_elements[2].bounds;
    parsed
        .source_diagonals
        .push(jade_pdf2docx_parser::ParsedSourceDiagonal {
            page: 2,
            start: [bounds.x0, bounds.y0],
            end: [bounds.x1, bounds.y1],
            stroke_width: 1.,
        });
    let plan = extract(&parsed, &pages, &SourceCharacterSpacing::default());
    assert!((0..6).all(|p| plan.page(p).footer.is_none()));
    assert_eq!(remove(pages.clone(), &plan), pages);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 桁数・size・明示基線・末尾ページ数が変わっても、一度ずつ移動し最後に継承を解除する。
    #[test]
    fn verified_prefix_is_covariant_with_source_baseline_and_counter(first in 1u32..9999,count in 3usize..9,tail in 1usize..4,size in 8u16..16,baseline in 10u16..30) {
        assert_selected(first,count,tail,f32::from(size),f32::from(baseline));
    }
}
