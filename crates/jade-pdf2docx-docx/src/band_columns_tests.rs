//! 段の区切り線で分けたページの表を、段ごとのセルに横に並べる回帰。
use super::*;

/// 区切り線の左右に表を 1 つずつ置いたページ（2 ページ目は通常の本文）。
fn banded(full_width_below: bool) -> String {
    banded_with_picture(full_width_below, None)
}

/// [`banded`] に、指定の範囲の図を加える。
fn banded_with_picture(full_width_below: bool, picture: Option<ParsedBounds>) -> String {
    banded_with_image(full_width_below, picture, false)
}

/// 指定した図を、行内またはページ位置を保つ浮動図として加える。
fn banded_with_image(
    full_width_below: bool,
    picture: Option<ParsedBounds>,
    floating: bool,
) -> String {
    let (parsed, tables) = banded_source_with(full_width_below, picture, floating);
    packaged(parsed, &tables)
}

/// [`banded`] の解析結果と表。
fn banded_source(full_width_below: bool) -> (ParsedDocument, Vec<PositionedTable>) {
    banded_source_with(full_width_below, None, false)
}

/// [`banded_with_image`] の解析結果と表。
fn banded_source_with(
    full_width_below: bool,
    picture: Option<ParsedBounds>,
    floating: bool,
) -> (ParsedDocument, Vec<PositionedTable>) {
    let mut parsed = source(2, &[]);
    if let Some(bounds) = picture {
        // 自作の1px白色PNG。
        let png_bytes = vec![
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 255,
            255, 63, 0, 5, 254, 2, 254, 13, 239, 70, 184, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
            130,
        ];
        parsed.image_elements.push(ParsedImageElement {
            page: 0,
            first_page_paint: false,
            bounds,
            png_bytes,
            width_px: 64,
            height_px: 64,
            floating,
            rotation_degrees: 0,
        });
    }
    parsed.text_elements.retain(|text| text.page != 0);
    parsed.graphics.push(ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds {
            x0: 290.,
            y0: 120.,
            x1: 290.,
            y1: 742.,
        },
        stroke_width: 0.5,
        dashed: false,
    });
    // 区切り線とみなすには、その左右に字が要る（表のセルの字）。
    for (x, label) in [(52., "L"), (334., "R")] {
        for row in 0..6 {
            let y = 505. + row as f32 * 9.;
            parsed.text_elements.push(ParsedTextElement {
                horizontal_scale: None,
                underline: None,
                baseline_y: Some(y),
                page: 0,
                bounds: ParsedBounds {
                    x0: x,
                    y0: y,
                    x1: x + 20.,
                    y1: y + 6.,
                },
                font_size: 6.,
                font_name: Some("Helvetica".into()),
                fill_color: None,
                text: format!("{label}{row}"),
                source_background: None,
                fill_stroke_width: None,
                font_weight: None,
            });
        }
    }
    if full_width_below {
        parsed.text_elements.push(ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: Some(120.),
            page: 0,
            bounds: ParsedBounds {
                x0: 48.,
                y0: 120.,
                x1: 540.,
                y1: 131.,
            },
            font_size: 11.,
            font_name: Some("Helvetica".into()),
            fill_color: None,
            text: "FULL WIDTH NOTE BELOW BOTH BANDS".into(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        });
    }
    let left = positioned_table(0);
    let mut right = positioned_table(0);
    right.bounds.x0 = 330.;
    right.bounds.x1 = 530.;
    right.table = OcrTable::new(vec![
        vec!["RIGHT R0C0".into(), "RIGHT R0C1".into()],
        vec!["RIGHT R1C0".into(), "RIGHT R1C1".into()],
    ]);
    (parsed, vec![left, right])
}

/// 区切り線の左右の表は、罫線の無い 1 行の表のセルに入れて横に並べる。
#[test]
fn tables_on_both_sides_of_a_band_rule_sit_side_by_side() {
    let xml = banded(false);
    let first = &xml[xml.find("<w:tbl>").unwrap()..];
    // 外の表の中に 2 つの表があり、外の表は 2 列。
    assert_eq!(xml.matches("<w:tbl>").count(), 3, "{xml}");
    assert_eq!(
        first[..first.find("</w:tblGrid>").unwrap()]
            .matches("<w:gridCol ")
            .count(),
        2
    );
    let left = xml.find("TABLE PAGE0 R0C0").unwrap();
    let right = xml.find("RIGHT R0C0").unwrap();
    assert!(left < right);
}

