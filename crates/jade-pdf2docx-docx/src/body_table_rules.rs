//! 閉じた原本表では、罫線と隣接する文字下線を別の候補として扱う。
use std::borrow::Cow;

use super::*;

/// 語を囲む 1 行の囲みとみなす枠の高さの上限（pt）。官報の本文の字（8～10.5pt）を 1 行囲む
/// 高さで、子表の最も低いもの（官報 0659 の 29pt）より十分低い。
const ONE_LINE_ENCLOSURE_MAX_HEIGHT_PT: f32 = 16.0;

/// 原本文字を照合した表と四辺を確認し、本文の書式候補だけを絞る。
pub(super) fn remove_outer_frames(
    graphics: &mut Vec<ParsedGraphicElement>,
    tables: &[&PositionedTable],
) {
    let frames = tables
        .iter()
        .filter(|table| {
            table.stroke_width.is_finite()
                && table.stroke_width > 0.
                && table.native_cells.iter().flatten().any(Option::is_some)
        })
        .filter_map(|table| {
            let bounds = normalized_bounds(table.bounds);
            closed(table.page, bounds, graphics).then_some((table.page, bounds))
        })
        .collect::<Vec<_>>();
    graphics.retain(|graphic| {
        !frames.iter().any(|(page, bounds)| {
            horizontal_edge(graphic, *page, bounds, bounds.y0)
                || horizontal_edge(graphic, *page, bounds, bounds.y1)
        })
    });
}

/// 同じ罫線候補を表の構造判定と文字下線の判定で使い分ける。
pub(super) struct TableRules<'a> {
    /// 原本ページを整数gridへ投影した罫線。
    pub(super) all: &'a [ParsedGraphicElement],
    /// 同じ論理境界を描く反復した二重罫線。
    pub(super) doubles: double_table_rules::DoubleRules,
    /// 閉じた外枠に完全に収まる独立した子grid。
    nested_frames: Vec<NestedFrame>,
    /// 表候補すべてで再利用する、ページ全体の文字下線候補。
    pub(super) page_underlines: Cow<'a, [ParsedGraphicElement]>,
    /// 表の枠を閉じるためだけに足した、原本に描かれていない辺。セルの罫線にも字の下線にもしない。
    undrawn: Vec<ParsedGraphicElement>,
}

/// 確認済みの子gridと、左右の縦罫線に接続する水平辺。
struct NestedFrame {
    /// 原本ページ番号。
    page: usize,
    /// 四辺を確認した子gridの外枠。
    bounds: ParsedBounds,
    /// 厳密な連結成分にある全幅水平罫線のY座標。
    row_rules: Vec<f32>,
}

impl<'a> TableRules<'a> {
    /// 互いに接触しない成分から、閉じた外枠と内側の罫線gridを照合する。
    pub(super) fn new(
        all: &'a [ParsedGraphicElement],
        components: &[Vec<ParsedGraphicElement>],
    ) -> Self {
        if components.len() < 2 {
            return Self {
                all,
                doubles: Default::default(),
                nested_frames: Vec::new(),
                page_underlines: Cow::Borrowed(all),
                undrawn: Vec::new(),
            };
        }
        let frames = components
            .iter()
            .filter_map(|component| {
                let page = component.first()?.page;
                let bounds = graphics_bounds(component)?;
                closed(page, bounds, component).then_some((page, bounds, component))
            })
            .collect::<Vec<_>>();
        let nested_frames = frames
            .iter()
            .filter(|(page, child, component)| {
                component.iter().any(|graphic| {
                    line(graphic, *page).is_some_and(|rule| {
                        is_vertical_line(&rule)
                            && rule.x0 > child.x0 + 1.
                            && rule.x0 < child.x1 - 1.
                            && close(rule.y0, child.y0)
                            && close(rule.y1, child.y1)
                    })
                }) && frames.iter().any(|(parent_page, parent, _)| {
                    parent_page == page
                        && parent.x0 < child.x0
                        && child.x1 < parent.x1
                        && parent.y0 < child.y0
                        && child.y1 < parent.y1
                })
            })
            .map(|(page, bounds, component)| {
                let mut row_rules = component
                    .iter()
                    .filter_map(|graphic| {
                        let b = line(graphic, *page)?;
                        (is_horizontal_line(&b) && b.x0 == bounds.x0 && b.x1 == bounds.x1)
                            .then_some(b.y0)
                    })
                    .collect::<Vec<_>>();
                row_rules.sort_unstable_by(f32::total_cmp);
                NestedFrame {
                    page: *page,
                    bounds: *bounds,
                    row_rules,
                }
            })
            .collect::<Vec<_>>();
        let box_edges = nested_box_edges(&frames, components);
        let page_underlines = match without_nested_grid_rules(all, &nested_frames) {
            underlines if box_edges.is_empty() => underlines,
            underlines => Cow::Owned(
                underlines
                    .iter()
                    .filter(|graphic| !box_edges.contains(graphic))
                    .cloned()
                    .collect(),
            ),
        };
        Self {
            all,
            doubles: Default::default(),
            nested_frames,
            page_underlines,
            undrawn: Vec::new(),
        }
    }

