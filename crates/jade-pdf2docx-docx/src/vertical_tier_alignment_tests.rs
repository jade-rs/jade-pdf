//! 縦書きの複数段のページで、段の途中の行の寄せをページ全体から推定しない回帰。
use super::*;

/// 回した座標の `x0`〜`x1`・上端 `top` に 8pt の行を置いた文字片を作る。
fn text_line(
    sample: &ParsedTextElement,
    x0: f32,
    x1: f32,
    top: f32,
    text: &str,
) -> ParsedTextElement {
    let mut line = sample.clone();
    line.text = text.into();
    line.font_size = 8.;
    line.baseline_y = Some(top - 8.);
    line.bounds = ParsedBounds {
        x0,
        x1,
        y0: top - 8.,
        y1: top,
    };
    line
}

/// 解析結果を本番の構築・ZIP 経路で DOCX にし、本文の XML を読む。
fn packaged(mut parsed: ParsedDocument) -> String {
    let docx =
        build_structured_docx_from_owned_images(&mut parsed, &None, &[], &Default::default())
            .unwrap();
    let bytes = pack_docx_to_bytes(docx, &[]).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    xml
}

/// 官報 0879 の中の段の公告の署名（ＫＳＪ２－４株式会社）は、段の下寄りに置いた短い行で、
/// 回したページの中央に近い。ページ全体の中央寄せとして組むと、段の上端より前へ負の字下げが
/// 付き、行の頭の字が上の段の下端に出る。段の中の行は段の原点からの字下げで組む。
#[test]
fn short_line_in_a_middle_tier_is_not_centred_on_the_page() {
    let mut parsed = source(2, &[]);
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.pages[0].rotation = vertical_pages::MARK + 3 * 360;
    parsed.pages[0].width = 842.;
    parsed.pages[0].height = 1200.;
    let sample = parsed.text_elements[0].clone();
    parsed.text_elements.clear();
    for (x0, x1, top, text) in [
        (
            60.,
            780.,
            1180.,
            "FIRST TIER PROSE LINE THAT RUNS THE WHOLE TIER",
        ),
        (
            60.,
            780.,
            780.,
            "SECOND TIER PROSE LINE THAT RUNS THE WHOLE TIER",
        ),
        (340., 412., 768., "SIGNATURE"),
        (
            60.,
            780.,
            380.,
            "THIRD TIER PROSE LINE THAT RUNS THE WHOLE TIER",
        ),
    ] {
        parsed
            .text_elements
            .push(text_line(&sample, x0, x1, top, text));
    }
    let xml = packaged(parsed);
    let end = xml.find("SIGNATURE").unwrap();
    let paragraph = &xml[xml[..end].rfind("<w:p ").unwrap()..end];
    assert!(!paragraph.contains("<w:jc w:val=\"center\""), "{paragraph}");
    assert!(!paragraph.contains("w:left=\"-"), "{paragraph}");
}

/// 官報 0650 のあらましの下段の行は、回したページの右の端に近い。ページ全体の右寄せとして組むと、
/// 行の終わりの余裕の分だけ行の頭が原本より下がる。段の中の行は段の原点からの字下げで組む。
#[test]
fn a_line_at_the_end_of_the_last_tier_is_not_right_aligned_on_the_page() {
    let mut parsed = source(2, &[]);
    parsed.pages.truncate(1);
    parsed.page_count = 1;
    parsed.pages[0].rotation = vertical_pages::MARK + 2 * 360;
    parsed.pages[0].width = 842.;
    parsed.pages[0].height = 1200.;
    let sample = parsed.text_elements[0].clone();
    parsed.text_elements.clear();
    for (x0, x1, top, text) in [
        (
            60.,
            780.,
            1180.,
            "FIRST TIER PROSE LINE THAT RUNS THE WHOLE TIER",
        ),
        (
            60.,
            780.,
            580.,
            "SECOND TIER PROSE LINE THAT RUNS THE WHOLE TIER",
        ),
        (560., 780., 568., "THE END OF THE LAST TIER"),
    ] {
        parsed
            .text_elements
            .push(text_line(&sample, x0, x1, top, text));
    }
    let xml = packaged(parsed);
    let end = xml.find("THE END").unwrap();
    let paragraph = &xml[xml[..end].rfind("<w:p ").unwrap()..end];
    assert!(!paragraph.contains("<w:jc w:val=\"right\""), "{paragraph}");
}
