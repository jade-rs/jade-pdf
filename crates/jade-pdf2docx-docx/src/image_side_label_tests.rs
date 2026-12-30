//! 図の横に横倒しで組んだ添え書きを、図と同じ行の btLr のセルに置く回帰。
use super::*;

/// 原本の座標（表示の向き）に置いた字。
fn text(body: &str, size: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedTextElement {
    ParsedTextElement {
        horizontal_scale: None,
        underline: None,
        source_background: None,
        fill_stroke_width: None,
        font_weight: None,
        baseline_y: None,
        page: 0,
        bounds: ParsedBounds { x0, y0, x1, y1 },
        font_size: size,
        font_name: None,
        fill_color: None,
        text: body.into(),
    }
}

/// 官報 第1775号（0283）の表紙：縦長の紙を 270 度回して横長に見せるページの左上に、題字の図と、
/// その右に下から上へ読む「発行 内閣府」「（原稿作成 国立印刷局）」の 2 列がある。
fn masthead_page() -> ParsedDocument {
    let mut parsed = source(2, &[0]);
    parsed.pages[0].rotation = 270;
    parsed.text_elements.retain(|text| text.page != 0);
    parsed.image_elements[0].bounds = ParsedBounds {
        x0: 66.,
        y0: 474.,
        x1: 204.,
        y1: 549.,
    };
    parsed.text_elements.extend([
        text("発行 内閣府", 9., 212.2, 478., 220.5, 544.7),
        text("（", 6.75, 222.2, 471., 229.2, 477.8),
        text("原稿作成 国立印刷局", 6.75, 222.1, 478., 228.4, 544.6),
        text("）", 6.75, 222.2, 545.2, 229.2, 552.),
        text("目次の最初の行", 9., 70.4, 360.3, 200., 368.9),
        text("目次の次の行", 9., 70.4, 344.6, 190., 353.3),
    ]);
    parsed
}

/// 官報 第1775号（0283）：題字の横の添え書きを本文の行として図の下に積むと、目次の最後の項目が
/// ページの下を越える。添え書きは図と同じ行の btLr のセルに、原本の左の列から、列の中は下から
/// 順に置く。
#[test]
fn sideways_labels_beside_a_figure_share_its_row_in_a_bottom_to_top_cell() {
    let (xml, _) = package_source(masthead_page());
    let direction = xml
        .find(r#"<w:textDirection w:val="btLr""#)
        .unwrap_or_else(|| panic!("no btLr cell: {xml}"));
    let row_start = xml[..direction].rfind("<w:tr>").unwrap();
    let row = &xml[row_start..row_start + xml[row_start..].find("</w:tr>").unwrap()];
    assert!(row.contains("<w:drawing>"), "{row}");
    let order = ["発行 内閣府", "（", "原稿作成 国立印刷局", "）"]
        .map(|label| row.find(label).unwrap_or_else(|| panic!("{label}: {row}")));
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{row}");
    assert_eq!(xml.matches("発行 内閣府").count(), 1, "{xml}");
    assert!(!row.contains("目次の最初の行"), "{row}");
}

/// 回していないページの図の横の字は、従来どおり本文の行にする。
#[test]
fn labels_beside_a_figure_on_an_upright_page_stay_in_the_flow() {
    let mut parsed = masthead_page();
    parsed.pages[0].rotation = 0;
    let (xml, _) = package_source(parsed);
    assert!(!xml.contains(r#"w:val="btLr""#), "{xml}");
    assert!(xml.contains("発行 内閣府"), "{xml}");
}
