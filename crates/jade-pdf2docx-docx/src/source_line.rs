//! 本文の一行の字を、原本で描いた位置と一緒に読み、原本が詰めた所だけを詰める字間を求める。
//!
//! 官報は行に収めるために、行の中の一部の約物だけを半角に詰めて組む。詰めた幅を行のすべての字に
//! 均すと行の両端は合うが、途中の字が原本から最大で詰めた幅だけずれる（官報 1094 の「る。）とし」は
//! 行頭の 2 字だけを詰める）。約物の後の字間を約物だけに付ければ Word では原本どおりになるが、
//! LibreOffice は負の字間を字の大きさの 1/6 までに制限し、run の最後の字と、数字と全角の字の
//! 境の前の字には付けない。そこで、原本とのずれが許容差に収まる範囲でなるべく長い run に分け、
//! run ごとに一つの字間を付ける。大きく詰めるのは約物の空いた半分に接する字だけで、ほかの字は
//! 詰めたと分からない幅にとどめる。
use super::*;
use vertical_punctuation::{is_closing, is_opening};

/// 字間を分ける候補を作るときの、許す字のずれ（字の大きさに対する比）。
const TOLERANCES_EMS: [f32; 6] = [0.125, 0.1875, 0.25, 0.3125, 0.375, 0.5];
/// run を一つ増やすのに見合う、字のずれの平均の減り（字の大きさに対する比）。
const PIECE_COST_EMS: f32 = 0.02;
/// 許す行末のはみ出しと、行末の足りない長さ（字の大きさに対する比）。はみ出すと罫線にかかる。
const END_EXCESS_EMS: f32 = 0.03;
const END_SHORTFALL_EMS: f32 = 0.25;
/// 一つの字を詰める幅の上限（字の大きさに対する比）。LibreOffice はこれより詰めない。
const MAX_SHRINK_EMS: f32 = 1. / 6.;
/// 約物の空きに接しない字を詰める幅の上限（字の大きさに対する比）。これより詰めると、数字や仮名の
/// 字面が触れて見える（官報 0103 の「2030年」）。行を収めきれないときは、字の位置のずれを残す。
pub(super) const MAX_PLAIN_SHRINK_EMS: f32 = 0.06;
/// 数字を詰める幅の上限（字の大きさに対する比）。ヒラギノの数字を原本の半 em の送りに戻す
/// 0.088em に、LibreOffice が数字の脇に空ける幅を受け持つ分を少し足す。字面はまだ触れない。
const MAX_DIGIT_SHRINK_EMS: f32 = 0.1;
/// 半角に詰めた約物一つの幅（字の大きさに対する比）と、その数を決めるときの誤差。
const HALF_EM: f32 = 0.5;
const HALF_EM_SLACK: f32 = 0.15;
/// 原本が詰めた約物とみなす、詰めた長さの下限（字の大きさに対する比）。
const SQUEEZED_EMS: f32 = 0.25;
/// LibreOffice が数字と全角の字の間に空ける幅（字の大きさに対する比）。設定では消えない。
pub(super) const OFFICE_DIGIT_GAP_EMS: f32 = 0.2;
/// 字の箱の端までの長さを持つとみなす文字片の、長さの不足（字の大きさに対する比）。
const BOX_SLACK_EMS: f32 = 0.2;
/// 全角の字の箱の上端からベースラインまで（字の大きさに対する比）。
const ASCENT_EMS: f32 = 0.88;
/// 原点がベースラインにある字の字面が、原点の先へ伸びる長さの上限（字の大きさに対する比）。
const BASELINE_REACH_EMS: f32 = 0.3;
/// 約物でない続く二字の原点の、最も短い間隔（字の大きさに対する比）。小数点の送りより短い。
const MIN_STEP_EMS: f32 = 0.2;
/// 半角空白を挟む二つの字の間に空きが無いとみなす、送りの誤差（字の大きさに対する比）。
const NO_ROOM_EMS: f32 = 0.1;

