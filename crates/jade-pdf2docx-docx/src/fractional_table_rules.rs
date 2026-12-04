//! セル所有を決めた整数gridと、寸法へ渡す一意な原本小数座標を区別する。
use super::*;

/// 既存gridの各境界へ一意に対応する、上書きしていない原本罫線座標。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Grid {
    /// 左から右への原本縦罫線座標。
    pub(super) xs: Vec<f32>,
    /// 下から上への原本横罫線座標。
    pub(super) ys: Vec<f32>,
    /// 右の全高枠と左の見出し罫線から、疎な本文の列を照合した表。
    pub(super) right_framed_body: bool,
}

/// 整数座標も含め、原本の罫線中心を一意に確認したgridを返す。
pub(super) fn physical_grid(
    graphics: &[ParsedGraphicElement],
    xs: &[i32],
    ys: &[i32],
    page: Option<usize>,
) -> Option<Grid> {
    let x = edges(graphics, xs, ys, true, page)?;
    let y = edges(graphics, ys, xs, false, page)?;
    for axis in [&x, &y] {
        let start = f64::from(axis[0]);
        if (f64::from(*axis.last()?) - start) * 20. > f64::from(i32::MAX)
            || axis.windows(2).any(|p| {
                ((f64::from(p[1]) - start) * 20.).round()
                    <= ((f64::from(p[0]) - start) * 20.).round()
            })
        {
            return None;
        }
    }
    Some(Grid {
        xs: x,
        ys: y,
        right_framed_body: false,
    })
}