    /// 表の枠を閉じるために足した `edges` を、表の形には使い、罫線と下線には使わない辺にする。
    pub(super) fn leave_undrawn(&mut self, edges: Vec<ParsedGraphicElement>) {
        if edges.is_empty() {
            return;
        }
        self.page_underlines = Cow::Owned(
            self.page_underlines
                .iter()
                .filter(|graphic| !edges.contains(graphic))
                .cloned()
                .collect(),
        );
        self.undrawn = edges;
    }

    /// 表の寸法を測る罫線（原本の罫線 `drawn` に、枠を閉じるために足した辺を加えたもの）。
    pub(super) fn for_measuring<'g>(
        &self,
        drawn: &'g [ParsedGraphicElement],
    ) -> Cow<'g, [ParsedGraphicElement]> {
        if self.undrawn.is_empty() {
            return Cow::Borrowed(drawn);
        }
        Cow::Owned(drawn.iter().chain(&self.undrawn).cloned().collect())
    }

    /// セルの罫線の有無を決める罫線（原本に描かれていない辺を除く）。
    pub(super) fn for_borders<'g>(
        &self,
        graphics: &'g [ParsedGraphicElement],
    ) -> Cow<'g, [ParsedGraphicElement]> {
        self.without_undrawn(Cow::Borrowed(graphics))
    }

    /// 原本に描かれていない辺を除く。
    fn without_undrawn<'g>(
        &self,
        graphics: Cow<'g, [ParsedGraphicElement]>,
    ) -> Cow<'g, [ParsedGraphicElement]> {
        if self.undrawn.is_empty() {
            return graphics;
        }
        Cow::Owned(
            graphics
                .iter()
                .filter(|graphic| !self.undrawn.contains(graphic))
                .cloned()
                .collect(),
        )
    }

    /// 閉じた子gridに近い独立した下線を、緩い接続による行境界の推定から除く。
    pub(super) fn for_table_geometry(
        &self,
        table_text: &native_table_text::TableTextSource<'_>,
        components: &[Vec<ParsedGraphicElement>],
    ) -> Cow<'a, [ParsedGraphicElement]> {
        if self.nested_frames.is_empty() {
            return Cow::Borrowed(self.all);
        }
        let captions = components
            .iter()
            .filter_map(|component| {
                let [graphic] = component.as_slice() else {
                    return None;
                };
                self.nested_frames
                    .iter()
                    .any(|frame| is_caption_underline(graphic, frame, table_text))
                    .then_some(graphic)
            })
            .collect::<Vec<_>>();
        if captions.is_empty() {
            return Cow::Borrowed(self.all);
        }
        Cow::Owned(
            self.all
                .iter()
                .filter(|graphic| !captions.contains(graphic))
                .cloned()
                .collect(),
        )
    }

    /// 子grid罫線と原本に描かれていない辺は表構造に残し、本文の下線候補を作るときだけ除く。
    pub(super) fn for_underlines<'g>(
        &self,
        graphics: &'g [ParsedGraphicElement],
    ) -> Cow<'g, [ParsedGraphicElement]> {
        self.without_undrawn(without_nested_grid_rules(graphics, &self.nested_frames))
    }
}