/// 行の一字。
#[derive(Debug, Clone, Copy)]
struct SourceChar {
    /// 字。
    ch: char,
    /// 文字片の番号。
    fragment: usize,
    /// 原本で字の送りが始まる位置（pt）。分からない字は `None`。
    start: Option<f32>,
}

/// 原本の位置の分かる一行。
pub(super) struct SourceLine {
    /// 行の字（行の両端の半角空白を含む）。
    chars: Vec<SourceChar>,
    /// 文字片の数。
    fragments: usize,
    /// 字の大きさ（pt）。
    size: f32,
    /// 行の始まり（pt）。
    start: f32,
    /// 行の最後の字の送りの終わり（pt）。
    end: f32,
}

/// 一つの字間を付ける、続く字の数と字間（twips、負は詰める）。
pub(super) type Pieces = Vec<(usize, i32)>;

impl SourceLine {
    /// 字の大きさ `size` の文字片の並びを読む。`leads` は文字片ごとの、前に足した空白。
    ///
    /// 字の位置は、Pdfium の字ごとの原点、つないだ描画の始まり、文字片の左端の順で使う。
    /// Pdfium の文字片の範囲は字面の範囲で、始め括弧で始まる文字片は半 em 内側から始まる。範囲の
    /// ままで測ると、詰めていない行（官報 0418 の「（昭和三十六年…」）も詰めた行に見える。
    ///
    /// 縦組みの字の原点はベースラインで、字の箱の端からずれる。ずれは行の中で一定なので、すべての
    /// 文字片の原点が分かる行だけで使い、範囲とは混ぜない。約物の無い行は詰めた所が無いので範囲で
    /// 測る。両端の字面の余りの分だけ短く測れ、LibreOffice が数字の脇に空ける幅の一部を打ち消す。
    ///
    /// 行の終わりは最後の字の原点に送りを足した位置とする。
    pub(super) fn read(
        row: &[&ParsedTextElement],
        leads: &[&str],
        size: f32,
        source: &SourceCharacterSpacing,
    ) -> Self {
        let has_mark = row
            .iter()
            .any(|text| text.text.contains(|ch| is_opening(ch) || is_closing(ch)));
        let origins = has_mark
            .then(|| {
                row.iter()
                    .map(|text| source.glyph_origins(text).filter(|own| advances(text, own)))
                    .collect()
            })
            .flatten()
            .unwrap_or_else(Vec::new);
        let mut chars = Vec::new();
        let (mut start, mut end) = (f32::INFINITY, f32::NEG_INFINITY);
        for (fragment, text) in row.iter().enumerate() {
            let to_char = |ch| SourceChar {
                ch,
                fragment,
                start: None,
            };
            chars.extend(leads[fragment].chars().map(to_char));
            let first = chars.len();
            chars.extend(text.text.chars().map(to_char));
            let bounds = normalized_bounds(text.bounds);
            let own: &mut [SourceChar] = &mut chars[first..];
            if let Some(origins) = origins.get(fragment) {
                for &(offset, origin) in *origins {
                    if let Some(own) = own.get_mut(offset as usize) {
                        own.start = Some(origin.x0);
                    }
                    start = start.min(origin.x0);
                }
                let last_end = own.iter().rev().find_map(|own| {
                    let (advance, explained) = half_em_digits::hiragino_advance(own.ch)?;
                    Some(own.start? + (advance - explained) * size)
                });
                end = end.max(last_end.unwrap_or(bounds.x1));
                continue;
            }
            start = start.min(bounds.x0);
            end = end.max(bounds.x1);
            for &(offset, x) in source.draw_starts(text).unwrap_or_default() {
                if let Some(own) = own.get_mut(offset as usize) {
                    own.start = Some(x);
                }
            }
            // 始め括弧で始まる文字片の左端が、字の箱の端か字面の端かは、文字片の長さで見分ける。
            let short = own.len() as f32 * size - (bounds.x1 - bounds.x0) > BOX_SLACK_EMS * size;
            if let Some(own) = own.first_mut() {
                own.start = (!short || !is_opening(own.ch)).then_some(bounds.x0);
            }
        }
        Self {
            chars,
            fragments: row.len(),
            size,
            start,
            end,
        }
    }

