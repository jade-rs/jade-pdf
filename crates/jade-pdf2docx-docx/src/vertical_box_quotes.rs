//! 縦書きの行の中の囲み（改正表の抜粋など）を挟む括弧を、囲みの載る行へ戻す。
//!
//! 原本は囲みを行の中央に置き、開き括弧を囲みの頭の右の角、閉じ括弧を囲みの尻の左の角へ
//! 半角ずらして組む。ずれたままでは括弧が行の幅の外に出て、それぞれ 1 行になる。
use super::*;

/// 括弧の外側の端と囲みの辺の、行の幅の向きのずれの許容（pt）。
const EDGE_TOLERANCE: f32 = 1.5;

/// 囲みの幅（行の幅の向き）の上限（字の大きさに対する比）。官報 1321 の 7 ページの改正表の抜粋は
/// 18 行分ある。
const MAX_BOX_LINES: f32 = 20.0;

/// 括弧だけを中央の行へ移してよい囲みの幅の上限（字の大きさに対する比）。これより広い囲みでは、
/// 囲みの直前・直後の字につなぐときだけ動かす。何行もの表を並べた囲み（官報 0463 の
/// 「中央防災会議の長」）は、括弧と間の字が表の横の別のセルに組まれるので、離れた字を頼りに
/// 動かすと表の横のセルから外れて字が落ちる。
const MAX_LONE_BOX_LINES: f32 = 4.0;

/// 囲みの中央と、囲みの前後の本文の字の中央のずれの許容（字の大きさに対する比）。
const HOST_TOLERANCE: f32 = 0.3;

/// 回した座標の行の向きの辺（原本の縦の罫線）。
struct Side {
    /// 行の向きの始まり。
    start: f32,
    /// 行の向きの終わり。
    end: f32,
    /// 行の幅の向きの位置。
    at: f32,
}

/// 囲みの角に置かれた単独の括弧。
struct Corner {
    /// 文字片の位置。
    index: usize,
    /// 開き括弧か（偽なら閉じ括弧）。
    opening: bool,
    /// 囲みの中央（行の幅の向き）。
    center: f32,
    /// 囲みの行の向きの範囲。
    span: (f32, f32),
    /// 囲みが [`MAX_LONE_BOX_LINES`] 以下の幅で、つなぐ字が無くても括弧だけを動かせるか。
    lone: bool,
}

/// 回した座標の `page` で、囲みの角に置かれた単独の括弧を、囲みの中央の行へ戻す。
///
/// 開き括弧は外側の端（上）が囲みの上の辺にそろい、囲みの頭の直前から始まる。閉じ括弧は
/// 外側の端（下）が囲みの下の辺にそろい、囲みの尻の直後から始まる。中央の行の、囲みの直前で
/// 終わる文字片（開き括弧）・直後から始まる文字片（閉じ括弧）があればその字につなぎ、無ければ
/// 括弧だけを中央の行へ移す（囲みの反対側にも中央の行の字が無ければ、表の枠の角なので動かさない）。
pub(super) fn center_on_boxes(parsed: &mut ParsedDocument, page: usize) {
    let corners = corners(parsed, page);
    let mut joined = BTreeSet::new();
    for corner in corners {
        let bracket = parsed.text_elements[corner.index].clone();
        let size = bracket.font_size.max(1.0);
        let (start, end) = corner.span;
        let host = parsed
            .text_elements
            .iter()
            .enumerate()
            .filter(|&(index, text)| {
                let b = normalized_bounds(text.bounds);
                index != corner.index
                    && !joined.contains(&index)
                    && text.page == page
                    && ((b.y0 + b.y1) / 2.0 - corner.center).abs() <= HOST_TOLERANCE * size
                    && if corner.opening {
                        (start - 1.5 * size..=start + size).contains(&b.x1)
                    } else {
                        (end - size..=end + 3.0 * size).contains(&b.x0)
                    }
            })
            .min_by(|(_, a), (_, b)| {
                let gap = |text: &ParsedTextElement| {
                    if corner.opening {
                        (start - text.bounds.x1).abs()
                    } else {
                        (text.bounds.x0 - end).abs()
                    }
                };
                gap(a).total_cmp(&gap(b))
            })
            .map(|(index, _)| index);
        if let Some(host) = host {
            let host = &mut parsed.text_elements[host];
            if corner.opening {
                host.text = format!("{}{}", host.text.trim_end(), bracket.text.trim());
                host.bounds.x1 = host.bounds.x1.max(bracket.bounds.x1);
            } else {
                host.text = format!("{}{}", bracket.text.trim(), host.text.trim_start());
                host.bounds.x0 = host.bounds.x0.min(bracket.bounds.x0);
            }
            joined.insert(corner.index);
        } else if corner.lone && has_line_through(parsed, page, corner.center, corner.span, size) {
            let bounds = &mut parsed.text_elements[corner.index].bounds;
            let shift = corner.center - (bounds.y0 + bounds.y1) / 2.0;
            bounds.y0 += shift;
            bounds.y1 += shift;
        }
    }
    let mut index = 0;
    parsed.text_elements.retain(|_| {
        index += 1;
        !joined.contains(&(index - 1))
    });
}

