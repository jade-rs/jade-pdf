//! simple Font の文字間隔・水平倍率・rise と後続描画の原点を固定する。
use jade_pdf2docx_parser::{ParsedDocument, parse_pdf_bytes};
use proptest::prelude::*;
#[path = "support/page_attribute_pdf.rs"]
mod page_attribute_pdf;
use page_attribute_pdf::{pages, pdf, stream};

/// Courier または一対多 ToUnicode の Font を持つページ/Form を生成する。
fn parse(content: &str, in_form: bool, ligature: bool) -> ParsedDocument {
    let mut objects = pages(
        "/MediaBox [0 0 500 500] /Resources << /Font << /F 10 0 R >> /XObject << /Fm 7 0 R >> >>",
    );
    objects[4] = stream(if in_form { "/Fm Do" } else { content });
    objects[5] = stream("");
    objects[6] = format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 500 500] /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    );
    objects.push(if ligature {
        "<< /Type /Font /Subtype /Type1 /BaseFont /Custom /FirstChar 65 /LastChar 65 /Widths [700] /ToUnicode 11 0 R >>".into()
    } else {
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".into()
    });
    if ligature {
        objects.push(stream("1 beginbfchar\n<41> <00660069>\nendbfchar"));
    }
    parse_pdf_bytes("text-spacing.pdf", &pdf(&objects)).unwrap()
}

/// Tc/Tw は code 数に適用し、末尾の間隔は表示範囲でなく次の原点へ反映する。
#[test]
fn spacing_advances_origin_without_trailing_bounds() {
    for in_form in [false, true] {
        let parsed = parse(
            "BT /F 10 Tf 2 Tc 5 Tw 10 10 Td (A B) Tj /F 20 Tf (C) Tj ET",
            in_form,
            false,
        );
        assert_eq!(parsed.text_elements[0].bounds.x1, 37.);
        assert_eq!(parsed.text_elements[1].bounds.x0, 39.);
    }
}

/// TJの語間に相当する正方向の空きは、glyph座標や後続原点を変えず空白へ復元する。
#[test]
fn tj_word_gaps_preserve_word_boundaries_and_glyph_positions() {
    for in_form in [false, true] {
        let parsed = parse(
            "BT /F 10 Tf 10 10 Td [(Alpha) -600 (Beta)] TJ /F 20 Tf (C) Tj ET",
            in_form,
            false,
        );
        assert_eq!(parsed.text_elements[0].text, "Alpha Beta");
        assert_eq!(parsed.text_elements[0].bounds.x0, 10.);
        assert_eq!(parsed.text_elements[0].bounds.x1, 70.);
        assert_eq!(parsed.text_elements[1].bounds.x0, 70.);
    }
}

/// 明示的な空白と小さなkerningから、余分な単語境界を作らない。
#[test]
fn explicit_spaces_and_small_kerning_do_not_gain_extra_spaces() {
    for (operand, expected) in [
        ("[(Alpha ) -600 (Beta)]", "Alpha Beta"),
        ("[(A) -50 (B)]", "AB"),
    ] {
        let parsed = parse(
            &format!("BT /F 10 Tf 10 10 Td {operand} TJ ET"),
            false,
            false,
        );
        assert_eq!(
            parsed
                .text_elements
                .iter()
                .map(|element| element.text.as_str())
                .collect::<String>(),
            expected
        );
    }
}

/// CJKの位置調整には英語の単語区切りを加えず、元のUnicode文字列を保持する。
#[test]
fn cjk_tracking_keeps_original_word_boundaries() {
    let mut objects = pages("/MediaBox [0 0 500 500] /Resources << /Font << /F 10 0 R >> >>");
    objects[4] = stream("BT /F 10 Tf 10 10 Td [(A) -600 (B)] TJ ET");
    objects[5] = stream("");
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Custom /FirstChar 65 /LastChar 66 /Widths [1000 1000] /ToUnicode 11 0 R >>".into());
    objects.push(stream("2 beginbfchar\n<41> <6F22>\n<42> <5B57>\nendbfchar"));
    let parsed = parse_pdf_bytes("cjk-tracking.pdf", &pdf(&objects)).unwrap();
    assert_eq!(parsed.text_elements[0].text, "漢字");
    assert_eq!(parsed.text_elements[0].bounds.x0, 10.);
    assert_eq!(parsed.text_elements[0].bounds.x1, 36.);
}

