//! 所有fontの実際のlookupとタブ境界を使い、無関係な規則だけを除外できるか検証する。
use super::*;
use proptest::prelude::*;

/// 所有fontのU+0020を日に置換し、試験側で独立したSFNT directoryを組む。
fn font(tables: &[([u8; 4], Vec<u8>)]) -> ParsedEmbeddedFont {
    let mut source = crate::layout_space::font("OwnedLayoutTabs");
    let face = ttf_parser::Face::parse(&source, 0).unwrap();
    let at = face
        .raw_face()
        .table_records
        .into_iter()
        .find(|r| r.tag.to_bytes() == *b"cmap")
        .unwrap()
        .offset as usize;
    for (offset, word) in [
        (26, 0x65e5u16),
        (32, 0x65e5),
        (36, 1u16.wrapping_sub(0x65e5)),
    ] {
        source[at + offset..at + offset + 2].copy_from_slice(&word.to_be_bytes());
    }
    let face = ttf_parser::Face::parse(&source, 0).unwrap();
    let mut records = face
        .raw_face()
        .table_records
        .into_iter()
        .map(|r| {
            (
                r.tag.to_bytes(),
                face.raw_face().table(r.tag).unwrap().to_vec(),
            )
        })
        .collect::<Vec<_>>();
    records.extend_from_slice(tables);
    records.sort_by_key(|r| r.0);
    let mut bytes = vec![0; 12 + records.len() * 16];
    bytes[..4].copy_from_slice(&0x10000u32.to_be_bytes());
    bytes[4..6].copy_from_slice(&(records.len() as u16).to_be_bytes());
    for (i, (tag, data)) in records.into_iter().enumerate() {
        let entry = 12 + i * 16;
        let offset = bytes.len();
        bytes[entry..entry + 4].copy_from_slice(&tag);
        bytes[entry + 8..entry + 12].copy_from_slice(&(offset as u32).to_be_bytes());
        bytes[entry + 12..entry + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&data);
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
    }
    ParsedEmbeddedFont {
        font_name: "OwnedLayoutTabs".into(),
        bytes,
    }
}

/// DFLTで一つのoptional featureから有効になるlookupを、試験側の固定offsetで作る。
fn layout(kind: u16, flags: u16, feature: &[u8; 4], subtable: &[u16]) -> Vec<u8> {
    let mut words = vec![1, 0, 10, 30, 44, 1];
    let mut bytes = words
        .drain(..)
        .flat_map(u16::to_be_bytes)
        .collect::<Vec<_>>();
    bytes.extend_from_slice(b"DFLT");
    for word in [8u16, 4, 0, 0, 0xffff, 1, 0, 1] {
        bytes.extend_from_slice(&word.to_be_bytes());
    }
    bytes.extend_from_slice(feature);
    for word in [8u16, 0, 1, 0, 1, 4, kind, flags, 1, 8] {
        bytes.extend_from_slice(&word.to_be_bytes());
    }
    for word in subtable {
        bytes.extend_from_slice(&word.to_be_bytes());
    }
    bytes
}

/// 対象外・対象内のgidへ実際に作用するSingleSubstまたはXAdvance調整を作る。
fn single(tag: &[u8; 4], covered: u16) -> ([u8; 4], Vec<u8>) {
    if tag == b"GSUB" {
        (*tag, layout(1, 0, b"ccmp", &[2, 8, 1, 0, 1, 1, covered]))
    } else {
        (*tag, layout(1, 0, b"mark", &[1, 8, 4, 200, 1, 1, covered]))
    }
}

/// 同一baselineの二断片を大きな空隙で分け、所有fontを実際のrunへ対応させる。
fn line() -> StructuredTextLine {
    let texts = [20., 100.].map(|x| ParsedTextElement {
        page: 0,
        text: "日".into(),
        font_size: 10.,
        font_name: Some("OwnedLayoutTabs".into()),
        baseline_y: Some(50.),
        bounds: ParsedBounds {
            x0: x,
            x1: x + 10.,
            y0: 50.,
            y1: 60.,
        },
        fill_color: None,
        font_weight: None,
        fill_stroke_width: None,
        source_background: None,
    });
    let mut runs = structured_text_runs_from_row(&texts.iter().collect::<Vec<_>>(), &[]);
    for run in &mut runs {
        run.style.font_embedded = true;
        run.style.embedded_face = Some(embedded_face::Face::default());
    }
    StructuredTextLine {
        top_y: 60.,
        left_x: 20.,
        right_x: 110.,
        alignment: ParagraphAlignment::Left,
        text: runs.iter().map(|r| r.text.as_str()).collect(),
        runs,
        tab_baseline: None,
        algorithm_marker_baseline: None,
        split_from_row: false,
    }
}