#[cfg(test)]
thread_local! {
    /// 原本線分を照合するループで訪問した要素数。
    static RULE_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 同じページの既存連結成分内で、各整数境界の原本軸座標をただ一つ照合する。
fn edges(
    graphics: &[ParsedGraphicElement],
    keys: &[i32],
    cross: &[i32],
    vertical: bool,
    page: Option<usize>,
) -> Option<Vec<f32>> {
    let lo = *cross.first()? as f32;
    let hi = *cross.last()? as f32;
    if keys.len() < 2 || lo >= hi || keys.windows(2).any(|pair| pair[0] >= pair[1]) {
        return None;
    }
    // 入力は有限値に限定されるため、NaNのslotは原本未確認の境界を表す。
    let mut values = vec![f32::NAN; keys.len()];
    for g in graphics {
        #[cfg(test)]
        RULE_VISITS.with(|visits| visits.set(visits.get() + 1));
        if page.is_some_and(|page| g.page != page) {
            continue;
        }
        let b = g.bounds;
        if ![b.x0, b.y0, b.x1, b.y1, g.stroke_width]
            .iter()
            .all(|v| v.is_finite())
            || g.stroke_width <= 0.
        {
            continue;
        }
        let (fixed, end, start, stop) = if vertical {
            (b.x0, b.x1, b.y0, b.y1)
        } else {
            (b.y0, b.y1, b.x0, b.x1)
        };
        if fixed != end || start.max(stop) <= lo || start.min(stop) >= hi {
            continue;
        }
        let Ok(key) = i32::try_from(fixed.round() as i64) else {
            continue;
        };
        let Ok(index) = keys.binary_search(&key) else {
            continue;
        };
        let value = &mut values[index];
        if !value.is_nan() && *value != fixed {
            return None;
        }
        *value = fixed;
    }
    values
        .windows(2)
        .all(|p| p[1] > p[0] && f64::from(p[1]) - f64::from(p[0]) <= f64::from(i32::MAX) / 20.)
        .then_some(values)
}

impl Grid {
    /// 整数gridから各軸の原本座標がずれる場合だけ、小数配置を検討する。
    pub(super) fn differs_from_projection(&self, xs: &[i32], ys: &[i32]) -> bool {
        self.xs.iter().zip(xs).any(|(a, b)| *a != *b as f32)
            || self.ys.iter().zip(ys).any(|(a, b)| *a != *b as f32)
    }

    /// 原本の表矩形を返し、Word配置も整数キーから独立させる。
    pub(super) fn bounds(&self) -> ParsedBounds {
        ParsedBounds {
            x0: self.xs[0],
            x1: *self.xs.last().unwrap(),
            y0: self.ys[0],
            y1: *self.ys.last().unwrap(),
        }
    }

    /// 最初の境界からの累積twipを丸め、列の合計幅へ丸め誤差を蓄積しない。
    pub(super) fn widths(&self) -> Vec<usize> {
        let left = f64::from(self.xs[0]);
        self.xs
            .windows(2)
            .map(|p| {
                (((f64::from(p[1]) - left) * 20.).round()
                    - ((f64::from(p[0]) - left) * 20.).round()) as usize
            })
            .collect()
    }

    /// 原本上端からの累積高へ既存の薄罫線補正を配分し、一度だけtwipへ丸める。
    pub(super) fn heights(&self, extra: f32) -> Option<Vec<f32>> {
        if !extra.is_finite() || extra < 0. {
            return None;
        }
        let top = f64::from(*self.ys.last()?);
        let count = self.ys.len() - 1;
        self.ys
            .windows(2)
            .rev()
            .enumerate()
            .map(|(i, p)| {
                let start = ((top - f64::from(p[1]) + f64::from(extra) * i as f64 / count as f64)
                    * 20.)
                    .round();
                let end = ((top - f64::from(p[0])
                    + f64::from(extra) * (i + 1) as f64 / count as f64)
                    * 20.)
                    .round();
                let height = end - start;
                (height > 0. && height <= f64::from(i32::MAX)).then_some(height as f32)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 一意な原本境界の精密化を、既存の本文への挿入順へ逆流させない。
    #[test]
    fn fractional_dimensions_do_not_move_body_flow_anchors() {
        let mut graphics = Vec::new();
        for x in [20.25, 60.75, 100.25] {
            graphics.push(ParsedGraphicElement {
                dashed: false,
                page: 0,
                bounds: ParsedBounds {
                    x0: x,
                    x1: x,
                    y0: 30.25,
                    y1: 90.25,
                },
                stroke_width: 0.5,
            });
        }
        for y in [30.25, 60.75, 90.25] {
            graphics.push(ParsedGraphicElement {
                dashed: false,
                page: 0,
                bounds: ParsedBounds {
                    x0: 20.25,
                    x1: 100.25,
                    y0: y,
                    y1: y,
                },
                stroke_width: 0.5,
            });
        }
        let text = |value: &str, x, y| ParsedTextElement {
            page: 0,
            text: value.into(),
            font_name: Some("Helvetica".into()),
            font_size: 10.,
            font_weight: Some(400),
            fill_color: None,
            fill_stroke_width: None,
            source_background: None,
            baseline_y: Some(y),
            bounds: ParsedBounds {
                x0: x,
                x1: x + 10.,
                y0: y,
                y1: y + 10.,
            },
        };
        let parsed = ParsedDocument {
            path: "owned-fractional-flow.pdf".into(),
            byte_len: 1,
            header: "%PDF-1.7".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![ParsedPage {
                page_number: 0,
                width: 200.,
                height: 200.,
                rotation: 0,
            }],
            graphics,
            source_diagonals: Vec::new(),
            source_table_header_rows: Vec::new(),
            text_elements: vec![text("A", 30., 75.), text("B", 70., 45.)],
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            quality: Default::default(),
        };
        let view = table_rule_topology::page(&parsed, 0);
        let table = infer_positioned_table_from_graphics(&parsed, 0, &view).unwrap();
        assert_eq!(
            table.bounds,
            ParsedBounds {
                x0: 20.,
                x1: 100.,
                y0: 30.,
                y1: 90.
            },
            "fractional geometry must not splice a floating table into a source body paragraph"
        );
        assert_eq!(
            positioned_table_layout_bounds(&table),
            ParsedBounds {
                x0: 20.25,
                x1: 100.25,
                y0: 30.25,
                y1: 90.25
            }
        );
        assert_eq!(
            table.source_rule_grid.unwrap().bounds(),
            ParsedBounds {
                x0: 20.25,
                x1: 100.25,
                y0: 30.25,
                y1: 90.25
            }
        );
    }

    /// 端点の丸めが同じtwipへ潰れるほど細い領域をWordセル幅へ渡さない。
    #[test]
    fn sub_twip_or_unresolved_grid_uses_fallback() {
        let line = |x| ParsedGraphicElement {
            dashed: false,
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                x1: x,
                y0: 10.,
                y1: 20.,
            },
            stroke_width: 1.,
        };
        let mut graphics = vec![line(0.4999), line(0.5001)];
        for y in [10., 20.] {
            graphics.push(ParsedGraphicElement {
                dashed: false,
                page: 0,
                bounds: ParsedBounds {
                    x0: 0.,
                    x1: 1.,
                    y0: y,
                    y1: y,
                },
                stroke_width: 1.,
            });
        }
        assert!(physical_grid(&graphics, &[0, 1], &[10, 20], None).is_none());
        assert!(physical_grid(&[], &[0, 20], &[10, 20], None).is_none());
    }

    /// 格子の各境界を確認するとき、原本の全罫線を軸ごとに一度だけ走査する。
    #[test]
    fn dense_grid_scans_source_rules_only_once_per_axis() {
        let xs = (0..240).map(|x| x * 3).collect::<Vec<_>>();
        let ys = (0..260).map(|y| y * 4).collect::<Vec<_>>();
        let horizontal = ys.iter().map(|y| ParsedBounds {
            x0: 0.,
            y0: *y as f32 + 0.25,
            x1: *xs.last().unwrap() as f32,
            y1: *y as f32 + 0.25,
        });
        let vertical = xs.iter().map(|x| ParsedBounds {
            x0: *x as f32 + 0.25,
            y0: 0.,
            x1: *x as f32 + 0.25,
            y1: *ys.last().unwrap() as f32,
        });
        let graphics = horizontal
            .chain(vertical)
            .map(|bounds| ParsedGraphicElement {
                dashed: false,
                page: 0,
                bounds,
                stroke_width: 0.5,
            })
            .collect::<Vec<_>>();
        RULE_VISITS.with(|visits| visits.set(0));
        let grid = physical_grid(&graphics, &xs, &ys, Some(0)).unwrap();
        assert_eq!(
            grid.xs,
            xs.iter().map(|x| *x as f32 + 0.25).collect::<Vec<_>>()
        );
        assert_eq!(
            grid.ys,
            ys.iter().map(|y| *y as f32 + 0.25).collect::<Vec<_>>()
        );
        assert_eq!(RULE_VISITS.with(std::cell::Cell::get), 2 * graphics.len());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]
        /// 累積境界の丸めで、各列端と全幅の誤差を半twip以内へ保つ。
        #[test]
        fn cumulative_widths_preserve_each_source_endpoint(gaps in proptest::collection::vec(105u16..999,1..20), offset in -100i16..100) {
            let mut xs=vec![f32::from(offset)/10.];
            for gap in gaps {xs.push(xs.last().unwrap()+f32::from(gap)/100.);}
            let grid=Grid {xs,ys:vec![0.,10.],right_framed_body:false};
            let mut actual=0usize;
            for (width,edge) in grid.widths().into_iter().zip(grid.xs.iter().skip(1)) {
                prop_assert!(width>0);actual+=width;
                let expected=(f64::from(*edge)-f64::from(grid.xs[0]))*20.;
                prop_assert!((actual as f64-expected).abs()<=0.50001);
            }
            let heights=grid.heights(0.).unwrap();prop_assert_eq!(heights,vec![200.]);
        }
    }
}