/// `page` の単独の括弧のうち、囲みの角に置かれたもの。
fn corners(parsed: &ParsedDocument, page: usize) -> Vec<Corner> {
    let sides = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page && !graphic.dashed)
        .map(|graphic| normalized_bounds(graphic.bounds))
        .filter(|bounds| bounds.y1 - bounds.y0 <= 0.5 && bounds.x1 > bounds.x0)
        .map(|bounds| Side {
            start: bounds.x0,
            end: bounds.x1,
            at: (bounds.y0 + bounds.y1) / 2.0,
        })
        .collect::<Vec<_>>();
    let mut corners = Vec::new();
    for (index, text) in parsed.text_elements.iter().enumerate() {
        let opening = matches!(text.text.trim(), "「" | "『");
        if text.page != page || !opening && !matches!(text.text.trim(), "」" | "』") {
            continue;
        }
        let size = text.font_size.max(1.0);
        let b = normalized_bounds(text.bounds);
        let Some(outer) = sides.iter().find(|side| {
            if opening {
                (side.at - b.y1).abs() <= EDGE_TOLERANCE
                    && (0.0..=size).contains(&(side.start - b.x0))
            } else {
                (side.at - b.y0).abs() <= EDGE_TOLERANCE
                    && (0.0..=size).contains(&(b.x0 - side.end))
            }
        }) else {
            continue;
        };
        let inner = sides
            .iter()
            .filter(|side| {
                if opening {
                    (side.start - outer.start).abs() <= 1.0 && side.at <= outer.at - size
                } else {
                    (side.end - outer.end).abs() <= 1.0 && side.at >= outer.at + size
                }
            })
            .map(|side| side.at)
            .min_by(|a, b| (a - outer.at).abs().total_cmp(&(b - outer.at).abs()))
            .filter(|at| (at - outer.at).abs() <= MAX_BOX_LINES * size);
        if let Some(inner) = inner {
            corners.push(Corner {
                index,
                opening,
                center: (outer.at + inner) / 2.0,
                span: (outer.start, outer.end),
                lone: (inner - outer.at).abs() <= MAX_LONE_BOX_LINES * size,
            });
        }
    }
    corners
}

