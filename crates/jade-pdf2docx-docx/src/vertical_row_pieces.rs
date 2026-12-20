//! 縦書きのページで、同じ行に間を空けて並ぶ本文の断片を一つの行に戻す。
//!
//! 原本の一つの行（列）が囲みを通ると、囲みの罫線の間の広い空きで行は前後の断片に分かれる。
//! 分かれた断片は別の段落になり、縦書きではそれぞれが 1 行分の送りを取る。同じ段の同じ行で、
//! 間を罫線が横切る断片は、前の断片の段落に後の断片をタブで原本の位置に置いて一つの行にする。
//! 罫線の無い溝で分かれた断片（左右の欄の行）はまとめない。
use super::*;
use docx_rs::TabValueType;

/// 同じ行とみる、二つの断片の行の上端の差（pt）。
const SAME_ROW_PT: f32 = 0.5;

/// 回した座標の縦書きのページ `page`（段 `tiers`、最初の段の原点 `origin`、原本の罫線 `rules`）で、
/// 同じ段の同じ行に間を空けて続き、間を罫線が横切る二つの本文の断片を、一つの段落にする。
///
/// 二つの断片の間に表があれば、その行は表と同じ送り幅の一行の表にするので（行の中の囲み）、
/// まとめない。
pub(super) fn join(
    blocks: &mut Vec<StructuredBlock>,
    page: &ParsedPage,
    tiers: &[(f32, f32)],
    origin: f32,
    rules: &[&ParsedGraphicElement],
) {
    let mut removed = BTreeSet::new();
    let mut index = 0;
    while index + 1 < blocks.len() {
        let Some(stop) = stop(blocks, index, (page, tiers, origin), rules) else {
            index += 1;
            continue;
        };
        let (left, right) = blocks.split_at_mut(index + 1);
        if split_body_row_tabs::merge_positioned_tab(
            &mut left[index],
            &mut right[0],
            stop,
            TabValueType::Left,
        ) {
            removed.insert(index + 1);
            index += 2;
        } else {
            index += 1;
        }
    }
    let mut position = 0;
    blocks.retain(|_| {
        position += 1;
        !removed.contains(&(position - 1))
    });
}

