//! 段の区切りの罫線を真ん中の行の罫線に持ち、上下の段の全体を囲む表の枠（回した座標）。
//!
//! 新旧対照表（官報 0141）は、区切りの罫線の行の範囲を上下の段の端の枠の罫線で囲み、見出しの欄
//! （改正後・改正前）の罫線が上の段の枠から下の段の枠まで区切りの罫線を横切る。区切りの罫線と枠の
//! 罫線は同じ行の範囲を持つので表の行の罫線に見え、見出しの欄の罫線に横切られる。枠の内側だけを
//! 横切り、両端が枠に接する罫線は段ごとの見出しの欄の罫線なので、段の区切りを妨げない。
use super::*;

/// 区切りの罫線 `separator`（回した座標の縦の線）と同じ行の範囲を持ち、その両側に一本ずつある
/// 枠の罫線と、その間で区切りの罫線を横切る見出しの欄の罫線（回した座標の横の線）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TierFrame {
    /// 区切りの罫線の左（下の段の外側）の枠の罫線の x。
    pub(super) left: f32,
    /// 区切りの罫線の右（上の段の外側）の枠の罫線の x。
    pub(super) right: f32,
    /// 区切りの罫線の行の範囲の始まり（y0）と終わり（y1）の側を閉じる罫線が無いか（前後のページへ
    /// 続く表の開いた辺）。
    pub(super) open: [bool; 2],
}

impl TierFrame {
    /// 区切りの罫線の行の範囲の中で区切りの罫線を横切る罫線 `rule` が、両端を枠の罫線に接する
    /// 見出しの欄の罫線か。
    pub(super) fn spans(&self, rule: &ParsedBounds) -> bool {
        (rule.x0 - self.left).abs() <= TOUCH_PT && (rule.x1 - self.right).abs() <= TOUCH_PT
    }
}

/// 区切りの罫線 `separator` の両側に、同じ行の範囲を持つ罫線が一本ずつだけ等しい距離にあり（上下の
/// 段が同じ高さ）、区切りの罫線をその行の範囲の中で横切る罫線が一本だけで両端をその二本に接し、
/// 区切りの罫線の端から [`HEADING_BAND_SPAN`] 以内の見出しの欄を閉じ、その欄の両側に字（段ごとの
/// 見出し）がある（`texts`）とき、その枠を返す。
pub(super) fn tier_frame(
    rules: &[ParsedBounds],
    texts: &[ParsedBounds],
    separator: &ParsedBounds,
) -> Option<TierFrame> {
    let x = (separator.x0 + separator.x1) / 2.0;
    let thin = |rule: &&ParsedBounds| rule.x1 - rule.x0 <= MAX_SEPARATOR_THICKNESS;
    let parallel = rules
        .iter()
        .filter(thin)
        .filter(|rule| {
            ((rule.x0 + rule.x1) / 2.0 - x).abs() > CROSSING_PT
                && (rule.y0 - separator.y0).abs() <= TOUCH_PT
                && (rule.y1 - separator.y1).abs() <= TOUCH_PT
        })
        .map(|rule| (rule.x0 + rule.x1) / 2.0)
        .collect::<Vec<_>>();
    let [left] = parallel
        .iter()
        .copied()
        .filter(|&edge| edge < x)
        .collect::<Vec<_>>()[..]
    else {
        return None;
    };
    let [right] = parallel
        .iter()
        .copied()
        .filter(|&edge| edge > x)
        .collect::<Vec<_>>()[..]
    else {
        return None;
    };
    let closed = |y: f32| {
        rules.iter().any(|rule| {
            rule.y1 - rule.y0 <= MAX_SEPARATOR_THICKNESS
                && ((rule.y0 + rule.y1) / 2.0 - y).abs() <= TOUCH_PT
                && rule.x0 <= left + TOUCH_PT
                && rule.x1 >= right - TOUCH_PT
        })
    };
    let frame = TierFrame {
        left,
        right,
        open: [!closed(separator.y0), !closed(separator.y1)],
    };
    let crossing = rules
        .iter()
        .filter(|rule| {
            rule.y1 - rule.y0 <= MAX_SEPARATOR_THICKNESS
                && rule.x0 < x - CROSSING_PT
                && rule.x1 > x + CROSSING_PT
                && rule.y0 > separator.y0
                && rule.y0 < separator.y1
        })
        .collect::<Vec<_>>();
    let [heading] = crossing[..] else {
        return None;
    };
    let y = (heading.y0 + heading.y1) / 2.0;
    // 見出しの欄は区切りの罫線の近い方の端と見出しの欄の罫線の間。
    let band = if separator.y1 - y < y - separator.y0 {
        (y, separator.y1)
    } else {
        (separator.y0, y)
    };
    let headed = |x0: f32, x1: f32| {
        texts.iter().any(|text| {
            let (cx, cy) = ((text.x0 + text.x1) / 2.0, (text.y0 + text.y1) / 2.0);
            cx > x0 && cx < x1 && cy > band.0 && cy < band.1
        })
    };
    (((x - left) - (right - x)).abs() <= CROSSING_PT
        && band.1 - band.0 <= HEADING_BAND_SPAN * (separator.y1 - separator.y0)
        && frame.spans(heading)
        && headed(left, x)
        && headed(x, right))
    .then_some(frame)
}