    /// 約物に接する半角空白のうち、原本に空きの無いものを除く。除いた空白があれば、文字片ごとの
    /// 字を返す。
    ///
    /// 約物を半角に詰めて次の字を前から描いた所では、文字抽出が間に半角空白を作る（官報 0084 の
    /// 「（一〇二） ） に対して」）。原本が半 em 空けた所（官報 0745）は、空白の前後の字の位置が
    /// 離れているので残す。
    pub(super) fn remove_generated_spaces(&mut self) -> Option<Vec<String>> {
        let is_mark = |ch| is_opening(ch) || is_closing(ch);
        let mut removed = false;
        let mut index = 0;
        while index < self.chars.len() {
            let count = self.chars[index..]
                .iter()
                .take_while(|entry| entry.ch == ' ')
                .count();
            let after = index + count;
            if count > 0
                && index > 0
                && let Some(next) = self.chars.get(after)
                && let previous = self.chars[index - 1]
                && (is_mark(previous.ch) || is_mark(next.ch))
                && let Some((from, to)) = previous.start.zip(next.start)
                && let Some((advance, explained)) = half_em_digits::hiragino_advance(previous.ch)
                && to - from <= (advance - explained + NO_ROOM_EMS) * self.size
            {
                self.chars.drain(index..after);
                removed = true;
                continue;
            }
            index = after + 1;
        }
        removed.then(|| {
            let mut texts = vec![String::new(); self.fragments];
            for entry in &self.chars {
                texts[entry.fragment].push(entry.ch);
            }
            texts
        })
    }

    /// 行の両端の半角空白を除く（run の字から落としてある行に使う）。
    pub(super) fn trim_ends(&mut self) {
        let inked = self.inked();
        self.chars.truncate(inked.end);
        self.chars.drain(..inked.start);
    }

    /// 行の両端の半角空白を除いた字の範囲。文字片の外接に入らない空白（「ＪＤ5702 」）は数えない。
    fn inked(&self) -> std::ops::Range<usize> {
        let is_ink = |entry: &SourceChar| entry.ch != ' ';
        let from = self.chars.iter().position(is_ink).unwrap_or(0);
        let to = self.chars.iter().rposition(is_ink).map_or(0, |at| at + 1);
        from..to.max(from)
    }

    /// 字の大きさ（pt）。
    pub(super) fn size(&self) -> f32 {
        self.size
    }