/// タブで独立した文字列に無関係なGSUB/GPOSだけがある場合は原本のstopを保つ。
#[test]
fn unaffected_lookups_preserve_editable_body_tab() {
    let font = font(&[single(b"GSUB", 0), single(b"GPOS", 0)]);
    let paragraph =
        paragraph(&line(), 0., 4000., &[font]).expect("unaffected font must retain source tabs");
    let doc = docx_rs::Docx::new().add_paragraph(paragraph).build();
    let xml = String::from_utf8(doc.document).unwrap();
    assert!(xml.contains("w:pos=\"2000\""));
    assert_eq!(
        xml.matches("<w:tab/>").count() + xml.matches("<w:tab />").count(),
        1
    );
    assert_eq!(xml.matches('日').count(), 2);
    assert!(xml.contains("OwnedLayoutTabs"));
}

/// 実際の入力に作用する置換とadvance変更は、feature名を問わず拒否する。
#[test]
fn active_substitution_or_positioning_keeps_fallback() {
    for tag in [b"GSUB", b"GPOS"] {
        let font = font(&[single(tag, 1)]);
        assert!(paragraph(&line(), 0., 4000., &[font]).is_none());
    }
}

/// 同じfontのrunが連続するときは、文字列外から始まるcontextを独立と仮定しない。
#[test]
fn adjacent_style_runs_do_not_gain_unproven_layout_clearance() {
    let font = font(&[single(b"GSUB", 0)]);
    let mut line = line();
    let mut run = line.runs[0].clone();
    run.style.source_bounds = Some(ParsedBounds {
        x0: 30.,
        x1: 40.,
        y0: 50.,
        y1: 60.,
    });
    line.runs.insert(1, run);
    assert!(paragraph(&line, 0., 4000., &[font]).is_none());
}

/// 対象外のlookupでも、glyphを読み飛ばし得るflagsや未知のfont機構は信用しない。
#[test]
fn filtering_flags_and_unhandled_layout_tables_are_rejected() {
    let (_, mut table) = single(b"GSUB", 0);
    table[50..52].copy_from_slice(&8u16.to_be_bytes());
    assert!(unaffected_layout_font::advance(&font(&[(*b"GSUB", table)]).bytes, "日").is_none());
    for tag in [b"kern", b"fvar", b"morx", b"mort", b"kerx"] {
        assert!(
            unaffected_layout_font::advance(&font(&[(*tag, vec![0; 16])]).bytes, "日").is_none()
        );
    }
    for tag in [b"GSUB", b"GPOS"] {
        let (_, mut table) = single(tag, 0);
        table[2..4].copy_from_slice(&1u16.to_be_bytes());
        assert!(unaffected_layout_font::advance(&font(&[(*tag, table)]).bytes, "日").is_none());
    }
}

/// 空列・未対応字形・規定より長い列は、部分的な文字列の幅で成功させない。
#[test]
fn text_and_lookup_limits_keep_fallback() {
    let ordinary = font(&[]);
    for text in ["".into(), "月".into(), "日".repeat(129)] {
        assert_eq!(
            unaffected_layout_font::advance(&ordinary.bytes, &text),
            None
        );
    }
    assert_eq!(
        unaffected_layout_font::advance(&ordinary.bytes, &"日".repeat(128)),
        Some(128.)
    );
    let (_, mut table) = single(b"GSUB", 0);
    table[44..46].copy_from_slice(&33u16.to_be_bytes());
    assert!(unaffected_layout_font::advance(&font(&[(*b"GSUB", table)]).bytes, "日").is_none());
}

/// 非整列・重複・範囲外のcoverageを、非作用の判定に利用しない。
#[test]
fn invalid_coverage_is_not_mistaken_for_disjoint_glyphs() {
    for subtable in [
        vec![2, 8, 1, 0, 1, 2, 1, 0],
        vec![2, 8, 1, 0, 1, 2, 0, 0],
        vec![2, 8, 1, 0, 1, 1, 2],
        vec![2, 8, 1, 0, 2, 1, 1, 0, 0],
        vec![2, 8, 1, 0, 2, 1, 0, 0, 1],
    ] {
        let table = layout(1, 0, b"ccmp", &subtable);
        assert_eq!(
            unaffected_layout_font::advance(&font(&[(*b"GSUB", table)]).bytes, "日"),
            None
        );
    }
}