/// 字間（Tc）を 1em 以上空けた漢字の描画（列ごとに字間を空けた見出しを一つの TJ に並べたもの）
/// は描画ごとに分け（区分の番号のローマ数字の後ろでは分けない）、字間の狭い描画は従来どおりつなぐ。
#[test]
fn widely_tracked_cjk_draws_keep_their_own_bounds() {
    let parse = |spacing: u32| {
        let mut objects = pages("/MediaBox [0 0 500 500] /Resources << /Font << /F 10 0 R >> >>");
        objects[4] = stream(&format!(
            "BT /F 10 Tf {spacing} Tc 10 10 Td [(AB) (C) (D) (E)] TJ ET"
        ));
        objects[5] = stream("");
        objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Custom /FirstChar 65 /LastChar 69 /Widths [1000 1000 1000 1000 1000] /ToUnicode 11 0 R >>".into());
        objects.push(stream(
            "5 beginbfchar\n<41> <79D1>\n<42> <76EE>\n<43> <91D1>\n<44> <2161>\n<45> <8CC7>\nendbfchar",
        ));
        parse_pdf_bytes("cjk-wide-tracking.pdf", &pdf(&objects)).unwrap()
    };
    let wide = parse(30);
    let texts = wide
        .text_elements
        .iter()
        .map(|element| element.text.as_str())
        .collect::<Vec<_>>();
    // 区分の番号のローマ数字の前では分け、番号と名前の間では分けない。
    assert_eq!(texts, ["科目", "金", "Ⅱ資"]);
    assert_eq!(wide.text_elements[1].bounds.x0, 90.);
    let narrow = parse(2);
    assert_eq!(narrow.text_elements[0].text, "科目金Ⅱ資");
}

/// 一つのTJに組んだ表の行で、同上の「〃」の後ろと、金額の「円」の後ろの数字は、3em 以上
/// 空いていれば別の描画として保つ（つなぐと列の境界で分けられない）。
#[test]
fn table_rows_in_one_tj_keep_columns_apart_after_ditto_marks_and_amounts() {
    let mut objects = pages("/MediaBox [0 0 500 500] /Resources << /Font << /F 10 0 R >> >>");
    objects[4] = stream("BT /F 10 Tf 10 10 Td [(A) -4000 (B) -4000 (C) -4000 (D)] TJ ET");
    objects[5] = stream("");
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Custom /FirstChar 65 /LastChar 68 /Widths [1000 1000 1000 500] /ToUnicode 11 0 R >>".into());
    objects.push(stream(
        "4 beginbfchar\n<41> <3003>\n<42> <682A>\n<43> <5186>\n<44> <0031>\nendbfchar",
    ));
    let parsed = parse_pdf_bytes("ditto-columns.pdf", &pdf(&objects)).unwrap();
    let texts = parsed
        .text_elements
        .iter()
        .map(|element| element.text.trim())
        .collect::<Vec<_>>();
    assert_eq!(texts, ["〃", "株円", "1"]);
}