    /// 行の両端の半角空白を除いた字。
    pub(super) fn text(&self) -> impl Iterator<Item = char> + '_ {
        self.chars[self.inked()].iter().map(|entry| entry.ch)
    }

    /// 原本の行の長さ（pt）。
    pub(super) fn extent(&self) -> f32 {
        self.end - self.start
    }

    /// 行のすべての字に同じ字間 `uniform` を付けるより、原本が詰めた所に字間を寄せた方が字の
    /// ずれが小さくなるとき、文字片ごとの字間を返す。同じ字間でよい行は `None`。
    pub(super) fn pieces(&self, uniform: i32) -> Option<Vec<Pieces>> {
        // 縦中横の一組は、字の数と行の中の長さが違い、途中で run を分けられない。
        if self
            .chars
            .iter()
            .any(|entry| vertical_punctuation::is_tate_mark(entry.ch))
        {
            return None;
        }
        let inked = self.inked();
        let target = self.shrink_before(inked.clone())?;
        let chars = &self.chars[inked.clone()];
        let is_mark = |entry: &SourceChar| is_opening(entry.ch) || is_closing(entry.ch);
        let squeezed = |(pair, shrink): (&[SourceChar], &[f32])| {
            pair.iter().any(is_mark) && shrink[1] - shrink[0] >= SQUEEZED_EMS * self.size
        };
        if !chars.windows(2).zip(target.windows(2)).any(squeezed) {
            return None;
        }
        let office = OfficeLine::new(chars, &target, self.size);
        let cost = |pieces: &Pieces| {
            word_deviation(&target, pieces).max(office.deviation(pieces).0) / self.size
                + PIECE_COST_EMS * pieces.len() as f32
        };
        let plain_limit = -(MAX_PLAIN_SHRINK_EMS * self.size * 20.) as i32;
        let capped = uniform < plain_limit;
        let even = vec![(target.len() - 1, uniform.max(plain_limit))];
        let evened = office.evened_within_limits(&target);
        let latest_end = office.deviation(&evened).1.max(0.) + END_EXCESS_EMS * self.size;
        let even_cost = if office.deviation(&even).1 <= latest_end {
            cost(&even)
        } else {
            f32::INFINITY
        };
        let fitted = TOLERANCES_EMS
            .into_iter()
            .map(|tolerance| office.fitted_pieces(&target, tolerance * self.size))
            .chain([evened.clone()])
            .filter(|pieces| {
                (-END_SHORTFALL_EMS * self.size..=latest_end).contains(&office.deviation(pieces).1)
            })
            .map(|pieces| (cost(&pieces), pieces))
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
            .filter(|&(best, _)| best < even_cost);
        let pieces = match fitted {
            Some((_, pieces)) => pieces,
            // どちらでも収まらない行は、約物を分けておくと、Word では下で残りを約物に寄せられる。
            None if capped => evened,
            None => return None,
        };
        let pieces = office.leave_rest_to_marks(&target, pieces);
        let mut spacings = vec![0; self.chars.len()];
        let mut at = inked.start;
        for (count, spacing) in pieces {
            spacings[at..at + count].fill(spacing);
            at += count;
        }
        let mut fragments = vec![Pieces::new(); self.fragments];
        for (entry, spacing) in self.chars.iter().zip(spacings) {
            let own = &mut fragments[entry.fragment];
            match own.last_mut() {
                Some((count, last)) if *last == spacing => *count += 1,
                _ => own.push((1, spacing)),
            }
        }
        Some(fragments)
    }

    /// 範囲の字ごとに、その字の前までに原本がヒラギノの送りより詰めた長さ（pt）を返す。最後に
    /// 行全体で詰めた長さを足す。位置の分からない字は、前後の位置の分かる字から埋める。
    fn shrink_before(&self, inked: std::ops::Range<usize>) -> Option<Vec<f32>> {
        let chars = &self.chars[inked];
        let origin = chars.first()?.start?;
        let mut target = Vec::with_capacity(chars.len() + 1);
        let mut set = 0.;
        let mut advances = Vec::with_capacity(chars.len());
        let mut known = Vec::new();
        for (index, entry) in chars.iter().enumerate() {
            if let Some(start) = entry.start {
                known.push(index);
                target.push(set - (start - origin));
            } else {
                target.push(0.);
            }
            let (advance, explained) = half_em_digits::hiragino_advance(entry.ch)?;
            advances.push((advance * self.size, explained * self.size));
            set += advance * self.size;
        }
        target.push(set - (self.end - origin));
        known.push(chars.len());
        for pair in known.windows(2) {
            self.fill_between(chars, &advances, &mut target, pair[0], pair[1]);
        }
        Some(target)
    }

    /// 位置の分かる字 `from` と `to` の間の字までに詰めた長さを埋める。数字の送りの差は数字に、
    /// 残りが半 em の倍数なら詰めたとみられる約物の後に、そうでなければ字に均して置く。
    fn fill_between(
        &self,
        chars: &[SourceChar],
        advances: &[(f32, f32)],
        target: &mut [f32],
        from: usize,
        to: usize,
    ) {
        let explained = advances[from..to].iter().map(|(_, own)| own).sum::<f32>();
        let rest = target[to] - target[from] - explained;
        let squeezed = squeezed_marks(chars, from, to, rest / self.size);
        let step = if squeezed.is_empty() {
            rest / (to - from) as f32
        } else {
            rest / squeezed.len() as f32
        };
        let mut set = target[from];
        for index in from..to - 1 {
            set += advances[index].1;
            if squeezed.is_empty() || squeezed.contains(&index) {
                set += step;
            }
            target[index + 1] = set;
        }
    }
}

