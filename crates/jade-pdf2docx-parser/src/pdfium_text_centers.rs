//! Pdfium の文字の中心を、文字順を保った矩形検索に使う。
use pdfium_render::prelude::PdfPageTextChars;

/// Pdfium の文字 index とユーザー空間の中心座標。
struct Center {
    /// Pdfium がページに割り当てた文字順。
    index: u32,
    /// 中心の x 座標。
    x: f32,
    /// 中心の y 座標。
    y: f32,
}

/// ページの文字矩形の中心。
pub(crate) struct PageCenters {
    /// 一般のページでは y 座標の順に並んだ文字の中心。
    points: Vec<Center>,
    /// 非有限の y 座標があるページでは従来どおり全候補を調べる。
    sorted: bool,
}

impl PageCenters {
    /// 文字矩形の中心を一度だけ求め、同じページの分割と復元で使う。
    pub(crate) fn new(characters: &PdfPageTextChars<'_>) -> Self {
        Self::from_centers(characters.iter().map(|character| {
            character.loose_bounds().ok().map(|bounds| {
                (
                    (bounds.left().value + bounds.right().value) / 2.0,
                    (bounds.bottom().value + bounds.top().value) / 2.0,
                )
            })
        }))
    }

    /// 呼び出し元が受け取った Pdfium の文字順に中心を記録する。
    fn from_centers(centers: impl Iterator<Item = Option<(f32, f32)>>) -> Self {
        let mut points = centers
            .enumerate()
            .filter_map(|(index, point)| {
                let (x, y) = point?;
                Some(Center {
                    index: index as u32,
                    x,
                    y,
                })
            })
            .collect::<Vec<_>>();
        let sorted = points.iter().all(|point| point.y.is_finite());
        if sorted {
            points.sort_unstable_by(|a, b| a.y.total_cmp(&b.y));
        }
        Self { points, sorted }
    }

    /// 矩形の上下端を含め、その高さに入る中心の範囲を探す。
    fn candidates(&self, bottom: f32, top: f32) -> &[Center] {
        if !self.sorted || bottom.is_nan() || top.is_nan() {
            return &self.points;
        }
        let first = self.points.partition_point(|point| point.y < bottom);
        let tail = &self.points[first..];
        &tail[..tail.partition_point(|point| point.y <= top)]
    }

    /// 矩形の中の文字 index を Pdfium の文字順で返す。
    pub(super) fn indices(&self, left: f32, bottom: f32, right: f32, top: f32) -> Vec<u32> {
        let mut indices = self
            .candidates(bottom, top)
            .iter()
            .filter(|center| {
                !(center.x < left || center.x > right || center.y < bottom || center.y > top)
            })
            .map(|center| center.index)
            .collect::<Vec<_>>();
        indices.sort_unstable();
        indices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 狭い矩形は交わる高さだけを調べ、同じ高さや逆方向の配置でも文字順に返す。
    #[test]
    fn a_narrow_rectangle_limits_candidates_and_preserves_text_order() {
        let points = PageCenters::from_centers(
            [
                Some((20.0, 41.0)),
                Some((20.0, 90.0)),
                None,
                Some((11.0, 39.0)),
                Some((20.0, 1.0)),
                Some((8.0, 40.0)),
            ]
            .into_iter(),
        );
        assert_eq!(points.candidates(39.0, 41.0).len(), 3);
        assert_eq!(points.indices(10.0, 39.0, 20.0, 41.0), [0, 3]);
    }

    /// SDK が非有限値を返したページでも、従来の矩形比較で残る文字を保持する。
    #[test]
    fn nonfinite_centers_keep_the_original_rectangle_comparisons() {
        let points = PageCenters::from_centers(
            [
                Some((15.0, 80.0)),
                Some((12.0, f32::NAN)),
                Some((f32::NAN, 40.0)),
                Some((12.0, f32::INFINITY)),
                Some((12.0, 40.0)),
            ]
            .into_iter(),
        );
        assert_eq!(points.indices(10.0, 39.0, 20.0, 41.0), [1, 2, 4]);
        assert_eq!(
            points.indices(10.0, f32::NEG_INFINITY, 20.0, f32::INFINITY),
            [0, 1, 2, 3, 4]
        );
    }
}
