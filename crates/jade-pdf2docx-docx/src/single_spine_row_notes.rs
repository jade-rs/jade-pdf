//! 一本の本文縦線で確認した表だけ、丸める前の実線と小注記のセル所有を照合する。
use super::*;

/// 共通横線の端点と実在する縦線で確認した、丸める前の各列の内部。
pub(super) struct Columns {
    /// 同じ整数へ投影された複数実線がある場合も、その共通部分だけを使う左右端。
    bands: Vec<(f32, f32)>,
}

impl Columns {
    /// 同じ原本ページの共通横線と全内部縦線を照合し、文字から列端を推定しない。
    pub(super) fn from_rules(
        xs: &[i32],
        ys: &[i32],
        graphics: &[ParsedGraphicElement],
        page: usize,
    ) -> Option<Self> {
        if !(4..=65).contains(&xs.len())
            || !(3..=257).contains(&ys.len())
            || graphics.len() > 8192
            || xs.windows(2).any(|p| p[0] >= p[1])
            || ys.windows(2).any(|p| p[0] >= p[1])
        {
            return None;
        }
        let mut edges = vec![Vec::new(); xs.len()];
        let mut levels = BTreeSet::new();
        for graphic in graphics.iter().filter(|g| g.page == page && finite(g)) {
            let b = graphic.bounds;
            if b.y0 == b.y1
                && projects_to(b.x0, xs[0])
                && projects_to(b.x1, *xs.last()?)
                && let Some(&y) = ys.iter().find(|&&y| projects_to(b.y0, y))
            {
                edges[0].push(b.x0);
                edges[xs.len() - 1].push(b.x1);
                levels.insert(y);
            }
        }
        if levels.len() < 2 {
            return None;
        }
        for index in 1..xs.len() - 1 {
            for graphic in graphics.iter().filter(|g| g.page == page && finite(g)) {
                let b = graphic.bounds;
                if b.x0 == b.x1
                    && projects_to(b.x0, xs[index])
                    && ys
                        .windows(2)
                        .any(|band| b.y0 <= band[0] as f32 + 1. && b.y1 >= band[1] as f32 - 1.)
                {
                    edges[index].push(b.x0);
                }
            }
        }
        let mut bands = Vec::new();
        for pair in edges.windows(2) {
            let left = pair[0].iter().copied().max_by(f32::total_cmp)?;
            let right = pair[1].iter().copied().min_by(f32::total_cmp)?;
            if left >= right {
                return None;
            }
            bands.push((left, right));
        }
        Some(Self { bands })
    }

    /// 余裕幅を加えず、注記の矩形全体が実線間へ収まる場合だけ列番号を返す。
    pub(super) fn column(&self, text: &ParsedTextElement) -> Option<usize> {
        let b = text.bounds;
        if ![b.x0, b.y0, b.x1, b.y1, text.font_size]
            .into_iter()
            .all(f32::is_finite)
            || b.x0 >= b.x1
            || b.y0 >= b.y1
            || text.font_size <= 0.
        {
            return None;
        }
        self.bands
            .iter()
            .position(|&(left, right)| b.x0 >= left && b.x1 <= right)
    }
}

/// 通常数値と一意に対応し、元の列・字高・基線を確認できた小注記。
#[derive(Default)]
pub(super) struct Verified<'a> {
    /// 同じ原本要素への参照と、実線で確認した列の番号。
    entries: Vec<(&'a ParsedTextElement, usize)>,
}

impl<'a> Verified<'a> {
    /// 注記を複製せず、確認済みの同じ原本要素だけを記録する。
    pub(super) fn push(&mut self, note: &'a ParsedTextElement, column: usize) {
        self.entries.push((note, column));
    }

    /// 同じ文字列の別描画を取り違えず、確認済みの元要素の列だけを返す。
    pub(super) fn column(&self, note: &ParsedTextElement) -> Option<usize> {
        self.entries
            .iter()
            .find(|(source, _)| std::ptr::eq(*source, note))
            .map(|(_, column)| *column)
    }
}

/// 飽和変換や許容差の拡大なしで、実線が元の整数グリッドへ投影されるか確認する。
fn projects_to(value: f32, coordinate: i32) -> bool {
    value.is_finite() && f64::from(value).round() == f64::from(coordinate)
}