/// `from` から `to` の前までの、後ろを半角に詰めたとみられる字の位置。詰めた長さ `rest`（em）が
/// 約物の連なりの数か、約物すべての数の半 em に当たるときだけ。
fn squeezed_marks(chars: &[SourceChar], from: usize, to: usize, rest: f32) -> Vec<usize> {
    let count = (rest / HALF_EM).round();
    if count < 1. || (rest - count * HALF_EM).abs() > HALF_EM_SLACK {
        return Vec::new();
    }
    // 終わりの約物はその後ろを、始め括弧はその前を詰める。行の終わりの約物も数えるので、行の中の
    // 約物と行末の約物のどちらを詰めたか分からない行は、均して置く。
    let joints = (from..to).filter(|&index| {
        is_closing(chars[index].ch) || chars.get(index + 1).is_some_and(|next| is_opening(next.ch))
    });
    let (runs, single): (Vec<_>, Vec<_>) = joints.partition(|&index| {
        let is_mark = |at: usize| {
            chars
                .get(at)
                .is_some_and(|entry| is_opening(entry.ch) || is_closing(entry.ch))
        };
        is_mark(index) && is_mark(index + 1)
            || is_closing(chars[index].ch) && index > from && is_closing(chars[index - 1].ch)
    });
    if runs.len() as f32 == count {
        runs
    } else if (runs.len() + single.len()) as f32 == count {
        let mut all = runs;
        all.extend(single);
        all
    } else {
        Vec::new()
    }
}

/// 字の原点が字の並びに沿って進むか。別の行の字の原点を拾った文字片では、約物でない字が前の字に
/// 重なる（官報 1276）。
fn advances(text: &ParsedTextElement, origins: &[(u32, ParsedBounds)]) -> bool {
    let chars = text.text.chars().collect::<Vec<_>>();
    let is_plain = |at: u32| {
        chars
            .get(at as usize)
            .is_some_and(|&ch| !is_opening(ch) && !is_closing(ch))
    };
    origins.windows(2).all(|pair| {
        let step = pair[1].1.x0 - pair[0].1.x0;
        !is_plain(pair[0].0) || !is_plain(pair[1].0) || step >= MIN_STEP_EMS * text.font_size
    })
}

/// 始め括弧で始まる文字片の、字の箱の左端から字面の左端まで（pt）。そうでない文字片と、原点の
/// 分からない文字片は 0。
///
/// Pdfium の文字片の左端は字面の左端なので、そのまま段落の字下げにすると、括弧の字面の余りの分
/// だけ行の字がすべて右にずれる（官報 0418 の「（昭和三十六年…」）。
pub(super) fn leading_inset(text: &ParsedTextElement, source: &SourceCharacterSpacing) -> f32 {
    let size = text.font_size;
    let bounds = normalized_bounds(text.bounds);
    let origins = source.glyph_origins(text).unwrap_or_default();
    let (Some((0, first)), Some((_, last))) = (origins.first(), origins.last()) else {
        return 0.;
    };
    if !text.text.starts_with(is_opening) {
        return 0.;
    }
    // 縦組みのフォントを回して描いた行の原点は、字の箱の左端ではなくベースラインにある。
    let upright = bounds.x1 > last.x0 + BASELINE_REACH_EMS * size;
    let box_start = first.x0 - if upright { 0. } else { ASCENT_EMS * size };
    let inset = bounds.x0 - box_start;
    if (0. ..=size).contains(&inset) {
        inset
    } else {
        0.
    }
}