/// 段を囲む枠の見出しの欄の、区切りの罫線の長さに対する最大の幅。官報の対照表は 0.04〜0.06。
const HEADING_BAND_SPAN: f32 = 0.1;

/// 字の無い帯で分けた全高の範囲 `gap` が、上下の段を囲む枠の区切りの罫線の行の範囲（`framed`）の
/// 途中で終わり、枠の中の行（官報 0141 の見出しの欄）を全高の範囲へ切り離すか。そのときは枠の真ん中の
/// 行の罫線で段に分ける。枠の行をすべて段に含む帯（官報 1323 の 27 ページ）はそのまま使う。
pub(super) fn cut_by(framed: &FullHeightRegion, gap: &FullHeightRegion) -> bool {
    framed.tier_frame.is_some()
        && framed.first == gap.first
        && if framed.first {
            gap.rows.1 < framed.rows.1
        } else {
            gap.rows.0 > framed.rows.0
        }
}

/// 枠から枠まで区切りの罫線を横切る見出しの欄の罫線を、区切りの罫線の位置で上下の段の二本に
/// 分ける。分けないと、段の範囲の判定で片方の段にしか属さず、もう一方の段の見出しの欄が閉じない。
pub(super) fn split_heading_rules(
    parsed: &mut ParsedDocument,
    page: usize,
    region: &FullHeightRegion,
    frame: TierFrame,
) {
    let x = region.rule_x;
    let mut lower = Vec::new();
    for graphic in parsed
        .graphics
        .iter_mut()
        .filter(|graphic| graphic.page == page)
    {
        let bounds = normalized_bounds(graphic.bounds);
        let center = (bounds.y0 + bounds.y1) / 2.0;
        if bounds.y1 - bounds.y0 > MAX_SEPARATOR_THICKNESS
            || center < region.rows.0 - TOUCH_PT
            || center > region.rows.1 + TOUCH_PT
            || !frame.spans(&bounds)
        {
            continue;
        }
        lower.push(ParsedGraphicElement {
            bounds: ParsedBounds { x1: x, ..bounds },
            ..graphic.clone()
        });
        graphic.bounds = ParsedBounds { x0: x, ..bounds };
    }
    parsed.graphics.extend(lower);
}

/// 段ごとに組んだ後（段の番号の下げ幅 `tier_height` × 段の差で並べた後）、区切りの罫線を
/// もう一方の段へも写す。区切りの罫線は上下の段の枠の共通の辺だが、図形は一つの段にしか
/// 属さないので、写さないと片方の段の枠が閉じない。
pub(super) fn copy_separator(
    parsed: &mut ParsedDocument,
    page: usize,
    region: &FullHeightRegion,
    split: &[(f32, f32)],
    tier_height: f32,
) {
    let x = region.rule_x;
    let length = region.rows.1 - region.rows.0;
    let copies = parsed
        .graphics
        .iter()
        .filter(|graphic| graphic.page == page)
        .filter_map(|graphic| {
            let bounds = normalized_bounds(graphic.bounds);
            let separator = bounds.x1 - bounds.x0 <= MAX_SEPARATOR_THICKNESS
                && ((bounds.x0 + bounds.x1) / 2.0 - x).abs() <= TOUCH_PT
                && ((bounds.y1 - bounds.y0) - length).abs() <= TOUCH_PT;
            if !separator {
                return None;
            }
            let tier = nearest_tier(split, bounds.x0, bounds.x1);
            let other = if tier == 0 { 1 } else { tier - 1 };
            let dy = tier_height * (tier as f32 - other as f32);
            Some(ParsedGraphicElement {
                bounds: ParsedBounds {
                    y0: bounds.y0 + dy,
                    y1: bounds.y1 + dy,
                    ..bounds
                },
                ..graphic.clone()
            })
        })
        .collect::<Vec<_>>();
    parsed.graphics.extend(copies);
}