/// ブロック `index` とその次が同じ段の同じ行の、間を罫線が横切る断片なら、後の断片を置くタブの位置（段の原点から、
/// twips）。
fn stop(
    blocks: &[StructuredBlock],
    index: usize,
    (page, tiers, origin): (&ParsedPage, &[(f32, f32)], f32),
    rules: &[&ParsedGraphicElement],
) -> Option<usize> {
    let [
        StructuredBlock::Paragraph {
            line: left,
            tabs: None,
            ..
        },
        StructuredBlock::Paragraph {
            line: right,
            tabs: None,
            ..
        },
    ] = &blocks[index..=index + 1]
    else {
        return None;
    };
    let size = structured_line_max_font_size(left);
    let tier = vertical_pages::tier_of(page, left.top_y);
    let &(tier_start, tier_end) = tiers.get(tier)?;
    let tier_origin = if tier == 0 { origin } else { tier_start };
    let row = (left.top_y - size, left.top_y.max(right.top_y));
    let table_between = blocks.iter().any(|block| {
        let StructuredBlock::Table { table, .. } = block else {
            return false;
        };
        let bounds = normalized_bounds(positioned_table_layout_bounds(table));
        bounds.x0 >= left.right_x - size
            && bounds.x1 <= right.left_x + size
            && bounds.y0 < row.1
            && bounds.y1 > row.0
    });
    let ruled_gap = rules.iter().any(|rule| {
        let bounds = normalized_bounds(rule.bounds);
        bounds.x1 - bounds.x0 <= 0.5
            && bounds.x0 > left.right_x
            && bounds.x1 < right.left_x
            && bounds.y0 <= row.0
            && bounds.y1 >= row.1
    });
    let same_row = (left.top_y - right.top_y).abs() <= SAME_ROW_PT
        && vertical_pages::tier_of(page, right.top_y) == tier
        && native_line_pitch::height_twips(size)?
            == native_line_pitch::height_twips(structured_line_max_font_size(right))?
        && right.left_x >= left.right_x + size
        && left.left_x >= tier_origin - size
        && right.right_x <= tier_end + size;
    let ruby = left
        .runs
        .iter()
        .chain(&right.runs)
        .any(|run| run.style.ruby.is_some());
    if !same_row || !ruled_gap || ruby || table_between {
        return None;
    }
    pdf_points_to_twips(right.left_x - tier_origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// テスト用の 1 行の段落ブロック（回した座標）。
    fn line(text: &str, left_x: f32, right_x: f32, top_y: f32) -> StructuredBlock {
        StructuredBlock::Paragraph {
            top_y,
            flow_index: 0,
            line: StructuredTextLine {
                top_y,
                left_x,
                right_x,
                alignment: ParagraphAlignment::Left,
                text: text.into(),
                runs: vec![StructuredTextRun {
                    text: text.into(),
                    style: StructuredTextStyle {
                        font_size: 8.,
                        ..Default::default()
                    },
                }],
                split_from_row: false,
                tab_baseline: None,
                algorithm_marker_baseline: None,
            },
            tabs: None,
        }
    }

    /// テスト用の回した 2 段のページ（段は 1 段の高さずつ下に積む）。
    fn page() -> ParsedPage {
        ParsedPage {
            page_number: 0,
            width: 842.0,
            height: 1190.0,
            rotation: vertical_pages::MARK + 720,
        }
    }

    /// 官報 1321 の 7 ページの下の段の囲みの辺（回した座標）。
    fn box_sides() -> Vec<ParsedGraphicElement> {
        [632.5, 657.5, 769.5]
            .map(|x| ParsedGraphicElement {
                page: 0,
                bounds: ParsedBounds {
                    x0: x,
                    x1: x,
                    y0: 46.0,
                    y1: 138.5,
                },
                stroke_width: 0.36,
                dashed: false,
            })
            .to_vec()
    }

    /// ブロックの文字列。
    fn texts(blocks: &[StructuredBlock]) -> Vec<String> {
        blocks
            .iter()
            .map(|block| match block {
                StructuredBlock::Paragraph { line, .. } => line.text.clone(),
                _ => String::new(),
            })
            .collect()
    }

    /// 官報 1321 の 7 ページの下の段（回した座標）。抜粋の囲みの行「総所得金額、租税特別措置法第三十七」と、
    /// 同じ行で段の終わりの切れた囲みの「の総」は一つの行になる（別の段落では 1 行分ずつ送りが増える）。
    #[test]
    fn pieces_of_one_row_share_one_line() {
        let mut blocks = vec![
            line("総所得金額、租税特別措置法第三十七", 492.8, 627.6, 133.7),
            line("の総", 774.2, 788.6, 133.6),
            line("条の十第一項（一般株式等に係る譲渡", 492.8, 628.1, 125.8),
            line("七条", 773.7, 788.6, 125.6),
        ];
        let sides = box_sides();
        let rules = sides.iter().collect::<Vec<_>>();
        join(
            &mut blocks,
            &page(),
            &[(57.0, 425.0), (429.0, 793.0)],
            57.0,
            &rules,
        );
        assert_eq!(
            texts(&blocks),
            vec![
                "総所得金額、租税特別措置法第三十七の総",
                "条の十第一項（一般株式等に係る譲渡七条"
            ]
        );
    }

    /// 次の行の断片（上端が字の大きさだけ下）と、重なる断片はまとめない。
    #[test]
    fn pieces_of_other_rows_stay() {
        let mut blocks = vec![
            line("総所得金額、租税特別措置法第三十七", 492.8, 627.6, 133.7),
            line("条の十第一項（一般株式等に係る譲渡", 492.8, 628.1, 125.8),
            line("の総", 600.0, 640.0, 125.8),
        ];
        let sides = box_sides();
        let rules = sides.iter().collect::<Vec<_>>();
        join(
            &mut blocks,
            &page(),
            &[(57.0, 425.0), (429.0, 793.0)],
            57.0,
            &rules,
        );
        assert_eq!(blocks.len(), 3);
    }

    /// 罫線の無い溝で分かれた同じ行の断片（左右の欄の行）はまとめない。
    #[test]
    fn pieces_across_a_blank_gutter_stay() {
        let mut blocks = vec![
            line("左の欄の行", 492.8, 627.6, 133.7),
            line("右の欄の行", 700.0, 788.6, 133.7),
        ];
        join(
            &mut blocks,
            &page(),
            &[(57.0, 425.0), (429.0, 793.0)],
            57.0,
            &[],
        );
        assert_eq!(blocks.len(), 2);
    }
}
