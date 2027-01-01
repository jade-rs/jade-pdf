//! 他ページの画像が、画像のないページの実段組を無効化しない回帰。
use super::*;
use proptest::prelude::*;
use std::io::{Cursor, Read};

#[path = "floating_image_anchor_tests.rs"]
mod floating_images;

#[path = "source_image_row_tests.rs"]
mod source_image_rows;

#[path = "page_chrome_occurrence_tests.rs"]
mod page_chrome_occurrences;

#[path = "page_table_column_tests.rs"]
mod tables;

#[path = "narrow_text_gutter_tests.rs"]
mod narrow_gutters;

#[path = "column_flow_tests.rs"]
mod column_flow;

#[path = "vertical_tier_alignment_tests.rs"]
mod vertical_tier_alignment;

#[path = "raster_band_tests.rs"]
mod raster_bands;

#[path = "inline_baseline_tests.rs"]
mod inline_baselines;
#[path = "inline_script_gutter_tests.rs"]
mod script_gutters;
#[path = "inline_script_row_tests.rs"]
mod script_rows;

#[path = "separated_box_table_tests.rs"]
mod separated_boxes;

#[path = "figure_gap_tests.rs"]
mod figure_gaps;

#[path = "image_side_label_tests.rs"]
mod image_side_labels;

/// 外部資料を使わず、二つの段と別ページの所有画像を持つ解析結果を作る。
fn source(page_count: usize, image_pages: &[usize]) -> ParsedDocument {
    assert!((2..=5).contains(&page_count));
    let mut parsed = ParsedDocument {
        source_diagonals: Vec::new(),
        quality: Default::default(),
        path: "owned-page-columns.pdf".into(),
        byte_len: 1,
        header: "%PDF-1.7".into(),
        version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
        page_count,
        pages: (0..page_count)
            .map(|page_number| ParsedPage {
                page_number,
                width: 612.,
                height: 792.,
                rotation: 0,
            })
            .collect(),
        graphics: Vec::new(),
        fills: Vec::new(),
        text_elements: Vec::new(),
        image_elements: Vec::new(),
        embedded_fonts: Vec::new(),
        text_preview: String::new(),
    };
    for page in 0..page_count {
        for (column, x) in [("LEFT", 48.), ("RIGHT", 330.)] {
            for row in 0..2 {
                let y = 695. - row as f32 * 25.;
                parsed.text_elements.push(ParsedTextElement {
                    horizontal_scale: None,
                    underline: None,
                    source_background: None,
                    fill_stroke_width: None,
                    font_weight: None,
                    baseline_y: Some(y),
                    page,
                    bounds: ParsedBounds {
                        x0: x,
                        y0: y,
                        x1: x + 65.,
                        y1: y + 11.,
                    },
                    font_size: 11.,
                    font_name: Some("Helvetica".into()),
                    fill_color: None,
                    text: format!("PAGE{} {column} {}", char::from(b'A' + page as u8), row + 1),
                });
            }
        }
    }
    for &page in image_pages {
        // 自作の1px白色PNG。外部fontや画像の再利用はない。
        let png_bytes = vec![
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 255,
            255, 63, 0, 5, 254, 2, 254, 13, 239, 70, 184, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
            130,
        ];
        parsed.image_elements.push(ParsedImageElement {
            page,
            first_page_paint: false,
            bounds: ParsedBounds {
                x0: 48.,
                y0: 180.,
                x1: 96.,
                y1: 228.,
            },
            png_bytes,
            width_px: 64,
            height_px: 64,
            floating: false,
            rotation_degrees: 0,
        });
    }
    parsed
}

/// 所有画像経路の実際のDOCXを開き、本文XMLと画像数を読む。
fn package(image_page: Option<usize>) -> (String, usize) {
    package_source(source(2, &image_page.into_iter().collect::<Vec<_>>()))
}

/// 表のない所有原本をZIP化し、画像と本文を検証可能にする。
fn package_source(parsed: ParsedDocument) -> (String, usize) {
    package_source_with_tables(parsed, &[])
}