/// 表の横から末尾に送った寸法ラベルを基準にして、本文へ表の高さを重ねて足さない。
#[test]
fn labels_beside_a_table_do_not_repeat_the_table_height_before_body_text() {
    let (mut parsed, tables) = banded_source(false);
    for (text, x, top) in [
        ("SIDE LABEL A", 251., 550.),
        ("SIDE LABEL B", 251., 520.),
        ("FORM INSTRUCTIONS", 52., 475.),
    ] {
        parsed.text_elements.push(ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                x1: x + 35.,
                y0: top - 8.,
                y1: top,
            },
            font_size: 8.,
            font_name: Some("Helvetica".into()),
            fill_color: None,
            text: text.into(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        });
    }
    let xml = packaged(parsed, &tables);
    let table = xml.find("TABLE PAGE0 R0C0").unwrap();
    let first = xml.find("SIDE LABEL A").unwrap();
    let second = xml.find("SIDE LABEL B").unwrap();
    let instructions = xml.find("FORM INSTRUCTIONS").unwrap();
    assert!(table < first && first < second && second < instructions);
    for (index, before) in [(second, 0), (instructions, 180)] {
        let preceding = &xml[..index];
        let start = preceding
            .rfind("<w:p>")
            .max(preceding.rfind("<w:p "))
            .unwrap();
        let paragraph = &xml[start..index];
        assert!(
            paragraph.contains(&format!("w:before=\"{before}\"")),
            "{paragraph}"
        );
    }
}

/// 段の中に収まる図があっても段を並べ、図はその段のセルに入れる（官報 0174 の図入りの
/// 2 段組。段を並べないと右の段が左の段の下に続き、ページからあふれる）。段の区切りを
/// またぐ図のあるページは並べない。
#[test]
fn a_picture_inside_one_band_keeps_the_bands_side_by_side() {
    let inside = ParsedBounds {
        x0: 400.,
        y0: 510.,
        x1: 450.,
        y1: 540.,
    };
    let xml = banded_with_picture(false, Some(inside));
    assert_eq!(xml.matches("<w:tbl>").count(), 3, "{xml}");
    let outer = &xml[xml.find("<w:tbl>").unwrap()..];
    let cells = outer[..outer.find("</w:tbl>").unwrap()].to_string();
    assert!(
        xml.find("<w:drawing>").unwrap() > xml.find("TABLE PAGE0 R0C0").unwrap(),
        "{cells}"
    );
    let across = ParsedBounds {
        x0: 200.,
        y0: 510.,
        x1: 400.,
        y1: 540.,
    };
    let xml = banded_with_picture(false, Some(across));
    assert_eq!(xml.matches("<w:tbl>").count(), 2, "{xml}");
    // 段の中身の下にある図も段に分けない（全幅の部分に行が無いと図が落ちる）。
    let below = ParsedBounds {
        x0: 400.,
        y0: 300.,
        x1: 450.,
        y1: 340.,
    };
    let xml = banded_with_picture(false, Some(below));
    assert_eq!(xml.matches("<w:tbl>").count(), 2, "{xml}");
    assert!(xml.contains("<w:drawing>"), "{xml}");
}

/// 段の下端と全幅の本文の範囲が重なっても、図を二重に入れない。
#[test]
fn a_picture_at_the_bottom_of_a_band_is_emitted_once() {
    let picture = ParsedBounds {
        x0: 400.,
        y0: 495.5,
        x1: 450.,
        y1: 505.5,
    };
    let xml = banded_with_picture(true, Some(picture));
    assert_eq!(xml.matches("<w:drawing>").count(), 1);
}

/// 段の境界線を中心にした細い図も、どちらの段にも入らずに消えない。
#[test]
fn a_picture_centered_on_the_band_rule_is_emitted_once() {
    let picture = ParsedBounds {
        x0: 289.5,
        y0: 510.,
        x1: 290.5,
        y1: 540.,
    };
    let xml = banded_with_picture(false, Some(picture));
    assert_eq!(xml.matches("<w:drawing>").count(), 1);
}

/// ページ基準の浮動図は、セルに閉じ込めず本文に置く。
#[test]
fn a_floating_picture_keeps_its_page_anchor_outside_the_bands() {
    let picture = ParsedBounds {
        x0: 400.,
        y0: 510.,
        x1: 450.,
        y1: 540.,
    };
    let xml = banded_with_image(false, Some(picture), true);
    assert_eq!(xml.matches("<w:tbl>").count(), 2);
    assert_eq!(xml.matches("<w:drawing>").count(), 1);
    assert!(xml.contains("<wp:positionH relativeFrom=\"page\">"));
    assert!(xml.contains("<wp:positionV relativeFrom=\"page\">"));
}

