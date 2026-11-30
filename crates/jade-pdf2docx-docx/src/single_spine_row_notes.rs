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
