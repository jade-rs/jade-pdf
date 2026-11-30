//! 同じTJ内でも、実測文字間の確認済み縦罫線を越えてセル本文を連結しない。
use super::{encode_alias_pdf, page_attribute_pdf, shared_alias_objects};
use proptest::prelude::*;

#[path = "bounded_form_rule_occlusion_tests.rs"]
mod bounded_form_rule_occlusion_tests;

/// 二つの原本glyphを広いTJ間隔へ置き、縦罫線と本文を同じ正のCTMで動かす。
fn ruled_alias_pdf(rule: &str, scale: f32, x: f32, y: f32) -> Vec<u8> {
    let (mut objects, program) = shared_alias_objects(2, 0x672c, false);
    objects[2] = objects[2].replace(
        "/Resources << /Font",
        "/Resources << /ExtGState << /Invisible << /Type /ExtGState /CA 0 /ca 1 >> /InvisibleFill << /Type /ExtGState /CA 1 /ca 0 >> /Normal << /BG2 /Default /UCR2 /Default /SM 0.02 >> /Unknown << /BG2 /Identity >> >> /Font",
    );
    objects[7] = page_attribute_pdf::stream(
        "1 begincodespacerange <0000> <FFFF> endcodespacerange 2 beginbfchar <0001> <65E5> <0002> <672C> endbfchar",
    );
    // Type3だけは外側の黒い文字色にかかわらずCharProcが白を描ける。
    if rule.contains("/Colored") {
        objects[2] = objects[2].replace("/F2 10 0 R", "/F2 10 0 R /Colored 13 0 R");
        objects.push("<< /Type /Font /Subtype /Type3 /Name /Colored /FontBBox [0 0 1000 1000] /FontMatrix [0.001 0 0 0.001 0 0] /Encoding << /Type /Encoding /Differences [65 /A] >> /FirstChar 65 /LastChar 65 /Widths [1000] /CharProcs << /A 14 0 R >> /Resources << >> >>".into());
        objects.push(page_attribute_pdf::stream(
            "1000 0 d0 1 g 0 0 1000 1000 re f",
        ));
    }
    objects[3] = page_attribute_pdf::stream(&format!(
        "q {scale} 0 0 {scale} {x} {y} cm {rule} BT /F1 10 Tf 20 120 Td [<0001> -3000 <0002>] TJ ET BT /F2 10 Tf 20 80 Td <0002> Tj ET Q"
    ));
    encode_alias_pdf(&objects, &program)
}

/// 見出しを隔てる実罫線が文字間を通る場合だけ、両セルへ元の文字矩形を渡す。
#[test]
fn measured_tj_fragments_do_not_join_across_a_vertical_rule() {
    for rule in [
        "1 w 45 100 m 45 140 l S",
        "/Normal gs 1 w 45 100 m 45 140 l S",
        "1 w 45 100 m 45 140 l S 70 10 m 80 20 l 90 10 l S",
        "1 w 45 100 m 45 140 l S 70 10 m 75 15 85 15 90 10 c S",
        "44.5 100 1 40 re f",
        "/Normal gs 44.5 100 1 40 re f",
        "q /Invisible gs 44.5 100 1 40 re f Q",
        "44.5 100 1 40 re f q [0.001 1.755] 0 d 70 10 m 80 20 l 90 10 l S Q",
        "44.5 100 1 40 re f q 0 g 0 G 3 w 45 100 m 45 140 l B Q",
        "44.5 100 1 40 re f q 0 G 3 w 45 100 m 45 140 l s Q",
        "44.5 100 1 40 re f q BT /F1 80 Tf 20 100 Td <0001> Tj ET Q",
        "44.5 100 1 40 re f q 1 g BT /F1 80 Tf 20 100 Td 3 Tr <0001> Tj ET Q",
    ] {
        let pdf = ruled_alias_pdf(rule, 1., 0., 0.);
        let parsed = crate::parse_pdf_bytes("owned-ruled-tj.pdf", &pdf).unwrap();
        assert_eq!(parsed.embedded_fonts.len(), 2);
        let header: Vec<_> = parsed
            .text_elements
            .iter()
            .filter(|text| text.bounds.y0 > 100.)
            .collect();
        assert_eq!(header.len(), 2);
        assert_eq!(header[0].text, "日");
        assert_eq!(header[1].text, "本");
        assert!((header[0].bounds.x0 - 20.).abs() < 0.001);
        assert!((header[1].bounds.x0 - 60.).abs() < 0.001);
    }
}