/// 横に並んだ表の下で区切り線をまたぐ注記（表の下の注記）があっても、段の中身がその下まで
/// 続くとき（右下の小さな表）は、注記の上で上下に分けて表を横に並べる（官報 1096。分けないと
/// 区切りを外して表を縦に積み、ページからあふれる）。
#[test]
fn a_note_spanning_below_side_by_side_tables_keeps_them_side_by_side() {
    let (mut parsed, mut tables) = banded_source(false);
    parsed.text_elements.push(ParsedTextElement {
        horizontal_scale: None,
        underline: None,
        baseline_y: Some(600.),
        page: 0,
        bounds: ParsedBounds {
            x0: 52.,
            y0: 600.,
            x1: 200.,
            y1: 608.,
        },
        font_size: 8.,
        font_name: Some("Helvetica".into()),
        fill_color: None,
        text: "HEADING OVER THE LEFT TABLE".into(),
        source_background: None,
        fill_stroke_width: None,
        font_weight: None,
    });
    parsed.text_elements.push(ParsedTextElement {
        horizontal_scale: None,
        underline: None,
        baseline_y: Some(450.),
        page: 0,
        bounds: ParsedBounds {
            x0: 48.,
            y0: 450.,
            x1: 400.,
            y1: 458.,
        },
        font_size: 8.,
        font_name: Some("Helvetica".into()),
        fill_color: None,
        text: "NOTE UNDER THE LEFT TABLE THAT RUNS PAST THE RULE".into(),
        source_background: None,
        fill_stroke_width: None,
        font_weight: None,
    });
    let mut small = positioned_table(0);
    small.bounds = ParsedBounds {
        x0: 330.,
        y0: 210.,
        x1: 450.,
        y1: 240.,
    };
    small.table = OcrTable::new(vec![vec!["SMALL A".into(), "SMALL B".into()]]);
    tables.push(small);
    let xml = packaged(parsed, &tables);
    // 段のセルを並べる外の表と、左右の表・右下の表。
    assert_eq!(xml.matches("<w:tbl>").count(), 4, "{xml}");
    let note = xml.find("NOTE UNDER THE LEFT TABLE").unwrap();
    assert!(note > xml.find("RIGHT R1C1").unwrap(), "{xml}");
}

/// 段内で採用されなかった縦罫線の左右の文字片を、別々の段落に積まない。
#[test]
fn fragments_at_an_unused_partial_rule_stay_in_the_same_paragraph() {
    let (mut parsed, _) = banded_source(false);
    parsed.graphics.push(ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds {
            x0: 440.0,
            y0: 315.0,
            x1: 440.0,
            y1: 675.0,
        },
        stroke_width: 0.5,
        dashed: false,
    });
    /// 原本の行に短い文字片を置く。
    fn text(body: String, x0: f32, x1: f32, y: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: Some(y),
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0: y,
                x1,
                y1: y + 6.0,
            },
            font_size: 6.0,
            font_name: Some("Helvetica".into()),
            fill_color: None,
            text: body,
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }
    for row in 0..6 {
        let y = 418.0 + row as f32 * 21.0;
        parsed
            .text_elements
            .push(text(format!("PartL{row}"), 413.0, 439.0, y));
        parsed
            .text_elements
            .push(text(format!("PartR{row}"), 443.0, 469.0, y));
    }
    parsed
        .text_elements
        .push(text("ONE SPANNING PHRASE".into(), 392.0, 525.0, 472.0));

    let xml = packaged(parsed, &[]);
    assert!(xml.contains("<w:tbl>"));
    assert!(
        xml.split("</w:p>")
            .any(|paragraph| paragraph.contains("PartL1") && paragraph.contains("PartR1")),
        "同じ行の文字片が別々の段落になっている"
    );
}

/// 段の上下の両方に背景の中心を含む範囲があっても、背景を上だけに置く。
#[test]
fn a_page_background_is_not_repeated_below_the_bands() {
    let background = ParsedBounds {
        x0: 0.0,
        y0: 0.0,
        x1: 600.0,
        y1: 800.0,
    };
    let (mut parsed, tables) = banded_source_with(true, Some(background), true);
    parsed.image_elements[0].first_page_paint = true;
    let xml = packaged(parsed, &tables);
    assert_eq!(xml.matches("<w:drawing>").count(), 1);
}