/// 画像の所有権を移し、原本から復元した表も含めてDOCXを検証する。
fn package_source_with_tables(
    mut parsed: ParsedDocument,
    tables: &[PositionedTable],
) -> (String, usize) {
    let docx =
        build_structured_docx_from_owned_images(&mut parsed, &None, tables, &Default::default())
            .unwrap();
    assert!(
        parsed
            .image_elements
            .iter()
            .all(|image| image.png_bytes.is_empty())
    );
    let bytes = pack_docx_to_bytes(docx, &[]).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let images = zip
        .file_names()
        .filter(|name| name.starts_with("word/media/") && name.ends_with(".png"))
        .count();
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    (xml, images)
}

/// 同じ文書の罫線を、各ページの左余白を調べるたびに全件読み直さない。
#[test]
fn structured_page_origins_share_one_source_rule_walk() {
    let mut parsed = source(5, &[]);
    parsed.text_elements.retain(|text| text.bounds.x0 < 100.);
    parsed.graphics = (0..parsed.page_count)
        .rev()
        .map(|page| {
            let left = 8. + 8. * page as f32;
            ParsedGraphicElement {
                page,
                bounds: ParsedBounds {
                    x0: left,
                    x1: left + 15.,
                    y0: 300.,
                    y1: 300.,
                },
                stroke_width: 0.5,
                dashed: false,
            }
        })
        .collect();
    let rules = parsed.graphics.len();
    table_rule_topology::SOURCE_RULE_VISITS.with(|visits| visits.set(0));
    let (xml, _) = package_source(parsed);
    assert!(xml.contains("PAGEA LEFT 1") && xml.contains("PAGEE LEFT 2"));
    assert_eq!(xml.matches("<w:br w:type=\"page\"").count(), 4);
    table_rule_topology::SOURCE_RULE_VISITS.with(|visits| assert_eq!(visits.get(), rules));
}

/// 用紙下端に本文があるときも、改ページ専用段落には最小の行高を使う。
#[test]
fn page_break_marker_uses_minimal_height_between_source_pages() {
    let mut parsed = source(2, &[]);
    parsed.text_elements.retain(|text| text.bounds.x0 < 100.);
    let last_on_first = &mut parsed.text_elements[1];
    last_on_first.bounds.y0 = 16.;
    last_on_first.bounds.y1 = 27.;
    last_on_first.baseline_y = Some(16.);
    let (xml, _) = package_source(parsed);
    let markers = xml
        .split("</w:p>")
        .filter(|paragraph| paragraph.contains("<w:br w:type=\"page\""))
        .collect::<Vec<_>>();
    let [marker] = markers.as_slice() else {
        panic!("one marker is expected between two source pages");
    };
    assert!(marker.contains("w:line=\"1\""));
    assert!(marker.contains("w:lineRule=\"exact\""));
    assert!(xml.contains("PAGEA LEFT 2") && xml.contains("PAGEB LEFT 1"));
}