/// 散文のtracking、未stroke・破線・文字に重なる罫線や別行を列の根拠にしない。
#[test]
fn unverified_rules_preserve_non_numeric_tj_tracking() {
    for rule in [
        "",
        "1 w 45 100 m 45 140 l n",
        "1 w [2 2] 0 d 45 100 m 45 140 l S",
        "1 w 25 100 m 25 140 l S",
        "1 w 45 20 m 45 60 l S",
        "1 w 40 100 m 50 140 l S",
        "40 100 10 40 re f",
        "44.5 100 1 40 re 44.5 100 1 40 re f*",
    ] {
        let pdf = ruled_alias_pdf(rule, 1., 0., 0.);
        let parsed = crate::parse_pdf_bytes("owned-unverified-ruled-tj.pdf", &pdf).unwrap();
        assert!(parsed.text_elements.iter().any(|text| text.text == "日本"));
    }
}

/// 旧graphicsに残る白・透明・clip外・後続塗りで隠れた線を、可視罫線と誤認しない。
#[test]
fn invisible_or_occluded_rules_do_not_split_source_text() {
    for rule in [
        "1 G 1 w 45 100 m 45 140 l S",
        "q /Invisible gs 1 w 45 100 m 45 140 l S Q",
        "q /Unknown gs 1 w 45 100 m 45 140 l S Q",
        "q 0 0 40 200 re W n 1 w 45 100 m 45 140 l S Q",
        "1 w 45 100 m 45 140 l S q 1 g 40 100 10 40 re f Q",
        "1 w 45 100 m 45 140 l S q 1 G 2 w 45 100 m 45 140 l S Q",
        "q /InvisibleFill gs 44.5 100 1 40 re f Q",
        "q 0 0 40 200 re W n 44.5 100 1 40 re f Q",
        "44.5 100 1 40 re f q 1 g 40 100 10 40 re f Q",
    ] {
        let pdf = ruled_alias_pdf(rule, 1., 0., 0.);
        let parsed = crate::parse_pdf_bytes("owned-invisible-ruled-tj.pdf", &pdf).unwrap();
        assert!(
            parsed.text_elements.iter().any(|text| text.text == "日本"),
            "unverified rule must preserve source tracking: {rule}"
        );
    }
}

/// 塗りとstrokeの合成演算や閉じたstrokeでも、後続の白い線は元の罫線を消す。
#[test]
fn white_combined_or_closed_strokes_do_not_prove_a_separator() {
    for operator in ["B", "B*", "b", "b*", "s"] {
        let rule = format!("44.5 100 1 40 re f q 0 g 1 G 3 w 45 100 m 45 140 l {operator} Q");
        let pdf = ruled_alias_pdf(&rule, 1., 0., 0.);
        let parsed = crate::parse_pdf_bytes("owned-combined-overpaint.pdf", &pdf).unwrap();
        assert!(
            parsed.text_elements.iter().any(|text| text.text == "日本"),
            "white stroke must invalidate separator: {operator}"
        );
    }
}