/// 用紙に浮かせるページ全体の背景の画像は本文の上端に数えず、上余白は背景の無いときと同じにする
/// （官報 0259 の決算公告は、上余白が 0 になって本文が原本より 50pt 上に組まれた）。
#[test]
fn a_page_background_does_not_remove_the_top_margin() {
    let top_margin = |background: Option<ParsedBounds>| {
        let (mut parsed, tables) = banded_source_with(true, background, false);
        for image in &mut parsed.image_elements {
            image.first_page_paint = true;
        }
        let xml = packaged(parsed, &tables);
        let (_, rest) = xml.split_once("<w:pgMar w:top=\"").unwrap();
        rest.split('"').next().unwrap().parse::<i32>().unwrap()
    };
    let without = top_margin(None);
    assert!(without > 0, "{without}");
    let background = ParsedBounds {
        x0: 0.0,
        y0: 0.0,
        x1: 600.0,
        y1: 800.0,
    };
    assert_eq!(top_margin(Some(background)), without);
}

/// 縦長のページは、背景の画像が真っ白でも、下で始まる段の最初の行に原本の空きを置く（置かないと
/// 段の最初の行が柱の下の罫線にかかる。官報 0191）。
#[test]
fn a_lower_band_keeps_its_source_gap_on_a_portrait_page() {
    let background = ParsedBounds {
        x0: 0.0,
        y0: 0.0,
        x1: 600.0,
        y1: 800.0,
    };
    let (mut parsed, _) = banded_source_with(true, Some(background), false);
    for text in &mut parsed.text_elements {
        if text.text.starts_with('L') {
            text.bounds.y0 -= 30.0;
            text.bounds.y1 -= 30.0;
            text.baseline_y = text.baseline_y.map(|y| y - 30.0);
        }
    }
    let xml = packaged(parsed, &[]);
    let paragraph = xml
        .split("</w:p>")
        .find(|paragraph| paragraph.contains(">L5<"))
        .unwrap();
    let (_, before) = paragraph.rsplit_once("w:before=\"").unwrap();
    assert_eq!(before.split('"').next(), Some("600"), "{paragraph}");
}

/// 段の上下にある全幅行に同じ日付が近くても、日付を両方へ割り当てない。
#[test]
fn a_date_close_to_both_full_width_groups_is_only_assigned_once() {
    let mut page = StructuredTextPage {
        band_split_lines: None,
        landscape_prose: None,
        page: 0,
        column_rule_x: None,
        has_charts: false,
        positioned_report: false,
        lines: Vec::new(),
    };
    for (left, right, top, size, text) in [
        (52., 100., 505., 6., "LEFT BAND"),
        (334., 410., 505., 6., "RIGHT BAND"),
        (86., 166., 470., 8., "Dated August 28"),
        (48., 540., 484., 18., "FULL WIDTH LEAD"),
        (48., 540., 455., 10., "FULL WIDTH CONTINUATION"),
    ] {
        let mut line = region_ocr::structured_line(
            ParsedBounds {
                x0: left,
                x1: right,
                y0: top - size,
                y1: top,
            },
            text.into(),
        );
        line.runs[0].style.font_size = size;
        page.lines.push(line);
    }
    let layout = band_columns(&source(2, &[]), &page, &[], &[290.], None);
    assert!(
        layout.is_none_or(|layout| !layout.above.contains(&2) || !layout.below.contains(&2)),
        "the date belongs to both full-width groups"
    );
}

/// 両方の段の下にある全幅の行は、段の表の後に全幅の段落として組む。
#[test]
fn a_full_width_line_below_the_bands_follows_the_band_table() {
    let xml = banded(true);
    assert_eq!(xml.matches("<w:tbl>").count(), 3, "{xml}");
    let note = xml.find("FULL WIDTH NOTE BELOW BOTH BANDS").unwrap();
    let last_table_end = xml.rfind("</w:tbl>").unwrap();
    assert!(note > last_table_end);
}

/// ページの端の狭い帯にある、字数に比べて幅のごく狭い行は、下から上へ読む段落にする。
#[test]
fn a_narrow_margin_line_is_set_sideways() {
    let line = |text: &str, left_x: f32, right_x: f32| StructuredTextLine {
        top_y: 500.,
        left_x,
        right_x,
        alignment: ParagraphAlignment::Left,
        runs: vec![StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle::default(),
        }],
        split_from_row: false,
        text: text.into(),
        tab_baseline: None,
        algorithm_marker_baseline: None,
    };
    assert!(sideways_margin_line(&[line("令和八年八月十三日官報", 41., 54.)], 57., 842.).is_some());
    // 横に組んだ普通の行、本文の段の幅の帯は対象外。
    assert!(sideways_margin_line(&[line("令和八年", 10., 50.)], 57., 842.).is_none());
    assert!(
        sideways_margin_line(&[line("令和八年八月十三日官報", 41., 54.)], 200., 842.).is_none()
    );
}

