//! 決算公告の囲みを並べたページを、原本の位置の図形にするかの判定（`plan`）の回帰。
use super::*;
use jade_pdf2docx_parser::{ParsedImageElement, ParsedTextElement};

/// 用紙の幅（pt、官報の A4）。
const WIDTH: f32 = 595.;
/// 用紙の高さ（pt）。
const HEIGHT: f32 = 842.;

/// 枠や表の辺にする罫線。
fn rule(x0: f32, y0: f32, x1: f32, y1: f32, stroke_width: f32) -> ParsedGraphicElement {
    ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds { x0, y0, x1, y1 },
        stroke_width,
        dashed: false,
    }
}

/// 4 本の罫線で閉じた長方形。
fn rectangle(b: ParsedBounds, stroke_width: f32) -> Vec<ParsedGraphicElement> {
    vec![
        rule(b.x0, b.y0, b.x0, b.y1, stroke_width),
        rule(b.x1, b.y0, b.x1, b.y1, stroke_width),
        rule(b.x0, b.y0, b.x1, b.y0, stroke_width),
        rule(b.x0, b.y1, b.x1, b.y1, stroke_width),
    ]
}

/// 横書きの字片（表のセルの字）。
fn text(x: f32, y: f32, label: String) -> ParsedTextElement {
    ParsedTextElement {
        horizontal_scale: None,
        underline: None,
        source_background: None,
        baseline_y: Some(y),
        page: 0,
        bounds: ParsedBounds {
            x0: x,
            y0: y,
            x1: x + 24.,
            y1: y + 8.,
        },
        font_size: 8.,
        font_weight: None,
        fill_stroke_width: None,
        font_name: Some("Helvetica".into()),
        fill_color: None,
        text: label,
    }
}

/// 公告の囲み（外側の太い線と、2pt 内側の細い線の二重の枠）。
fn double_frame(parsed: &mut ParsedDocument, frame: ParsedBounds) {
    parsed.graphics.extend(rectangle(frame, 1.08));
    parsed.graphics.extend(rectangle(
        ParsedBounds {
            x0: frame.x0 + 2.1,
            y0: frame.y0 + 2.1,
            x1: frame.x1 - 2.1,
            y1: frame.y1 - 2.1,
        },
        0.36,
    ));
}

/// 公告の囲みと、その中の 2 列 3 行の表。
fn framed_table(parsed: &mut ParsedDocument, frame: ParsedBounds, label: &str) {
    double_frame(parsed, frame);
    let (left, middle, right) = (frame.x0 + 10., frame.x0 + 70., frame.x0 + 150.);
    let top = frame.y1 - 20.;
    let rows = [top, top - 15., top - 30., top - 45.];
    parsed.graphics.extend(rectangle(
        ParsedBounds {
            x0: left,
            y0: rows[3],
            x1: right,
            y1: top,
        },
        0.36,
    ));
    parsed
        .graphics
        .push(rule(middle, rows[3], middle, top, 0.36));
    for &y in &rows[1..3] {
        parsed.graphics.push(rule(left, y, right, y, 0.36));
    }
    for row in 0..3 {
        let y = rows[row + 1] + 4.;
        parsed
            .text_elements
            .push(text(left + 4., y, format!("{label}A{row}")));
        parsed
            .text_elements
            .push(text(middle + 4., y, format!("{label}B{row}")));
    }
}

/// 囲みの範囲。
fn frame(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedBounds {
    ParsedBounds { x0, y0, x1, y1 }
}

/// 囲みだけを並べた 1 ページの解析結果。
fn page(frames: &[ParsedBounds]) -> ParsedDocument {
    let mut parsed = ParsedDocument {
        source_diagonals: Vec::new(),
        quality: Default::default(),
        path: "framed-notices.pdf".into(),
        byte_len: 1,
        header: "%PDF-1.7".into(),
        version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
        page_count: 1,
        pages: vec![ParsedPage {
            page_number: 0,
            width: WIDTH,
            height: HEIGHT,
            rotation: 0,
        }],
        graphics: Vec::new(),
        fills: Vec::new(),
        text_elements: Vec::new(),
        image_elements: Vec::new(),
        embedded_fonts: Vec::new(),
        text_preview: String::new(),
    };
    for (index, &bounds) in frames.iter().enumerate() {
        framed_table(&mut parsed, bounds, &format!("F{index}"));
    }
    parsed
}

/// 官報令和8年8月7日号外第178号124頁の形。左の列に同じ高さの囲みが四つ、右の列に縦に長い囲みが
/// 二つ並び、縦書きの公告の無い囲みも同じ高さの隣を持たない。囲みと表と字の持ち主が一意に決まれば、
/// 同じ形の繰り返しが無くても原本の位置に組む（囲みの罫線を描く）。
#[test]
fn unrepeated_frames_with_one_owner_each_are_planned() {
    let mut frames = (0..4)
        .map(|row| {
            let y1 = 780. - row as f32 * 184.;
            frame(47., y1 - 174., 377., y1)
        })
        .collect::<Vec<_>>();
    frames.extend([frame(386., 422., 548., 780.), frame(386., 54., 548., 412.)]);
    let parsed = page(&frames);
    let plan = plan(&parsed, &SourceCharacterSpacing::default(), 0, WIDTH, &[])
        .expect("囲みごとに表が一つずつある");
    assert_eq!(plan.panels.len(), 6);
    assert!(plan.panels.iter().all(|panel| panel.slots.len() == 1));
}

/// 官報令和8年10月20日号外第230号78頁の形。右端の囲みは官報の案内で、字は背景の画像の中にあり、
/// 二次元コードの画像だけが置かれる。表の囲みの右側には縦書きの公告が並ぶ。右端の画像だけの囲みも
/// 左端と同じく背景の囲みとして組み、囲みの中の画像はページを図形にする妨げにしない。
#[test]
fn a_raster_rail_on_the_right_edge_with_its_own_image_is_planned() {
    let frames = [
        frame(47., 606., 377., 780.),
        frame(47., 422., 461., 596.),
        frame(47., 238., 461., 412.),
        frame(47., 54., 461., 228.),
        frame(386., 606., 548., 780.),
    ];
    let mut parsed = page(&frames);
    let rail = frame(470., 54., 548., 596.);
    double_frame(&mut parsed, rail);
    parsed.image_elements.push(ParsedImageElement {
        page: 0,
        first_page_paint: false,
        bounds: frame(477., 448., 497., 468.),
        png_bytes: Vec::new(),
        width_px: 167,
        height_px: 167,
        floating: false,
        rotation_degrees: 0,
    });
    let mut notices = Vec::new();
    for &notice_frame in &frames[..4] {
        let bounds = frame(
            notice_frame.x1 - 40.,
            notice_frame.y0 + 10.,
            notice_frame.x1 - 30.,
            notice_frame.y1 - 10.,
        );
        notices.push((bounds, vec![parsed.text_elements.len()]));
        parsed.text_elements.push(ParsedTextElement {
            baseline_y: None,
            bounds,
            ..text(0., 0., "公告の列".into())
        });
    }
    let plan = plan(
        &parsed,
        &SourceCharacterSpacing::default(),
        0,
        WIDTH,
        &notices,
    )
    .expect("右端の囲みは背景の囲み");
    assert!(plan.raster_rail);
    assert_eq!(plan.panels.len(), 6);
    let rail_panel = plan
        .panels
        .iter()
        .find(|panel| panel.frame == rail)
        .expect("右端の囲みも描く");
    assert!(rail_panel.slots.is_empty() && rail_panel.notices.is_empty());
}