/// 一つの要素へつないだ描画ごとの始まり（字の位置と表示座標の左端）を、要素と照合して返す。
#[test]
fn merged_draws_keep_their_start_positions() {
    let mut objects = pages("/MediaBox [0 0 500 500] /Resources << /Font << /F 10 0 R >> >>");
    objects[4] = stream("BT /F 10 Tf 10 10 Td [(AB) -2000 (C) -2000 (AB)] TJ ET");
    objects[5] = stream("");
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Custom /FirstChar 65 /LastChar 67 /Widths [1000 1000 1000] /ToUnicode 11 0 R >>".into());
    objects.push(stream(
        "3 beginbfchar\n<41> <79D1>\n<42> <76EE>\n<43> <91D1>\nendbfchar",
    ));
    let (parsed, spacing) = jade_pdf2docx_parser::parse_pdf_bytes_for_word_with_spacing(
        "draw-starts.pdf",
        &pdf(&objects),
        &Default::default(),
    )
    .unwrap();
    let [element] = parsed.text_elements.as_slice() else {
        panic!("{:?}", parsed.text_elements);
    };
    assert_eq!(element.text, "科目金科目");
    assert_eq!(
        spacing.draw_starts(element),
        Some([(0, 10.0), (2, 50.0), (3, 80.0)].as_slice())
    );
}

/// 合成した語間も、連続する描画の文字位置に含める。
#[test]
fn merged_draw_starts_include_inferred_word_spaces() {
    let mut objects = pages("/MediaBox [0 0 500 500] /Resources << /Font << /F 10 0 R >> >>");
    objects[4] = stream("BT /F 10 Tf 10 10 Td [(Alpha) -600 (Beta) -600 (Gamma)] TJ ET");
    objects[5] = stream("");
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".into());
    let (parsed, spacing) = jade_pdf2docx_parser::parse_pdf_bytes_for_word_with_spacing(
        "draw-word-spaces.pdf",
        &pdf(&objects),
        &Default::default(),
    )
    .unwrap();
    let [element] = parsed.text_elements.as_slice() else {
        panic!("{:?}", parsed.text_elements);
    };
    assert_eq!(element.text, "Alpha Beta Gamma");
    assert_eq!(
        spacing.draw_starts(element),
        Some([(0, 10.0), (6, 46.0), (11, 76.0)].as_slice())
    );
}