/// 同じ高さの科目と金額は 1 つの段落にまとめ、金額は科目の段落に付ける。本文の行どうしや、
/// 高さの違う金額はまとめない。
#[test]
fn amounts_on_a_label_row_join_the_label_paragraph() {
    let line = |text: &str, left_x: f32, right_x: f32, top_y: f32| StructuredTextLine {
        top_y,
        left_x,
        right_x,
        alignment: ParagraphAlignment::Left,
        runs: vec![StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle::default(),
        }],
        split_from_row: true,
        text: text.into(),
        tab_baseline: None,
        algorithm_marker_baseline: None,
    };
    let block = |flow_index: usize, line: StructuredTextLine| StructuredBlock::Paragraph {
        top_y: line.top_y,
        flow_index,
        line,
        tabs: None,
    };
    let mut blocks = vec![
        block(0, line("有価証券", 97., 128., 543.)),
        block(1, line("18,346", 280., 305., 543.)),
        block(2, line("たな卸資産", 97., 137., 528.)),
        block(3, line("112", 290., 305., 520.)),
        block(4, line("左の段の本文の行", 97., 180., 500.)),
        block(5, line("右の段の本文の行", 330., 420., 500.)),
    ];
    let attached = attach_row_amounts(&mut blocks);
    assert_eq!(blocks.len(), 5);
    assert_eq!(
        attached
            .iter()
            .map(|(flow, lines)| (
                *flow,
                lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>(),
        vec![(0, vec!["18,346".to_string()])]
    );
}

/// 区切り線を字の大きさまでだけ越えた行の頭は、行の大半のある段に入れる（官報 0021 の右の箱の
/// 社名）。同じ高さのすぐ隣に続く行のある断片や、大きく越えた行はそのまま。
#[test]
fn a_small_overhang_past_a_band_edge_stays_in_its_band() {
    let line = |text: &str, left_x: f32, right_x: f32| StructuredTextLine {
        top_y: 208.,
        left_x,
        right_x,
        alignment: ParagraphAlignment::Left,
        runs: vec![StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_size: 7.,
                ..StructuredTextStyle::default()
            },
        }],
        split_from_row: false,
        text: text.into(),
        tab_baseline: None,
        algorithm_marker_baseline: None,
    };
    let edges = [213.5, 383.5];
    let name = line("株式会社あいおいニッセイ同和自動車研究所", 376.5, 535.8);
    assert_eq!(band_span(&name, &[], &edges), (383.5, 535.8));
    let wide = line("第32期・第32期（通算加入後期間）決算公告", 367.2, 462.6);
    assert_eq!(band_span(&wide, &[], &edges), (367.2, 462.6));
    let head = line("一般正味財産9,733,153,", 300., 374.);
    assert_eq!(band_span(&name, &[head], &edges), (376.5, 535.8));
}

/// 横長原本では、両側に本文がある小画像を文字と同じ行に戻して段を横に並べる。
#[test]
fn raster_text_on_a_landscape_line_stays_between_its_text_runs() {
    let (mut parsed, _) = banded_source_with(
        false,
        Some(ParsedBounds {
            x0: 395.,
            y0: 419.,
            x1: 435.,
            y1: 427.,
        }),
        true,
    );
    parsed.pages[0].rotation = 270;
    parsed.graphics[0].bounds.y0 = 31.;
    parsed.graphics[0].bounds.y1 = 560.;
    parsed.image_elements[0].width_px = 53;
    parsed.image_elements[0].height_px = 11;
    let mut text = parsed
        .text_elements
        .iter()
        .find(|text| text.page == 0)
        .unwrap()
        .clone();
    text.font_size = 8.;
    for (body, font, x0, x1, y) in [
        ("(Source label : ", "Helvetica", 334., 393., 419.),
        (")", "Times-Roman", 435.3, 439., 419.),
        ("Lower left row", "Helvetica", 52., 100., 355.),
        ("Lower right row", "Helvetica", 334., 391., 355.),
    ] {
        text.text = body.into();
        text.font_name = Some(font.into());
        text.baseline_y = Some(y);
        text.bounds = ParsedBounds {
            x0,
            x1,
            y0: y,
            y1: y + 8.,
        };
        parsed.text_elements.push(text.clone());
    }
    let xml = packaged(parsed.clone(), &[]);
    assert_eq!(xml.matches("<w:tbl>").count(), 1, "{xml}");
    let label = xml.split_once("(Source label :").unwrap().1;
    let same_paragraph = label.split_once("</w:p>").unwrap().0;
    assert!(same_paragraph.contains("<wp:inline"));
    let (before, after) = same_paragraph.split_once("</wp:inline>").unwrap();
    assert!(!before.contains(">)</w:t>"));
    assert!(after.contains(">)</w:t>"));
    assert_eq!(xml.matches("<wp:inline").count(), 1);

    // 元の文字と画像が重なる場合は段の外の浮動図を保つ。
    text = parsed
        .text_elements
        .iter()
        .find(|text| text.text == ")")
        .unwrap()
        .clone();
    text.text = "overlay".into();
    text.bounds.x0 = 400.;
    text.bounds.x1 = 425.;
    parsed.text_elements.push(text);
    let xml = packaged(parsed, &[]);
    assert!(!xml.contains("<w:tbl>"), "{xml}");
    assert!(xml.contains("<wp:anchor"));
}

