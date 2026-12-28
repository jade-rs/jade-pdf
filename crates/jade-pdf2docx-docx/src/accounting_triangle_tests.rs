//! 原本から独立した三角符号を認識し、金額と同じWordセルに保持する。
use super::*;
use docx_rs::BuildXML;

/// 四行の日本語摘要、埋め込み三角符号、等幅の金額を原本座標に置く。
fn fixture(sign_baseline_offset: f32, flag_heading: bool, embed_amounts: bool) -> ParsedDocument {
    let mut parsed = source_grid_selection_tests::source();
    parsed.graphics.clear();
    parsed.text_elements.clear();
    parsed.pages[0].width = 310.;
    parsed.pages[0].height = 210.;
    parsed.embedded_fonts = [
        ("OwnedLabel", '項'),
        ("OwnedOpenTriangle", '△'),
        ("OwnedSolidTriangle", '▲'),
        ("OwnedAmount", '2'),
    ]
    .into_iter()
    .map(|(name, ch)| source_grid_selection_tests::owned_character_font(name, ch as u16))
    .collect();
    let mut add = |text: &str, x: f32, y: f32, font: &str, width: f32| {
        parsed.text_elements.push(ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            page: 0,
            text: text.into(),
            font_size: 10.,
            font_name: Some(font.into()),
            font_weight: None,
            baseline_y: Some(y),
            fill_color: None,
            bounds: ParsedBounds {
                x0: x,
                y0: y,
                x1: x + width,
                y1: y + 10.,
            },
        });
    };
    if flag_heading {
        for (text, x, width) in [
            ("Item", 20., 24.),
            ("Flag", 120., 24.),
            ("Amount", 180., 36.),
        ] {
            add(text, x, 182., "Courier", width);
        }
    }
    for (y, label, sign, amount) in [
        (160., "項項", Some(("△", "OwnedOpenTriangle")), "2,900,000"),
        (146., "項", None, "2,900,000"),
        (
            132.,
            "項項項",
            Some(("▲", "OwnedSolidTriangle")),
            "2,000,000",
        ),
        (118., "項項項項", None, "21,527"),
    ] {
        add(
            label,
            20.,
            y,
            "OwnedLabel",
            10. * label.chars().count() as f32,
        );
        if let Some((sign, font)) = sign {
            add(sign, 120., y + sign_baseline_offset, font, 10.);
        }
        if embed_amounts {
            let amount = if amount.len() == 9 {
                "222222222"
            } else {
                "222222"
            };
            let width = 10. * amount.len() as f32;
            add(amount, 260. - width, y, "OwnedAmount", width);
        } else {
            let width = 6. * amount.len() as f32;
            add(amount, 238. - width, y, "Courier", width);
        }
    }
    parsed
}

/// 三角符号と金額を同じセルに入れ、空きは原本の金額位置に対応したタブで表す。
#[test]
fn detached_triangles_stay_in_the_editable_amount_cell() {
    let parsed = fixture(0., false, false);
    let table = infer_positioned_table_from_text_grid_page(
        &native_table_text::TableTextSource::new(&parsed),
        0,
        false,
    )
    .expect("verified source amount rows");
    assert_eq!(table.table.col_count(), Some(2));
    assert_eq!(table.table.rows[0], ["項項", "△2,900,000"]);
    assert_eq!(table.table.rows[2], ["項項項", "▲2,000,000"]);
    let cell = &table.source_cell_runs[0][1];
    let xml =
        String::from_utf8(text_grid_cell_styles::cell_paragraph(cell).unwrap().build()).unwrap();
    assert!(xml.contains("OwnedOpenTriangle") && xml.contains(">△</w:t>"));
    assert!(
        xml.contains(r#"w:pos="1280""#) && xml.contains("<w:tab />"),
        "{xml}"
    );
}

/// 別の列に見出しがある場合や、符号が別の基線にある場合は金額と結合しない。
#[test]
fn triangle_ownership_requires_an_unlabelled_column_and_matching_baselines() {
    for (baseline_offset, heading) in [(0., true), (1.5, false)] {
        let parsed = fixture(baseline_offset, heading, false);
        let table = infer_positioned_table_from_text_grid_page(
            &native_table_text::TableTextSource::new(&parsed),
            0,
            false,
        );
        assert!(
            table.is_none_or(|table| !table.source_cell_runs.iter().any(|row| {
                row.iter().any(|cell| {
                    text_grid_cell_styles::cell_paragraph(cell).is_some_and(|p| {
                        String::from_utf8(p.build()).unwrap().contains("<w:tab />")
                    })
                })
            }))
        );
    }
}

/// 原本の幅を確認した埋め込み金額を一つのrunとし、符号行でも同じ基線に置く。
#[test]
fn an_embedded_amount_uses_its_measured_width_and_right_tab() {
    let parsed = fixture(0., false, true);
    let table = infer_positioned_table_from_text_grid_page(
        &native_table_text::TableTextSource::new(&parsed),
        0,
        false,
    )
    .expect("verified source amount rows");
    for (row, has_sign, width) in [
        (0, true, 1800),
        (1, false, 1800),
        (2, true, 1800),
        (3, false, 1200),
    ] {
        let p = text_grid_cell_styles::cell_paragraph(&table.source_cell_runs[row][1]).unwrap();
        let xml = String::from_utf8(p.build()).unwrap();
        assert!(
            xml.contains(&format!(r#"<w:fitText w:val="{width}""#)),
            "{xml}"
        );
        assert_eq!(
            xml.contains(r#"<w:tab w:val="right" w:pos="2800""#),
            has_sign,
            "{xml}"
        );
    }
}
