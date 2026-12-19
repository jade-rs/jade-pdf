//! 別ページの表が実段組を無効化せず、表末尾にも原本ページ境界を保持する回帰。
use super::*;

#[path = "page_section_evidence.rs"]
mod evidence;

#[path = "band_columns_tests.rs"]
mod band_columns;
use evidence::sections;

/// 自作の2行2列の表を、原本ページ末尾に配置する。
fn positioned_table(page: usize) -> PositionedTable {
    PositionedTable {
        page,
        bounds: ParsedBounds {
            x0: 48.,
            y0: 500.,
            x1: 248.,
            y1: 560.,
        },
        stroke_width: 0.5,
        font_name: Some("Helvetica".into()),
        font_embedded: false,
        embedded_face: None,
        font_size: Some(11.),
        column_widths_twips: vec![2000; 2],
        source_rule_grid: None,
        row_heights_twips: vec![600.; 2],
        legacy_source_grid_row_heights: None,
        source_row_heights_twips: None,
        table: OcrTable::new(
            (0..2)
                .map(|row| {
                    (0..2)
                        .map(|column| format!("TABLE PAGE{page} R{row}C{column}"))
                        .collect()
                })
                .collect(),
        ),
        cell_underlines: vec![vec![false; 2]; 2],
        cell_alignments: vec![vec![ParagraphAlignment::Left; 2]; 2],
        plain_source_grid: false,
        row_heights_are_minimums: false,
        docx_table: None,
        native_cells: vec![vec![None; 2]; 2],
        source_cell_runs: Vec::new(),
        nested_tables: Vec::new(),
        tier_cut_edges: [None; 2],
        vertical_notice: None,
    }
}

/// 一方だけに表を持つ原本を所有データから梱包し、実際の本文XMLを読む。
fn table_and_columns(table_page: usize) -> String {
    let mut parsed = source(2, &[]);
    parsed
        .text_elements
        .retain(|text| text.page != table_page || text.bounds.x0 == 48.);
    packaged(parsed, &[positioned_table(table_page)])
}

/// 本文がない表・画像ページも、同じ本番構築・ZIP経路で検証する。
fn packaged(mut parsed: ParsedDocument, tables: &[PositionedTable]) -> String {
    let summary = tables.first().map(|table| table.table.clone());
    let docx =
        build_structured_docx_from_owned_images(&mut parsed, &summary, tables, &Default::default())
            .unwrap();
    let bytes = pack_docx_to_bytes(docx, &[]).unwrap();
    document_xml(bytes)
}

/// 本番file/bytes経路が渡す推定表の互換要約も、他ページの段組を無効化しない。
#[test]
fn inferred_table_summary_preserves_other_pages_columns() {
    let mut parsed = source(2, &[]);
    parsed.text_elements.retain(|text| text.page != 0);
    let table = positioned_table(0);
    let summary = Some(table.table.clone());
    let docx = build_structured_docx_from_owned_images(
        &mut parsed,
        &summary,
        &[table],
        &Default::default(),
    )
    .unwrap();
    let xml = document_xml(pack_docx_to_bytes(docx, &[]).unwrap());
    let sections = sections(&xml);
    assert_eq!(
        sections.len(),
        2,
        "inferred table summary must preserve source sections"
    );
    assert_eq!((sections[0].columns, sections[0].tables), (1, 1));
    assert_eq!((sections[1].columns, sections[1].tables), (2, 0));
    assert!(sections[1].text.contains("PAGEB RIGHT 1"));
}

/// 段間を横切る未分割行が本文内に残るページへ、狭い実段組を適用しない。
#[test]
fn unsplit_body_row_crossing_the_gutter_does_not_enter_columns() {
    let mut parsed = source(2, &[]);
    let mut wide = parsed.text_elements[0].clone();
    wide.bounds.x1 = 550.;
    wide.bounds.y0 = 682.;
    wide.bounds.y1 = 693.;
    wide.baseline_y = Some(682.);
    wide.text = "FULL WIDTH BODY ROW".into();
    parsed.text_elements.push(wide);
    let pages = text_lines_by_page_from_pdf_text_elements(&parsed, &[]);
    assert!(
        detected_text_columns_for_page(&parsed, &pages[0], &[]).is_none(),
        "unsplit body row crossing the gutter must not be forced into a narrow column"
    );
}

