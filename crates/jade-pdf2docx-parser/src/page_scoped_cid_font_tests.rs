//! 同じBaseFont名でも、正式なページ資源と元programの所属を混同しない。
use super::{SOURCE, owned_cid_font, page_attribute_pdf, reuse};
use proptest::prelude::*;

#[path = "page_scoped_cid_spacing_tests.rs"]
mod spacing;

/// 所有する矩形字形を、別々のUnicode対応表へ割り当てた二つの完成program。
fn programs() -> [Vec<u8>; 2] {
    [65, 66].map(|unicode| {
        let fonts = reuse(SOURCE, &owned_cid_font(), unicode);
        assert_eq!(fonts.len(), 1);
        fonts.into_iter().next().unwrap().bytes
    })
}

/// 親・CID・descriptorの名前を一致させ、直接辞書の一対一の所有関係を作る。
fn font(name: &str, cmap: usize, file: usize) -> String {
    format!(
        "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /ToUnicode {cmap} 0 R /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDToGIDMap /Identity /DW 1000 /W [1 [1000]] /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor << /Type /FontDescriptor /FontName /{name} /Flags 4 /FontFile2 {file} 0 R /Ascent 800 /Descent -200 /FontBBox [0 0 1000 1000] >> >>] >>"
    )
}

/// 同じ名前・同じCIDを使ってAとBを描く、xref付きの二ページ原本をメモリ内に作る。
fn source(name: &str, reverse: bool, same_page: bool, programs: &[Vec<u8>; 2]) -> Vec<u8> {
    source_with(name, reverse, same_page, programs, |_| {})
}

/// 元の三つの対照は同じbyte列のまま保ち、追加ケースだけ辞書を組立前に変更する。
fn source_with(
    name: &str,
    reverse: bool,
    same_page: bool,
    programs: &[Vec<u8>; 2],
    edit: impl FnOnce(&mut Vec<String>),
) -> Vec<u8> {
    let kids = if reverse {
        "9 0 R 3 0 R"
    } else {
        "3 0 R 9 0 R"
    };
    let resources = if same_page {
        "/F 5 0 R /G 11 0 R"
    } else {
        "/F 5 0 R"
    };
    let content = if same_page {
        "BT /F 12 Tf 20 120 Td <0001> Tj /G 12 Tf 30 0 Td <0001> Tj ET"
    } else {
        "BT /F 12 Tf 20 120 Td <0001> Tj ET"
    };
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        format!("<< /Type /Pages /Count 2 /Kids [{kids}] >>"),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << {resources} >> >> >>"),
        page_attribute_pdf::stream(content),
        font(name, 6, 7),
        page_attribute_pdf::stream("1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfchar <0001> <0041> endbfchar"),
        page_attribute_pdf::stream(&"0".repeat(programs[0].len())),
        "<< /Type /OwnedUnused >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 10 0 R /Resources << /Font << /F 11 0 R >> >> >>".into(),
        page_attribute_pdf::stream("BT /F 12 Tf 20 120 Td <0001> Tj ET"),
        font(name, 12, 13),
        page_attribute_pdf::stream("1 begincodespacerange <0000> <FFFF> endcodespacerange 1 beginbfchar <0001> <0042> endbfchar"),
        page_attribute_pdf::stream(&"0".repeat(programs[1].len())),
    ];
    edit(&mut objects);
    let mut bytes = page_attribute_pdf::pdf(&objects);
    for (number, program) in [7, 13].into_iter().zip(programs) {
        let marker = format!("{number} 0 obj\n<< /Length {} >>\nstream\n", program.len());
        let at = bytes
            .windows(marker.len())
            .position(|part| part == marker.as_bytes())
            .unwrap()
            + marker.len();
        bytes[at..at + program.len()].copy_from_slice(program);
    }
    bytes
}

/// 使用文字とそのページが指す元programを、公開IRの名前で一意に再対応できることを確認する。
fn assert_original_program_ownership(parsed: &crate::ParsedDocument, programs: &[Vec<u8>; 2]) {
    assert_eq!(
        parsed.embedded_fonts.len(),
        2,
        "distinct source programs need distinct usable font identities"
    );
    assert_ne!(
        parsed.embedded_fonts[0].font_name.to_ascii_lowercase(),
        parsed.embedded_fonts[1].font_name.to_ascii_lowercase()
    );
    for (text, expected) in [("A", &programs[0]), ("B", &programs[1])] {
        let elements = parsed
            .text_elements
            .iter()
            .filter(|element| element.text == text)
            .collect::<Vec<_>>();
        assert_eq!(elements.len(), 1);
        let selected = parsed
            .embedded_fonts
            .iter()
            .filter(|font| Some(&font.font_name) == elements[0].font_name.as_ref())
            .collect::<Vec<_>>();
        assert_eq!(
            selected.len(),
            1,
            "each source occurrence must select one original program"
        );
        assert_eq!(
            &selected[0].bytes, expected,
            "do not rewrite or substitute the original font program"
        );
        assert!(
            crate::font_validation::complete_unicode_cmap_covers_actual_text(
                &crate::decode::DecodeBudget::default(),
                expected,
                &selected[0].font_name,
                &parsed.text_elements,
            )
        );
    }
}