/// Word で字間 `pieces` を付けて組んだ字の、原本の位置からのずれの平均（pt）。Word はどの
/// 字間もそのまま字の後ろに付ける。
fn word_deviation(target: &[f32], pieces: &Pieces) -> f32 {
    let spacings = pieces
        .iter()
        .flat_map(|&(count, spacing)| std::iter::repeat_n(spacing, count));
    let mut set = 0.;
    let mut sum = 0f32;
    for (shrink, spacing) in target.iter().zip(spacings) {
        sum += (shrink - set).abs();
        set -= spacing as f32 / 20.;
    }
    sum += target.last().map_or(0., |shrink| (shrink - set).abs());
    sum / target.len() as f32
}

/// LibreOffice での行の組まれ方。
struct OfficeLine {
    /// 字の大きさ（pt）。
    size: f32,
    /// 字ごとの、その字の前までに詰める長さ（pt）。LibreOffice が数字の脇に空ける幅を足してある。
    target: Vec<f32>,
    /// 字ごとの、その字の前にある、負の字間の効く字の数。
    spaced: Vec<usize>,
    /// 字ごとの、その字の後ろを詰める幅の上限（pt）。
    limits: Vec<f32>,
}

impl OfficeLine {
    /// 字の並びと、字の前までに詰める長さ `target`（pt、最後は行全体）から作る。
    fn new(chars: &[SourceChar], target: &[f32], size: f32) -> Self {
        let mut line = Self {
            size,
            target: Vec::with_capacity(target.len()),
            spaced: vec![0],
            limits: Vec::with_capacity(chars.len()),
        };
        let is_letter = |ch: char| !ch.is_ascii() && !is_opening(ch) && !is_closing(ch);
        let mut gap = 0.;
        for (index, shrink) in target.iter().enumerate() {
            line.target.push(shrink + gap);
            let Some(entry) = chars.get(index) else {
                break;
            };
            let next = chars.get(index + 1).map(|next| next.ch);
            let has_room = is_closing(entry.ch)
                || entry.ch.is_whitespace()
                || next.is_some_and(|next| is_opening(next) || next.is_whitespace());
            line.limits.push(
                size * if has_room {
                    MAX_SHRINK_EMS
                } else if entry.ch.is_ascii_digit() {
                    MAX_DIGIT_SHRINK_EMS
                } else {
                    MAX_PLAIN_SHRINK_EMS
                },
            );
            let changes_script = next.is_some_and(|next| entry.ch.is_ascii() != next.is_ascii());
            if changes_script
                && next.is_some_and(|next| {
                    entry.ch.is_ascii_digit() && is_letter(next)
                        || is_letter(entry.ch) && next.is_ascii_digit()
                })
            {
                gap += OFFICE_DIGIT_GAP_EMS * size;
            }
            line.spaced
                .push(line.spaced[index] + usize::from(!changes_script));
        }
        line
    }

    /// 字の前 `from` から `to` の前までを一つの run にしたとき、負の字間の効く字の数。run の最後の
    /// 字には効かない。
    fn spaced_in_run(&self, from: usize, to: usize) -> usize {
        self.spaced[to - 1] - self.spaced[from]
    }

    /// 字間 `pieces` で組んだ字の、原本の位置からのずれの平均と、行末のはみ出し（pt）。
    fn deviation(&self, pieces: &Pieces) -> (f32, f32) {
        let (mut set, mut sum, mut index) = (0f32, 0f32, 0);
        for &(count, spacing) in pieces {
            let shrink = (-spacing as f32 / 20.).min(MAX_SHRINK_EMS * self.size);
            for at in 0..count {
                sum += (self.target[index] - set).abs();
                let applies = at + 1 < count && self.spaced[index + 1] > self.spaced[index];
                if shrink < 0. || applies {
                    set += shrink;
                }
                index += 1;
            }
        }
        let end = self.target[index] - set;
        ((sum + end.abs()) / self.target.len() as f32, end)
    }