/// 梱包済みDOCXから、Wordが解釈する本文を読み出す。
fn document_xml(bytes: Vec<u8>) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 表だけのページがあっても、他のページの二段組を一列へ戻さない。
#[test]
fn table_only_page_preserves_later_columns() {
    let mut parsed = source(2, &[]);
    parsed.text_elements.retain(|text| text.page != 0);
    let xml = packaged(parsed, &[positioned_table(0)]);
    let sections = sections(&xml);
    assert_eq!(
        sections.len(),
        2,
        "table-only page must not disable page-local sections"
    );
    assert_eq!((sections[0].columns, sections[0].tables), (1, 1));
    assert!(sections[0].text.contains("TABLE PAGE0 R1C1"));
    assert_eq!((sections[1].columns, sections[1].tables), (2, 0));
    assert!(sections[1].text.contains("PAGEB RIGHT 1"));
}

/// 縦書きの上下の表は、両方の原本の端が確認できる場合に横位置をそろえる。
#[test]
fn vertical_table_pair_shares_the_source_width_with_verified_edges() {
    let mut parsed = source(2, &[]);
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.text_elements.clear();
    parsed.pages[0].rotation = vertical_pages::MARK + 360;
    let first = positioned_table(0);
    let mut second = positioned_table(0);
    second.bounds.x0 = 280.0;
    second.bounds.x1 = 480.0;
    second.bounds.y1 -= 1.0;
    second.table.rows[0][0] = "SECOND TABLE".into();
    let tables = [first, second];
    parsed.graphics = tables
        .iter()
        .flat_map(|table| {
            let bounds = table.bounds;
            [bounds.x0, bounds.x1].map(|x| ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: x,
                    x1: x,
                    ..bounds
                },
                stroke_width: 0.5,
                dashed: false,
            })
        })
        .collect();

    let paired = packaged(parsed.clone(), &tables);
    assert_eq!(paired.matches("<w:tbl>").count(), 3);
    assert!(paired.contains("<w:gridCol w:w=\"640\""));
    assert_eq!(paired.matches("SECOND TABLE").count(), 1);

    parsed.graphics.pop();
    let separate = packaged(parsed, &tables);
    assert_eq!(separate.matches("<w:tbl>").count(), 2);
    assert_eq!(separate.matches("SECOND TABLE").count(), 1);
}

/// 二つの描画命令に分けられた端の罫線も、つながっていれば上段・下段で送り幅を共有する。
#[test]
fn vertical_table_pair_uses_contiguous_segments_at_the_source_edge() {
    let mut parsed = source(2, &[]);
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.text_elements.clear();
    parsed.pages[0].rotation = vertical_pages::MARK + 360;
    let first = positioned_table(0);
    let mut second = positioned_table(0);
    second.bounds.x0 = 280.0;
    second.bounds.x1 = 480.0;
    let tables = [first, second];
    for table in &tables {
        let bounds = table.bounds;
        for x in [bounds.x0, bounds.x1] {
            for (y0, y1) in [(530.0, bounds.y1), (bounds.y0, 530.0)] {
                parsed.graphics.push(ParsedGraphicElement {
                    page: 0,
                    bounds: ParsedBounds {
                        x0: x,
                        y0,
                        x1: x,
                        y1,
                    },
                    stroke_width: 0.5,
                    dashed: false,
                });
            }
        }
    }
    let paired = packaged(parsed.clone(), &tables);
    assert_eq!(paired.matches("<w:tbl>").count(), 3);

    parsed.graphics.last_mut().unwrap().bounds.y1 -= 4.0;
    let separate = packaged(parsed, &tables);
    assert_eq!(separate.matches("<w:tbl>").count(), 2);
}

/// 縦書きの上段本文と下段の罫線表は、原本で重なる送り幅を共有する。
#[test]
fn vertical_prose_shares_the_source_width_with_the_ruled_table_below_it() {
    let mut parsed = source(2, &[]);
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.pages[0].rotation = vertical_pages::MARK + 360;
    let line = parsed.text_elements[0].clone();
    parsed.text_elements = [
        (548.0, "UPPER FIRST LINE"),
        (531.0, "UPPER SECOND LINE"),
        (510.0, "UPPER THIRD LINE"),
        (480.0, "FOLLOWING BODY LINE"),
    ]
    .into_iter()
    .map(|(top, text)| {
        let mut line = line.clone();
        line.bounds = ParsedBounds {
            x0: 62.0,
            y0: top - 8.0,
            x1: 174.0,
            y1: top,
        };
        line.baseline_y = Some(top - 8.0);
        line.text = text.into();
        line
    })
    .collect();

    let mut table = positioned_table(0);
    table.bounds.x0 = 340.0;
    table.bounds.x1 = 540.0;
    let bounds = table.bounds;
    parsed.graphics = [bounds.x0, bounds.x1]
        .into_iter()
        .map(|x| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                x1: x,
                ..bounds
            },
            stroke_width: 0.5,
            dashed: false,
        })
        .collect();
    let xml = packaged(parsed.clone(), std::slice::from_ref(&table));
    assert_eq!(xml.matches("<w:tbl>").count(), 2);
    let wrapper_end = xml.rfind("</w:tbl>").unwrap();
    assert!(xml.find("UPPER THIRD LINE").unwrap() < wrapper_end);
    assert!(xml.find("FOLLOWING BODY LINE").unwrap() > wrapper_end);

    parsed.graphics.pop();
    let separate = packaged(parsed, &[table]);
    assert_eq!(separate.matches("<w:tbl>").count(), 1);
    assert_eq!(separate.matches("UPPER THIRD LINE").count(), 1);
}

