//! 本文を画像で描き、段の見出しだけを字で置いた横長のページ（官報 0817 の裁判所の公告）の回帰。
use super::*;
use std::io::{Cursor, Read};

/// 表示座標の `x0`〜`x1`・下端 `y0` に置いた、大きさ `size` の文字片。
fn text(x0: f32, x1: f32, y0: f32, size: f32, text: &str) -> ParsedTextElement {
    ParsedTextElement {
        underline: None,
        page: 0,
        baseline_y: Some(y0),
        bounds: ParsedBounds {
            x0,
            x1,
            y0,
            y1: y0 + size,
        },
        text: text.into(),
        font_size: size,
        font_name: None,
        font_weight: None,
        fill_color: None,
        fill_stroke_width: None,
        source_background: None,
        horizontal_scale: None,
    }
}

/// 4 段の横長のページ。1・2 段目は下の方の見出しだけ、3 段目は上の見出しだけ、4 段目は本文の
/// すべてが字。`background` があれば、その画素の 1px の PNG をページ全体に敷く（黒なら段の本文を
/// 描いた画像、白なら何も描いていない画像）。
fn source(background: Option<[u8; 3]>) -> ParsedDocument {
    let graphics = [241., 425., 609.]
        .into_iter()
        .map(|x| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0: 46.,
                x1: x,
                y1: 549.,
            },
            stroke_width: 0.36,
            dashed: false,
        })
        .collect();
    let mut text_elements = vec![
        text(90., 207., 158., 9., "破産債権の届出期間及び一般"),
        text(90., 126., 149., 9., "調査期日"),
        text(274., 391., 162.9, 9., "破産債権の届出期間及び一般"),
        text(274., 310., 153.9, 9., "調査期間"),
        text(476.5, 548.5, 536.3, 9., "書面による計算報告"),
        text(674., 728., 536.3, 9., "特別清算開始"),
    ];
    for row in 0..30 {
        let y = 519.6 - row as f32 * 11.5;
        text_elements.push(text(613., 757., y, 8., "東京都千代田区丸の内二丁目"));
    }
    let image_elements = background
        .map(|pixel| ParsedImageElement {
            page: 0,
            first_page_paint: true,
            bounds: ParsedBounds {
                x0: 0.,
                y0: 0.,
                x1: 842.,
                y1: 595.,
            },
            png_bytes: png(pixel),
            width_px: 1,
            height_px: 1,
            floating: false,
            rotation_degrees: 0,
        })
        .into_iter()
        .collect();
    ParsedDocument {
        path: "raster-court.pdf".into(),
        version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
        header: "%PDF-1.7".into(),
        byte_len: 0,
        page_count: 1,
        pages: vec![ParsedPage {
            page_number: 0,
            width: 595.,
            height: 842.,
            rotation: 270,
        }],
        graphics,
        text_elements,
        quality: Default::default(),
        text_preview: String::new(),
        image_elements,
        embedded_fonts: Vec::new(),
        fills: Vec::new(),
        source_diagonals: Vec::new(),
    }
}

/// 1 画素が `pixel` の RGB の PNG。
fn png(pixel: [u8; 3]) -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc = flate2::Crc::new();
        crc.update(&out[start..]);
        out.extend_from_slice(&crc.sum().to_be_bytes());
    }
    let mut raw = vec![0u8];
    raw.extend_from_slice(&pixel);
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, &raw).unwrap();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    chunk(&mut out, b"IDAT", &encoder.finish().unwrap());
    chunk(&mut out, b"IEND", &[]);
    out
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

/// 段の本文が画像のページでは、見出しの 2 行しか字の無い段の脇の罫線も段の区切りにする。
#[test]
fn rules_beside_heading_only_columns_divide_a_raster_page() {
    assert_eq!(
        column_bands::column_band_edges(&source(Some([0; 3])), 0, &[]),
        [241., 425., 609.]
    );
    // 本文が字のページ（白いだけの画像を敷いたページも）では、字の少ない側の罫線（枠の辺など）を
    // 区切りにしない。
    for background in [None, Some([255; 3])] {
        assert_eq!(
            column_bands::column_band_edges(&source(background), 0, &[]),
            [609.]
        );
    }
    // DOCX を組む間（画像のバイト列を DOCX へ移した後）も同じに見分ける。段の表の列の数で確かめる。
    let columns = |background| {
        let xml = packaged(source(background));
        let grid = &xml[xml.find("<w:tblGrid>").unwrap()..];
        grid[..grid.find("</w:tblGrid>").unwrap()]
            .matches("<w:gridCol ")
            .count()
    };
    assert!(columns(Some([0; 3])) >= 4);
    assert!(columns(Some([255; 3])) < 4);
}

/// 段のセルの最初の行は、段の表の上端から原本の空きを置く。下の方の見出しを段の上端に詰めない。
#[test]
fn a_heading_low_in_its_column_keeps_its_source_height() {
    let xml = packaged(source(Some([0; 3])));
    let paragraph = |needle: &str| {
        let at = xml.find(needle).unwrap();
        let start = xml[..at].rfind("<w:p ").unwrap();
        xml[start..at].to_string()
    };
    let before = |needle: &str| {
        let paragraph = paragraph(needle);
        let value = paragraph.split("w:before=\"").nth(1).unwrap();
        value[..value.find('"').unwrap()].parse::<u32>().unwrap()
    };
    // 原本の段の頭（545.3）から見出しの上端（167）まで約 378pt。
    let low = before("破産債権の届出期間及び一般");
    assert!((7400..7700).contains(&low), "{low}");
    // どの段よりも上で始まる段は、表の上端から詰めて組む。
    let top = paragraph("特別清算開始");
    assert!(
        !top.contains("w:before=") || top.contains("w:before=\"0\""),
        "{top}"
    );
}

/// 段の上に全幅の柱を `top`（表示座標の上端）に置いたページ。
fn with_head(top: f32) -> ParsedDocument {
    let mut parsed = source(Some([0; 3]));
    parsed.text_elements.push(text(
        60.,
        780.,
        top - 12.,
        12.,
        "令和８年８月２６日　水曜日　官報　第１７７６号",
    ));
    parsed
}

/// 段のセルの最初の行の空きは、段の上の柱の下端から測る。柱がページの上端の少し上にあれば
/// その位置から（段の無いページの行の空きと同じ）、1 行分上にあればページの上端から組まれる
/// 位置から測る。
#[test]
fn a_band_below_a_running_head_starts_below_the_head() {
    let before = |top: f32| {
        let xml = packaged(with_head(top));
        let at = xml.find("特別清算開始").unwrap();
        let paragraph = &xml[xml[..at].rfind("<w:p ").unwrap()..at];
        let value = paragraph.split("w:before=\"").nth(1).unwrap_or("0\"");
        value[..value.find('"').unwrap()].parse::<u32>().unwrap()
    };
    // 柱の下端 585.5 から見出しの上端 545.3 まで 40.2pt。
    let near = before(597.5);
    assert!((790..=810).contains(&near), "{near}");
    // 柱の下端はページの上端 595 から 12pt の 583 で、見出しまで 37.7pt。
    let above = before(607.);
    assert!((745..=760).contains(&above), "{above}");
}
