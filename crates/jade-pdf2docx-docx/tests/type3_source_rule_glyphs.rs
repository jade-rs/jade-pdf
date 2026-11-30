//! 罫線だけを描くType3字形を、本文の文字と区別して編集可能なWord表へ渡す。
use jade_pdf2docx_docx::{
    convert_minimum_pdf_bytes_to_docx_bytes, convert_minimum_pdf_bytes_to_docx_bytes_with_options,
};
use jade_pdf2docx_parser::ParseOptions;
use std::io::{Cursor, Read};

#[allow(dead_code)]
#[path = "../../jade-pdf2docx-parser/tests/support/page_attribute_pdf.rs"]
mod fixture;

/// 同じ表の罫線を、塗り矩形または矩形だけを描く二つのType3字形で描く。
fn grid_objects(use_glyphs: bool, extra: &str) -> Vec<String> {
    let mut content = String::new();
    for y in [180, 220, 260] {
        let rule = if use_glyphs {
            format!("BT /Rule 10 Tf 1 0 0 1 60 {y} Tm (A) Tj ET\n")
        } else {
            format!("60 {y} 240 .5 re f\n")
        };
        content.push_str(&rule);
    }
    for x in [60, 180, 300] {
        let rule = if use_glyphs {
            format!("BT /Rule 10 Tf 1 0 0 1 {x} 180 Tm (B) Tj ET\n")
        } else {
            format!("{x} 180 .5 80 re f\n")
        };
        content.push_str(&rule);
    }
    content.push_str(
        "BT /Text 10 Tf 1 0 0 1 72 240 Tm (Alpha) Tj ET
         BT /Text 10 Tf 1 0 0 1 192 240 Tm (Gamma) Tj ET
         BT /Text 10 Tf 1 0 0 1 72 200 Tm (Beta) Tj ET
         BT /Text 10 Tf 1 0 0 1 192 200 Tm (Control) Tj ET",
    );
    content.push_str(extra);
    vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Contents 4 0 R /Resources << /Font << /Text 5 0 R /Rule 6 0 R >> >> >>".into(),
        fixture::stream(&content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /Type /Font /Subtype /Type3 /Name /Rule /FontBBox [0 0 24000 8000] /FontMatrix [.001 0 0 .001 0 0] /CharProcs << /horizontal 7 0 R /vertical 8 0 R >> /Encoding << /Type /Encoding /Differences [65 /horizontal /vertical] >> /FirstChar 65 /LastChar 66 /Widths [24000 100] /Resources << >> >>".into(),
        fixture::stream("24000 0 0 0 24000 50 d1 0 0 24000 50 re f"),
        fixture::stream("100 0 0 0 50 8000 d1 0 0 50 8000 re f"),
    ]
}

/// xrefを含む通常のPDFとして同じ罫線を検査する。
fn grid_pdf(use_glyphs: bool) -> Vec<u8> {
    fixture::pdf(&grid_objects(use_glyphs, ""))
}