/// 狭い表を挟む上下段も、原本と同じ送り幅で同時に組む。
#[test]
fn vertical_tables_and_side_prose_share_one_source_region() {
    let mut parsed = source(2, &[]);
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.pages[0].rotation = vertical_pages::MARK + 360;
    parsed.pages[0].width = 842.0;
    parsed.pages[0].height = 595.0;
    let sample = parsed.text_elements[0].clone();
    parsed.text_elements.clear();
    for (left, right, top, text) in [
        (70., 210., 350., "TOP OUTER PROSE"),
        (645., 780., 348., "BOTTOM OUTER PROSE"),
        (72., 210., 300., "TOP MORE PROSE"),
        (645., 780., 290., "BOTTOM MORE PROSE"),
        (72., 210., 188., "TOP LAST PROSE"),
    ] {
        let mut line = sample.clone();
        line.text = text.into();
        line.font_size = 8.;
        line.baseline_y = Some(top - 8.);
        line.bounds = ParsedBounds {
            x0: left,
            x1: right,
            y0: top - 8.,
            y1: top,
        };
        parsed.text_elements.push(line);
    }
    let tables = [
        (70., 780., 363., 430., "PRECEDING TABLE"),
        (260., 415., 180., 360., "FIRST MIDDLE TABLE"),
        (440., 600., 180., 360., "SECOND MIDDLE TABLE"),
        (625., 780., 180., 240., "BOTTOM OUTER TABLE"),
    ]
    .map(|(x0, x1, y0, y1, name)| {
        let mut table = positioned_table(0);
        table.bounds = ParsedBounds { x0, x1, y0, y1 };
        table.column_widths_twips = vec![((x1 - x0) * 10.0) as usize; 2];
        table.row_heights_twips = vec![(y1 - y0) * 10.; 2];
        table.table.rows[0][0] = name.into();
        table
    });
    for table in &tables {
        let bounds = table.bounds;
        for x in [bounds.x0, bounds.x1] {
            parsed.graphics.push(ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: x,
                    x1: x,
                    ..bounds
                },
                stroke_width: 0.5,
                dashed: false,
            });
        }
    }
    let xml = packaged(parsed.clone(), &tables);
    let position = |text| xml.find(text).unwrap();
    assert!(position("TOP OUTER PROSE") < position("FIRST MIDDLE TABLE"));
    assert!(position("FIRST MIDDLE TABLE") < position("SECOND MIDDLE TABLE"));
    assert!(position("SECOND MIDDLE TABLE") < position("BOTTOM OUTER PROSE"));
    assert!(position("BOTTOM OUTER PROSE") < position("BOTTOM OUTER TABLE"));
    for label in ["TOP LAST PROSE", "BOTTOM OUTER TABLE", "TOP OUTER PROSE"] {
        assert_eq!(xml.matches(label).count(), 1);
    }

    parsed.text_elements[0].bounds.x1 = 280.;
    let separate = packaged(parsed, &tables);
    assert!(
        separate.find("FIRST MIDDLE TABLE").unwrap() < separate.find("TOP OUTER PROSE").unwrap()
    );
}

