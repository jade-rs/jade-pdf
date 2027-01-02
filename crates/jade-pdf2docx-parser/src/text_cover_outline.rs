//! 塗りと切り抜きの輪郭を線分で持ち、文字の枠が内側に収まるかを調べる。
use crate::{ParsedBounds, parser::transform_point};

/// 曲線1本を分ける線分の数。
const CURVE_STEPS: u8 = 16;
/// 一つのpathで使う線分の上限。多いpathは、絵や地図の一部とみなす。
const MAX_EDGES: usize = 4_096;

/// ページ座標の閉じた輪郭。
#[derive(Clone)]
pub(crate) struct Outline {
    /// 始点と終点の座標を並べた線分。
    edges: Vec<[f32; 4]>,
    /// 内側を偶奇規則で決めるか。
    even_odd: bool,
}

impl Outline {
    /// 矩形のどこも輪郭の外に出ないか。線分が矩形に触れなければ、内外は矩形の中で変わらない。
    pub(crate) fn contains(&self, bounds: ParsedBounds) -> bool {
        let x = f32::midpoint(bounds.x0, bounds.x1);
        let y = f32::midpoint(bounds.y0, bounds.y1);
        let mut winding = 0_i32;
        for &edge in &self.edges {
            if touches(edge, bounds) {
                return false;
            }
            let [x0, y0, x1, y1] = edge;
            if (y0 <= y) != (y1 <= y) && x0 + (y - y0) / (y1 - y0) * (x1 - x0) > x {
                winding += if y1 > y0 { 1 } else { -1 };
            }
        }
        if self.even_odd {
            winding % 2 != 0
        } else {
            winding != 0
        }
    }

    /// 輪郭に外接する矩形を返す。
    pub(crate) fn bounds(&self) -> ParsedBounds {
        let mut bounds = ParsedBounds {
            x0: f32::INFINITY,
            y0: f32::INFINITY,
            x1: f32::NEG_INFINITY,
            y1: f32::NEG_INFINITY,
        };
        for &[x, y, _, _] in &self.edges {
            bounds.x0 = bounds.x0.min(x);
            bounds.y0 = bounds.y0.min(y);
            bounds.x1 = bounds.x1.max(x);
            bounds.y1 = bounds.y1.max(y);
        }
        bounds
    }

    /// 内側の決め方だけを変える。
    pub(crate) fn with_rule(self, even_odd: bool) -> Self {
        Self { even_odd, ..self }
    }

    /// 線分の数を返す。
    pub(crate) fn len(&self) -> usize {
        self.edges.len()
    }
}

/// 線分の一部が、矩形の中か縁にあるか。
fn touches([x0, y0, x1, y1]: [f32; 4], bounds: ParsedBounds) -> bool {
    let (mut enter, mut leave) = (0.0_f32, 1.0_f32);
    for (start, delta, low, high) in [
        (x0, x1 - x0, bounds.x0, bounds.x1),
        (y0, y1 - y0, bounds.y0, bounds.y1),
    ] {
        if delta == 0.0 {
            if start < low || start > high {
                return false;
            }
            continue;
        }
        let (a, b) = ((low - start) / delta, (high - start) / delta);
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    enter <= leave
}

/// pathを組み立てる命令から、ページ座標の輪郭を作る。
#[derive(Default)]
pub(crate) struct Builder {
    /// 完成した線分。
    edges: Vec<[f32; 4]>,
    /// 現在のsubpathの始点。
    start: Option<[f32; 2]>,
    /// 現在の点。
    current: Option<[f32; 2]>,
    /// 輪郭を正しく追えなくなったか。
    broken: bool,
}

impl Builder {
    /// 前のsubpathを閉じ、新しい始点へ移る。
    pub(crate) fn move_to(&mut self, matrix: [f32; 6], [x, y]: [f32; 2]) {
        self.close();
        let (x, y) = transform_point(matrix, x, y);
        self.broken |= !(x.is_finite() && y.is_finite());
        self.start = Some([x, y]);
        self.current = self.start;
    }

    /// 現在の点から直線を引く。
    pub(crate) fn line_to(&mut self, matrix: [f32; 6], [x, y]: [f32; 2]) {
        let (x, y) = transform_point(matrix, x, y);
        self.push([x, y]);
    }

    /// 現在の点から三次曲線を引く。始点側の制御点がなければ現在の点を使う。
    pub(crate) fn curve_to(
        &mut self,
        matrix: [f32; 6],
        first: Option<[f32; 2]>,
        second: [f32; 2],
        end: [f32; 2],
    ) {
        let Some(from) = self.current else {
            self.broken = true;
            return;
        };
        let point = |[x, y]: [f32; 2]| {
            let (x, y) = transform_point(matrix, x, y);
            [x, y]
        };
        let (first, second, end) = (first.map_or(from, point), point(second), point(end));
        for step in 1..CURVE_STEPS {
            let t = f32::from(step) / f32::from(CURVE_STEPS);
            let s = 1.0 - t;
            self.push([0, 1].map(|axis| {
                s * s * s * from[axis]
                    + 3.0 * s * s * t * first[axis]
                    + 3.0 * s * t * t * second[axis]
                    + t * t * t * end[axis]
            }));
        }
        self.push(end);
    }

    /// 矩形を一つのsubpathとして加える。
    pub(crate) fn rectangle(&mut self, matrix: [f32; 6], [x, y, width, height]: [f32; 4]) {
        self.move_to(matrix, [x, y]);
        self.line_to(matrix, [x + width, y]);
        self.line_to(matrix, [x + width, y + height]);
        self.line_to(matrix, [x, y + height]);
        self.close();
    }

    /// 現在のsubpathを始点まで閉じる。
    pub(crate) fn close(&mut self) {
        if let Some(start) = self.start
            && self.current != Some(start)
        {
            self.push(start);
        }
    }

    /// 全てのsubpathを閉じた輪郭を取り出し、次のpathに備えて空にする。
    pub(crate) fn finish(&mut self, even_odd: bool) -> Option<Outline> {
        self.close();
        let Self { edges, broken, .. } = std::mem::take(self);
        (!broken && !edges.is_empty()).then_some(Outline { edges, even_odd })
    }

    /// 現在の点から線分を加える。
    fn push(&mut self, [x, y]: [f32; 2]) {
        let Some([x0, y0]) = self.current else {
            self.broken = true;
            return;
        };
        if self.edges.len() >= MAX_EDGES || !(x.is_finite() && y.is_finite()) {
            self.broken = true;
            return;
        }
        self.edges.push([x0, y0, x, y]);
        self.current = Some([x, y]);
    }
}
