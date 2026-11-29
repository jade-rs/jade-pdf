//! Contentsのstream境界で、座標変換・path・operand・色・q保存を初期化しない。
use super::{DecodeBudget, ParsedGraphicElement, extract_graphics_from_pdf_bytes};
use crate::page_attribute_fixture::{pdf, stream};
use proptest::prelude::*;

/// 自作の正式PDFだけを使い、指定したbyte位置でページ本文を分割する。
fn document(parts: &[&str], second_page: Option<&str>) -> Vec<u8> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        format!(
            "<< /Type /Pages /Count {} /Kids {} /MediaBox [0 0 400 400] /Resources << >> >>",
            if second_page.is_some() { 2 } else { 1 },
            if second_page.is_some() {
                "[3 0 R 4 0 R]"
            } else {
                "[3 0 R]"
            }
        ),
        String::new(),
        "<< /Type /OwnedUnused >>".into(),
    ];
    let references = (0..parts.len())
        .map(|i| format!("{} 0 R", i + 5))
        .collect::<Vec<_>>()
        .join(" ");
    objects[2] = format!("<< /Type /Page /Parent 2 0 R /Contents [{references}] >>");
    objects.extend(parts.iter().map(|part| stream(part)));
    if let Some(content) = second_page {
        objects[3] = format!(
            "<< /Type /Page /Parent 2 0 R /Contents {} 0 R >>",
            objects.len() + 1
        );
        objects.push(stream(content));
    }
    pdf(&objects)
}

/// 同じ公開PDF構造の抽出経路を使い、停止や部分結果を成功に含めない。
fn graphics(parts: &[&str], second_page: Option<&str>) -> Vec<ParsedGraphicElement> {
    let budget = DecodeBudget::default();
    let result = extract_graphics_from_pdf_bytes(&budget, &document(parts, second_page));
    budget.check().unwrap();
    result
}

/// 別streamで始めた反転・拡大とq保存が、後続の細い塗り罫線にも作用する。
#[test]
fn contents_array_keeps_matrix_and_saved_state() {
    let parts = [
        "q 0.75 0 0 -0.75 0 300 cm ",
        "20 40 120 0.64 re f ",
        "Q 12 20 100 0.5 re f",
    ];
    let actual = graphics(&parts, None);
    let expected = graphics(&[&parts.concat()], None);
    assert_eq!(actual, expected);
    assert!(actual.iter().any(|line| {
        (line.bounds.x0 - 15.).abs() < 0.0001
            && (line.bounds.x1 - 105.).abs() < 0.0001
            && (line.bounds.y0 - 269.76).abs() < 0.0001
            && (line.stroke_width - 0.48).abs() < 0.0001
    }));
}

/// 細い矩形のpathが途中で切れていても、最後のfまで同じ頂点列を使う。
#[test]
fn contents_array_keeps_unpainted_path() {
    let parts = ["10 20 m 110 20 l ", "110 21 l 10 21 l h f"];
    assert_eq!(graphics(&parts, None), graphics(&[&parts.concat()], None));
    assert_eq!(graphics(&parts, None).len(), 1);
}

/// 既知の白はstream境界で黒へ戻さず、原本で見えない白罫線を増やさない。
#[test]
fn contents_array_keeps_confirmed_white_fill() {
    let parts = ["1 g ", "20 30 100 1 re f"];
    let expected = graphics(&[&parts.concat()], None);
    assert!(expected.is_empty());
    assert_eq!(graphics(&parts, None), expected);
}

/// 前のページの変換と色は、次ページの初期状態へ持ち越さない。
#[test]
fn new_page_resets_graphics_state() {
    let actual = graphics(
        &["2 0 0 2 10 20 cm ", "10 10 80 1 re f"],
        Some("10 10 80 1 re f"),
    );
    let second = actual
        .iter()
        .filter(|line| line.page == 1)
        .collect::<Vec<_>>();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].bounds.x0, 10.);
    assert_eq!(second[0].bounds.x1, 90.);
    assert_eq!(second[0].bounds.y0, 10.5);
}

/// 任意のbyte位置で切り分ける、自己完結した一つの矩形描画。
const PATH: &str = "q 2 0 0 2 10 20 cm 10 20 m 40 20 l 40 20.5 l 10 20.5 l h f Q";

proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(32))]
    /// 数値・命令の途中や空streamでも、原本と同じ連続byte列として解釈する。
    #[test]
    fn arbitrary_contents_byte_boundary_preserves_original_graphics(split in 0..=PATH.len()) {
        let expected=graphics(&[PATH],None);
        prop_assert_eq!(expected.len(),1);
        prop_assert_eq!(graphics(&[&PATH[..split],&PATH[split..]],None),expected);
    }
}