/// 原本の段間罫線が本文と片側の表を区切る末尾を、二段のまま組む。
#[test]
fn vertical_tail_with_a_source_divider_keeps_both_lanes() {
    let mut parsed = source(2, &[]);
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.pages[0].rotation = vertical_pages::MARK + 360;
    parsed.pages[0].width = 842.;
    parsed.pages[0].height = 595.;
    let sample = parsed.text_elements[0].clone();
    parsed.text_elements.clear();
    for (x0, x1, top, label) in [
        (65., 200., 228., "TOP FIRST LINE"),
        (452., 600., 224., "BOTTOM FIRST LINE"),
        (72., 400., 202., "TOP SECOND LINE"),
        (453., 510., 194., "BOTTOM PAIRED"),
        (620., 770., 194., "BOTTOM FOLLOWER"),
        (75., 410., 132., "TOP FINAL PROSE"),
        (460., 775., 105., "BOTTOM WITH SIDE TABLE"),
        (460., 790., 54., "BOTTOM LAST LINE"),
    ] {
        let mut line = sample.clone();
        line.text = label.into();
        line.font_size = 8.;
        line.baseline_y = Some(top - 8.);
        line.bounds = ParsedBounds {
            x0,
            x1,
            y0: top - 8.,
            y1: top,
        };
        parsed.text_elements.push(line);
    }
    let tables = [
        (70., 780., 233., 350., "PRECEDING TABLE"),
        (70., 413., 46., 108., "UPPER TAIL TABLE"),
    ]
    .map(|(x0, x1, y0, y1, name)| {
        let mut table = positioned_table(0);
        table.bounds = ParsedBounds { x0, x1, y0, y1 };
        table.column_widths_twips = vec![((x1 - x0) * 10.0) as usize; 2];
        table.row_heights_twips = vec![(y1 - y0) * 10.; 2];
        table.table.rows[0][0] = name.into();
        table
    });
    for table in &tables {
        let bounds = table.bounds;
        for x in [bounds.x0, bounds.x1] {
            parsed.graphics.push(ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: x,
                    x1: x,
                    ..bounds
                },
                stroke_width: 0.5,
                dashed: false,
            });
        }
    }
    parsed.graphics.push(ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds {
            x0: 425.,
            x1: 425.,
            y0: 46.,
            y1: 230.,
        },
        stroke_width: 0.36,
        dashed: false,
    });

    let xml = packaged(parsed.clone(), &tables);
    let upper = xml.find("UPPER TAIL TABLE").unwrap();
    assert!(xml.find("TOP FIRST LINE").unwrap() < upper);
    assert!(upper < xml.find("BOTTOM FIRST LINE").unwrap());
    for label in ["BOTTOM PAIRED", "BOTTOM FOLLOWER", "BOTTOM LAST LINE"] {
        assert_eq!(xml.matches(label).count(), 1);
    }

    parsed.graphics.pop();
    let separate = packaged(parsed, &tables);
    assert!(
        separate.find("BOTTOM FIRST LINE").unwrap() < separate.find("UPPER TAIL TABLE").unwrap()
    );
}

/// 二段で対応する比較表と、その前後の本文を原本と同じ並びで組む。
#[test]
fn aligned_vertical_comparison_keeps_the_prose_around_each_table() {
    let mut parsed = source(2, &[]);
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.pages[0].rotation = vertical_pages::MARK + 360;
    parsed.pages[0].width = 842.;
    parsed.pages[0].height = 595.;
    let sample = parsed.text_elements[0].clone();
    parsed.text_elements.clear();
    for (x0, x1, labels) in [
        (
            81.,
            260.,
            ["UPPER LEAD", "UPPER SECOND", "UPPER FOLLOW", "UPPER LAST"],
        ),
        (
            436.,
            750.,
            ["LOWER LEAD", "LOWER SECOND", "LOWER FOLLOW", "LOWER LAST"],
        ),
    ] {
        for (top, text) in [542., 528., 224., 210.].into_iter().zip(labels) {
            let mut line = sample.clone();
            line.text = text.into();
            line.font_size = 8.;
            line.baseline_y = Some(top - 8.);
            line.bounds = ParsedBounds {
                x0,
                x1,
                y0: top - 8.,
                y1: top,
            };
            parsed.text_elements.push(line);
        }
    }
    let tables = [
        (83., 411., "UPPER COMPARISON"),
        (439., 767., "LOWER COMPARISON"),
    ]
    .map(|(x0, x1, name)| {
        let mut table = positioned_table(0);
        table.bounds = ParsedBounds {
            x0,
            x1,
            y0: 234.,
            y1: 514.,
        };
        table.column_widths_twips = vec![3280; 2];
        table.row_heights_twips = vec![2800.; 2];
        table.table.rows[0][0] = name.into();
        table
    });
    for table in &tables {
        let bounds = table.bounds;
        for x in [bounds.x0, bounds.x1] {
            parsed.graphics.push(ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: x,
                    x1: x,
                    ..bounds
                },
                stroke_width: 0.5,
                dashed: false,
            });
        }
    }
    let xml = packaged(parsed.clone(), &tables);
    let body = xml.split_once("<w:body>").unwrap().1;
    assert!(body.starts_with("<w:tbl>"));
    let labels = [
        "UPPER LEAD",
        "UPPER COMPARISON",
        "UPPER LAST",
        "LOWER LEAD",
        "LOWER COMPARISON",
        "LOWER LAST",
    ];
    let positions = labels.map(|text| xml.find(text).unwrap());
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    for label in labels {
        assert_eq!(xml.matches(label).count(), 1);
    }

    // 片側をまたぐ行があれば、既存の本文と表の流れを保つ。
    parsed.text_elements[0].bounds.x1 = 450.;
    let separate = packaged(parsed.clone(), &tables);
    assert!(
        separate
            .split_once("<w:body>")
            .unwrap()
            .1
            .starts_with("<w:p")
    );

    // 対応する行が片方の送り位置から外れていれば、二段に推定しない。
    parsed.text_elements[0].bounds.x1 = 260.;
    parsed.text_elements[4].bounds.y0 -= 3.;
    parsed.text_elements[4].bounds.y1 -= 3.;
    parsed.text_elements[4].baseline_y = parsed.text_elements[4].baseline_y.map(|y| y - 3.);
    let unaligned = packaged(parsed, &tables);
    assert!(
        unaligned
            .split_once("<w:body>")
            .unwrap()
            .1
            .starts_with("<w:p")
    );
}