/// 破線や不明な座標を、小注記の列端の根拠へ追加しない。
fn finite(graphic: &ParsedGraphicElement) -> bool {
    !graphic.dashed
        && graphic.stroke_width.is_finite()
        && graphic.stroke_width >= 0.
        && [
            graphic.bounds.x0,
            graphic.bounds.y0,
            graphic.bounds.x1,
            graphic.bounds.y1,
        ]
        .into_iter()
        .all(f32::is_finite)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 原本の小数端点を持つ横線二本・本文線一本・見出し線一本を作る。
    fn rules(
        edge: f32,
        dx: f32,
        dy: f32,
        scale: f32,
    ) -> (Vec<i32>, Vec<i32>, Vec<ParsedGraphicElement>) {
        let source_xs = [51.24, 103.56, edge, 215.7];
        let xs = source_xs.map(|x| (x * scale + dx).round() as i32).to_vec();
        let ys = [0., 70., 100.]
            .map(|y| (y * scale + dy).round() as i32)
            .to_vec();
        let graphic = |x0, y0, x1, y1| ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x0 * scale + dx,
                y0: y0 * scale + dy,
                x1: x1 * scale + dx,
                y1: y1 * scale + dy,
            },
            stroke_width: 0.5 * scale,
            dashed: false,
        };
        let graphics = vec![
            graphic(51.24, 70., 215.7, 70.),
            graphic(51.24, 100., 215.7, 100.),
            graphic(103.56, 0., 103.56, 100.),
            graphic(edge, 70., edge, 100.),
        ];
        (xs, ys, graphics)
    }

    /// 内容だけでなく、有限な実測矩形を持つ小注記を作る。
    fn note(right: f32) -> ParsedTextElement {
        ParsedTextElement {
            source_background: None,
            baseline_y: Some(60.),
            page: 0,
            bounds: ParsedBounds {
                x0: 164.28,
                y0: 60.,
                x1: right,
                y1: 64.74,
            },
            font_size: 4.74,
            font_weight: None,
            fill_stroke_width: None,
            font_name: None,
            fill_color: None,
            text: "10)".into(),
        }
    }

    /// 整数の端より外でも実線内なら所有し、実線を越える矩形には余裕幅を加えない。
    #[test]
    fn fractional_column_ownership_uses_the_actual_rule_without_padding() {
        let (xs, ys, graphics) = rules(171.48, 0., 0., 1.);
        let columns = Columns::from_rules(&xs, &ys, &graphics, 0).unwrap();
        assert_eq!(columns.column(&note(171.39)), Some(1));
        assert_eq!(columns.column(&note(171.49)), None);
        let mut invalid = note(171.39);
        invalid.bounds.x1 = f32::NAN;
        assert_eq!(columns.column(&invalid), None);
    }

    /// 同じ高さの二重描画、内部線の欠落、別ページの線だけでは列端を証明しない。
    #[test]
    fn source_columns_require_independent_levels_all_edges_and_the_same_page() {
        let (xs, ys, graphics) = rules(171.48, 0., 0., 1.);
        assert!(Columns::from_rules(&xs, &ys, &graphics, 1).is_none());
        let mut duplicate = graphics.clone();
        duplicate[1] = duplicate[0].clone();
        assert!(Columns::from_rules(&xs, &ys, &duplicate, 0).is_none());
        assert!(Columns::from_rules(&xs, &ys, &graphics[..3], 0).is_none());
    }

    /// 同じ整数へ潰れる異なる実線がある場合、両方の内側だけを使う。
    #[test]
    fn collapsed_source_edges_use_their_conservative_intersection() {
        let (xs, ys, mut graphics) = rules(171.48, 0., 0., 1.);
        let mut extra = graphics[3].clone();
        extra.bounds.x0 = 171.12;
        extra.bounds.x1 = 171.12;
        graphics.push(extra);
        let columns = Columns::from_rules(&xs, &ys, &graphics, 0).unwrap();
        assert_eq!(columns.column(&note(171.39)), None);
        assert_eq!(columns.column(&note(171.1)), Some(1));
    }

    /// 同じ文字列・座標でも別描画を取り違えず、確認した元の参照だけを返す。
    #[test]
    fn verified_notes_keep_source_identity_through_nested_references() {
        let original = note(171.39);
        let copied = original.clone();
        let references = [&original];
        let mut verified = Verified::default();
        for note in &references {
            verified.push(note, 1);
        }
        assert_eq!(verified.column(&original), Some(1));
        assert_eq!(verified.column(&copied), None);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]
        /// 移動・拡大・小数端点が変わっても、実線内の注記だけを同じ列へ対応させる。
        #[test]
        fn unrounded_note_ownership_survives_source_transforms(fraction in 10u8..=49, dx in 0u8..=20, dy in 0u8..=20, scale in 1u8..=2) {
            let edge = 171. + f32::from(fraction) / 100.;
            let (dx, dy, scale) = (f32::from(dx), f32::from(dy), f32::from(scale));
            let (xs, ys, graphics) = rules(edge, dx, dy, scale);
            let columns = Columns::from_rules(&xs, &ys, &graphics, 0).unwrap();
            let mut inside = note(edge - 0.01);
            inside.bounds.x0 = inside.bounds.x0 * scale + dx;
            inside.bounds.x1 = inside.bounds.x1 * scale + dx;
            inside.bounds.y0 = inside.bounds.y0 * scale + dy;
            inside.bounds.y1 = inside.bounds.y1 * scale + dy;
            inside.font_size *= scale;
            prop_assert_eq!(columns.column(&inside), Some(1));
            inside.bounds.x1 = (edge + 0.01) * scale + dx;
            prop_assert_eq!(columns.column(&inside), None);
        }
    }
}
