//! 後続Formの必須BBoxに覆われない原本縦罫線は、異なるセルの文字を分離できる。
use super::{encode_alias_pdf, page_attribute_pdf, shared_alias_objects};

/// 二文字を隔てる原本縦線の後へ、局所BBoxにclipされた白い大きな塗りを呼ぶ。
fn source(bbox: &str, matrix: &str, call: &str) -> Vec<u8> {
    let (mut objects, program) = shared_alias_objects(2, 0x672c, false);
    let number = objects.len() + 1;
    objects[2] = objects[2].replace(
        "/Resources << /Font",
        &format!("/Resources << /XObject << /Fm {number} 0 R >> /Font"),
    );
    objects[7] = page_attribute_pdf::stream(
        "1 begincodespacerange <0000> <FFFF> endcodespacerange 2 beginbfchar <0001> <65E5> <0002> <672C> endbfchar",
    );
    objects[3] = page_attribute_pdf::stream(&format!(
        "44.5 100 1 40 re f {call} BT /F1 10 Tf 20 120 Td [<0001> -3000 <0002>] TJ ET BT /F2 10 Tf 20 80 Td <0002> Tj ET"
    ));
    let body = "q 1 g -1000 -1000 2000 2000 re f Q";
    objects.push(format!("<< /Type /XObject /Subtype /Form /BBox [{bbox}] /Matrix [{matrix}] /Resources << >> /Length {} >>\nstream\n{body}\nendstream", body.len()));
    encode_alias_pdf(&objects, &program)
}

/// Formの白い本文が大きくても、呼出BBoxが離れていれば表の実罫線を失わない。
#[test]
fn later_disjoint_form_bbox_preserves_ruled_tj_cell_fragments() {
    let pdf = source("0 0 10 10", "1 0 0 1 0 0", "/Fm Do");
    let parsed = crate::parse_pdf_bytes("owned-disjoint-form-rule.pdf", &pdf).unwrap();
    let header = parsed
        .text_elements
        .iter()
        .filter(|t| t.bounds.y0 > 100.)
        .collect::<Vec<_>>();
    assert_eq!(header.len(), 2);
    assert_eq!(header[0].text, "日");
    assert_eq!(header[1].text, "本");
    assert!((header[0].bounds.x0 - 20.).abs() < 0.001);
    assert!((header[1].bounds.x0 - 60.).abs() < 0.001);
}

/// 元罫線に重なるBBox、Form行列または呼出CTMを、離れた局所座標と取り違えない。
#[test]
fn overlapping_form_bbox_retains_the_existing_unverified_rule_path() {
    for (bbox, matrix, call) in [
        ("40 100 50 140", "1 0 0 1 0 0", "/Fm Do"),
        ("0 0 10 40", "1 0 0 1 40 100", "/Fm Do"),
        ("0 0 10 40", "1 0 0 1 0 0", "q 1 0 0 1 40 100 cm /Fm Do Q"),
    ] {
        let pdf = source(bbox, matrix, call);
        let parsed = crate::parse_pdf_bytes("owned-overlapping-form-rule.pdf", &pdf).unwrap();
        assert!(parsed.text_elements.iter().any(|t| t.text == "日本"));
    }
}