proptest! {
    /// ページ数と画像ページの組合せが変わっても、画像のない各ページの段組を保つ。
    #[test]
    fn image_page_permutations_preserve_unaffected_columns(
        page_count in 2usize..=5,
        image_mask in 0u8..32,
    ) {
        let image_pages = (0..page_count)
            .filter(|page| image_mask & (1 << page) != 0)
            .collect::<Vec<_>>();
        let (xml, images) = package_source(source(page_count, &image_pages));
        prop_assert_eq!(xml.matches(r#"w:num="2""#).count(), page_count - image_pages.len());
        prop_assert_eq!(xml.matches("<w:drawing>").count(), image_pages.len());
        prop_assert_eq!(images > 0, !image_pages.is_empty());
    }
}

/// 前後どちらのページに画像があっても、もう一方の実段組と画像所属を保つ。
#[test]
fn another_pages_image_preserves_columns_and_stays_before_its_section_boundary() {
    let (control, _) = package(None);
    assert_eq!(control.matches(r#"w:num="2""#).count(), 2);
    for image_page in 0..2 {
        let (xml, images) = package(Some(image_page));
        assert_eq!(images, 1, "owned image payload must survive packaging");
        assert_eq!(
            xml.matches(r#"w:num="2""#).count(),
            1,
            "image on page {image_page} must not erase the other page's columns: {xml}"
        );
        let drawing = xml.find("<w:drawing>").unwrap();
        let boundary = xml.find("<w:sectPr>").unwrap();
        // sectPrは段落の先頭側のpPrに保存される。境界段落そのものの画像も前ページに属する。
        let boundary_paragraph_end = boundary + xml[boundary..].find("</w:p>").unwrap();
        assert_eq!(
            drawing < boundary_paragraph_end,
            image_page == 0,
            "image must stay in its original page section: {xml}"
        );
    }
}

/// 対象の所有テキスト段落から、符号つき左indentを独立して読む。
fn indent_for_text(xml: &str, target: &str) -> i32 {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_str(xml);
    let mut text = String::new();
    let mut indent = 0;
    let mut in_text = false;
    loop {
        match reader.read_event().unwrap() {
            Event::Start(e) if e.name().as_ref() == b"w:p" => {
                text.clear();
                indent = 0;
            }
            Event::Start(e) if e.name().as_ref() == b"w:t" => in_text = true,
            Event::Empty(e) if e.name().as_ref() == b"w:ind" => {
                for attr in e.attributes() {
                    let attr = attr.unwrap();
                    if attr.key.as_ref() == b"w:left" {
                        indent = std::str::from_utf8(&attr.value).unwrap().parse().unwrap();
                    }
                }
            }
            Event::Text(e) if in_text => text.push_str(&e.decode().unwrap()),
            Event::End(e) if e.name().as_ref() == b"w:t" => in_text = false,
            Event::End(e) if e.name().as_ref() == b"w:p" && text == target => return indent,
            Event::Eof => panic!("missing owned paragraph {target}"),
            _ => {}
        }
    }
}

/// 均等段の開始点より左・右の原本行を、符号を保ったindentで配置する。
#[test]
fn unequal_source_gutter_keeps_signed_right_column_displacement() {
    // Word領域:幅12240twip、左960、右0、段間425。右段原点は6812.5twip。
    for (source_left, expected_indent) in [(330., -213), (360., 388)] {
        let mut parsed = source(2, &[1]);
        for text in &mut parsed.text_elements {
            if text.text.contains("RIGHT") {
                let shift = source_left - text.bounds.x0;
                text.bounds.x0 += shift;
                text.bounds.x1 += shift;
            }
        }
        let (xml, _) = package_source(parsed);
        assert_eq!(
            indent_for_text(&xml, "PAGEA RIGHT 1"),
            expected_indent,
            "source column x={source_left} must survive Word column placement"
        );
    }
}

/// 最初の実sectionに保存された整数twip属性を、生成XMLから読む。
fn first_section_attribute(xml: &str, element: &[u8], attribute: &[u8]) -> f64 {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_str(xml);
    let mut in_section = false;
    loop {
        match reader.read_event().unwrap() {
            Event::Start(e) if e.name().as_ref() == b"w:sectPr" => in_section = true,
            Event::Empty(e) if in_section && e.name().as_ref() == element => {
                for attr in e.attributes() {
                    let attr = attr.unwrap();
                    if attr.key.as_ref() == attribute {
                        return std::str::from_utf8(&attr.value).unwrap().parse().unwrap();
                    }
                }
            }
            Event::Eof => panic!("missing owned section attribute"),
            _ => {}
        }
    }
}

proptest! {
    /// ページ幅・余白が端数でも、実XMLのWord領域とindentの和が原本位置を保つ。
    #[test]
    fn fractional_section_geometry_preserves_source_column_x(
        // 正のf32の全bit表現を同じ半開区間から生成し、float sampler内部の丸めpanicを避ける。
        width in (600.0_f32.to_bits()..1400.0_f32.to_bits()).prop_map(f32::from_bits),
        left_fraction in (0.02_f32.to_bits()..0.12_f32.to_bits()).prop_map(f32::from_bits),
        right_fraction in (0.58_f32.to_bits()..0.82_f32.to_bits()).prop_map(f32::from_bits),
    ) {
        let left = width * left_fraction;
        let right = width * right_fraction;
        let mut parsed = source(2, &[1]);
        for page in &mut parsed.pages { page.width = width; }
        for text in &mut parsed.text_elements {
            let x = if text.text.contains("RIGHT") { right } else { left };
            text.bounds.x0 = x;
            text.bounds.x1 = x + 65.;
        }
        let (xml, _) = package_source(parsed);
        let word_width = first_section_attribute(&xml, b"w:pgSz", b"w:w");
        let word_left = first_section_attribute(&xml, b"w:pgMar", b"w:left");
        let word_gap = first_section_attribute(&xml, b"w:cols", b"w:space");
        let word_right_origin = (word_width + word_left + word_gap) / 2.;
        let position = word_right_origin + f64::from(indent_for_text(&xml, "PAGEA RIGHT 1"));
        let error = (position - f64::from(right) * 20.).abs();
        prop_assert!(error <= 0.5001, "Word region quantisation must preserve source x; error={error}twip");
    }
}

/// 分割された原本行の断片を、既知の基線範囲に置く。
fn staggered_tab_row(baselines: &[f32]) -> ParsedDocument {
    let mut parsed = source(2, &[]);
    let sample = parsed.text_elements[0].clone();
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.text_elements = baselines
        .iter()
        .enumerate()
        .map(|(index, &y)| {
            let mut item = sample.clone();
            let x = 48. + 180. * index as f32;
            item.bounds = ParsedBounds {
                x0: x,
                x1: x + 42.,
                y0: y,
                y1: y + 11.,
            };
            item.baseline_y = Some(y);
            item.text = format!("Field {}", index + 1);
            item
        })
        .collect();
    parsed
}

/// 上端が開いた一行の表は、セル内で折り返しても字を切らない高さにする。
#[test]
fn a_single_continued_table_row_can_grow_to_fit_its_text() {
    let mut parsed = source_grid_selection_tests::source();
    parsed.pages[0].width = 320.;
    parsed
        .graphics
        .retain(|rule| is_vertical_line(&rule.bounds) || rule.bounds.y0 == 0.);
    let graphics = table_rule_topology::page(&parsed, 0);
    let continued = infer_positioned_table_from_graphics(&parsed, 0, &graphics).unwrap();
    assert_eq!(continued.table.rows.len(), 1);
    assert!(continued.row_heights_are_minimums);
}

/// 開いた表の列線と共通基線だけを持ち、本文の罫線が少ない原本を作る。
fn open_side_table() -> ParsedDocument {
    let mut parsed = staggered_tab_row(&[695.]);
    let sample = parsed.text_elements.pop().unwrap();
    let mut add_text = |column, center_y, text: String| {
        let mut item = sample.clone();
        let x = [110., 330., 397., 464.][column];
        item.text = text;
        item.font_size = 12.;
        item.baseline_y = Some(center_y - 6.);
        item.bounds = ParsedBounds {
            x0: x,
            x1: x + 32.,
            y0: center_y - 6.,
            y1: center_y + 6.,
        };
        parsed.text_elements.push(item);
    };
    for (column, title) in ["Label", "Values", "by", "group"].into_iter().enumerate() {
        add_text(column, 543., title.into());
        add_text(column, 529., format!("Column {}", column + 1));
        for row in 0..6 {
            let text = if column == 0 {
                format!("Item {row}")
            } else {
                format!("{}", column * 10 + row)
            };
            add_text(column, 433. + row as f32 * 14., text);
        }
    }
    let mut rule = |x0, y0, x1, y1| {
        parsed.graphics.push(ParsedGraphicElement {
            page: 0,
            stroke_width: 0.4,
            dashed: false,
            bounds: ParsedBounds { x0, x1, y0, y1 },
        });
    };
    for y in [420., 440., 468., 520., 522.] {
        rule(94., y, 515., y);
    }
    for (x, top) in [(315., 550.), (382., 536.), (449., 536.)] {
        rule(x, 420., x, 519.);
        rule(x, 522., x, top);
    }
    parsed
}

/// 開いた左右の文字列を表に含め、横罫線のない本文行を独立したセルにする。
#[test]
fn open_side_table_with_shared_baselines_keeps_each_row_and_column() {
    let mut parsed = open_side_table();
    let graphics = table_rule_topology::page(&parsed, 0);
    let table = infer_positioned_table_from_graphics(&parsed, 0, &graphics).unwrap();
    assert!(table.row_heights_are_minimums);
    let model = table.docx_table.unwrap();
    assert_eq!(model.rows.len(), 8);
    assert_eq!(model.rows[0][1].grid_span, 3);
    assert_eq!(
        model.rows[2]
            .iter()
            .map(|cell| cell.text.as_str())
            .collect::<Vec<_>>(),
        ["Item 5", "15", "25", "35"]
    );
    assert!(
        model
            .rows
            .iter()
            .flatten()
            .all(|cell| cell.vertical_merge.is_none())
    );

    parsed.text_elements.retain(|element| element.text != "35");
    assert!(
        infer_positioned_table_from_graphics(&parsed, 0, &graphics)
            .is_none_or(|table| table.table.col_count() != Some(4))
    );
}

/// 左端のそろう散文では、短い終わりの行を見て長い行の利用可能幅を保つ。
#[test]
fn short_prose_line_confirms_the_left_margin_of_full_width_lines() {
    let mut parsed = staggered_tab_row(&[695.]);
    let sample = parsed.text_elements.pop().unwrap();
    for index in 0..5 {
        let mut item = sample.clone();
        let y = 700. - index as f32 * 20.;
        let (left, right, text) = match index {
            0 => (222., 390., "A centered heading".to_owned()),
            4 => (77., 155., "This is the last line.".to_owned()),
            _ => (
                77.,
                530.,
                format!(
                    "This source paragraph line {index} contains enough words to fill the original body width."
                ),
            ),
        };
        item.bounds = ParsedBounds {
            x0: left,
            x1: right,
            y0: y,
            y1: y + 11.,
        };
        item.baseline_y = Some(y);
        item.text = text;
        parsed.text_elements.push(item);
    }
    let (xml, _) = package_source(parsed.clone());
    assert_eq!(xml.matches("<w:jc w:val=\"center\"").count(), 1);
    assert!(xml.contains("A centered heading") && xml.contains("This is the last line."));

    // 終わりの行がずれていても、左端のそろう長い行どうしは左から組む。
    parsed.text_elements[4].bounds.x0 += 7.;
    let (xml, _) = package_source(parsed);
    assert_eq!(xml.matches("<w:jc w:val=\"center\"").count(), 1);
}

/// 半point内の基線差で、独立した入力欄を縦に積まずに一行に保つ。
#[test]
fn fractional_baseline_offsets_keep_split_form_fields_in_one_row() {
    let (xml, _) = package_source(staggered_tab_row(&[695., 694.6]));
    assert_eq!(xml.matches("<w:tab w:val=\"left\"").count(), 1);
    assert!(xml.contains("Field 1") && xml.contains("Field 2"));
}

/// 本文中に、同じ右端へそろえた疑似コードの注記を置く。
fn algorithm_comments(comment_baselines: &[f32]) -> ParsedDocument {
    let mut parsed = staggered_tab_row(&[695.]);
    let sample = parsed.text_elements.pop().unwrap();
    let mut add = |text: String, x0, x1, y, baseline| {
        let mut item = sample.clone();
        item.text = text;
        item.bounds = ParsedBounds {
            x0,
            x1,
            y0: y,
            y1: y + 11.,
        };
        item.baseline_y = Some(baseline);
        parsed.text_elements.push(item);
    };
    add(
        "Algorithm 1  Calculate a result for the supplied inputs".into(),
        48.,
        550.,
        720.,
        720.,
    );
    for (index, &offset) in comment_baselines.iter().enumerate() {
        let y = 690. - index as f32 * 40.;
        add(format!("{}: Calculate v", index + 1), 48., 146., y, y);
        add(
            format!("▷ Note {}", index + 1),
            418. - index as f32 * 20.,
            550.,
            y,
            y + offset,
        );
        add(
            "Continue the calculation using the previously inspected inputs".into(),
            66.,
            534.,
            y - 20.,
            y - 20.,
        );
    }
    parsed
}

/// 同じ基線で右端がそろう複数の注記を、本文と同じ編集可能な行に保つ。
#[test]
fn repeated_algorithm_comments_use_right_tabs() {
    let (xml, _) = package_source(algorithm_comments(&[0., 0., 0., 0.8]));
    assert_eq!(xml.matches("<w:tab w:val=\"right\"").count(), 3);
    for number in 1..=4 {
        assert!(xml.contains(&format!("{number}: Calculate v")));
        assert!(xml.contains(&format!("▷ Note {number}")));
    }
    let (xml, _) = package_source(algorithm_comments(&[0., 0., 0.8]));
    assert!(!xml.contains("<w:tab w:val=\"right\""));
}

/// 連番と右注記で確認した長い手順には、同じ左原点で使える幅を残す。
#[test]
fn numbered_algorithm_steps_keep_their_full_line_width() {
    let mut parsed = staggered_tab_row(&[695.]);
    let sample = parsed.text_elements.pop().unwrap();
    for (index, (text, left, right)) in [
        ("Algorithm example", 222., 390.),
        ("1: Prepare", 79., 133.),
        (
            "2: Process the data and write the result into the source array",
            79.,
            529.,
        ),
        ("▷ Keep the measured values", 406., 529.),
        ("3: Verify", 79., 133.),
        ("4: Return", 79., 133.),
    ]
    .into_iter()
    .enumerate()
    {
        let mut element = sample.clone();
        let y = 700. - index as f32 * 15.;
        element.bounds = ParsedBounds {
            x0: left,
            x1: right,
            y0: y,
            y1: y + 11.,
        };
        element.text = text.into();
        element.baseline_y = Some(y);
        parsed.text_elements.push(element);
    }
    let (xml, _) = package_source(parsed.clone());
    assert_eq!(xml.matches("<w:jc w:val=\"center\"").count(), 1);
    assert!(xml.contains("2: Process the data"));

    // 番号が続かなくても、左端のそろう行は左から組む。
    parsed.text_elements[4].text = "8: Verify".into();
    let (xml, _) = package_source(parsed);
    assert_eq!(xml.matches("<w:jc w:val=\"center\"").count(), 1);
}

/// WordでCourier Newを選ぶ原本の別名も、確認済み等幅をタブ配置に使う。
#[test]
fn courier_alias_tab_fields_use_the_emitted_word_family_width() {
    let mut parsed = staggered_tab_row(&[695., 695.]);
    let (left, right) = parsed.text_elements.split_at_mut(1);
    left[0].text = "MMMMMMMMMMMMMMMMMMMMMMMM".into();
    left[0].font_name = Some("ABCDEF+CourierStd".into());
    left[0].bounds.x1 = 206.4;
    right[0].bounds.x0 = 300.;
    right[0].bounds.x1 = 342.;
    let (xml, _) = package_source(parsed);
    assert!(xml.contains("Courier New") && xml.contains("Field 2"));
    assert_eq!(xml.matches("<w:tab w:val=\"left\"").count(), 1);
}

/// 最後の欄が折り返す可能性がある場合も、一行目と二行目以降で原本の横位置を保つ。
#[test]
fn wide_terminal_tab_field_preserves_its_continuation_indent() {
    let mut parsed = staggered_tab_row(&[695., 695.]);
    let right = &mut parsed.text_elements[1];
    right.text = "illuminated ".repeat(12).trim_end().to_owned();
    right.bounds.x0 = 330.;
    right.bounds.x1 = 502.;
    let (xml, _) = package_source(parsed);
    assert!(xml.contains("Field 1") && xml.contains("illuminated illuminated"));
    assert_eq!(xml.matches("<w:tab w:val=\"left\"").count(), 1);
    assert!(xml.contains("w:left=\"5640\"") && xml.contains("w:hanging=\"5640\""));
}

/// 隣の基線との差だけを使って、別の高さの断片まで連鎖で取り込まない。
#[test]
fn successive_offsets_cannot_expand_a_single_tab_row_past_half_a_point() {
    let (xml, _) = package_source(staggered_tab_row(&[695., 694.6, 694.2]));
    assert_eq!(xml.matches("<w:tab w:val=\"left\"").count(), 1);
    assert!(xml.contains("Field 3"));
}