/// 白い文字や自己着色Type3のCharProcで隠れた罫線は、元の黒いpathだけで受理しない。
#[test]
fn later_text_paint_does_not_prove_a_visible_rule() {
    for overlay in [
        "q 1 g BT /F1 80 Tf 20 100 Td <0001> Tj ET Q",
        "q 1 G 80 w BT /F1 80 Tf 20 100 Td 1 Tr <0001> Tj ET Q",
        "q 1 g 1 G 80 w BT /F1 80 Tf 20 100 Td 2 Tr <0001> Tj ET Q",
        "q BT /Colored 80 Tf 20 100 Td (A) Tj ET Q",
    ] {
        let rule = format!("44.5 100 1 40 re f {overlay}");
        let pdf = ruled_alias_pdf(&rule, 1., 0., 0.);
        let parsed = crate::parse_pdf_bytes("owned-text-overpaint-rule.pdf", &pdf).unwrap();
        assert!(
            parsed.text_elements.iter().any(|text| text.text == "日本"),
            "text paint must invalidate separator: {overlay}"
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 後続の白strokeが元線を全幅で覆うとき、拡縮や線幅によらず分離を取り消す。
    #[test]
    fn later_white_stroke_does_not_prove_a_visible_separator(width in 1.1f32..4., scale in 0.25f32..1.) {
        let rule = format!("1 w 45 100 m 45 140 l S q 1 G {width} w 45 100 m 45 140 l S Q");
        let pdf = ruled_alias_pdf(&rule, scale, 0., 0.);
        let parsed = crate::parse_pdf_bytes("owned-overpainted-rule.pdf", &pdf).unwrap();
        prop_assert!(parsed.text_elements.iter().any(|text| text.text == "日本"));
    }

    /// strokeを伴う塗りの演算・正の拡縮・太さによらず、白で隠れた元線は採用しない。
    #[test]
    fn combined_white_stroke_occlusion_survives_scaling(width in 1.1f32..4., scale in 0.25f32..1., operator in prop::sample::select(vec!["B", "B*", "b", "b*", "s"])) {
        let rule = format!("44.5 100 1 40 re f q 0 g 1 G {width} w 45 100 m 45 140 l {operator} Q");
        let pdf = ruled_alias_pdf(&rule, scale, 0., 0.);
        let parsed = crate::parse_pdf_bytes("owned-combined-overpaint-scale.pdf", &pdf).unwrap();
        prop_assert!(parsed.text_elements.iter().any(|text| text.text == "日本"));
    }

    /// 文字の描画mode・色・拡縮によらず、黒または非描画の場合だけ元罫線を残せる。
    #[test]
    fn text_overpaint_preserves_only_black_or_invisible_rules(scale in 0.25f32..1., white in any::<bool>(), mode in 0u8..4) {
        let color = u8::from(white);
        let rule = format!("44.5 100 1 40 re f q {color} g {color} G 80 w BT /F1 80 Tf 20 100 Td {mode} Tr <0001> Tj ET Q");
        let pdf = ruled_alias_pdf(&rule, scale, 0., 0.);
        let parsed = crate::parse_pdf_bytes("owned-text-overpaint-rule-scale.pdf", &pdf).unwrap();
        prop_assert_eq!(parsed.text_elements.iter().any(|text| text.text == "日本"), white && mode != 3);
    }

    /// 正の拡縮・移動によらず、罫線両側の本文と前進幅を同じ座標系で保つ。
    #[test]
    fn ruled_tj_source_positions_survive_positive_ctm(scale in 0.25f32..1., x in 0f32..20., y in 0f32..20., defaults in any::<bool>(), filled in any::<bool>(), graph in any::<bool>()) {
        let draw = if filled { "44.5 100 1 40 re f" } else { "1 w 45 100 m 45 140 l S" };
        let after = if graph { "q [0.001 1.755] 0 d 70 10 m 80 20 l 90 10 l S Q" } else { "" };
        let rule = format!("{} {draw} {after}", if defaults { "/Normal gs" } else { "" });
        let pdf = ruled_alias_pdf(&rule, scale, x, y);
        let parsed = crate::parse_pdf_bytes("owned-ruled-tj-ctm.pdf", &pdf).unwrap();
        let header: Vec<_> = parsed.text_elements.iter().filter(|text| text.bounds.y0 > 100. * scale + y).collect();
        prop_assert_eq!(header.len(), 2);
        prop_assert_eq!(header[0].text.as_str(), "日");
        prop_assert_eq!(header[1].text.as_str(), "本");
        prop_assert!((header[0].bounds.x0 - (20. * scale + x)).abs() < 0.001);
        prop_assert!((header[1].bounds.x0 - (60. * scale + x)).abs() < 0.001);
    }
}