/// 厳密には子gridに接しない実線を、外側の原本文字と照合する。
fn is_caption_underline(
    graphic: &ParsedGraphicElement,
    frame: &NestedFrame,
    table_text: &native_table_text::TableTextSource<'_>,
) -> bool {
    let Some(b) = line(graphic, frame.page) else {
        return false;
    };
    let tolerance = GRAPHIC_COMPONENT_JOIN_TOLERANCE_PT;
    if !is_horizontal_line(&b)
        || b.x0 < frame.bounds.x0 - tolerance
        || b.x1 > frame.bounds.x1 + tolerance
        || b.x0 >= frame.bounds.x1
        || b.x1 <= frame.bounds.x0
    {
        return false;
    }
    let above = b.y0 > frame.bounds.y1;
    let gap = if above {
        b.y0 - frame.bounds.y1
    } else {
        frame.bounds.y0 - b.y0
    };
    if gap <= 0.0 || gap > tolerance {
        return false;
    }
    table_text.nonempty_texts(frame.page).any(|text| {
        let text_bounds = normalized_bounds(text.bounds);
        text_bounds.y0 >= b.y0
            && (above || text_bounds.y1 <= frame.bounds.y0)
            && parsed_text_has_underline(text, std::slice::from_ref(graphic), &[])
    })
}

/// 別の成分の範囲の内側にある閉じた枠（子表）の上下の辺を返す。
///
/// 子表の上辺は子表の上の行の字の、下辺は子表の中の最後の行の字のすぐ下にあり、下線と同じ
/// 位置に来る。枠の辺なので字の下線にしない（官報 0142・1087 の子表の上の見出し）。外の
/// 成分は閉じていなくてよい（上が開いた、前のページから続く枠）。
///
/// 1 行の高さしかない枠は表ではなく語の囲み（官報 1179 の「支払基金委託金」の破線の囲み）で、
/// 下の辺は囲んだ語の下にある囲みの印なので下線の候補に残し、上の辺だけを除く。
fn nested_box_edges<'g>(
    frames: &[(usize, ParsedBounds, &'g Vec<ParsedGraphicElement>)],
    components: &[Vec<ParsedGraphicElement>],
) -> Vec<&'g ParsedGraphicElement> {
    frames
        .iter()
        .filter(|(page, child, _)| {
            components.iter().any(|component| {
                component.first().is_some_and(|first| first.page == *page)
                    && graphics_bounds(component).is_some_and(|parent| {
                        parent.x0 < child.x0
                            && child.x1 < parent.x1
                            && parent.y0 < child.y0
                            && child.y1 < parent.y1
                    })
            })
        })
        .flat_map(|(page, child, component)| {
            let encloses_one_line = child.y1 - child.y0 <= ONE_LINE_ENCLOSURE_MAX_HEIGHT_PT;
            component.iter().filter(move |graphic| {
                (!encloses_one_line && horizontal_edge(graphic, *page, child, child.y0))
                    || horizontal_edge(graphic, *page, child, child.y1)
            })
        })
        .collect()
}

/// 原本の同じ線だけを除き、別に描かれた近接線は下線候補に残す。
fn without_nested_grid_rules<'g>(
    graphics: &'g [ParsedGraphicElement],
    frames: &[NestedFrame],
) -> Cow<'g, [ParsedGraphicElement]> {
    if frames.is_empty() {
        return Cow::Borrowed(graphics);
    }
    Cow::Owned(
        graphics
            .iter()
            .filter(|graphic| {
                !frames.iter().any(|frame| {
                    line(graphic, frame.page).is_some_and(|b| {
                        is_horizontal_line(&b)
                            && b.x0 == frame.bounds.x0
                            && b.x1 == frame.bounds.x1
                            && frame
                                .row_rules
                                .binary_search_by(|y| y.total_cmp(&b.y0))
                                .is_ok()
                    })
                })
            })
            .cloned()
            .collect(),
    )
}

/// 整数gridとの端点差を確認し、対向辺の許容範囲が重なる小さい枠は推測しない。
fn closed(page: usize, bounds: ParsedBounds, graphics: &[ParsedGraphicElement]) -> bool {
    if ![bounds.x0, bounds.x1, bounds.y0, bounds.y1]
        .iter()
        .all(|v| v.is_finite())
        || bounds.x1 - bounds.x0 <= 2.
        || bounds.y1 - bounds.y0 <= 2.
    {
        return false;
    }
    [bounds.y0, bounds.y1].into_iter().all(|y| {
        graphics
            .iter()
            .any(|g| horizontal_edge(g, page, &bounds, y))
    }) && [bounds.x0, bounds.x1].into_iter().all(|x| {
        graphics.iter().any(|graphic| {
            line(graphic, page).is_some_and(|b| {
                is_vertical_line(&b)
                    && close(b.x0, x)
                    && close(b.y0, bounds.y0)
                    && close(b.y1, bounds.y1)
            })
        })
    })
}

