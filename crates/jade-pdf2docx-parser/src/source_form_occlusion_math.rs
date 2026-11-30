//! f32積和を外向きの区間で覆い、相殺・融合・途中overflowでFormのclipを過小にしない。
use crate::ParsedBounds;

/// 有限f32の端点をf64に保持し、各演算の実値と丸めの候補を一緒に囲う。
#[derive(Clone, Copy)]
struct Interval {
    /// 確認済みの下端。上位精度へ変えてもf32端点自体の値は失わない。
    lower: f64,
    /// 確認済みの上端。有限のf32で囲えない演算は区間を返さない。
    upper: f64,
}

impl Interval {
    /// 呼出側で検証した有限f32を、幅のない入力区間へ移す。
    fn point(value: f32) -> Self {
        Self {
            lower: f64::from(value),
            upper: f64::from(value),
        }
    }

    /// castの二重丸めも一ULP外へ覆い、途中の非有限値を有限のclipと扱わない。
    fn outward(lower: f64, upper: f64) -> Option<Self> {
        if !lower.is_finite() || !upper.is_finite() || lower > upper {
            return None;
        }
        let lower = (lower as f32).next_down();
        let upper = (upper as f32).next_up();
        (lower.is_finite() && upper.is_finite()).then_some(Self {
            lower: f64::from(lower),
            upper: f64::from(upper),
        })
    }

    /// 正負の全端点の積を取り、融合される前の実値と非融合f32の積を共に覆う。
    fn multiply(self, other: Self) -> Option<Self> {
        let products = [
            self.lower * other.lower,
            self.lower * other.upper,
            self.upper * other.lower,
            self.upper * other.upper,
        ];
        Self::outward(
            products.iter().copied().fold(f64::INFINITY, f64::min),
            products.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    }

    /// 相殺後だけを丸めず、各段階の和の範囲を外へ広げて次の演算へ渡す。
    fn add(self, other: Self) -> Option<Self> {
        Self::outward(self.lower + other.lower, self.upper + other.upper)
    }
}

/// 二つの積とその和を、途中の丸めや融合で範囲を縮めず評価する。
fn product_sum(a: Interval, b: Interval, c: Interval, d: Interval) -> Option<Interval> {
    a.multiply(b)?.add(c.multiply(d)?)
}

/// 既存IRと同じparent×localの合成式も、各係数のf32丸めを含む区間へ展開する。
fn concatenate(parent: [f32; 6], local: [f32; 6]) -> Option<[Interval; 6]> {
    let a = parent.map(Interval::point);
    let b = local.map(Interval::point);
    Some([
        product_sum(a[0], b[0], a[2], b[1])?,
        product_sum(a[1], b[0], a[3], b[1])?,
        product_sum(a[0], b[2], a[2], b[3])?,
        product_sum(a[1], b[2], a[3], b[3])?,
        product_sum(a[0], b[4], a[2], b[5])?.add(a[4])?,
        product_sum(a[1], b[4], a[3], b[5])?.add(a[5])?,
    ])
}

/// 座標の積和も区間で進め、行列だけをf32へ丸めて十分とは扱わない。
fn transform(point: [Interval; 2], matrix: [Interval; 6]) -> Option<[Interval; 2]> {
    Some([
        product_sum(matrix[0], point[0], matrix[2], point[1])?.add(matrix[4])?,
        product_sum(matrix[1], point[0], matrix[3], point[1])?.add(matrix[5])?,
    ])
}

/// 合成後の変換と二段変換の全頂点を囲い、途中のoverflowは未知の遮蔽へ戻す。
pub(super) fn bounds(parent: [f32; 6], local: [f32; 6], bbox: [f32; 4]) -> Option<ParsedBounds> {
    if parent
        .iter()
        .chain(local.iter())
        .chain(bbox.iter())
        .any(|v| !v.is_finite())
        || crate::parser::concat_matrix(parent, local)
            .iter()
            .any(|v| !v.is_finite())
    {
        return None;
    }
    let combined = concatenate(parent, local)?;
    let parent = parent.map(Interval::point);
    let local = local.map(Interval::point);
    let mut lower = [f64::INFINITY; 2];
    let mut upper = [f64::NEG_INFINITY; 2];
    for point in [
        [bbox[0], bbox[1]],
        [bbox[2], bbox[1]],
        [bbox[2], bbox[3]],
        [bbox[0], bbox[3]],
    ] {
        let point = point.map(Interval::point);
        for transformed in [
            transform(point, combined)?,
            transform(transform(point, local)?, parent)?,
        ] {
            for axis in 0..2 {
                lower[axis] = lower[axis].min(transformed[axis].lower);
                upper[axis] = upper[axis].max(transformed[axis].upper);
            }
        }
    }
    let bounds = ParsedBounds {
        x0: (lower[0] as f32).next_down(),
        y0: (lower[1] as f32).next_down(),
        x1: (upper[0] as f32).next_up(),
        y1: (upper[1] as f32).next_up(),
    };
    [bounds.x0, bounds.y0, bounds.x1, bounds.y1]
        .iter()
        .all(|v| v.is_finite())
        .then_some(bounds)
}