/// 比較表の前後で同じ高さにある本文を、一つの送り幅に収める。
#[test]
fn vertical_comparison_prose_shares_lines_in_a_mixed_page() {
    let mut parsed = source(2, &[]);
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.pages[0].rotation = vertical_pages::MARK + 360;
    parsed.pages[0].width = 842.;
    parsed.pages[0].height = 595.;
    let sample = parsed.text_elements[0].clone();
    parsed.text_elements.clear();
    for (top, left, right) in [
        (532., "LEAD A", "LEAD B"),
        (518., "NEXT A", "NEXT B"),
        (338., "AFTER A", "AFTER B"),
        (324., "LAST A", "LAST B"),
    ] {
        for (x0, x1, text) in [(83., 245., left), (439., 610., right)] {
            let mut line = sample.clone();
            line.text = text.into();
            line.font_size = 8.;
            line.baseline_y = Some(top - 8.);
            line.bounds = ParsedBounds {
                x0,
                x1,
                y0: top - 8.,
                y1: top,
            };
            parsed.text_elements.push(line);
        }
    }
    let tables = [
        (83., 411., 350., 501., "COMPARISON A"),
        (439., 767., 350., 501., "COMPARISON B"),
        (70., 781., 100., 300., "FOLLOWING TABLE"),
    ]
    .map(|(x0, x1, y0, y1, text)| {
        let mut table = positioned_table(0);
        table.bounds = ParsedBounds { x0, x1, y0, y1 };
        table.column_widths_twips = vec![((x1 - x0) * 10.) as usize; 2];
        table.row_heights_twips = vec![(y1 - y0) * 10.; 2];
        table.table.rows[0][0] = text.into();
        for x in [x0, x1] {
            parsed.graphics.push(ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: x,
                    x1: x,
                    y0,
                    y1,
                },
                stroke_width: 0.5,
                dashed: false,
            });
        }
        table
    });
    let xml = packaged(parsed.clone(), &tables);
    for (left, right) in [
        ("LEAD A", "LEAD B"),
        ("NEXT A", "NEXT B"),
        ("AFTER A", "AFTER B"),
        ("LAST A", "LAST B"),
    ] {
        let row = &xml[xml.find(left).unwrap()..xml.find(right).unwrap()];
        assert!(row.contains("<w:tab />"));
        assert!(!row.contains("</w:p>"));
        assert_eq!(xml.matches(left).count(), 1);
        assert_eq!(xml.matches(right).count(), 1);
    }
    assert!(xml.find("LAST B").unwrap() < xml.find("FOLLOWING TABLE").unwrap());

    let shifted = &mut parsed.text_elements[7];
    shifted.bounds.y0 -= 3.;
    shifted.bounds.y1 -= 3.;
    shifted.baseline_y = shifted.baseline_y.map(|y| y - 3.);
    let separate = packaged(parsed, &tables);
    assert!(!separate.contains("<w:tab />"));
}

