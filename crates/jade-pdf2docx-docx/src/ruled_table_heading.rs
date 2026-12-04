//! 行間を共有する表見出しを、実罫線内の編集可能なフレームへ配置する。
use jade_pdf2docx_parser::{ParsedBounds, ParsedGraphicElement, ParsedTextElement};

/// 下の明細行と原本の罫線で区切られた見出し。
pub(super) struct Band(ParsedBounds);

impl Band {
    /// 全幅の横罫線、明細まで届く右端の縦罫線、見出し内の短い列罫線を照合する。
    pub(super) fn detect(graphics: &[ParsedGraphicElement], width: f32) -> Option<Self> {
        if graphics.len() < 14 {
            return None;
        }
        let rules = || {
            graphics
                .iter()
                .filter(|rule| !rule.dashed && (0.25..=2.).contains(&rule.stroke_width))
                .map(|rule| rule.bounds)
        };
        let mut rails = rules()
            .filter(|b| {
                b.y0 == b.y1
                    && b.y0.is_finite()
                    && b.x0 >= 0.
                    && b.x1 <= width
                    && b.x1 - b.x0 > width * 0.62
            })
            .collect::<Vec<_>>();
        if rails.len() < 5 {
            return None;
        }
        rails.sort_unstable_by(|a, b| b.y0.total_cmp(&a.y0));
        let top = *rails.first()?;
        rails.retain(|b| (b.x0 - top.x0).abs() <= 1. && (b.x1 - top.x1).abs() <= 1.);
        let [_, header_bottom, middle @ .., body_bottom] = rails.as_slice() else {
            return None;
        };
        if middle.len() < 2
            || !(32. ..=90.).contains(&(top.y0 - header_bottom.y0))
            || header_bottom.y0 - body_bottom.y0 < 150.
        {
            return None;
        }

        let body_edges = || {
            rules().filter(|b| {
                b.x0 == b.x1 && (b.y0 - body_bottom.y0).abs() <= 1. && (b.y1 - top.y0).abs() <= 1.
            })
        };
        if !body_edges().any(|b| (b.x0 - top.x1).abs() <= 1.) {
            return None;
        }
        let right_column = body_edges().find(|b| (40. ..=120.).contains(&(top.x1 - b.x0)))?;

        let partial_stems = rules().filter(|b| {
            b.x0 == b.x1
                && top.x0 + 1. < b.x0
                && b.x0 < right_column.x0 - 1.
                && (b.y0 - header_bottom.y0).abs() <= 1.
                && (4. ..=22.).contains(&(top.y0 - b.y1))
                && rules().any(|divider| {
                    divider.y0 == divider.y1
                        && (divider.y0 - b.y1).abs() <= 1.
                        && divider.x0 < b.x0
                        && b.x0 < divider.x1
                        && divider.x1 - divider.x0 < top.x1 - top.x0
                })
        });
        let mut columns = partial_stems.map(|b| b.x0).collect::<Vec<_>>();
        columns.sort_unstable_by(f32::total_cmp);
        columns.dedup_by(|a, b| (*a - *b).abs() <= 1.);
        (columns.len() >= 6).then_some(Self(ParsedBounds {
            y0: header_bottom.y0,
            y1: top.y0,
            ..top
        }))
    }

    /// 原本の枠内に入る見出しだけを、文字の実基線で配置する。
    pub(super) fn anchor(&self, text: &ParsedTextElement) -> Option<ParsedBounds> {
        let bounds = text.bounds;
        let baseline = text.baseline_y?;
        let frame = self.0;
        ((4. ..=18.).contains(&text.font_size)
            && [bounds.x0, bounds.x1, bounds.y0, bounds.y1, baseline]
                .into_iter()
                .all(f32::is_finite)
            && frame.x0 <= bounds.x0
            && bounds.x0 < bounds.x1
            && bounds.x1 <= frame.x1
            && frame.y0 < baseline
            && baseline < frame.y1
            && bounds.y1 <= frame.y1 + 0.5
            && (bounds.y0 - baseline).abs() <= text.font_size * 0.5)
            .then_some(ParsedBounds {
                y0: baseline,
                ..bounds
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.8,
            dashed: false,
        }
    }

    #[test]
    fn heading_frames_require_joined_header_and_body_rules() {
        let mut rules: Vec<_> = [770., 713., 385., 190., 45.]
            .into_iter()
            .map(|y| rule(70., y, 550., y))
            .collect();
        rules.extend([
            rule(472., 44.7, 472., 769.6),
            rule(549.6, 44.7, 549.6, 769.6),
            rule(70., 759., 322., 759.),
            rule(325., 759., 472., 759.),
        ]);
        rules.extend(
            [112., 154., 196., 239., 281., 373., 422.]
                .into_iter()
                .map(|x| rule(x, 712.6, x, 758.6)),
        );
        let band = Band::detect(&rules, 596.).unwrap();
        let mut heading = ParsedTextElement {
            page: 0,
            text: "分類".into(),
            baseline_y: Some(760.8),
            bounds: ParsedBounds {
                x0: 154.,
                y0: 760.8,
                x1: 173.,
                y1: 770.3,
            },
            font_size: 9.5,
            font_name: None,
            font_weight: None,
            fill_color: None,
            fill_stroke_width: None,
            source_background: None,
        };
        assert_eq!(band.anchor(&heading), Some(heading.bounds));
        heading.baseline_y = Some(771.);
        assert!(band.anchor(&heading).is_none());

        rules[6].bounds.y0 = 715.;
        assert!(Band::detect(&rules, 596.).is_none());
    }
}
