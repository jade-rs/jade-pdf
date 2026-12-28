//! 左右の段に分けて組んだ表の、見出しの無い後ろの半分の回帰（官報 0324 のキャッシュ・フロー
//! 計算書を模した自作の入力）。
use super::*;

/// 後ろの半分の欄の縦罫線の上端（pt）。
const TOP: f32 = 208.2;
/// 後ろの半分の欄の縦罫線の下端（pt）。
const BOTTOM: f32 = 46.0;
/// 後ろの半分の欄の縦罫線の x（pt）。項目の欄 272pt、金額の欄 71pt。
const BACK_HALF: [f32; 3] = [437.5, 709.5, 780.5];
/// 前の半分の欄の縦罫線の x（pt）。欄の幅は後ろの半分と同じ。
const FRONT_HALF: [f32; 3] = [69.5, 341.5, 412.5];

/// テスト用の原本の罫線を作る。
fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
    ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds { x0, y0, x1, y1 },
        stroke_width: 0.36,
        dashed: false,
    }
}

/// テスト用の原本の字を作る。
fn text(value: &str, x0: f32, x1: f32, y0: f32) -> ParsedTextElement {
    ParsedTextElement {
        horizontal_scale: None,
        underline: None,
        source_background: None,
        fill_stroke_width: None,
        font_weight: None,
        page: 0,
        text: value.into(),
        font_name: Some("Helvetica".into()),
        font_size: 8.,
        fill_color: Some("000000".into()),
        baseline_y: Some(y0 + 1.),
        bounds: ParsedBounds {
            x0,
            y0,
            x1,
            y1: y0 + 8.,
        },
    }
}

/// 項目と金額の行を、欄の縦罫線 `xs` の間に `top` から `pitch` おきに下へ並べる（空の字は置かない）。
fn rows(xs: [f32; 3], top: f32, pitch: f32, rows: &[(&str, &str)]) -> Vec<ParsedTextElement> {
    rows.iter()
        .enumerate()
        .flat_map(|(index, (label, amount))| {
            let y0 = top - pitch * index as f32;
            let right = xs[2] - 3.5;
            [
                text(
                    label,
                    xs[0] + 28.,
                    xs[0] + 28. + 4.4 * label.len() as f32,
                    y0,
                ),
                text(amount, right - 4.4 * amount.len() as f32, right, y0),
            ]
        })
        .filter(|text| !text.text.is_empty())
        .collect()
}

/// 1 ページの原本を作る。後ろの半分は欄の縦罫線 3 本だけで区切り、上下の辺も行の罫線も無い。
/// 最後の行は縦罫線の下端の 1pt 上にある。`front_half` なら、横罫線で見出しを区切った前の半分を
/// 左の段に置く。
fn source(front_half: bool) -> ParsedDocument {
    let mut graphics = BACK_HALF
        .into_iter()
        .map(|x| rule(x, BOTTOM, x, TOP))
        .collect::<Vec<_>>();
    let mut text_elements = rows(
        BACK_HALF,
        195.9,
        16.5,
        &[
            ("Donations", "20,372,964"),
            ("Grants", "1,268,563,286"),
            ("Royalties", "604,203,526"),
            ("Rents", "98,025,412"),
            ("Deposits", "2,716,417,338"),
            ("Refunds", "5,209,708,811"),
            ("Other income", "5,938,536,135"),
            ("Interest", "5,494,347"),
            ("Subtotal", "139,721,099,408"),
            ("Operating cash flow", "137,771,081,398"),
        ],
    );
    if front_half {
        graphics.extend(FRONT_HALF.map(|x| rule(x, 45.5, x, 173.9)));
        graphics.push(rule(69.5, 156.4, 412.5, 156.4));
        graphics.push(rule(69.5, 173.9, 412.5, 173.9));
        text_elements.extend(rows(FRONT_HALF, 161.2, 0., &[("Item", "Amount")]));
        text_elements.extend(rows(
            FRONT_HALF,
            144.8,
            24.,
            &[
                ("Operating activities", ""),
                ("Research", "43,324,704,549"),
                ("Personnel", "50,110,382,913"),
                ("Other", "5,129,013,867"),
                ("Fees", "135,274,176"),
            ],
        ));
    }
    ParsedDocument {
        source_diagonals: Vec::new(),
        quality: Default::default(),
        path: "bare-column-frame.pdf".into(),
        byte_len: 1,
        header: "%PDF-1.7".into(),
        version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
        page_count: 1,
        pages: vec![ParsedPage {
            page_number: 0,
            width: 842.,
            height: 595.,
            rotation: 0,
        }],
        graphics,
        fills: Vec::new(),
        text_elements,
        image_elements: Vec::new(),
        embedded_fonts: Vec::new(),
        text_preview: String::new(),
    }
}