/// 官報 号外特第56号（0634）：アラビア文字の画像の後に閉じ括弧が二つ続き、最後の断片が
/// 「)⒞」の行でも、画像を最初の閉じ括弧の前に戻して段を横に並べる（段に分けないと、右の
/// 半分の告示が左の目次の後へ回り、2 ページになる）。
#[test]
fn raster_text_before_several_closing_runs_stays_in_its_line() {
    let (mut parsed, _) = banded_source_with(
        false,
        Some(ParsedBounds {
            x0: 395.,
            y0: 419.,
            x1: 435.,
            y1: 427.,
        }),
        true,
    );
    parsed.pages[0].rotation = 270;
    parsed.graphics[0].bounds.y0 = 31.;
    parsed.graphics[0].bounds.y1 = 560.;
    parsed.image_elements[0].width_px = 53;
    parsed.image_elements[0].height_px = 11;
    let mut text = parsed
        .text_elements
        .iter()
        .find(|text| text.page == 0)
        .unwrap()
        .clone();
    text.font_size = 8.;
    for (body, x0, x1, y) in [
        ("(Source label : ", 334., 393., 419.),
        (")", 435.3, 439., 419.),
        (")⒞", 439.5, 452., 419.),
        ("Lower left row", 52., 100., 355.),
        ("Lower right row", 334., 391., 355.),
    ] {
        text.text = body.into();
        text.font_name = Some("Helvetica".into());
        text.baseline_y = Some(y);
        text.bounds = ParsedBounds {
            x0,
            x1,
            y0: y,
            y1: y + 8.,
        };
        parsed.text_elements.push(text.clone());
    }
    let xml = packaged(parsed, &[]);
    assert_eq!(xml.matches("<w:tbl>").count(), 1, "{xml}");
    let label = xml.split_once("(Source label :").unwrap().1;
    let same_paragraph = label.split_once("</w:p>").unwrap().0;
    let (before, after) = same_paragraph.split_once("</wp:inline>").unwrap();
    assert!(!before.contains(">)</w:t>"), "{same_paragraph}");
    assert!(after.contains(")⒞"), "{same_paragraph}");
}

