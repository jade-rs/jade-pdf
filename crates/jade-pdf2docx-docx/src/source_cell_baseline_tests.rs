//! 元の基線で段落余白を決め、文字・行高・紙寸法を保つ公開builderの回帰。
use super::*;
use proptest::prelude::*;
use std::io::{Cursor, Read};

/// 一行ずつの所有セルを小数原点へ移し、原本fontのgap/Win差を残す。
fn source(scale: f32, dx: f32, dy: f32) -> ParsedDocument {
    let mut p = source_grid_selection_tests::source();
    p.text_elements
        .retain(|t| matches!(t.baseline_y, Some(60. | 20.)));
    for g in &mut p.graphics {
        g.bounds.x0 = g.bounds.x0 * scale + dx;
        g.bounds.x1 = g.bounds.x1 * scale + dx;
        g.bounds.y0 = g.bounds.y0 * scale + dy;
        g.bounds.y1 = g.bounds.y1 * scale + dy;
        g.stroke_width *= scale;
    }
    for t in &mut p.text_elements {
        t.bounds.x0 = t.bounds.x0 * scale + dx;
        t.bounds.x1 = t.bounds.x1 * scale + dx;
        t.bounds.y0 = t.bounds.y0 * scale + dy;
        t.bounds.y1 = t.bounds.y1 * scale + dy;
        t.baseline_y = t.baseline_y.map(|b| b * scale + dy);
        t.font_size *= scale;
    }
    p.pages[0].width = 1000.;
    p.pages[0].height = 1000.;
    let font = &mut p.embedded_fonts[0];
    let records = ttf_parser::Face::parse(&font.bytes, 0)
        .unwrap()
        .raw_face()
        .table_records
        .into_iter()
        .collect::<Vec<_>>();
    let offset = |tag: &[u8; 4]| {
        records
            .iter()
            .find(|r| r.tag == ttf_parser::Tag::from_bytes(tag))
            .unwrap()
            .offset as usize
    };
    let (h, o) = (offset(b"hhea"), offset(b"OS/2"));
    for (at, value) in [
        (h + 8, 250u16),
        (o, 3),
        (o + 72, 250),
        (o + 74, 1000),
        (o + 76, 400),
    ] {
        font.bytes[at..at + 2].copy_from_slice(&value.to_be_bytes());
    }
    p
}

/// 製品と同じstructured builder/梱包を通し、編集可能なXMLとfont一覧を返す。
fn output(p: &ParsedDocument) -> (String, String) {
    let tables = infer_positioned_tables_from_pdf_graphics(p);
    assert_eq!(tables.len(), 1);
    let docx =
        build_structured_docx_from_parsed(p, &Some(tables[0].table.clone()), &tables).unwrap();
    let bytes = package::pack_docx_to_bytes(docx, &p.embedded_fonts).unwrap();
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut document = String::new();
    z.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut document)
        .unwrap();
    let mut fonts = String::new();
    z.by_name("word/fontTable.xml")
        .unwrap()
        .read_to_string(&mut fonts)
        .unwrap();
    (document, fonts)
}

/// 20ptの元基線offsetからfont ascent8ptと半罫線0.25ptだけを引く。
#[test]
fn single_grid_uses_the_source_baseline_and_natural_font_line() {
    let p = source(1., 20.75, 20.75);
    let before = p.clone();
    let (xml, fonts) = output(&p);
    assert_eq!(xml.matches("w:lineRule=\"atLeast\"").count(), 4);
    assert_eq!(xml.matches("w:before=\"235\"").count(), 4);
    assert_eq!(xml.matches("<w:trHeight w:val=\"800\"").count(), 2);
    assert_eq!(xml.matches("AAA").count(), 4);
    let generated = fonts.split_once(r#"<w:font w:name="JadeLM-"#).unwrap().1;
    let identifier = generated.split_once('"').unwrap().0;
    assert!(identifier.len() + "JadeLM-".len() <= 31);
    assert!(xml.contains(&format!("JadeLM-{identifier}")));
    assert!(xml.contains("<w:color w:val=\"123456\""));
    assert_eq!(p, before);
}

/// 一つでも原本baselineが未確認なら、font/縦位置の部分的な切替をしない。
#[test]
fn one_unknown_source_baseline_keeps_the_whole_existing_table_path() {
    let mut p = source(1., 20.75, 20.75);
    p.text_elements[0].baseline_y = None;
    let (xml, fonts) = output(&p);
    assert!(!xml.contains("w:lineRule=\"atLeast\""));
    assert!(!fonts.contains("JadeLM-"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 原点と縮尺を独立に変えても、元の基線から同じ余白を導き寸法を縮めない。
    #[test]
    fn baseline_plan_follows_source_translation_and_scale(scale in 1u16..5, dx in 20u16..60, dy in 20u16..60) {
        let s=f32::from(scale);let p=source(s,f32::from(dx)+0.75,f32::from(dy)+0.75);
        let (xml,fonts)=output(&p);let half=table_border_size_for_pdf_rule(0.5*s)as f32/16.;let before=((20.*s-8.*s-half)*20.).round()as u32;
        prop_assert_eq!(xml.matches("w:lineRule=\"atLeast\"").count(),4);
        prop_assert_eq!(xml.matches(&format!("w:before=\"{before}\"")).count(),4);
        prop_assert!(fonts.contains("JadeLM-"));
        prop_assert_eq!(xml.matches("AAA").count(),4);
        prop_assert_eq!(xml.matches(&format!("<w:trHeight w:val=\"{}\"",800*scale)).count(),2);
    }
}