/// 段ごとの枠の表（区切りの罫線と枠の罫線の間の、区切りの罫線の行の範囲の高さの表）の、
/// 原本で開いた辺（[`close_cut_tables`] が表にするために補った辺）の罫線を引かない。
pub(super) fn open_sides(region: &FullHeightRegion, tables: &mut [PositionedTable]) {
    let Some(frame) = region.tier_frame else {
        return;
    };
    let near = |a: f32, b: f32| (a - b).abs() <= TIER_CUT_TOLERANCE_PT;
    let length = region.rows.1 - region.rows.0;
    for table in tables {
        let bounds = normalized_bounds(table.bounds);
        let tier_box = [(frame.left, region.rule_x), (region.rule_x, frame.right)]
            .iter()
            .any(|&(x0, x1)| near(bounds.x0, x0) && near(bounds.x1, x1));
        if !tier_box || !near(bounds.y1 - bounds.y0, length) {
            continue;
        }
        let model = table
            .docx_table
            .get_or_insert_with(|| docx_table_model_from_ocr_table(&table.table));
        // 回した座標は上が大きいので、最初の行が行の範囲の終わり（y1）の側。
        let last = model.rows.len().saturating_sub(1);
        for (index, row) in model.rows.iter_mut().enumerate() {
            for borders in row.iter_mut().filter_map(|cell| cell.borders.as_mut()) {
                if frame.open[1] && index == 0 {
                    borders.top = false;
                }
                if frame.open[0] && index == last {
                    borders.bottom = false;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 回した座標の罫線の矩形。
    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedBounds {
        ParsedBounds { x0, y0, x1, y1 }
    }

    /// 官報 0141 の対照表: 区切りの罫線（x 425）と上下の段の端の枠（x 69.5・780.5）が同じ行の
    /// 範囲を持ち、見出しの欄の罫線（y 459.8・481.5）が枠から枠まで横切る。
    #[test]
    fn heading_column_rules_from_frame_to_frame_make_a_tier_frame() {
        let separator = rule(425.0, 46.0, 425.0, 481.5);
        let rules = [
            separator,
            rule(69.5, 46.0, 69.5, 481.5),
            rule(780.5, 46.0, 780.5, 481.5),
            rule(69.5, 459.8, 780.5, 459.8),
            rule(69.5, 481.5, 780.5, 481.5),
        ];
        // 見出しの欄の「改正後」「改正前」。
        let headings = [
            rule(560.0, 466.0, 620.0, 474.0),
            rule(200.0, 466.0, 260.0, 474.0),
        ];
        assert_eq!(
            tier_frame(&rules, &headings, &separator),
            Some(TierFrame {
                left: 69.5,
                right: 780.5,
                open: [true, false],
            })
        );
        // 枠の内側で止まる横切りの罫線は表の列の罫線。
        let mut column = rules.to_vec();
        column.push(rule(300.0, 200.0, 780.5, 200.0));
        assert_eq!(tier_frame(&column, &headings, &separator), None);
        // 横切る罫線が無ければ枠とみない（ほかの判定のまま）。
        assert_eq!(tier_frame(&rules[..3], &headings, &separator), None);
        // 同じ範囲の罫線が片側に二本あれば表の行の罫線。
        let mut rows = rules.to_vec();
        rows.push(rule(600.0, 46.0, 600.0, 481.5));
        assert_eq!(tier_frame(&rows, &headings, &separator), None);
    }

    /// 枠で囲んだ普通の 2 列の表（区切りの罫線が列の罫線、横切る罫線が行の罫線）は段を囲む枠でない。
    /// 対照表は、上下の段が同じ高さで区切りの罫線が枠の真ん中にあり、横切る罫線は区切りの罫線の端の
    /// 細い見出しの欄を閉じる一本だけで、その欄に段ごとの見出しが一つずつある。
    #[test]
    fn a_plain_framed_two_column_table_is_not_a_tier_frame() {
        let headings = [
            rule(560.0, 466.0, 620.0, 474.0),
            rule(200.0, 466.0, 260.0, 474.0),
        ];
        let frame = |separator: f32, row: f32| {
            [
                rule(separator, 46.0, separator, 481.5),
                rule(69.5, 46.0, 69.5, 481.5),
                rule(780.5, 46.0, 780.5, 481.5),
                rule(69.5, row, 780.5, row),
                rule(69.5, 481.5, 780.5, 481.5),
            ]
        };
        // 列の幅が違う（区切りの罫線が枠の真ん中にない）。
        let narrow = frame(300.0, 459.8);
        let texts = [
            rule(560.0, 466.0, 620.0, 474.0),
            rule(120.0, 466.0, 180.0, 474.0),
        ];
        assert_eq!(tier_frame(&narrow, &texts, &narrow[0]), None);
        // 行の罫線が表の途中にある（端の細い見出しの欄でない）。
        let middle = frame(425.0, 260.0);
        assert_eq!(tier_frame(&middle, &headings, &middle[0]), None);
        // 端の欄の片側に字が無い（段ごとの見出しでない）。
        let heading = frame(425.0, 459.8);
        assert_eq!(tier_frame(&heading, &headings[..1], &heading[0]), None);
        // 端の欄を閉じる罫線のほかに、枠から枠まで横切る罫線がある（行が二つ以上の表）。
        let mut more = heading.to_vec();
        more.push(rule(69.5, 260.0, 780.5, 260.0));
        assert_eq!(tier_frame(&more, &headings, &heading[0]), None);
        assert!(tier_frame(&heading, &headings, &heading[0]).is_some());
    }

    /// 官報 0141: 対照表の枠が上下の段の全体を囲み、区切りの罫線が枠の真ん中の行の罫線になる
    /// ページは、区切りの罫線の行を段に分け、その外の前文を全高の範囲にする。見出しの欄の罫線は
    /// 段ごとの二本に分かれ、区切りの罫線は両方の段の枠の辺になる。
    #[test]
    fn a_frame_around_both_tiers_splits_the_rows_at_its_middle_rule() {
        use super::super::tests::{document, text};
        let graphic = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            page: 0,
            bounds: rule(x0, y0, x1, y1),
            stroke_width: 0.36,
            dashed: false,
        };
        let mut texts = Vec::new();
        for row in 0..18 {
            let y = 60.0 + 20.0 * row as f32;
            texts.push(text("上の段", 440.0, y, 760.0, y + 8.0));
            texts.push(text("下の段", 100.0, y, 380.0, y + 8.0));
        }
        texts.push(text("改正後", 560.0, 466.0, 620.0, 474.0));
        texts.push(text("改正前", 200.0, 466.0, 260.0, 474.0));
        // 枠の外の前文（全高の範囲）。
        for row in 0..4 {
            let y = 495.0 + 16.0 * row as f32;
            texts.push(text("前文", 100.0, y, 760.0, y + 8.0));
        }
        texts.push(text("前文", 300.0, 559.0, 400.0, 567.0));
        let mut parsed = document(texts);
        parsed.graphics = vec![
            graphic(425.0, 46.0, 425.0, 481.5),
            graphic(69.5, 46.0, 69.5, 481.5),
            graphic(780.5, 46.0, 780.5, 481.5),
            graphic(69.5, 459.8, 780.5, 459.8),
            graphic(69.5, 481.5, 780.5, 481.5),
        ];
        // 枠を見ない判定では、前文と見出しの欄の字が字の無い帯で分けた全高の範囲になる。
        assert!(full_height_region(&parsed, 0, 842.0, 595.0, false).is_none());
        let gap = gap_region(&parsed, 0, 842.0, 595.0).unwrap();
        assert!(gap.rows.1 < 459.8);
        let region = full_height_region(&parsed, 0, 842.0, 595.0, true).unwrap();
        assert!(cut_by(&region, &gap));
        // 枠の行をすべて段に含む帯（官報 1323 の 27 ページ）はそのまま使う。
        let whole = FullHeightRegion {
            rows: (46.0, 490.0),
            ..gap
        };
        assert!(!cut_by(&region, &whole));
        assert_eq!(region.rows, (46.0, 481.5));
        assert!(region.first);
        assert_eq!(
            region.tier_frame.map(|frame| frame.open),
            Some([true, false])
        );
        clip_tier_graphics(&mut parsed, 0, &region);
        let mut heads = parsed
            .graphics
            .iter()
            .map(|graphic| graphic.bounds)
            .filter(|bounds| bounds.y0 == bounds.y1)
            .map(|bounds| (bounds.x0, bounds.x1, bounds.y0))
            .collect::<Vec<_>>();
        heads.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(
            heads,
            [
                (69.5, 425.0, 459.8),
                (69.5, 425.0, 481.5),
                (425.0, 780.5, 459.8),
                (425.0, 780.5, 481.5),
            ]
        );
        // 段ごとに 595pt ずつ下げて並べた後、区切りの罫線はもう一方の段にも写る。
        let split = [(75.0, 418.0), (431.0, 775.0)];
        copy_separator(&mut parsed, 0, &region, &split, 595.0);
        let separators = parsed
            .graphics
            .iter()
            .map(|graphic| graphic.bounds)
            .filter(|bounds| bounds.x0 == 425.0 && bounds.x1 == 425.0)
            .map(|bounds| (bounds.y0, bounds.y1))
            .collect::<Vec<_>>();
        assert_eq!(separators, [(46.0, 481.5), (641.0, 1076.5)]);
    }
}
