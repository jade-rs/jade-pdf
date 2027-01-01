//! 索引での検索が、Pdfiumの全文字走査と同じ結果になることを確認する。
use super::*;
use crate::pdfium_text::budget_tests::with_page;

/// 重なり・空白・改行・回転・飛び地のある本文で、矩形・本文・近傍の文字がPdfiumと一致する。
#[test]
fn searches_match_pdfium() {
    let crowded = (0..900)
        .map(|index| {
            let (x, y) = (index % 30 * 3, index / 30 * 3);
            format!("BT /F 4 Tf {x} {y} Td (a{index} b) Tj ET ")
        })
        .collect::<String>();
    for content in [
        "BT /F 12 Tf 10 80 Td (one two  three) Tj 0 -14 Td (four) Tj 30 0 Td ( five) Tj ET",
        "BT /F 12 Tf 10 80 Td (ab) Tj 2 1 Td (cd) Tj ET BT /F 30 Tf 5 70 Td (X Y) Tj ET",
        "BT /F 12 Tf 0 1 -1 0 40 20 Tm (turned text) Tj ET BT /F 9 Tf 20 30 Td (flat) Tj ET",
        &crowded,
    ] {
        with_page(content, |text| {
            let characters = text.chars();
            let index = TextIndex::new(&DecodeBudget::default(), &characters).unwrap();
            let expected: Vec<_> = text.segments().iter().map(|part| part.bounds()).collect();
            let found = rects(text, &characters, Some(&index));
            assert!(!expected.is_empty());
            assert!(expected == found);
            for rect in expected {
                assert_eq!(index.text(&rect).unwrap(), text.inside_rect(rect));
                let (wide, high) = (rect.width() / 2.0, rect.height() / 2.0);
                let middle = rect.bottom() + high;
                for x in [rect.left(), rect.right(), rect.left() + wide] {
                    let native = characters
                        .get_char_near_point(x, wide, middle, high)
                        .map(|character| character.index());
                    assert_eq!(index.nearest((x, wide), (middle, high)), native);
                }
            }
        });
    }
}
