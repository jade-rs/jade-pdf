//! 原本の点線を直線区間に展開し、切抜き後も元の点の間隔を保つ。
use super::{Path, SourceChartCommand as Command};
use crate::{
    decode::DecodeBudget,
    syntax::{Lexer, Token},
};

/// 位相0の二要素パターンだけを検証し、塗る長さと空白の長さを返す。
pub(super) fn pair(raw: &[u8]) -> Option<[f32; 2]> {
    let mut lexer = Lexer {
        bytes: raw,
        cursor: 0,
    };
    if !matches!(lexer.next()?, Token::Open(false)) {
        return None;
    }
    let mut length = || {
        let Token::Word(word) = lexer.next()? else {
            return None;
        };
        crate::syntax::number_word(word).filter(|n| n.is_finite() && *n > 0.)
    };
    let pair = [length()?, length()?];
    (matches!(lexer.next()?, Token::Close(false)) && lexer.next().is_none()).then_some(pair)
}

/// 一輪郭の折れ線で、点線の位相を各頂点をまたいで引き継ぐ。
pub(super) fn expand(
    budget: &DecodeBudget,
    commands: &[Command],
    lengths: [f64; 2],
) -> Option<Option<Path>> {
    let [Command::Move(start), segments @ ..] = commands else {
        return Some(None);
    };
    if !lengths.into_iter().all(|n| n.is_finite() && n > 0.) {
        return Some(None);
    }
    let mut start = start.map(f64::from);
    let mut phase = 0;
    let mut remaining = lengths[0];
    let mut continuing = false;
    let mut path = Path::default();
    for command in segments {
        let Command::Line(end) = command else {
            return Some(None);
        };
        let end = end.map(f64::from);
        let delta = [end[0] - start[0], end[1] - start[1]];
        let length = delta[0].hypot(delta[1]);
        if !length.is_finite() {
            return Some(None);
        }
        let mut offset = 0.;
        let at = |value: f64| {
            let fraction = value / length;
            [
                (start[0] + delta[0] * fraction) as f32,
                (start[1] + delta[1] * fraction) as f32,
            ]
        };
        while offset < length {
            if budget.is_stopped() {
                return None;
            }
            let available = length - offset;
            let used = available.min(remaining);
            let next = (offset + used).min(length);
            if next <= offset {
                return Some(None);
            }
            if phase == 0 {
                if !continuing {
                    path.push(budget, Command::Move(at(offset)))?;
                }
                path.push(budget, Command::Line(at(next)))?;
                if path.invalid {
                    return Some(None);
                }
            }
            if remaining <= available {
                phase ^= 1;
                remaining = lengths[phase];
                continuing = false;
            } else {
                remaining -= used;
                continuing = phase == 0;
            }
            offset = next;
        }
        start = end;
    }
    Some((!path.commands.is_empty()).then_some(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ParseLimits;

    #[test]
    fn dash_pattern_requires_two_positive_lengths() {
        assert_eq!(pair(b"[.001 1.755]"), Some([0.001, 1.755]));
        for invalid in [
            b"[0 2]" as &[u8],
            b"[1 -2]",
            b"[1 2 3]",
            b"[1 [2]]",
            b"[1 2] 3",
        ] {
            assert_eq!(pair(invalid), None);
        }
    }

    #[test]
    fn dash_phase_continues_across_line_vertices() {
        let budget = DecodeBudget::new(&ParseLimits::default());
        let path = expand(
            &budget,
            &[
                Command::Move([0., 0.]),
                Command::Line([1., 0.]),
                Command::Line([1., 5.]),
            ],
            [2., 2.],
        )
        .unwrap()
        .unwrap();
        assert!(matches!(
            path.commands.as_slice(),
            [
                Command::Move([0., 0.]),
                Command::Line([1., 0.]),
                Command::Line([1., 1.]),
                Command::Move([1., 3.]),
                Command::Line([1., 5.]),
            ]
        ));
    }
}