/// 実段組みの一段目で、表の脇に収まる本文と罫線表を同じ送り幅に収める。
#[test]
fn vertical_tier_keeps_prose_alongside_paired_tables() {
    let mut parsed = source(2, &[]);
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.pages[0].rotation = vertical_pages::MARK + 720;
    parsed.pages[0].width = 842.;
    parsed.pages[0].height = 1190.;
    let sample = parsed.text_elements[0].clone();
    parsed.text_elements.clear();
    for (x0, x1, top, text) in [
        (65., 420., 1050., "FIRST TIER PROSE"),
        (65., 395., 764., "BEFORE PAIRED TABLES"),
        (220., 227., 730.3, "甲"),
        (66., 92., 715., "乙丙丁"),
        (217., 224., 690., "戊"),
        (66., 92., 676., "己庚辛"),
        (210., 217., 648.1, "壬"),
        (417., 424., 647.9, "癸"),
        (429.25, 789., 550., "SECOND TIER PROSE"),
    ] {
        let mut line = sample.clone();
        line.text = text.into();
        line.font_size = 8.;
        line.baseline_y = Some(top - 8.);
        line.bounds = ParsedBounds {
            x0,
            x1,
            y0: top - 8.,
            y1: top,
        };
        parsed.text_elements.push(line);
    }
    let tables = [
        (97., 209., "FIRST TIER TABLE"),
        (230., 417., "SECOND TIER TABLE"),
    ]
    .map(|(x0, x1, text)| {
        let mut table = positioned_table(0);
        let bounds = ParsedBounds {
            x0,
            x1,
            y0: 640.,
            y1: 730.,
        };
        table.bounds = bounds;
        table.column_widths_twips = vec![((x1 - x0) * 10.) as usize; 2];
        table.row_heights_twips = vec![900.; 2];
        table.table.rows[0][0] = text.into();
        for x in [x0, x1] {
            parsed.graphics.push(ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: x,
                    x1: x,
                    ..bounds
                },
                stroke_width: 0.5,
                dashed: false,
            });
        }
        table
    });
    let xml = packaged(parsed.clone(), &tables);
    let parts = [
        "BEFORE PAIRED TABLES",
        "乙丙丁",
        "己庚辛",
        "FIRST TIER TABLE",
        "甲",
        "戊",
        "壬",
        "SECOND TIER TABLE",
        "癸",
        "SECOND TIER PROSE",
    ];
    let positions = parts.map(|text| xml.find(text).unwrap());
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(xml.matches("w:type=\"column\"").count(), 1);
    assert!(parts.iter().all(|text| xml.matches(text).count() == 1));

    parsed.graphics.pop();
    let separate = packaged(parsed, &tables);
    assert!(separate.find("甲").unwrap() < separate.find("FIRST TIER TABLE").unwrap());
}

/// 最終ページの表のために前ページの左右段を一つの縦列へ流さない。
#[test]
fn table_on_last_page_preserves_earlier_columns_and_cells() {
    let xml = table_and_columns(1);
    assert_eq!(
        xml.matches("w:num=\"2\"").count(),
        1,
        "table on another page must not erase columns"
    );
    assert_eq!(xml.matches("<w:sectPr").count(), 2);
    assert_eq!(xml.matches("<w:tbl>").count(), 1);
    for row in 0..2 {
        for column in 0..2 {
            assert_eq!(
                xml.matches(&format!("TABLE PAGE1 R{row}C{column}")).count(),
                1
            );
        }
    }
    assert!(xml.contains("PAGEA LEFT 1") && xml.contains("PAGEA RIGHT 1"));
}

/// 表が最後のblockでも、次ページの実段組に表や本文を取り残さない。
#[test]
fn table_at_page_end_keeps_its_own_section_before_later_columns() {
    let xml = table_and_columns(0);
    let sections = sections(&xml);
    assert_eq!(
        sections.len(),
        2,
        "last table must retain its source page boundary"
    );
    assert_eq!((sections[0].columns, sections[0].tables), (1, 1));
    assert!(sections[0].text.contains("TABLE PAGE0 R1C1"));
    assert!(sections[0].text.contains("PAGEA LEFT 1"));
    assert!(!sections[0].text.contains("PAGEB"));
    assert_eq!((sections[1].columns, sections[1].tables), (2, 0));
    assert!(
        sections[1].text.contains("PAGEB LEFT 1") && sections[1].text.contains("PAGEB RIGHT 1")
    );
    assert!(!sections[1].text.contains("TABLE PAGE0"));
}

/// 本文のないfloating画像ページも、A4既定値へ変えず原本寸法で保持する。
#[test]
fn floating_image_only_page_keeps_source_size_and_later_columns() {
    let mut parsed = source(2, &[0]);
    parsed.text_elements.retain(|text| text.page != 0);
    parsed.image_elements[0].floating = true;
    parsed.pages[0].width = 420.;
    parsed.pages[0].height = 300.;
    let xml = packaged(parsed, &[]);
    let sections = sections(&xml);
    assert_eq!(sections.len(), 2);
    assert_eq!(
        (sections[0].width, sections[0].height),
        (8400, 6000),
        "floating-only source page must retain its own dimensions"
    );
    assert_eq!((sections[0].columns, sections[0].drawings), (1, 1));
    assert_eq!((sections[1].columns, sections[1].drawings), (2, 0));
}

/// 全ページに同じ上下見出しを持ち、最初だけ本文が空の原本を作る。
fn header_only_first_page() -> ParsedDocument {
    let mut parsed = source(2, &[]);
    parsed.text_elements.retain(|text| text.page != 0);
    let template = parsed.text_elements[0].clone();
    for page in 0..2 {
        for (text, top) in [("RUNNING HEADER", 752.), ("RUNNING FOOTER", 40.)] {
            let mut line = template.clone();
            line.page = page;
            line.text = text.into();
            line.font_size = 9.;
            line.bounds = ParsedBounds {
                x0: 190.,
                x1: 350.,
                y0: top - 9.,
                y1: top,
            };
            line.baseline_y = Some(top - 9.);
            parsed.text_elements.push(line);
        }
    }
    parsed
}