/// BaseFont名だけで一括拒否せず、別ページの正式な資源所属を保った元programを残す。
#[test]
fn disjoint_page_resources_keep_distinct_programs_with_the_same_basefont() {
    let programs = programs();
    let parsed = crate::parse_pdf_bytes(
        "owned-page-scoped-CID.pdf",
        &source("CIDFont+F1", false, false, &programs),
    )
    .unwrap();
    assert_eq!(parsed.page_count, 2);
    assert_original_program_ownership(&parsed, &programs);
}

/// 同じページの同名programは、ページ番号だけで任意の一つへ対応させない。
#[test]
fn ambiguous_same_page_resource_names_keep_existing_font_fallback() {
    let programs = programs();
    let parsed = crate::parse_pdf_bytes(
        "owned-ambiguous-page-CID.pdf",
        &source("CIDFont+F1", false, true, &programs),
    )
    .unwrap();
    assert!(parsed.embedded_fonts.is_empty());
    assert!(
        parsed
            .text_elements
            .iter()
            .any(|text| text.text.contains('A'))
    );
    assert!(
        parsed
            .text_elements
            .iter()
            .any(|text| text.text.contains('B'))
    );
}

/// native SDKで本文が置き換わっても、ページの実使用文字を元programへ再対応する。
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn native_replacement_preserves_page_scoped_original_programs() {
    let programs = programs();
    for name in [
        "CIDFont+F1",
        "ABCDEF+OwnedShared",
        "CIDFont#2BF1",
        "CIDFONT+f1",
    ] {
        let input = source(name, true, false, &programs);
        let limits = crate::ParseLimits::default();
        let parsed = crate::pdfium_backend::parse_pdf(
            std::path::Path::new("owned-native-page-CID.pdf"),
            &input,
            &limits,
            &crate::decode::DecodeBudget::new(&limits),
        )
        .unwrap();
        assert_original_program_ownership(&parsed, &programs);
    }
}

/// 一方のCID幅が元programと違う場合、そのprogramだけを採用せず他方と混同しない。
#[test]
fn conflicting_cid_width_does_not_reuse_the_other_page_program() {
    let programs = programs();
    let input = source_with("CIDFont+F1", false, false, &programs, |objects| {
        objects[10] = objects[10].replace("/W [1 [1000]]", "/W [1 [900]]");
    });
    let parsed = crate::parse_pdf_bytes("owned-page-CID-width.pdf", &input).unwrap();
    assert_eq!(parsed.embedded_fonts.len(), 1);
    assert_eq!(parsed.embedded_fonts[0].bytes, programs[0]);
    let b = parsed
        .text_elements
        .iter()
        .find(|text| text.text == "B")
        .unwrap();
    assert_ne!(
        b.font_name.as_ref(),
        Some(&parsed.embedded_fonts[0].font_name)
    );
}

/// 同名の別親が正式ページから一度も参照されなければ、ページ番号で所有を推測しない。
#[test]
fn unreferenced_same_name_owner_keeps_global_fallback() {
    let programs = programs();
    let input = source_with("CIDFont+F1", false, false, &programs, |objects| {
        objects[8] = objects[8].replace("/F 11 0 R", "/F 5 0 R");
    });
    let parsed = crate::parse_pdf_bytes("owned-page-CID-unreferenced.pdf", &input).unwrap();
    assert!(parsed.embedded_fonts.is_empty());
}

/// 生成予定の別名を元入力が大小文字・escapeを変えて使っていても上書きしない。
#[test]
fn generated_alias_does_not_shadow_an_existing_pdf_font_name() {
    let programs = programs();
    for name in ["JadeCIDScope00000005", "ja#64ecidscope00000005"] {
        let input = source_with("CIDFont+F1", false, false, &programs, |objects| {
            objects.push(format!("<< /Type /FontDescriptor /FontName /{name} >>"));
        });
        let parsed = crate::parse_pdf_bytes("owned-page-CID-alias-conflict.pdf", &input).unwrap();
        assert_eq!(parsed.embedded_fonts.len(), 1);
        assert_eq!(parsed.embedded_fonts[0].bytes, programs[1]);
        let a = parsed
            .text_elements
            .iter()
            .find(|text| text.text == "A")
            .unwrap();
        assert_ne!(
            a.font_name.as_ref(),
            Some(&parsed.embedded_fonts[0].font_name)
        );
    }
}