    /// 字の前までに詰める長さ `target`（pt、最後は行全体）を、続く字ごとの一定の字間で近似する。
    ///
    /// 許容差 `tolerance`（pt）の中で伸ばせるだけ伸ばした字間を順に取る。詰める幅が急に増える
    /// 所は、上限の字間で追いつくまで詰める。上限は run の字ごとの上限の最も小さいもの。
    fn fitted_pieces(&self, target: &[f32], tolerance: f32) -> Pieces {
        let count = target.len() - 1;
        let mut pieces: Pieces = Vec::new();
        let (mut at, mut set) = (0usize, 0f32);
        while at < count {
            // 残った最後の字の後ろの字間は、どの字の位置も変えない。
            if at + 1 == count {
                pieces.push((1, 0));
                break;
            }
            let (end, shrink) = (!self.squeezes_pair(target, at))
                .then(|| self.longest_piece(target, tolerance, at, set))
                .flatten()
                .unwrap_or_else(|| {
                    if target[at + 1] < set {
                        // 原本が空けた所は、一字の字間を広げる（正の字間は最後の字にも効く）。
                        return (at + 1, target[at + 1] - set);
                    }
                    self.catch_up(target, tolerance, at, set)
                });
            // 行末は、はみ出さないよう切り上げる。
            let twips = if end == count {
                (shrink * 20. - 0.001).ceil()
            } else {
                (shrink * 20.).round()
            }
            .min((self.limit(at, end) * 20.).floor()) as i32;
            // 同じ字間の続く run は、LibreOffice では一つに組まれ、継ぎ目の字にも字間が効く。
            let joined = pieces.last().is_some_and(|&(_, last)| last == -twips);
            let spaced = match (twips > 0, joined) {
                (true, true) => {
                    self.spaced_in_run(at, end) + (self.spaced[at] - self.spaced[at - 1])
                }
                (true, false) => self.spaced_in_run(at, end),
                (false, _) => end - at,
            };
            match pieces.last_mut() {
                Some((count, _)) if joined => *count += end - at,
                _ => pieces.push((end - at, -twips)),
            }
            set += spaced as f32 * twips as f32 / 20.;
            at = end;
        }
        pieces
    }

    /// 続く字 `from` から `to` の前までに同じ字間を付けるときの、詰める幅の上限（pt）。
    fn limit(&self, from: usize, to: usize) -> f32 {
        self.limits[from..to]
            .iter()
            .copied()
            .fold(f32::INFINITY, f32::min)
    }

    /// `at` から、上限の字間で許容差まで追いつく範囲の終わりと、一字あたりに詰める長さ。大きく
    /// 詰められる字の連なり（「。）」）は、ほかの字と別の範囲にする。
    fn catch_up(&self, target: &[f32], tolerance: f32, at: usize, set: f32) -> (usize, f32) {
        let count = target.len() - 1;
        let limit = self.limit(at, at + 2);
        let end = (at + 2..count)
            .find(|&end| {
                let reach = limit * self.spaced_in_run(at, end) as f32;
                target[end] - set - reach <= tolerance
                    || self.limits[end] < limit
                    || limit <= self.plain_limit() && self.squeezes_pair(target, end)
            })
            .unwrap_or(count);
        (end, limit)
    }

    /// 詰めた約物の連なり（「。）」）を上限まで詰め、残りをほかの字に、字ごとの上限の中で均す。
    fn evened_within_limits(&self, target: &[f32]) -> Pieces {
        let count = target.len() - 1;
        let twips = |ems: f32| (ems * self.size * 20.).floor() as i32;
        let evened = |spread: i32| {
            let mut pieces = Pieces::new();
            for (index, limit) in self.limits[..count].iter().enumerate() {
                let in_pair = self.squeezes_pair(target, index)
                    || index > 0 && self.squeezes_pair(target, index - 1);
                let own = if in_pair {
                    twips(MAX_SHRINK_EMS)
                } else if *limit > MAX_DIGIT_SHRINK_EMS * self.size {
                    // 一字だけの約物の字間は LibreOffice では効かないので、前後の字と同じにする。
                    spread.min(twips(MAX_PLAIN_SHRINK_EMS))
                } else {
                    spread.min((limit * 20.).floor() as i32)
                };
                match pieces.last_mut() {
                    Some((count, last)) if *last == -own => *count += 1,
                    _ => pieces.push((1, -own)),
                }
            }
            pieces
        };
        let most = twips(MAX_DIGIT_SHRINK_EMS);
        (0..most)
            .map(evened)
            .find(|pieces| self.deviation(pieces).1 <= 0.)
            .unwrap_or_else(|| evened(most))
    }