/// 表のセルと隣の段で、文字画像をそれぞれの表示段落へ戻す。
#[test]
fn raster_text_in_a_source_table_and_its_neighbor_keeps_both_lanes() {
    let (mut parsed, _) = banded_source_with(
        false,
        Some(ParsedBounds {
            x0: 91.,
            x1: 126.,
            y0: 466.,
            y1: 474.,
        }),
        true,
    );
    parsed.pages[0].rotation = 270;
    parsed.pages[0].height = 580.;
    parsed.graphics[0].bounds.y0 = 120.;
    parsed.graphics[0].bounds.y1 = 550.;
    parsed.image_elements[0].width_px = 47;
    parsed.image_elements[0].height_px = 11;
    let mut wide = parsed.image_elements[0].clone();
    wide.bounds = ParsedBounds {
        x0: 350.,
        x1: 513.25,
        y0: 390.,
        y1: 398.,
    };
    wide.width_px = 218;
    parsed.image_elements.push(wide);
    let mut text = parsed.text_elements[0].clone();
    parsed.text_elements.retain(|text| text.page != 0);
    text.page = 0;
    text.font_size = 8.;
    for (body, font, x0, x1, y) in [
        ("New", "Helvetica", 60., 77., 510.),
        ("Old", "Helvetica", 160., 175., 510.),
        ("Entry A", "Helvetica", 60., 86., 479.),
        ("(Source:", "Helvetica", 60., 90., 466.),
        (")", "Times-Roman", 126.1, 129., 466.),
        ("End of cell", "Helvetica", 60., 103., 453.),
        ("Entry B", "Helvetica", 160., 186., 479.),
        ("Continuation", "Helvetica", 160., 208., 466.),
        ("Right lane", "Helvetica", 334., 372., 520.),
        ("Parallel text", "Helvetica", 350., 393., 496.),
        ("Script:", "Helvetica", 350., 372., 403.),
        (")", "Times-Roman", 513.3, 516., 390.),
        ("End of lane", "Helvetica", 350., 391., 363.),
    ] {
        text.text = body.into();
        text.font_name = Some(font.into());
        text.baseline_y = Some(y);
        text.bounds = ParsedBounds {
            x0,
            x1,
            y0: y,
            y1: y + 8.,
        };
        parsed.text_elements.push(text.clone());
    }
    for (x0, x1, y0, y1) in [
        (48., 248., 530., 530.),
        (48., 248., 495., 495.),
        (48., 248., 440., 440.),
        (48., 48., 440., 530.),
        (148., 148., 440., 530.),
        (248., 248., 440., 530.),
    ] {
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, x1, y0, y1 },
            stroke_width: 0.5,
            dashed: false,
        });
    }
    let mut table = infer_positioned_table_from_graphics(&parsed, 0, &parsed.graphics[1..])
        .expect("source comparison grid");
    table
        .docx_table
        .get_or_insert_with(|| docx_table_model_from_ocr_table(&table.table));

    let xml = packaged(parsed.clone(), std::slice::from_ref(&table));
    assert_eq!(xml.matches("<w:tbl>").count(), 2, "{xml}");
    assert_eq!(xml.matches("<wp:inline").count(), 2, "{xml}");
    let (_, after_label) = xml.split_once("(Source:").unwrap();
    let (paragraph, _) = after_label.split_once("</w:p>").unwrap();
    let (_, after_image) = paragraph.split_once("</wp:inline>").unwrap();
    assert!(after_image.contains(")</w:t>"));
    assert!(xml.contains("w:hRule=\"atLeast\""));

    // 本文の上に描いた図は、文字画像として再配置しない。
    text.text = "Overlay".into();
    text.bounds = ParsedBounds {
        x0: 382.,
        x1: 414.,
        y0: 390.,
        y1: 398.,
    };
    text.baseline_y = Some(390.);
    parsed.text_elements.push(text);
    let xml = packaged(parsed, &[table]);
    assert!(!xml.contains("<wp:inline"), "{xml}");
    assert_eq!(xml.matches("<wp:anchor").count(), 2, "{xml}");
}

/// 行ごとに枠数の異なる公告を、枠の中の表と同じ行へ戻す。
#[test]
fn closed_notice_rows_can_have_different_column_counts() {
    let mut parsed = source(2, &[]);
    let mut text = parsed.text_elements[0].clone();
    parsed.text_elements.retain(|t| t.page != 0);
    let mut tables = Vec::new();
    for (row, (top, bottom, slots)) in [
        (650., 510., &[(50., 208.), (219., 377.), (388., 546.)][..]),
        (495., 355., &[(50., 292.), (304., 546.)][..]),
    ]
    .into_iter()
    .enumerate()
    {
        for (column, &(left, right)) in slots.iter().enumerate() {
            for bounds in [
                ParsedBounds {
                    x0: left,
                    x1: left,
                    y0: bottom,
                    y1: top,
                },
                ParsedBounds {
                    x0: right,
                    x1: right,
                    y0: bottom,
                    y1: top,
                },
                ParsedBounds {
                    x0: left,
                    x1: right,
                    y0: top,
                    y1: top,
                },
                ParsedBounds {
                    x0: left,
                    x1: right,
                    y0: bottom,
                    y1: bottom,
                },
            ] {
                parsed.graphics.push(ParsedGraphicElement {
                    page: 0,
                    bounds,
                    stroke_width: 0.5,
                    dashed: false,
                });
            }
            let baseline = top - 24. - 7. * column as f32;
            text.bounds = ParsedBounds {
                x0: left + 10.,
                x1: right - 10.,
                y0: baseline,
                y1: baseline + 10.,
            };
            text.baseline_y = Some(text.bounds.y0);
            text.text = format!("Financial statement for public notice {row} {column}");
            parsed.text_elements.push(text.clone());
            let mut table = positioned_table(0);
            table.bounds = ParsedBounds {
                x0: left + 10.,
                x1: right - 10.,
                y0: bottom + 8.,
                y1: top - 48.,
            };
            table.table =
                OcrTable::new(vec![vec![format!("ITEM {row} {column}"), "BALANCE".into()]]);
            tables.push(table);
        }
    }
    let xml = packaged(parsed, &tables);
    assert_eq!(xml.matches("<w:tbl>").count(), 7, "{xml}");
    for (row, columns) in [(0, 3), (1, 2)] {
        for column in 0..columns {
            let label = format!("Financial statement for public notice {row} {column}");
            let (_, after) = xml.split_once(&label).unwrap();
            assert!(
                after
                    .split_once("</w:tbl>")
                    .unwrap()
                    .0
                    .contains(&format!("ITEM {row} {column}"))
            );
        }
    }
}