/// 表の左右端と同じ範囲を持つ外側の水平線だけを識別する。
fn horizontal_edge(
    graphic: &ParsedGraphicElement,
    page: usize,
    frame: &ParsedBounds,
    y: f32,
) -> bool {
    line(graphic, page).is_some_and(|b| {
        is_horizontal_line(&b) && close(b.y0, y) && close(b.x0, frame.x0) && close(b.x1, frame.x1)
    })
}

/// 同じページの有限な実線だけを根拠にし、未知の線幅や座標は除外する。
fn line(graphic: &ParsedGraphicElement, page: usize) -> Option<ParsedBounds> {
    let b = graphic.bounds;
    if graphic.page != page
        || !graphic.stroke_width.is_finite()
        || graphic.stroke_width <= 0.
        || ![b.x0, b.x1, b.y0, b.y1].iter().all(|v| v.is_finite())
    {
        return None;
    }
    Some(normalized_bounds(b))
}

/// 独立して量子化された原本の辺とgrid端点を、既存の1pt範囲で照合する。
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1.
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 所有する原本の四辺を作り、後続のテストで一辺ずつ変える。
    fn frame(page: usize, b: ParsedBounds) -> Vec<ParsedGraphicElement> {
        [
            (b.x0, b.y0, b.x1, b.y0),
            (b.x0, b.y1, b.x1, b.y1),
            (b.x0, b.y0, b.x0, b.y1),
            (b.x1, b.y0, b.x1, b.y1),
        ]
        .into_iter()
        .map(|(x0, y0, x1, y1)| ParsedGraphicElement {
            dashed: false,
            page,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 1.,
        })
        .collect()
    }

    /// 元のframeは有限で、許容範囲が重ならない距離を持つ。
    fn bounds() -> ParsedBounds {
        ParsedBounds {
            x0: 10.,
            y0: 20.,
            x1: 210.,
            y1: 70.,
        }
    }

    /// 一辺でも欠ける場合や別ページの辺を、閉じたframeの根拠へ足さない。
    #[test]
    fn every_actual_edge_on_the_same_page_is_required() {
        let b = bounds();
        let source = frame(2, b);
        assert!(closed(2, b, &source));
        assert!(!closed(1, b, &source));
        for i in 0..4 {
            let mut missing = source.clone();
            missing.remove(i);
            assert!(!closed(2, b, &missing));
            let mut wrong = source.clone();
            wrong[i].page = 3;
            assert!(!closed(2, b, &wrong));
        }
    }

    /// 短い独立線や許容端点を越える線を、全幅の外辺と見なさない。
    #[test]
    fn partial_or_displaced_lines_are_not_outer_frame_edges() {
        let b = bounds();
        let mut source = frame(0, b);
        source[1].bounds.x1 -= 10.;
        assert!(!closed(0, b, &source));
        let mut source = frame(0, b);
        source[3].bounds.x0 += 2.;
        source[3].bounds.x1 += 2.;
        assert!(!closed(0, b, &source));
        let line = ParsedGraphicElement {
            dashed: false,
            page: 0,
            bounds: ParsedBounds {
                x0: 20.,
                y0: 70.,
                x1: 100.,
                y1: 70.,
            },
            stroke_width: 1.,
        };
        assert!(!horizontal_edge(&line, 0, &b, b.y1));
    }

    /// 非有限の座標・線幅と対向辺の区別できない小さいframeは未確認のままにする。
    #[test]
    fn invalid_or_ambiguous_frames_do_not_gain_confidence() {
        let b = bounds();
        for width in [0., -1., f32::NAN, f32::INFINITY] {
            let mut source = frame(0, b);
            source[0].stroke_width = width;
            assert!(!closed(0, b, &source));
        }
        let mut source = frame(0, b);
        source[2].bounds.y0 = f32::NAN;
        assert!(!closed(0, b, &source));
        let tiny = ParsedBounds { x1: 11., ..b };
        assert!(!closed(0, tiny, &frame(0, tiny)));
    }

    /// min/maxでNaNが有限な相方へ消えても、元の未知座標を実辺として使わない。
    #[test]
    fn raw_nonfinite_coordinates_cannot_be_hidden_by_normalization() {
        let b = bounds();
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for coord in 0..4 {
                let mut source = frame(0, b);
                let edge = &mut source[1].bounds;
                *match coord {
                    0 => &mut edge.x0,
                    1 => &mut edge.x1,
                    2 => &mut edge.y0,
                    _ => &mut edge.y1,
                } = value;
                assert!(!closed(0, b, &source));
            }
        }
    }

    /// 枠の中に置いた 1 欄の子表の上下の辺は、子表の上下の行の字の下線にしない（官報 0142 の
    /// 「〔建築物に関する事項〕」の下の子表の上辺）。枠の中の独立した線は下線の候補に残す。
    #[test]
    fn edges_of_a_box_inside_another_frame_are_not_underlines() {
        let rule = |x0: f32, y0: f32, x1: f32, y1: f32| ParsedGraphicElement {
            dashed: false,
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.36,
        };
        // 上の開いた（前のページから続く）2 欄の枠。
        let parent = vec![
            rule(70., 198., 70., 549.),
            rule(425., 198., 425., 549.),
            rule(781., 198., 781., 549.),
            rule(70., 198., 781., 198.),
        ];
        let child = ParsedBounds {
            x0: 83.,
            y0: 310.,
            x1: 411.,
            y1: 367.,
        };
        let mut boxed = frame(0, child);
        boxed.push(rule(83., 338., 411., 338.));
        let underline = vec![rule(100., 420., 180., 420.)];
        let all = [parent.clone(), boxed.clone(), underline.clone()].concat();
        let rules = TableRules::new(&all, &[parent, boxed.clone(), underline.clone()]);
        let underlines = rules.page_underlines.as_ref();
        assert!(!underlines.contains(&boxed[0]));
        assert!(!underlines.contains(&boxed[1]));
        assert!(underlines.contains(&boxed[4]));
        assert!(underlines.contains(&underline[0]));
    }

    /// 枠の中で 1 行の語だけを囲む破線の囲みは、下の辺を囲んだ語の下線に残し、上の辺は上の
    /// 行の字の下線にしない（官報 1179 の「支払基金委託金」の囲みと、その上の「［同左］」）。
    #[test]
    fn lower_edge_of_a_one_line_enclosure_stays_an_underline() {
        let parent = frame(
            0,
            ParsedBounds {
                x0: 439.,
                y0: 141.,
                x1: 767.,
                y1: 221.,
            },
        );
        let enclosure = frame(
            0,
            ParsedBounds {
                x0: 478.5,
                y0: 156.6,
                x1: 538.5,
                y1: 168.6,
            },
        )
        .into_iter()
        .map(|rule| ParsedGraphicElement {
            dashed: true,
            stroke_width: 0.24,
            ..rule
        })
        .collect::<Vec<_>>();
        let all = [parent.clone(), enclosure.clone()].concat();
        let rules = TableRules::new(&all, &[parent, enclosure.clone()]);
        let underlines = rules.page_underlines.as_ref();
        assert!(underlines.contains(&enclosure[0]));
        assert!(!underlines.contains(&enclosure[1]));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]
        /// 表の移動・size・ページ番号を変えても、四辺と独立線の役割は変わらない。
        #[test]
        fn closed_frame_proof_is_covariant(x in -100_f32..100.,y in -100_f32..100.,width in 10_f32..300.,height in 10_f32..200.,page in 0_usize..10) {
            let b=ParsedBounds{x0:x,y0:y,x1:x+width,y1:y+height};let mut source=frame(page,b);
            prop_assert!(closed(page,b,&source));source.push(ParsedGraphicElement{page,bounds:ParsedBounds{x0:x+2.,y0:y+height+3.,x1:x+width-2.,y1:y+height+3.},stroke_width:1.,dashed:false});
            prop_assert!(closed(page,b,&source));prop_assert!(!horizontal_edge(source.last().unwrap(),page,&b,b.y1));
        }
    }
}
