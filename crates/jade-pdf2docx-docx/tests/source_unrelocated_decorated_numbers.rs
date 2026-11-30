//! footerへの移動を確認できない装飾付き数字を、本文の見た目だけで削除しない。
use jade_pdf2docx_docx::convert_minimum_pdf_bytes_to_docx_bytes;
use proptest::prelude::*;
use quick_xml::{Reader, events::Event};
use std::io::{Cursor, Read};

/// 公開原本と同じUTF-16BE・局所Form clipを持つ所有PDFをメモリ内だけに作る。
fn source(labels: &[Option<String>], forms: bool) -> Vec<u8> {
    let font = 3 + labels.len() * 2;
    let japanese = font + 1;
    let descendant = font + 2;
    let first_form = font + 3;
    let kids = (0..labels.len())
        .map(|i| format!("{} 0 R", 3 + i * 2))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", labels.len()),
    ];
    let mut form_objects = Vec::new();
    for (page, label) in labels.iter().enumerate() {
        let mut content = format!(
            "BT /F 12 Tf 72 700 Td (Body{}) Tj ET",
            char::from(b'A' + u8::try_from(page).unwrap())
        );
        let mut xobjects = String::new();
        if let Some(label) = label {
            let codes = label
                .encode_utf16()
                .map(|c| format!("{c:04X}"))
                .collect::<String>();
            if forms {
                let number = first_form + form_objects.len();
                let data = format!("BT /J 8 Tf 0 -6.938 Td <{codes}> Tj ET");
                form_objects.push(format!("<< /Type /XObject /Subtype /Form /BBox [0 -8.00101 100 0.800156] /Resources << /Font << /J {japanese} 0 R >> >> /Length {} >>\nstream\n{data}\nendstream",data.len()));
                xobjects = format!(" /XObject << /Fm {number} 0 R >>");
                content.push_str(" q 1 0 0 1 294 17.6251 cm /Fm Do Q");
            } else {
                content.push_str(&format!(" BT /J 8 Tf 294 10.6871 Td <{codes}> Tj ET"));
            }
        }
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F {font} 0 R /J {japanese} 0 R >>{xobjects} >> /Contents {} 0 R >>",4+page*2));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    objects.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    );
    objects.push(format!("<< /Type /Font /Subtype /Type0 /BaseFont /MSPGothic /Encoding /UniJIS-UTF16-H /DescendantFonts [{descendant} 0 R] >>"));
    objects.push("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /MSPGothic /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 5 >> /DW 1000 >>".into());
    objects.extend(form_objects);
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer << /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    bytes
}

/// 全Word本文partの可視文字だけを読み、attributeやrelationship番号を文字と数えない。
fn visible_text(bytes: &[u8]) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let names = zip
        .file_names()
        .filter(|n| n.starts_with("word/") && n.ends_with(".xml"))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut text = String::new();
    for name in names {
        let mut xml = String::new();
        zip.by_name(&name)
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        let mut reader = Reader::from_str(&xml);
        let mut in_text = false;
        loop {
            match reader.read_event().unwrap() {
                Event::Start(t) if t.name().as_ref() == b"w:t" => in_text = true,
                Event::End(t) if t.name().as_ref() == b"w:t" => in_text = false,
                Event::Text(t) if in_text => text.push_str(&t.decode().unwrap()),
                Event::Eof => break,
                _ => {}
            }
        }
    }
    text
}

/// 既知の原本文字がDOCXのどこかへ一度ずつ移り、移動先のない文字を捨てないことを確認する。
fn assert_preserved(labels: &[Option<String>], forms: bool) {
    let input = source(labels, forms);
    let parsed =
        jade_pdf2docx_parser::parse_pdf_bytes("owned-unrelocated-footer.pdf", &input).unwrap();
    let original = parsed
        .text_elements
        .iter()
        .map(|t| t.text.as_str())
        .collect::<String>();
    for label in labels.iter().flatten() {
        assert_eq!(
            original.matches(label).count(),
            1,
            "source must decode before DOCX assertion"
        );
    }
    let package =
        convert_minimum_pdf_bytes_to_docx_bytes("owned-unrelocated-footer.pdf", &input).unwrap();
    let actual = visible_text(&package);
    for label in labels.iter().flatten() {
        assert_eq!(
            actual.matches(label).count(),
            1,
            "label {label:?} lost or duplicated: {actual:?}"
        );
    }
    for page in 0..labels.len() {
        assert_eq!(
            actual
                .matches(&format!(
                    "Body{}",
                    char::from(b'A' + u8::try_from(page).unwrap())
                ))
                .count(),
            1
        );
    }
}

/// 連番が確認できない一ページでも、hyphenの両側を除いて数字を削除しない。
#[test]
fn single_unrelocated_decorated_number_is_not_dropped() {
    for forms in [false, true] {
        assert_preserved(&[Some("-1-".into())], forms);
    }
}

/// 最終連絡先ページに番号がない文書でも、先行ページの全ラベルを保持する。
#[test]
fn partial_decorated_sequence_preserves_all_five_folio_labels() {
    let labels = (1..=5)
        .map(|n| Some(format!("-{n}-")))
        .chain([None])
        .collect::<Vec<_>>();
    for forms in [false, true] {
        assert_preserved(&labels, forms);
    }
}

/// 非連番をfooterへ昇格できなくても、元の装飾・全角数字を変更せず残す。
#[test]
fn unverified_fullwidth_decorated_numbers_are_not_discarded() {
    assert_preserved(&[Some("－１－".into()), Some("－３－".into()), None], false);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 桁数・ページ数・Formの有無が変わっても、末尾無番号ページの前の全ラベルを一度ずつ保持する。
    #[test]
    fn unrelocated_partial_sequences_preserve_source_text(first in 1u32..9000,count in 1usize..6,forms in any::<bool>()) {
        let labels=(0..count).map(|i|Some(format!("-{}-",first+i as u32))).chain([None]).collect::<Vec<_>>();
        assert_preserved(&labels,forms);
    }
}