/// 見出し移動後に本文が空でも、source pageとそのpart参照を捨てない。
#[test]
fn header_only_page_keeps_source_boundary_before_later_columns() {
    let mut parsed = header_only_first_page();
    let docx =
        build_structured_docx_from_owned_images(&mut parsed, &None, &[], &Default::default())
            .unwrap();
    let bytes = pack_docx_to_bytes(docx, &[]);
    assert!(
        bytes.is_ok(),
        "header-only page must preserve source section and parts: {:?}",
        bytes.as_ref().err()
    );
    let bytes = bytes.unwrap();
    evidence::assert_chrome_relationships(&bytes);
    let xml = document_xml(bytes);
    let sections = sections(&xml);
    assert_eq!(
        sections.len(),
        2,
        "header-only page must preserve source section and parts"
    );
    assert_eq!((sections[0].width, sections[0].height), (12240, 15840));
    assert!(sections[0].text.is_empty());
    assert_eq!((sections[0].columns, sections[1].columns), (1, 2));
    assert!(sections[1].text.contains("PAGEB RIGHT 1"));
    assert!(!xml.contains("RUNNING HEADER") && !xml.contains("RUNNING FOOTER"));
}

proptest! {
    /// 表・画像・本文なしの並びを変えても、各source pageの内容を他sectionへ流さない。
    #[test]
    fn page_local_tables_images_and_bodyless_pages_preserve_ownership(
        page_count in 2usize..=5,
        table_mask in 0u8..32,
        image_mask in 0u8..32,
        bodyless_mask in 0u8..32,
    ) {
        // 最終ページは必ず二段組。残りのページの全組合せを同じ本番経路で検証する。
        let earlier = (1usize << (page_count - 1)) - 1;
        let table_mask = usize::from(table_mask) & earlier;
        let image_mask = usize::from(image_mask) & earlier;
        let bodyless_mask = usize::from(bodyless_mask) & (table_mask | image_mask);
        let image_pages: Vec<_> = (0..page_count)
            .filter(|page| image_mask & (1 << page) != 0).collect();
        let mut parsed = source(page_count, &image_pages);
        parsed.text_elements.retain(|text| bodyless_mask & (1 << text.page) == 0);
        for image in &mut parsed.image_elements {
            image.floating = true;
        }
        let tables: Vec<_> = (0..page_count)
            .filter(|page| table_mask & (1 << page) != 0).map(positioned_table).collect();
        let xml = packaged(parsed, &tables);
        let sections = sections(&xml);
        prop_assert_eq!(sections.len(), page_count);
        for (page, section) in sections.iter().enumerate() {
            let has_table = table_mask & (1 << page) != 0;
            let has_image = image_mask & (1 << page) != 0;
            prop_assert_eq!(section.tables, usize::from(has_table));
            prop_assert_eq!(section.drawings, usize::from(has_image));
            prop_assert_eq!(section.columns, if has_table || has_image {1} else {2});
            prop_assert_eq!((section.width, section.height), (12240, 15840));
            let own_marker = format!("PAGE{}", char::from(b'A' + page as u8));
            prop_assert_eq!(section.text.contains(&own_marker), bodyless_mask & (1 << page) == 0);
            for other in 0..page_count {
                if other != page {
                    prop_assert!(!section.text.contains(&format!("PAGE{}", char::from(b'A' + other as u8))), "foreign body page");
                    prop_assert!(!section.text.contains(&format!("TABLE PAGE{other} ")), "foreign table page");
                }
            }
            if has_table {
                for row in 0..2 {
                    for column in 0..2 {
                        prop_assert_eq!(section.text.matches(&format!("TABLE PAGE{page} R{row}C{column}")).count(), 1);
                    }
                }
            }
        }
    }
}

/// 大きい表の範囲に重ねて推定した小さい表は除き、離れた表は残す。
#[test]
fn table_inside_a_larger_table_is_dropped() {
    let large = positioned_table(0);
    let mut small = positioned_table(0);
    small.bounds = ParsedBounds {
        x0: 60.,
        y0: 510.,
        x1: 200.,
        y1: 550.,
    };
    let mut apart = positioned_table(1);
    apart.bounds = small.bounds;
    let kept = drop_tables_inside_larger_tables(vec![large, small, apart]);
    assert_eq!(
        kept.iter()
            .map(|table| (table.page, table.bounds.x0))
            .collect::<Vec<_>>(),
        vec![(0, 48.), (1, 60.)]
    );
}