/// 位置調整を受けるmarkがない場合だけ、base coverageの重なりで全列を拒否しない。
#[test]
fn mark_base_membership_alone_does_not_adjust_a_base_glyph() {
    // Format1、mark=gid0、base=gid1、anchor未使用。markは入力にない。
    let table = layout(
        4,
        0,
        b"mark",
        &[1, 12, 18, 1, 24, 30, 1, 1, 0, 1, 1, 1, 1, 0, 0, 1, 0],
    );
    let font = font(&[(*b"GPOS", table)]);
    assert_eq!(unaffected_layout_font::advance(&font.bytes, "日"), Some(1.));
}

/// 無関係な規則があっても、右端や次のstopを越すrunのタブを増やさない。
#[test]
fn measured_run_must_still_fit_source_stop_and_right_edge() {
    let font = font(&[single(b"GSUB", 0)]);
    assert!(paragraph(&line(), 0., 2100., std::slice::from_ref(&font)).is_none());
    let mut row = line();
    row.runs[0].text = "日".repeat(10);
    row.runs[0].style.source_bounds.as_mut().unwrap().x1 = 120.;
    assert!(paragraph(&row, 0., 4000., &[font]).is_none());
}

/// glyph coverageが対象外でも、壊れた言語・featureの参照から有効幅を主張しない。
#[test]
fn invalid_layout_references_keep_fallback() {
    for (at, value) in [(18, 0u16), (28, 1), (42, 1)] {
        let (_, mut table) = single(b"GSUB", 0);
        table[at..at + 2].copy_from_slice(&value.to_be_bytes());
        assert!(unaffected_layout_font::advance(&font(&[(*b"GSUB", table)]).bytes, "日").is_none());
    }
}

/// 結合濁点へ分解され得る仮名は、cmapで字形が存在しても非shaping経路へ入れない。
#[test]
fn decomposable_kana_is_not_claimed_as_an_unchanged_glyph_sequence() {
    let mut font = font(&[single(b"GSUB", 0)]);
    let face = ttf_parser::Face::parse(&font.bytes, 0).unwrap();
    let at = face
        .raw_face()
        .table_records
        .into_iter()
        .find(|r| r.tag.to_bytes() == *b"cmap")
        .unwrap()
        .offset as usize;
    for (offset, word) in [
        (26, 0x30acu16),
        (32, 0x30ac),
        (36, 1u16.wrapping_sub(0x30ac)),
    ] {
        font.bytes[at + offset..at + offset + 2].copy_from_slice(&word.to_be_bytes());
    }
    assert_eq!(
        ttf_parser::Face::parse(&font.bytes, 0)
            .unwrap()
            .glyph_index('ガ'),
        Some(ttf_parser::GlyphId(1))
    );
    assert_eq!(unaffected_layout_font::advance(&font.bytes, "ガ"), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 不完全なlayout表が対象外のlookupとして通らず、panicも起こさない。
    #[test]
    fn truncated_layout_never_grants_tab_clearance(cut in 0usize..70, use_gpos in any::<bool>()) {
        let tag = if use_gpos { b"GPOS" } else { b"GSUB" };
        let (_, mut table) = single(tag, 0);
        if cut < table.len() {
            table.truncate(cut);
            prop_assert!(paragraph(&line(), 0., 4000., &[font(&[(*tag, table)])]).is_none());
        }
    }

    /// 合字は完全一致した場合だけ拒否し、作用しないprefixだけで元advanceを失わない。
    #[test]
    fn ligature_matching_and_nonmatching_sequences_are_distinct(count in 1usize..33) {
        let text = "日".repeat(count);
        let inactive = layout(4, 0, b"ccmp", &[1, 8, 1, 14, 1, 1, 1, 1, 4, 1, 2, 0]);
        prop_assert_eq!(unaffected_layout_font::advance(&font(&[(*b"GSUB", inactive)]).bytes, &text), Some(count as f64));
        let active = layout(4, 0, b"ccmp", &[1, 8, 1, 14, 1, 1, 1, 1, 4, 1, 2, 1]);
        prop_assert_eq!(unaffected_layout_font::advance(&font(&[(*b"GSUB", active)]).bytes, &text), if count == 1 {Some(1.)} else {None});
    }
}