/// 原本の字の範囲。
fn text_bounds(parsed: &ParsedDocument) -> Vec<ParsedBounds> {
    parsed
        .text_elements
        .iter()
        .map(|text| text.bounds)
        .collect()
}

/// 見出しのある前の半分と欄の幅が同じ、欄の縦罫線だけの後ろの半分は、原本の縦罫線を左右の罫線に
/// 持つ表になり、原本に無い上下の辺と行の罫線は引かず、最後の行の字にも下線を付けない。
#[test]
fn back_half_with_only_column_rules_becomes_a_table_with_open_top_and_bottom() {
    let tables = infer_positioned_tables_from_pdf_graphics(&source(true));
    let back = tables
        .iter()
        .find(|table| normalized_bounds(table.bounds).x1 > 700.)
        .unwrap_or_else(|| panic!("no table in the back half among {} tables", tables.len()));
    let bounds = normalized_bounds(back.bounds);
    assert_eq!(
        (bounds.x0.round(), bounds.x1.round()),
        (438., 781.),
        "the table spans the column rules"
    );
    assert_eq!(back.table.col_count(), Some(2));
    assert_eq!(back.table.rows[0], vec!["Donations", "20,372,964"]);
    let model = back.docx_table.as_ref().expect("cell borders");
    assert!(model.rows.len() > 1);
    for (index, row) in model.rows.iter().enumerate() {
        let borders = row
            .iter()
            .map(|cell| cell.borders.expect("borders"))
            .collect::<Vec<_>>();
        assert!(borders.iter().all(|b| b.left && b.right), "row {index}");
        assert!(borders.iter().all(|b| !b.top), "row {index} top");
        assert!(borders.iter().all(|b| !b.bottom), "row {index} bottom");
        assert!(
            row.iter().all(|cell| cell.underline.is_none()),
            "row {index}"
        );
    }
    assert!(
        back.cell_underlines.iter().flatten().all(Option::is_none),
        "{:?}",
        back.cell_underlines
    );
}

/// 欄の幅が同じ前の半分が無い縦罫線だけの面（紙面の段の区切りなど）は閉じない。
#[test]
fn column_rules_without_a_headed_front_half_are_left_open() {
    let parsed = source(false);
    assert!(closing_edges(&parsed.graphics, &text_bounds(&parsed), 595.).is_empty());
}

/// 両端の字の無い欄（隣の段との間の罫線）は表に入れない。
#[test]
fn empty_outer_column_is_not_part_of_the_back_half() {
    let mut parsed = source(true);
    parsed.graphics.push(rule(425., BOTTOM, 425., TOP));
    let edges = closing_edges(&parsed.graphics, &text_bounds(&parsed), 595.)
        .into_iter()
        .map(|edge| (edge.bounds.x0, edge.bounds.y0, edge.bounds.x1))
        .collect::<Vec<_>>();
    assert_eq!(edges, vec![(437.5, BOTTOM, 780.5), (437.5, TOP, 780.5)]);
}
