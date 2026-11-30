//! 元のグラフがclip端に触れるとき、塗りと線の支持範囲を別々に切り抜く。
use super::{Path, SourceChartCommand as Command};
use crate::{
    decode::DecodeBudget,
    form_clip::{Clip, Point},
};

/// 直線だけの一輪郭を検証済みの凸領域で切り抜く。
pub(super) fn fill(
    budget: &DecodeBudget,
    commands: &[Command],
    page: &Clip,
    clip: Option<&Clip>,
) -> Option<Option<Path>> {
    let mut polygon = budget.metadata_vector(commands.len())?;
    for command in commands {
        match command {
            Command::Move(p) | Command::Line(p) => polygon.push(p.map(f64::from)),
            Command::Close => {}
            Command::Cubic(_) => return Some(None),
        }
    }
    if polygon.first() == polygon.last() {
        polygon.pop();
    }
    let mut polygon = page.clip_polygon(budget, polygon)?;
    if let Some(clip) = clip {
        polygon = clip.clip_polygon(budget, polygon)?;
    }
    if polygon.len() < 3 {
        return Some(None);
    }
    let mut path = Path::default();
    for (i, point) in polygon.into_iter().enumerate() {
        let point = point.map(|v| v as f32);
        path.push(
            budget,
            if i == 0 {
                Command::Move(point)
            } else {
                Command::Line(point)
            },
        )?;
    }
    path.push(budget, Command::Close)?;
    Some((!path.invalid).then_some(path))
}

/// 線幅の余裕をクリップから差し引き、外へ描画しない直線区間を保持する。
pub(super) fn stroke(
    budget: &DecodeBudget,
    commands: &[Command],
    page: &Clip,
    clip: Option<&Clip>,
    pad: f32,
) -> Option<Option<Path>> {
    let Some(mut r) = page.axis_aligned_rectangle() else {
        return Some(None);
    };
    if let Some(clip) = clip {
        let Some(other) = clip.axis_aligned_rectangle() else {
            return Some(None);
        };
        r = [
            r[0].max(other[0]),
            r[1].max(other[1]),
            r[2].min(other[2]),
            r[3].min(other[3]),
        ];
    }
    let pad = f64::from(pad);
    let r = [r[0] + pad, r[1] + pad, r[2] - pad, r[3] - pad];
    if r[0] >= r[2] || r[1] >= r[3] {
        return Some(None);
    }
    let mut path = Path::default();
    let mut first = None;
    let mut current = None;
    let mut last = None;
    for command in commands {
        let next = match *command {
            Command::Move(p) => {
                first = Some(p);
                current = Some(p);
                last = None;
                continue;
            }
            Command::Line(p) => Some(p),
            Command::Close => first,
            Command::Cubic(_) => return Some(None),
        };
        if let Some((a, b)) = current.zip(next).and_then(|(a, b)| segment(a, b, r)) {
            if last != Some(a) {
                path.push(budget, Command::Move(a))?;
            }
            path.push(budget, Command::Line(b))?;
            last = Some(b);
        } else {
            last = None;
        }
        current = next;
    }
    Some((!path.invalid && path.commands.len() >= 2).then_some(path))
}

/// 直線パラメータと矩形の各半平面の交差を計算する。
fn segment(start: [f32; 2], end: [f32; 2], r: [f64; 4]) -> Option<([f32; 2], [f32; 2])> {
    let a: Point = start.map(f64::from);
    let b: Point = end.map(f64::from);
    let delta = [b[0] - a[0], b[1] - a[1]];
    let mut low = 0_f64;
    let mut high = 1_f64;
    for axis in 0..2 {
        if delta[axis] == 0. {
            if a[axis] < r[axis] || a[axis] > r[axis + 2] {
                return None;
            }
        } else {
            let l = (r[axis] - a[axis]) / delta[axis];
            let h = (r[axis + 2] - a[axis]) / delta[axis];
            low = low.max(l.min(h));
            high = high.min(l.max(h));
        }
    }
    (low < high).then(|| {
        let at = |t| [(a[0] + delta[0] * t) as f32, (a[1] + delta[1] * t) as f32];
        (at(low), at(high))
    })
}
