//! 縦書き用の定義済みCMapを使うFontの、文字列の範囲と送り。
use jade_pdf2docx_parser::parse_pdf_bytes;

#[allow(dead_code)]
#[path = "support/page_attribute_pdf.rs"]
mod fixture;

/// 縦書きの文字列は原点から下へ並び、TJの数値と負の字間は字を下へ離す。
#[test]
fn vertical_strings_run_down_from_their_origin() {
    let content = "BT /V 10 Tf 1 0 0 1 200 700 Tm <004100420043> Tj <0041> Tj ET \
                   BT /V 10 Tf -1 Tc 1 0 0 1 100 700 Tm [<0042> 1000 <0043>] TJ ET";
    let pdf = fixture::pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] /MediaBox [0 0 300 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Resources << /Font << /V 5 0 R >> >> /Contents 4 0 R >>"
            .into(),
        fixture::stream(content),
        "<< /Type /Font /Subtype /Type0 /BaseFont /Mincho /Encoding /Identity-V \
         /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>"
            .into(),
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /Mincho /DW 1000 \
         /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> >>"
            .into(),
        fixture::stream(concat!(
            "1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n3 beginbfchar\n",
            "<0041> <7E26>\n<0042> <66F8>\n<0043> <6587>\nendbfchar"
        )),
    ]);
    let parsed = parse_pdf_bytes("vertical.pdf", &pdf).unwrap();
    let found = parsed
        .text_elements
        .iter()
        .map(|text| {
            let bounds = text.bounds;
            let rounded = [bounds.x0, bounds.y0, bounds.x1, bounds.y1].map(f32::round);
            (text.text.as_str(), rounded)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        found,
        [
            ("縦書文縦", [195., 660., 205., 700.]),
            // 字の高さ10pt、字間1pt、TJの10ptの順に下がる。
            ("書文", [95., 669., 105., 700.]),
        ]
    );
}