/// 通常のPDFバイト変換から編集可能なWord本文を得る。
fn document_xml(pdf: &[u8]) -> String {
    let mut package = zip::ZipArchive::new(Cursor::new(
        convert_minimum_pdf_bytes_to_docx_bytes("owned-type3-table.pdf", pdf).unwrap(),
    ))
    .unwrap();
    let mut xml = String::new();
    package
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 罫線の文字コードを本文へ混ぜず、同じ四つのセルと読み順を維持する。
#[test]
fn rectangular_type3_glyphs_recover_editable_table_rules() {
    let direct = document_xml(&grid_pdf(false));
    let glyphs = document_xml(&grid_pdf(true));
    for xml in [&direct, &glyphs] {
        assert_eq!(xml.matches("<w:tbl>").count(), 1);
        assert_eq!(xml.matches("<w:tc>").count(), 4);
        assert!(!xml.contains(">A</w:t>") && !xml.contains(">B</w:t>"));
        let positions = ["Alpha", "Gamma", "Beta", "Control"].map(|label| {
            xml.find(&format!(">{label}</w:t>"))
                .unwrap_or_else(|| panic!("missing {label}"))
        });
        assert!(positions.windows(2).all(|p| p[0] < p[1]));
    }
}

/// すべての字形を復元できた罫線fontだけなら、品質のstrict拒否を発生させない。
#[test]
fn fully_recovered_rectangular_type3_draws_pass_strict() {
    let options = ParseOptions {
        strict: true,
        ..Default::default()
    };
    assert!(
        convert_minimum_pdf_bytes_to_docx_bytes_with_options(
            "owned-type3-strict-table.pdf",
            &grid_pdf(true),
            &options
        )
        .is_ok()
    );
}

/// 同じTJの復元対象外の字形は文字として残し、strictの診断も保持する。
#[test]
fn mixed_type3_show_retains_unverified_glyph_and_diagnosis() {
    let mut objects = grid_objects(true, "\nBT /Rule 10 Tf 1 0 0 1 60 90 Tm [(A) (C)] TJ ET");
    objects[5] = objects[5]
        .replace("/vertical 8 0 R >>", "/vertical 8 0 R /ordinary 9 0 R >>")
        .replace(
            "[65 /horizontal /vertical]",
            "[65 /horizontal /vertical /ordinary]",
        )
        .replace(
            "/LastChar 66 /Widths [24000 100]",
            "/LastChar 67 /Widths [24000 100 600]",
        );
    objects.push(fixture::stream(
        "600 0 0 0 600 600 d1 0 0 m 600 0 l 300 600 l h f",
    ));
    let pdf = fixture::pdf(&objects);
    let doc = document_xml(&pdf);
    assert!(doc.contains(">C</w:t>"));
    let options = ParseOptions {
        strict: true,
        ..Default::default()
    };
    let error = convert_minimum_pdf_bytes_to_docx_bytes_with_options(
        "owned-type3-mixed-table.pdf",
        &pdf,
        &options,
    )
    .unwrap_err();
    assert!(error.to_string().contains("unsupported_font"), "{error}");
}

/// escapeの綴りが違っても同名Fontが二つあれば、どちらの字形からも罫線を作らない。
#[test]
fn duplicate_decoded_font_names_cannot_supply_type3_rules() {
    let mut objects = grid_objects(true, "");
    objects[2] = objects[2].replace("/Rule 6 0 R", "/Rule 6 0 R /Ru#6Ce 5 0 R");
    let doc = document_xml(&fixture::pdf(&objects));
    assert_eq!(doc.matches("<w:tbl>").count(), 0);
}

/// 塗りで明示的または暗黙に閉じる四辺から、reと同じ矩形罫線を復元する。
#[test]
fn orthogonal_type3_subpaths_keep_the_same_editable_table() {
    let direct = document_xml(&grid_pdf(false));
    for close in ["h", "0 0 l", ""] {
        let mut objects = grid_objects(true, "");
        objects[6] = fixture::stream(&format!(
            "24000 0 0 0 24000 50 d1 0 0 m 24000 0 l 24000 50 l 0 50 l {close} f"
        ));
        objects[7] = fixture::stream(&format!(
            "100 0 0 0 50 8000 d1 0 0 m 0 8000 l 50 8000 l 50 0 l {close} f"
        ));
        assert_eq!(document_xml(&fixture::pdf(&objects)), direct, "{close}");
    }
}

/// 四隅が同じでも対角に交差するpathを矩形へ補完しない。
#[test]
fn self_intersecting_type3_paths_are_still_reported() {
    let mut objects = grid_objects(true, "");
    objects[6] = fixture::stream("24000 0 0 0 24000 50 d1 0 0 m 24000 50 l 0 50 l 24000 0 l h f");
    let options = ParseOptions {
        strict: true,
        ..Default::default()
    };
    let error = convert_minimum_pdf_bytes_to_docx_bytes_with_options(
        "owned-type3-self-intersection.pdf",
        &fixture::pdf(&objects),
        &options,
    )
    .unwrap_err();
    assert!(error.to_string().contains("unsupported_font"), "{error}");
}

/// 負の幅・高さで描いたreも同じ外接矩形に正規化する。
#[test]
fn signed_type3_rectangles_keep_the_same_editable_table() {
    let mut objects = grid_objects(true, "");
    objects[6] = fixture::stream("24000 0 0 0 24000 50 d1 24000 0 -24000 50 re f");
    objects[7] = fixture::stream("100 0 0 0 50 8000 d1 0 8000 50 -8000 re f");
    assert_eq!(
        document_xml(&fixture::pdf(&objects)),
        document_xml(&grid_pdf(false))
    );
}

/// 辞書とTfが別のescapeで同じ名前を使っても、実際の選択を検出する。
#[test]
fn escaped_type3_selections_still_recover_rules() {
    let mut objects = grid_objects(true, "");
    objects[2] = objects[2].replace("/Rule 6 0 R", "/Ru#6Ce 6 0 R");
    let (_, content) = objects[3].split_once("\nstream\n").unwrap();
    let (content, _) = content.rsplit_once("\nendstream").unwrap();
    objects[3] = fixture::stream(&content.replace("/Rule 10 Tf", "/Rul#65 10 Tf"));
    assert_eq!(
        document_xml(&fixture::pdf(&objects)),
        document_xml(&grid_pdf(false))
    );
}

/// 全幅の二重罫線を描くPDFを、通常のpathまたはType3字形として組み立てる。
fn double_rule_pdf(
    use_glyphs: bool,
    paired_rows: &[i32],
    paired_columns: &[i32],
    extra: &str,
) -> Vec<u8> {
    let mut objects = grid_objects(use_glyphs, extra);
    if use_glyphs {
        objects[6] =
            fixture::stream("24000 0 0 0 24000 150 d1 0 0 24000 50 re 0 100 24000 50 re f");
    } else {
        let (_, content) = objects[3].split_once("\nstream\n").unwrap();
        let (content, _) = content.rsplit_once("\nendstream").unwrap();
        let mut content = content.to_string();
        for y in paired_rows {
            let single = format!("60 {y} 240 .5 re f");
            let other = y + 1;
            content = content.replace(&single, &format!("{single}\n60 {other} 240 .5 re f"));
        }
        for x in paired_columns {
            let single = format!("{x} 180 .5 80 re f");
            let other = x + 1;
            content = content.replace(&single, &format!("{single}\n{other} 180 .5 80 re f"));
        }
        objects[3] = fixture::stream(&content);
    }
    fixture::pdf(&objects)
}

/// 二重罫線で挟まれた帯を空行にせず、Wordのセル境界へ二重線を設定する。
#[test]
fn direct_double_rules_keep_two_editable_rows() {
    let xml = document_xml(&double_rule_pdf(false, &[180, 220, 260], &[], ""));
    assert_eq!(xml.matches("<w:tr>").count(), 2);
    assert_eq!(xml.matches("<w:tc>").count(), 4);
    assert_eq!(xml.matches("w:val=\"double\" w:sz=\"4\"").count(), 8);
    assert!(xml.find(">Gamma</w:t>").unwrap() < xml.find(">Beta</w:t>").unwrap());
}

/// 孤立した細い行は、二重罫線と区別して空行を維持する。
#[test]
fn isolated_narrow_empty_row_stays_between_single_rules() {
    let xml = document_xml(&double_rule_pdf(false, &[220], &[], ""));
    assert_eq!(xml.matches("<w:tr>").count(), 3);
    assert_eq!(xml.matches("<w:tc>").count(), 6);
    assert!(!xml.contains("w:val=\"double\""));
}

/// 二本の罫線を一度に塗るType3字形は、直接描画したものと同じ表を作る。
#[test]
fn type3_double_rules_match_direct_double_rules() {
    assert_eq!(
        document_xml(&double_rule_pdf(true, &[], &[], "")),
        document_xml(&double_rule_pdf(false, &[180, 220, 260], &[], ""))
    );
}

/// 偶奇塗りで重なる矩形は独立した実線として扱えない。
#[test]
fn overlapping_type3_double_rules_keep_diagnostic() {
    let mut objects = grid_objects(true, "");
    objects[6] = fixture::stream("24000 0 0 0 24000 150 d1 0 0 24000 50 re 0 25 24000 50 re f*");
    let options = ParseOptions {
        strict: true,
        ..Default::default()
    };
    let error = convert_minimum_pdf_bytes_to_docx_bytes_with_options(
        "owned-type3-overlapping-rules.pdf",
        &fixture::pdf(&objects),
        &options,
    )
    .unwrap_err();
    assert!(error.to_string().contains("unsupported_font"), "{error}");
}

/// 上下に加え左右も二重の表は、行と列の両方で論理境界を一つにまとめる。
#[test]
fn double_rules_on_both_axes_keep_two_by_two_cells() {
    let xml = document_xml(&double_rule_pdf(
        false,
        &[180, 220, 260],
        &[60, 180, 300],
        "",
    ));
    assert_eq!(xml.matches("<w:tr>").count(), 2);
    assert_eq!(xml.matches("<w:tc>").count(), 4);
    assert_eq!(xml.matches("w:val=\"double\"").count(), 16);
}

/// 二本の間に原本文字がある狭いセルを残す。
#[test]
fn occupied_band_between_repeated_close_rules_stays_editable() {
    let xml = document_xml(&double_rule_pdf(
        false,
        &[180, 220, 260],
        &[],
        "\nBT /Text .4 Tf 1 0 0 1 72 220.5 Tm (Narrow) Tj ET",
    ));
    assert_eq!(xml.matches("<w:tr>").count(), 5);
    assert!(xml.contains(">Narrow</w:t>"));
    assert!(!xml.contains("w:val=\"double\""));
}

/// 外側だけが二重の表は、内側の単線と同じ二行の表として保つ。
#[test]
fn double_outer_rules_and_single_inner_rule_keep_two_rows() {
    let xml = document_xml(&double_rule_pdf(false, &[180, 260], &[], ""));
    assert_eq!(xml.matches("<w:tr>").count(), 2);
    assert_eq!(xml.matches("<w:tc>").count(), 4);
    assert_eq!(xml.matches("w:val=\"double\" w:sz=\"4\"").count(), 4);
    assert!(xml.find(">Gamma</w:t>").unwrap() < xml.find(">Beta</w:t>").unwrap());
}

/// 二重の外枠と一重の内側二辺を持つ表は、両方向とも二行二列に戻す。
#[test]
fn mixed_rules_on_both_axes_keep_two_by_two_cells() {
    let xml = document_xml(&double_rule_pdf(false, &[180, 260], &[60, 300], ""));
    assert_eq!(xml.matches("<w:tr>").count(), 2);
    assert_eq!(xml.matches("<w:tc>").count(), 4);
    assert_eq!(xml.matches("w:val=\"double\" w:sz=\"4\"").count(), 8);
}

/// 単線が混じる表では、外枠を二重にしても内側の狭い空行を残す。
#[test]
fn mixed_outer_rules_keep_an_uncertain_narrow_interior_row() {
    let xml = document_xml(&double_rule_pdf(
        false,
        &[180, 220, 260],
        &[],
        "\n60 235 240 .5 re f",
    ));
    assert_eq!(xml.matches("<w:tr>").count(), 4);
    assert_eq!(xml.matches("w:val=\"double\" w:sz=\"4\"").count(), 4);
}

/// 一つのType3字形だけで中央に二重罫線を描くPDFを組み立てる。
fn single_type3_rule_pdf(extra: &str, y: f32, char_proc: &str) -> Vec<u8> {
    let mut objects = grid_objects(false, extra);
    let (_, content) = objects[3].split_once("\nstream\n").unwrap();
    let (content, _) = content.rsplit_once("\nendstream").unwrap();
    objects[3] = fixture::stream(&content.replace(
        "60 220 240 .5 re f",
        &format!("BT /Rule 10 Tf 1 0 0 1 60 {y} Tm (A) Tj ET"),
    ));
    objects[6] = fixture::stream(char_proc);
    fixture::pdf(&objects)
}

/// 単独のType3字形が描く二重罫線は、実在する狭い空行と区別する。
#[test]
fn single_paired_type3_glyph_is_one_interior_table_boundary() {
    let xml = document_xml(&single_type3_rule_pdf(
        "",
        220.,
        "24000 0 0 0 24000 150 d1 0 0 24000 50 re 0 100 24000 50 re f",
    ));
    assert_eq!(xml.matches("<w:tr>").count(), 2);
    assert_eq!(xml.matches("<w:tc>").count(), 4);
    assert_eq!(xml.matches("w:val=\"double\" w:sz=\"4\"").count(), 4);
    assert!(!xml.contains(">A</w:t>"));
}

/// 同じ字形の二本でも、間に文字がある場合はセルを結合しない。
#[test]
fn single_paired_type3_glyph_keeps_an_occupied_narrow_row() {
    let xml = document_xml(&single_type3_rule_pdf(
        "\nBT /Text .4 Tf 1 0 0 1 72 220.5 Tm (Narrow) Tj ET",
        220.,
        "24000 0 0 0 24000 150 d1 0 0 24000 50 re 0 100 24000 50 re f",
    ));
    assert_eq!(xml.matches("<w:tr>").count(), 3);
    assert!(xml.contains(">Narrow</w:t>"));
    assert!(!xml.contains("w:val=\"double\""));
}

/// 整数gridで二本が同じ座標に丸まっても、字形の二重罫線をセル書式として保つ。
#[test]
fn subpoint_paired_type3_glyph_keeps_double_border_style() {
    let xml = document_xml(&single_type3_rule_pdf(
        "",
        219.9,
        "24000 0 0 0 24000 65 d1 0 0 24000 25 re 0 40 24000 25 re f",
    ));
    assert_eq!(xml.matches("<w:tr>").count(), 2);
    assert_eq!(xml.matches("<w:tc>").count(), 4);
    assert_eq!(xml.matches("w:val=\"double\" w:sz=\"2\"").count(), 4);
}
