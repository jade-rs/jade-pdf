use super::*;
use crate::{
    DocxCellBorders, DocxTableCellModel, DocxTableModel, ParagraphAlignment, ParsedBounds,
    ParsedGraphicElement,
};

/// 縦（`vertical`）か横の細い線。
fn line(vertical: bool, at: f32, from: f32, to: f32) -> ParsedGraphicElement {
    let (x0, y0, x1, y1) = if vertical {
        (at, from, at, to)
    } else {
        (from, at, to, at)
    };
    ParsedGraphicElement {
        page: 0,
        bounds: ParsedBounds { x0, y0, x1, y1 },
        stroke_width: 0.36,
        dashed: false,
    }
}

/// 位置と範囲。
fn spans(rules: &[AxisRule]) -> Vec<(f32, f32, f32)> {
    rules
        .iter()
        .map(|rule| (rule.at, rule.from, rule.to))
        .collect()
}

/// `graphics` から選んだ囲みの罫線（横長のページ、左右の端の罫線と段の境の線つき）。
fn selected(graphics: Vec<ParsedGraphicElement>) -> OpenFrameRules {
    let edges = [
        line(true, 57., 37.5, 557.5),
        line(true, 425., 46., 549.),
        line(true, 793., 37.5, 557.5),
    ];
    let page = ParsedPage {
        page_number: 0,
        width: 595.,
        height: 842.,
        rotation: 270,
    };
    let parsed = ParsedDocument {
        quality: Default::default(),
        path: Default::default(),
        byte_len: 0,
        header: "%PDF-1.4".into(),
        version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 4 },
        page_count: 1,
        pages: vec![page.clone()],
        graphics: edges.into_iter().chain(graphics).collect(),
        fills: Vec::new(),
        image_elements: Vec::new(),
        embedded_fonts: Vec::new(),
        text_preview: String::new(),
        text_elements: Vec::new(),
        source_diagonals: Vec::new(),
    };
    select(&parsed, &page, |rule| [57., 425., 793.].contains(&rule.at))
}

/// ページの下端で切れて次のページへ続く囲み（官報 1050 の右下）は、左右の辺を紙面の枠の端まで、上の辺を
/// 原本の長さで残す。字の下線は囲みではない。
#[test]
fn a_frame_running_off_the_page_keeps_its_three_sides() {
    let rules = selected(vec![
        line(true, 437.5, 0., 115.2),
        line(true, 780.5, 0., 115.2),
        line(false, 115.2, 437.5, 780.5),
        line(false, 300., 100., 250.),
    ]);
    assert_eq!(
        spans(&rules.upright),
        [(437.5, 46., 115.2), (780.5, 46., 115.2)]
    );
    assert_eq!(spans(&rules.level), [(115.2, 437.5, 780.5)]);
}

/// 行ごとのセルの辺 `borders` を持つ、x 180〜412、y 100〜300 の 2 行 1 列の表。
fn table(borders: [DocxCellBorders; 2]) -> PositionedTable {
    let mut table = crate::page_frame_rules::tests::table(180., 412., 100., 300.);
    table.row_heights_twips = vec![800., 3200.];
    table.docx_table = Some(DocxTableModel {
        rows: borders
            .map(|borders| {
                vec![DocxTableCellModel {
                    text: String::new(),
                    underline: None,
                    alignment: ParagraphAlignment::Left,
                    grid_span: 1,
                    vertical_merge: None,
                    width_twips: None,
                    borders: Some(borders),
                }]
            })
            .into(),
    });
    table
}

/// 表の辺が引く線は表に任せ、表の外へ続く線（官報 0392 の左の開いた列）と、表の範囲の中でも辺を引かない
/// 行の側線（官報 1196）だけを残す。
#[test]
fn rules_drawn_by_a_table_are_left_to_the_table() {
    let rule = |at, from, to| AxisRule::solid(at, from, to, 0.36);
    let mut rules = OpenFrameRules {
        upright: vec![rule(70., 100., 300.), rule(180., 100., 300.)],
        level: vec![rule(260., 70., 412.), rule(320., 70., 412.)],
    };
    let none = DocxCellBorders {
        top: false,
        left: false,
        bottom: false,
        right: false,
        ..DocxCellBorders::all()
    };
    rules.subtract_tables([table([DocxCellBorders::all(), none])].iter());
    assert_eq!(
        spans(&rules.upright),
        [(70., 100., 300.), (180., 100., 258.5)]
    );
    assert_eq!(spans(&rules.level), [(260., 70., 178.5), (320., 70., 412.)]);
}

/// 切り抜きで隠れた先まで長さを残した縦の線（官報 1242 の左上の表）は、下端の行の罫線で止める。
#[test]
fn hidden_ends_of_column_rules_are_not_drawn() {
    let rules = selected(vec![
        line(true, 69.5, 380.6, 498.5),
        line(true, 412.5, 380.6, 498.5),
        line(false, 453.2, 69.5, 412.5),
        line(false, 498.5, 69.5, 412.5),
    ]);
    assert_eq!(
        spans(&rules.upright),
        [(69.5, 453.2, 498.5), (412.5, 453.2, 498.5)]
    );
}

/// 行の罫線の無い表の続き（官報 0326 の右下）の列の線は、横の線に接しなくても残す。
#[test]
fn columns_without_rows_running_off_the_page_are_kept() {
    let columns = [437.5, 528.5, 591.5, 654.5, 717.5];
    let rules = selected(
        columns
            .iter()
            .map(|&x| line(true, x, 46., 329.2))
            .chain([line(true, 300., 100., 250.)])
            .collect(),
    );
    assert_eq!(spans(&rules.upright), columns.map(|x| (x, 46., 329.2)));
}

/// 行の罫線の無い表の続きは、列の間の短い小計の線も残す。左端の線が下の別の表の辺と一本にまとまって
/// いても、二つの間は引かない（官報 0694 の左の損益計算書の続き）。
#[test]
fn columns_without_rows_keep_their_subtotal_rules_and_end_together() {
    let rules = selected(vec![
        line(true, 69.5, 46., 549.),
        line(true, 220., 156., 549.),
        line(true, 284., 156., 549.),
        line(true, 348., 156., 549.),
        line(false, 356., 220., 284.),
        line(false, 46., 69.5, 780.5),
        line(false, 128.8, 69.5, 780.5),
        line(true, 780.5, 46., 128.8),
    ]);
    let left = spans(&rules.upright)
        .into_iter()
        .filter(|rule| rule.0 == 69.5)
        .collect::<Vec<_>>();
    assert_eq!(left, [(69.5, 156., 549.), (69.5, 46., 128.8)]);
    assert!(spans(&rules.level).contains(&(356., 220., 284.)));
}