    /// 上限まで詰めても Word で原本の行の終わりを越える行は、残りを上限の字間の約物に寄せる。
    ///
    /// Word は字間をそのまま使うので、約物の空いた半分（半 em まで）を詰めれば行が収まる（官報 0213 の
    /// 「る。）（以下「大学等」という。）において実習」）。LibreOffice は 1/6 em を越える分を捨てるので、
    /// そちらの組版は変わらない。
    fn leave_rest_to_marks(&self, target: &[f32], mut pieces: Pieces) -> Pieces {
        let most = (MAX_SHRINK_EMS * self.size * 20.).floor() as i32;
        let set = pieces
            .iter()
            .map(|&(count, spacing)| count as i32 * spacing)
            .sum::<i32>();
        let rest = target.last().map_or(0., |shrink| shrink * 20.) + set as f32;
        let marks = pieces
            .iter()
            .filter(|(_, spacing)| *spacing == -most)
            .map(|(count, _)| count)
            .sum::<usize>();
        if marks == 0 || rest <= END_EXCESS_EMS * self.size * 20. {
            return pieces;
        }
        let room = (HALF_EM * self.size * 20.).floor() as i32 - most;
        let more = ((rest / marks as f32).ceil() as i32).min(room);
        for (_, spacing) in &mut pieces {
            if *spacing == -most {
                *spacing -= more;
            }
        }
        pieces
    }

    /// `at` から続く二字がどちらも約物の空きに接し、原本がその後ろを詰めたか。
    fn squeezes_pair(&self, target: &[f32], at: usize) -> bool {
        at + 2 < target.len()
            && self.limit(at, at + 2) > MAX_DIGIT_SHRINK_EMS * self.size
            && target[at + 2] - target[at] >= SQUEEZED_EMS * self.size
    }

    /// 約物の空きに接しない字を詰める幅の上限（pt）。
    fn plain_limit(&self) -> f32 {
        MAX_PLAIN_SHRINK_EMS * self.size
    }

    /// `at` から一定の字間で許容差に収まる最も長い範囲の終わりと、一字あたりに詰める長さ。
    fn longest_piece(
        &self,
        target: &[f32],
        tolerance: f32,
        at: usize,
        set: f32,
    ) -> Option<(usize, f32)> {
        let count = target.len() - 1;
        let (mut low, mut high) = (-self.size, MAX_SHRINK_EMS * self.size);
        let mut best = None;
        for (end, reached) in target.iter().enumerate().skip(at + 1) {
            let tolerance = if end == count {
                0.05 * self.size
            } else {
                tolerance
            };
            let limit = self.limits[end - 1];
            if limit < low || best.is_some() && self.squeezes_pair(target, end - 1) {
                return best;
            }
            high = high.min(limit);
            let span = (self.spaced[end] - self.spaced[at]) as f32;
            let room = reached - set;
            if span == 0. {
                if room.abs() > tolerance {
                    return best;
                }
                continue;
            }
            let from = low.max((room - tolerance) / span);
            let to = high.min((room + tolerance) / span);
            if from > to {
                // 次に詰める幅が増えるなら先に詰めておき、減るなら詰めずにおく。
                let ahead = room > (low + high) / 2. * span;
                let eager = if ahead { high } else { low.max(0.).min(high) };
                return best.map(|(end, _)| (end, eager));
            }
            (low, high) = (from, to);
            best = Some((end, low.max(0.).min(high)));
        }
        let spaced = self.spaced_in_run(at, count).max(1);
        let exact = (target[count] - set) / spaced as f32;
        Some((count, exact.min(self.limit(at, count))))
    }
}

#[cfg(test)]
#[path = "source_line_tests.rs"]
mod tests;