/// 字間を 1em 以上空けた描画は、字ごとの始まりも記録する（字ごとに別の欄へ置いた数字）。
#[test]
fn widely_spaced_draws_record_each_character_start() {
    let mut objects = pages("/MediaBox [0 0 500 500] /Resources << /Font << /F 10 0 R >> >>");
    objects[4] = stream("BT /F 10 Tf 50 Tc 10 10 Td (ABC) Tj ET");
    objects[5] = stream("");
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Custom /FirstChar 65 /LastChar 67 /Widths [500 500 500] /ToUnicode 11 0 R >>".into());
    objects.push(stream(
        "3 beginbfchar\n<41> <0039>\n<42> <0030>\n<43> <0030>\nendbfchar",
    ));
    let (parsed, spacing) = jade_pdf2docx_parser::parse_pdf_bytes_for_word_with_spacing(
        "spaced-digits.pdf",
        &pdf(&objects),
        &Default::default(),
    )
    .unwrap();
    let [element] = parsed.text_elements.as_slice() else {
        panic!("{:?}", parsed.text_elements);
    };
    assert_eq!(element.text, "900");
    let starts = spacing.draw_starts(element).unwrap();
    assert_eq!(
        starts.iter().map(|(offset, _)| *offset).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert!(
        starts.windows(2).all(|pair| pair[1].1 - pair[0].1 > 40.0),
        "{starts:?}"
    );
}

/// 別のTj命令の隣接描画は従来どおり結合し、TJ配列内の推論を適用しない。
#[test]
fn separate_show_operators_do_not_gain_inferred_tj_spaces() {
    let parsed = parse(
        "BT /F 10 Tf 20 150 Td (Top) Tj 1 0 0 1 42 150 Tm (Line) Tj ET",
        false,
        false,
    );
    assert_eq!(parsed.text_elements[0].text, "TopLine");
}

/// Tz は glyph と間隔/TJ 数値調整を倍率変更し、Tm の位置は変更しない。
#[test]
fn horizontal_scaling_applies_to_glyph_spacing_and_tj() {
    for in_form in [false, true] {
        let parsed = parse(
            "BT /F 10 Tf 2 Tc 50 Tz 10 10 Td [(A) 200 (B)] TJ /F 20 Tf (C) Tj ET",
            in_form,
            false,
        );
        assert_eq!(parsed.text_elements[0].bounds.x0, 10.);
        assert_eq!(parsed.text_elements[0].bounds.x1, 16.);
        assert_eq!(parsed.text_elements[1].bounds.x0, 17.);
        assert_eq!(parsed.text_elements[1].bounds.x1, 23.);
    }
}

/// Ts は回転した文字縦軸に沿って描画だけを移動し、次の原点を変更しない。
#[test]
fn rise_moves_rotated_baseline_without_changing_advance() {
    let parsed = parse(
        "BT /F 10 Tf 3 Ts 0 1 -1 0 100 100 Tm (A) Tj 0 Ts /F 20 Tf (B) Tj ET",
        true,
        false,
    );
    assert_eq!(parsed.text_elements[0].bounds.x1, 97.);
    assert_eq!(parsed.text_elements[1].bounds.x1, 100.);
    assert_eq!(parsed.text_elements[1].bounds.y0, 106.);
}

/// 二重引用符は Tw/Tc を更新して改行し、その状態を後続の Tj へ残す。
#[test]
fn double_quote_sets_persistent_word_and_character_spacing() {
    let parsed = parse(
        "BT /F 10 Tf 12 TL 10 50 Td 5 2 (A B) \" /F 20 Tf (C) Tj ET",
        true,
        false,
    );
    assert_eq!(parsed.text_elements[0].bounds.y0, 38.);
    assert_eq!(parsed.text_elements[0].bounds.x1, 37.);
    assert_eq!(parsed.text_elements[1].bounds.x0, 39.);
}

/// q/Q は spacing/scale/rise を保存し、BT は文字状態を初期化しない。
#[test]
fn graphics_restore_and_text_object_preserve_text_state() {
    let parsed = parse(
        "2 Tc 5 Tw 50 Tz 3 Ts q 0 Tc 0 Tw 100 Tz 0 Ts Q BT /F 10 Tf 10 10 Td (A B) Tj ET BT /F 20 Tf 50 50 Td (C) Tj ET",
        true,
        false,
    );
    assert_eq!(parsed.text_elements[0].bounds.x1, 23.5);
    assert_eq!(parsed.text_elements[0].bounds.y0, 13.);
    assert_eq!(parsed.text_elements[1].bounds.x1, 56.);
    assert_eq!(parsed.text_elements[1].bounds.y0, 53.);
}

/// Unicode の fi に対応する一 glyph には Tc を一度だけ適用する。
#[test]
fn ligature_spacing_uses_encoded_character_count() {
    let parsed = parse(
        "BT /F 10 Tf 2 Tc 10 10 Td (A) Tj /F 20 Tf (A) Tj ET",
        true,
        true,
    );
    assert_eq!(parsed.text_elements[0].text, "fi");
    assert_eq!(parsed.text_elements[1].bounds.x0, 19.);
}

/// 負の Tc/Tz でも glyph 全体の外接範囲と負方向の advance を保持する。
#[test]
fn negative_spacing_and_scaling_keep_all_glyph_extents() {
    let parsed = parse(
        "BT /F 10 Tf -10 Tc -50 Tz 100 100 Td (AB) Tj /F 20 Tf (C) Tj ET",
        true,
        false,
    );
    assert_eq!(parsed.text_elements[0].bounds.x0, 97.);
    assert_eq!(parsed.text_elements[0].bounds.x1, 102.);
    assert_eq!(parsed.text_elements[1].bounds.x0, 98.);
    assert_eq!(parsed.text_elements[1].bounds.x1, 104.);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 同じCourier語間を文字またはTJ移動で表しても、回転・水平倍率・Tc下の文字列と外接範囲は一致する。
    #[test]
    fn word_gap_matches_literal_space_geometry(
        left in 1usize..9,
        right in 1usize..9,
        spacing in 0i32..4,
        scale in 25i32..151,
        rotation in 0usize..4,
        in_form in any::<bool>(),
    ) {
        let matrix = ["1 0 0 1", "0 1 -1 0", "-1 0 0 -1", "0 -1 1 0"][rotation];
        let prefix = format!("BT /F 10 Tf {spacing} Tc {scale} Tz {matrix} 200 200 Tm ");
        let suffix = " /F 20 Tf (Z) Tj ET";
        let a = "A".repeat(left);
        let b = "B".repeat(right);
        let literal = parse(&format!("{prefix}({a} {b}) Tj{suffix}"), in_form, false);
        let adjustment = -(600 + 100 * spacing);
        let positioned = parse(&format!("{prefix}[({a}) {adjustment} ({b})] TJ{suffix}"), in_form, false);
        prop_assert_eq!(literal.text_elements.len(), positioned.text_elements.len());
        for (a, b) in literal.text_elements.iter().zip(&positioned.text_elements) {
            prop_assert_eq!(&a.text, &b.text);
            for (x, y) in [(a.bounds.x0, b.bounds.x0), (a.bounds.x1, b.bounds.x1), (a.bounds.y0, b.bounds.y0), (a.bounds.y1, b.bounds.y1)] {
                prop_assert!((x-y).abs() < 0.001);
            }
        }
    }

    /// Tj/TJ の分割は間隔を含めた glyph の位置と後続原点を変えない。
    #[test]
    fn splitting_show_preserves_spacing(count in 1usize..20, spacing in -3i32..8, scale in 25i32..151) {
        let prefix = format!("BT /F 10 Tf {spacing} Tc {scale} Tz 100 100 Td ");
        let suffix = " /F 20 Tf (Z) Tj ET";
        let whole = parse(&format!("{prefix}({}) Tj{suffix}", "A".repeat(count)), true, false);
        let expected_origin = 100. + count as f32 * (6. + spacing as f32) * scale as f32 / 100.;
        prop_assert!((whole.text_elements[1].bounds.x0 - expected_origin).abs() < 0.001);
        for split in ["(A) Tj ".repeat(count), format!("[{}] TJ", "(A) ".repeat(count))] {
            let fragments = parse(&format!("{prefix}{split}{suffix}"), true, false);
            prop_assert_eq!(whole.text_elements.len(), fragments.text_elements.len());
            for (a, b) in whole.text_elements.iter().zip(&fragments.text_elements) {
                prop_assert_eq!((&a.text, &a.font_name, a.font_size, &a.fill_color), (&b.text, &b.font_name, b.font_size, &b.fill_color));
                for (x, y) in [(a.bounds.x0, b.bounds.x0), (a.bounds.x1, b.bounds.x1), (a.bounds.y0, b.bounds.y0), (a.bounds.y1, b.bounds.y1)] {
                    prop_assert!((x-y).abs() < 0.001);
                }
            }
        }
    }
}

/// 幅表が無い simple Font でも Tc/Tw は Unicode でなく encoded code を数える。
#[test]
fn unknown_simple_metrics_keep_encoded_spacing_semantics() {
    for (mapping, text, expected) in [
        ("<41> <00660069>", "A", 22.),
        ("<41> <0020>\n<42> <0042>", "AB", 24.),
    ] {
        let mut objects = pages("/MediaBox [0 0 500 500] /Resources << /Font << /F 10 0 R >> >>");
        objects[4] = stream(&format!(
            "BT /F 10 Tf 2 Tc 20 Tw 10 10 Td ({text}) Tj /F 20 Tf (B) Tj ET"
        ));
        objects[5] = stream("");
        objects
            .push("<< /Type /Font /Subtype /Type1 /BaseFont /Custom /ToUnicode 11 0 R >>".into());
        objects.push(stream(&format!("2 beginbfchar\n{mapping}\nendbfchar")));
        let parsed = parse_pdf_bytes("unknown-font-spacing.pdf", &pdf(&objects)).unwrap();
        assert_eq!(parsed.text_elements[1].bounds.x0, expected);
    }
}