/// 再抽出後に元programにない文字が加われば、別名でも元の字形検査を必ずやり直す。
#[test]
fn revalidation_removes_a_scoped_program_with_an_uncovered_visible_character() {
    let programs = programs();
    let input = source("CIDFont+F1", false, false, &programs);
    let budget = crate::decode::DecodeBudget::default();
    let (mut parsed, _, _) = crate::parser::parse_pdf_bytes_with_viewports(
        "owned-page-CID-revalidation.pdf".into(),
        &input,
        &crate::ParseLimits::default(),
        &budget,
    )
    .unwrap();
    assert_original_program_ownership(&parsed, &programs);
    parsed
        .text_elements
        .iter_mut()
        .find(|text| text.text == "A")
        .unwrap()
        .text = "C".into();
    crate::parser::page_scoped_cid_fonts::apply(
        &budget,
        &input,
        &mut parsed.embedded_fonts,
        &mut parsed.text_elements,
    );
    assert_eq!(parsed.embedded_fonts.len(), 1);
    assert_eq!(parsed.embedded_fonts[0].bytes, programs[1]);
    let c = parsed
        .text_elements
        .iter()
        .find(|text| text.text == "C")
        .unwrap();
    assert_ne!(
        c.font_name.as_ref(),
        Some(&parsed.embedded_fonts[0].font_name)
    );
    budget.check().unwrap();
}

/// 同じresourceキーの重複・escape同値を、ページ内で唯一の所有根拠と認めない。
#[test]
fn duplicate_resource_keys_cannot_prove_a_disjoint_page_group() {
    let programs = programs();
    for category in [true, false] {
        let input = source_with("CIDFont+F1", false, false, &programs, |objects| {
            objects[2] = if category {
                objects[2].replace(
                    "/Font << /F 5 0 R >>",
                    "/Font << /F 5 0 R >> /#46ont << /F 14 0 R >>",
                )
            } else {
                objects[2].replace("/F 5 0 R", "/F 5 0 R /#46 14 0 R")
            };
            objects.push(font("Other", 12, 13));
        });
        let parsed =
            crate::parse_pdf_bytes("owned-page-CID-duplicate-resource.pdf", &input).unwrap();
        assert_eq!(
            parsed
                .embedded_fonts
                .iter()
                .map(|font| font.font_name.as_str())
                .collect::<Vec<_>>(),
            vec!["Other"]
        );
    }
}

/// 停止した予算で再検証を呼んでも、別名や元programの部分的な変更を行わない。
#[test]
fn stopped_budget_does_not_restart_page_font_binding() {
    let programs = programs();
    let input = source("CIDFont+F1", false, false, &programs);
    let budget = crate::decode::DecodeBudget::default();
    let (mut parsed, _, _) = crate::parser::parse_pdf_bytes_with_viewports(
        "owned-page-CID-stopped.pdf".into(),
        &input,
        &crate::ParseLimits::default(),
        &budget,
    )
    .unwrap();
    let names = parsed
        .text_elements
        .iter()
        .map(|text| text.font_name.clone())
        .collect::<Vec<_>>();
    assert!(budget.charge_metadata_workspace_bytes(u64::MAX).is_none());
    crate::parser::page_scoped_cid_fonts::apply(
        &budget,
        &input,
        &mut parsed.embedded_fonts,
        &mut parsed.text_elements,
    );
    assert_eq!(
        parsed
            .text_elements
            .iter()
            .map(|text| text.font_name.clone())
            .collect::<Vec<_>>(),
        names
    );
    assert_original_program_ownership(&parsed, &programs);
    assert!(matches!(
        budget.check(),
        Err(crate::ParseError::ResourceLimit { .. })
    ));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// ページ木の順序や任意の共有名に依存せず、文字は元のprogramだけへ対応する。
    #[test]
    fn page_resource_program_ownership_is_order_and_name_invariant(reverse in any::<bool>(), suffix in 0u16..1000) {
        let programs=programs();
        let parsed=crate::parse_pdf_bytes("owned-page-scoped-CID-property.pdf", &source(&format!("OwnedShared{suffix}"),reverse,false,&programs)).unwrap();
        assert_original_program_ownership(&parsed,&programs);
    }
}