/// 表を引用する短い続きは、元の高さの隣接セルに置く。
#[test]
fn quoted_landscape_table_text_can_share_the_table_height() {
    let table = positioned_table(0);
    let bounds = table.bounds;
    let label = |text: &str, left_x: f32| StructuredBlock::Paragraph {
        top_y: bounds.y1 - 15.,
        flow_index: 0,
        line: StructuredTextLine {
            top_y: bounds.y1 - 15.,
            left_x,
            right_x: left_x + 32.,
            alignment: ParagraphAlignment::Left,
            text: text.into(),
            runs: vec![StructuredTextRun {
                text: text.into(),
                style: StructuredTextStyle {
                    font_size: 8.,
                    ..Default::default()
                },
            }],
            split_from_row: false,
            tab_baseline: None,
            algorithm_marker_baseline: None,
        },
        tabs: None,
    };
    let mut blocks = vec![
        StructuredBlock::Table {
            order_index: 0,
            top_y: bounds.y1,
            table,
            band_rank: (false, 0),
        },
        label("」に改める。", bounds.x1),
    ];
    let plans = landscape_table_quotes::plans(&blocks, 40., 410.);
    let plan = &plans[&0];
    assert_eq!(plan.last, 1);
    let docx_rs::TableChild::TableRow(row) = &plan.table.rows[0];
    assert_eq!(row.cells.len(), 2);

    blocks[1] = label("別個の本文", bounds.x1);
    assert!(landscape_table_quotes::plans(&blocks, 40., 410.).is_empty());
    blocks[1] = label("」に改める。", bounds.x1 + 12.);
    assert!(landscape_table_quotes::plans(&blocks, 40., 410.).is_empty());
}

/// 用紙の高さの 7 割に満たない縦罫線（官報 0341・0477。下に段をまたぐ囲みがある段の区切り）は、
/// ページ全体の段の区切りにせず、一部の高さの区切りとして扱う。
#[test]
fn a_separator_shorter_than_seven_tenths_of_the_page_is_not_a_full_band_edge() {
    let (mut parsed, tables) = banded_source(false);
    let full = column_bands::column_band_edges(&parsed, 0, &tables);
    assert_eq!(full.len(), 1, "{full:?}");
    for graphic in &mut parsed.graphics {
        if graphic.bounds.x0 == 290. {
            graphic.bounds.y0 = 230.;
            graphic.bounds.y1 = 760.;
        }
    }
    assert!(column_bands::column_band_edges(&parsed, 0, &tables).is_empty());
}

/// 縦書きの公告のセルは、原本の字の範囲より字の余裕の分だけ下へ延びる（官報 0954 の組織変更
/// 公告）。その後の本文の空きは、範囲の下端ではなくセルの下端から測る（範囲の下端から測ると
/// 余裕の分を二重に足し、囲みが原本より高くなる）。
#[test]
fn text_below_a_vertical_notice_cell_is_spaced_from_the_cell_bottom() {
    let (mut parsed, mut tables) = banded_source(false);
    // 左の段の中で、表の右に、範囲（500〜560）より 15pt 低い 485 まで延びる縦書きのセルを置く。
    tables[0].bounds.x1 = 150.;
    let notice = &mut tables[1];
    notice.bounds.x0 = 160.;
    notice.bounds.x1 = 248.;
    notice.vertical_notice = Some(Box::new(Table::without_borders(vec![
        TableRow::new(vec![TableCell::new()])
            .row_height(1500.)
            .height_rule(HeightRule::Exact),
    ])));
    notice.row_heights_twips = vec![1500.];
    parsed.text_elements.push(ParsedTextElement {
        horizontal_scale: None,
        underline: None,
        baseline_y: None,
        page: 0,
        bounds: ParsedBounds {
            x0: 52.,
            x1: 120.,
            y0: 462.,
            y1: 470.,
        },
        font_size: 8.,
        font_name: Some("Helvetica".into()),
        fill_color: None,
        text: "NEXT NOTICE".into(),
        source_background: None,
        fill_stroke_width: None,
        font_weight: None,
    });
    let xml = packaged(parsed, &tables);
    let index = xml.find("NEXT NOTICE").unwrap();
    let preceding = &xml[..index];
    let start = preceding
        .rfind("<w:p>")
        .max(preceding.rfind("<w:p "))
        .unwrap();
    let paragraph = &xml[start..index];
    // セルの下端 485 から 470 まで 15pt。
    assert!(paragraph.contains("w:before=\"300\""), "{paragraph}");
}