/// 囲みの中央 `center` を通る本文の字が、囲み（行の向きの範囲 `start`〜`end`）の直前か直後にあるか。
fn has_line_through(
    parsed: &ParsedDocument,
    page: usize,
    center: f32,
    (start, end): (f32, f32),
    size: f32,
) -> bool {
    parsed.text_elements.iter().any(|text| {
        let b = normalized_bounds(text.bounds);
        text.page == page
            && ((b.y0 + b.y1) / 2.0 - center).abs() <= HOST_TOLERANCE * size
            && ((start - 3.0 * size..=start + size).contains(&b.x1)
                || (end - size..=end + 3.0 * size).contains(&b.x0))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用の文字片（回した座標）。
    fn text(body: &str, x0: f32, x1: f32, y0: f32, y1: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: body.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    /// テスト用の罫線（回した座標）。
    fn rule(x0: f32, x1: f32, y0: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.5,
            dashed: false,
        }
    }

    /// テスト用の解析結果。
    fn document(
        text_elements: Vec<ParsedTextElement>,
        graphics: Vec<ParsedGraphicElement>,
    ) -> ParsedDocument {
        ParsedDocument {
            quality: QualityReport::default(),
            path: std::path::PathBuf::new(),
            byte_len: 0,
            header: "%PDF-1.4".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 4 },
            page_count: 1,
            pages: vec![ParsedPage {
                page_number: 0,
                width: 595.0,
                height: 842.0,
                rotation: 0,
            }],
            graphics,
            fills: Vec::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            text_elements,
            source_diagonals: Vec::new(),
        }
    }

    /// 文字片の文字列。
    fn texts(parsed: &ParsedDocument) -> Vec<&str> {
        parsed
            .text_elements
            .iter()
            .map(|text| text.text.as_str())
            .collect()
    }

    /// 文字片の行の中央（回した座標の縦）。
    fn center(parsed: &ParsedDocument, body: &str) -> f32 {
        let text = parsed
            .text_elements
            .iter()
            .find(|text| text.text == body)
            .unwrap();
        (text.bounds.y0 + text.bounds.y1) / 2.0
    }

    /// 官報 0005 の「 及びデジタル庁、デジタル庁及び復興 / 庁 」の座標（回した座標）。2 行分の
    /// 囲みの頭の右の角にある開き括弧と、尻の左の角にある閉じ括弧は、囲みの中央の行
    /// （「、防災庁及び復興庁の事務」に、」と「を」の行）へ移る。官報 1321 の 19 ページの
    /// 「…総所得金額…」の囲みも同じ形。
    #[test]
    fn brackets_at_box_corners_move_onto_the_line_through_the_box() {
        let mut parsed = document(
            vec![
                text(
                    "「、防災庁及び復興庁の事務」に、",
                    74.9,
                    192.0,
                    460.0,
                    467.9,
                ),
                text("「", 190.9, 192.8, 469.0, 476.6),
                text("及びデジタル庁", 197.6, 252.6, 464.0, 471.9),
                text("」", 369.1, 376.0, 451.0, 458.6),
                text("を", 373.6, 380.3, 460.0, 467.1),
            ],
            vec![
                rule(193.5, 368.5, 451.5, 451.5),
                rule(193.5, 368.5, 476.5, 476.5),
                rule(193.5, 193.5, 451.5, 476.5),
                rule(281.0, 281.0, 451.5, 476.5),
                rule(368.5, 368.5, 451.5, 476.5),
            ],
        );
        center_on_boxes(&mut parsed, 0);
        assert_eq!(
            texts(&parsed),
            vec![
                "「、防災庁及び復興庁の事務」に、「",
                "及びデジタル庁",
                "」を"
            ]
        );
    }

    /// 何行もの表を並べた囲みの間の「を」の行（官報 0463 の「中央防災会議の長」の 2 つの囲み、
    /// 幅 90pt で、46pt と 136pt の外の辺の間の 87pt に欄の罫線がある）は、括弧を動かさない。
    /// 括弧の角の囲みは欄の罫線までの 5 行分で、その中央は「を」の行ではない。
    #[test]
    fn brackets_between_two_wide_tables_stay() {
        let mut parsed = document(
            vec![
                text("」", 209.1, 216.0, 45.7, 53.4),
                text("を", 219.9, 227.9, 87.2, 95.2),
                text("「", 222.9, 224.8, 128.7, 136.4),
            ],
            vec![
                rule(69.0, 208.5, 46.2, 46.2),
                rule(69.0, 208.5, 87.2, 87.2),
                rule(69.0, 208.5, 136.2, 136.2),
                rule(225.5, 416.5, 46.2, 46.2),
                rule(225.5, 416.5, 87.2, 87.2),
                rule(225.5, 416.5, 136.2, 136.2),
            ],
        );
        center_on_boxes(&mut parsed, 0);
        assert_eq!(texts(&parsed), vec!["」", "を", "「"]);
    }

    /// 行頭の囲みの前の開き括弧（前に字が無い）は、囲みの後に続く中央の行へ移す（官報 1321 の
    /// 19 ページの「の総所得金額…」の囲み）。
    #[test]
    fn a_bracket_at_the_head_of_a_line_moves_onto_it() {
        let mut parsed = document(
            vec![
                text("「", 64.0, 66.0, 379.0, 386.6),
                text("に改め、同表第二百六十", 340.0, 428.0, 370.0, 378.0),
            ],
            vec![
                rule(69.5, 324.5, 361.5, 361.5),
                rule(69.5, 324.5, 386.5, 386.5),
            ],
        );
        center_on_boxes(&mut parsed, 0);
        assert!((center(&parsed, "「") - 374.0).abs() < 0.01);
    }

    /// 官報 1321 の 19 ページの 10 行分の囲み（「総所得金額」を「総所得金額、租税特別措置法…」に改める
    /// 抜粋、幅 81pt）。行の中の囲みが何行分でも、囲みの角の括弧は中央の行の「一条第一号の項中」と
    /// 「を」へつながる。
    #[test]
    fn brackets_at_a_wide_box_join_the_line_through_it() {
        let mut parsed = document(
            vec![
                text("一条第一号の項中", 64.2, 124.6, 313.7, 321.7),
                text("「", 126.9, 128.8, 350.7, 358.3),
                text("総所得金額", 140.0, 180.0, 345.7, 353.7),
                text("」", 385.1, 392.0, 276.7, 284.3),
                text("を", 389.6, 396.3, 313.7, 321.7),
            ],
            vec![
                rule(129.5, 384.5, 358.2, 358.2),
                rule(129.5, 384.5, 277.2, 277.2),
                rule(241.0, 241.0, 277.2, 358.2),
            ],
        );
        center_on_boxes(&mut parsed, 0);
        assert_eq!(
            texts(&parsed),
            vec!["一条第一号の項中「", "総所得金額", "」を"]
        );
    }

    /// 官報 1321 の 7 ページの 18 行分の囲み（幅 145pt）の頭の角の開き括弧は、中央の行の
    /// 「二百六十一条第一号の項中」へつながる。
    #[test]
    fn a_bracket_at_an_eighteen_line_box_joins_the_line_through_it() {
        let mut parsed = document(
            vec![
                text("二百六十一条第一号の項中", 62.3, 156.6, 114.7, 122.7),
                text("「", 158.9, 160.8, 183.7, 191.3),
            ],
            vec![
                rule(161.5, 416.5, 191.2, 191.2),
                rule(161.5, 416.5, 46.2, 46.2),
            ],
        );
        center_on_boxes(&mut parsed, 0);
        assert_eq!(texts(&parsed), vec!["二百六十一条第一号の項中「"]);
    }

    /// 何行分もの囲みの角の括弧は、囲みの直前・直後に中央の行の字が無ければ動かさない（官報 0463 の
    /// 表の枠。行の幅の中央を通る字が 2 字分離れていても、その行は囲みの中央の行とは限らない）。
    #[test]
    fn a_lone_bracket_at_a_wide_box_stays() {
        let mut parsed = document(
            vec![
                text("「", 106.9, 108.8, 222.1, 229.7),
                text("に改め", 70.0, 94.0, 199.0, 207.0),
            ],
            vec![
                rule(109.5, 364.5, 229.6, 229.6),
                rule(109.5, 364.5, 180.6, 180.6),
            ],
        );
        center_on_boxes(&mut parsed, 0);
        assert!((center(&parsed, "「") - 225.9).abs() < 0.01);
    }

    /// 表のマスの中の括弧（囲みの角に接しない）は動かさない。
    #[test]
    fn brackets_inside_a_box_stay() {
        let mut parsed = document(
            vec![text("「", 200.9, 202.8, 460.0, 467.6)],
            vec![
                rule(193.5, 368.5, 451.5, 451.5),
                rule(193.5, 368.5, 476.5, 476.5),
            ],
        );
        center_on_boxes(&mut parsed, 0);
        assert!((center(&parsed, "「") - 463.8).abs() < 0.01);
    }

    /// 段の終わりの表のマスの枠の角にある開き括弧（官報 0463 の「第十三条第一」の枠）は、枠の中央を
    /// 通る本文の行が枠の前後に無いので動かさない。
    #[test]
    fn a_bracket_at_a_table_frame_without_a_line_through_it_stays() {
        let mut parsed = document(
            vec![
                text("「", 366.9, 368.8, 221.1, 228.8),
                text("第十三条第一", 380.0, 420.0, 216.0, 224.0),
            ],
            vec![
                rule(369.5, 421.0, 179.6, 179.6),
                rule(369.5, 421.0, 228.6, 228.6),
            ],
        );
        center_on_boxes(&mut parsed, 0);
        assert!((center(&parsed, "「") - 224.95).abs() < 0.01);
    }
}