/// 表の上端がずれていても、両側を覆う原本の段境界があれば左段を先に読み出す。
#[test]
fn staggered_tables_follow_a_verified_column_rule() {
    let mut parsed = source(2, &[]);
    parsed.text_elements.clear();
    let mut left = positioned_table(0);
    left.table = OcrTable::new(vec![
        vec!["LEFT FIRST".into(), "Left 2".into()],
        vec!["Left 3".into(), "Left 4".into()],
    ]);
    let mut right = positioned_table(0);
    right.bounds = ParsedBounds {
        x0: 320.,
        y0: 540.,
        x1: 520.,
        y1: 600.,
    };
    right.table = OcrTable::new(vec![
        vec!["RIGHT FIRST".into(), "Right 2".into()],
        vec!["Right 3".into(), "Right 4".into()],
    ]);
    let tables = [right, left];
    for table in &tables {
        let ParsedBounds { x0, y0, x1, y1 } = table.bounds;
        for (x0, y0, x1, y1) in [
            (x0, y0, x1, y0),
            (x0, y1, x1, y1),
            (x0, y0, x0, y1),
            (x1, y0, x1, y1),
        ] {
            parsed.graphics.push(ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds { x0, y0, x1, y1 },
                stroke_width: 0.5,
                dashed: false,
            });
        }
    }
    let xml = packaged(parsed.clone(), &tables);
    assert!(xml.find("RIGHT FIRST").unwrap() < xml.find("LEFT FIRST").unwrap());
    assert!(!xml.contains("<w:tblpPr"));

    parsed.graphics.push(ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds {
            x0: 285.,
            y0: 480.,
            x1: 285.,
            y1: 630.,
        },
        stroke_width: 0.5,
        dashed: false,
    });
    let height = parsed.pages[0].height;
    let xml = packaged(parsed, &tables);
    assert_eq!(xml.matches("<w:tbl>").count(), 2);
    assert!(xml.find("LEFT FIRST").unwrap() < xml.find("RIGHT FIRST").unwrap());
    assert_eq!(xml.matches("<w:tblpPr").count(), 2);
    for table in &tables {
        let x = table.bounds.x0 * 20.;
        let y = (height - table.bounds.y1) * 20.;
        assert!(xml.contains(&format!(r#"w:tblpX="{x:.0}""#)));
        assert!(xml.contains(&format!(r#"w:tblpY="{y:.0}""#)));
    }
}

/// 官報 1321 の 7 ページ：下の段の頭の囲みと、囲みへ入る行（「を「」）・囲みから出る行（「」に改める。」）を
/// 一行の表にしたときも、その表の前で改段する。改段が表の後になると、表が上の段の終わりに組まれて
/// あふれ、下の段の残りの行が次のページへ送られる。
#[test]
fn a_band_at_the_head_of_the_lower_tier_follows_the_column_break() {
    let mut parsed = source(2, &[]);
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.pages[0].rotation = vertical_pages::MARK + 720;
    parsed.pages[0].width = 842.;
    parsed.pages[0].height = 1190.;
    let sample = parsed.text_elements[0].clone();
    parsed.text_elements.clear();
    for (x0, x1, top, text) in [
        (65., 420., 1050., "FIRST TIER PROSE"),
        (429.6, 444.8, 479.3, "を「"),
        (701.1, 748., 479.9, "」に改める。"),
        (429.25, 789., 380., "SECOND TIER PROSE"),
    ] {
        let mut line = sample.clone();
        line.text = text.into();
        line.font_size = 8.;
        line.baseline_y = Some(top - 8.);
        line.bounds = ParsedBounds {
            x0,
            x1,
            y0: top - 8.,
            y1: top,
        };
        parsed.text_elements.push(line);
    }
    let mut table = positioned_table(0);
    let bounds = ParsedBounds {
        x0: 446.,
        x1: 701.,
        y0: 404.,
        y1: 549.,
    };
    table.bounds = bounds;
    table.font_size = Some(8.);
    table.column_widths_twips = vec![2550; 2];
    table.row_heights_twips = vec![1450.; 2];
    table.table.rows[0][0] = "LOWER TIER BOX".into();
    for x in [bounds.x0, bounds.x1] {
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                x1: x,
                ..bounds
            },
            stroke_width: 0.5,
            dashed: false,
        });
    }
    let xml = packaged(parsed, &[table]);
    let position = |text| xml.find(text).unwrap();
    let column_break = position("w:type=\"column\"");
    assert!(position("FIRST TIER PROSE") < column_break);
    assert!(column_break < position("を「"), "{xml}");
    assert_eq!(xml.matches("w:type=\"column\"").count(), 1);
}
