//! 列の境界をまたいで字間を空けて組んだ見出し（「資 産 の 部」「科 目」など）を、1 つのセルに
//! まとめる。
//!
//! 見出しの行に列の縦罫線が通っていなくても、1 字ずつの文字片を中心の x で列に割り当てると
//! 「資産の | 部」のように列の境界で分かれ、両方のセルに字があるので横に結合されない。同じ
//! 基線に等間隔で並び、間にほかの文字がなく、境界に縦罫線の通らない 1 字ずつの漢字・かなの
//! 並びは、並びの中央の列にまとめて割り当てる（隣の空いたセルは罫線の欠けた境界として結合される）。

use super::*;

/// 字間の上限（字数）。
const MAX_GAP_EMS: f32 = 5.0;
/// 字間のばらつきの上限（最大 / 最小）。
const MAX_GAP_RATIO: f32 = 1.25;

/// 字間を空けた見出しの文字片（漢字・かなだけ。区分の番号のローマ数字で始まってもよい）。字間を
/// 1em 以上空けた描画は、字を一つずつか数字ずつに分けて受け取る（「Ⅰ資」「本金」）。
fn is_spaced_glyph(text: &ParsedTextElement) -> bool {
    let kana_kanji = |ch: char| matches!(ch as u32, 0x3041..=0x30FA | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF);
    let text = text.text.trim();
    let text = text
        .strip_prefix(|ch: char| matches!(ch as u32, 0x2160..=0x217F))
        .unwrap_or(text);
    // 単位の英字（「MHz」）も見出しの字。数字は含めない（隣の欄の数値をつながない）。
    let letter = |ch: char| kana_kanji(ch) || ch.is_ascii_alphabetic();
    // 見出しの文字片は短い（長い文字片は本文の行で、前の項目番号とつながない）。
    // 括弧は、見出しの続きを開く文字片の末尾（「国内分配（」）か、閉じ括弧だけの文字片（「）」）。
    let body = text.strip_suffix(['（', '(']).unwrap_or(text);
    matches!(text, "）" | ")")
        || !body.is_empty() && text.chars().count() <= 5 && body.chars().all(letter)
}

/// 列の境界 `x` に、行 `y0..y1` の中を通る縦罫線があるか。
pub(super) fn ruled(graphics: &[ParsedGraphicElement], x: f32, y0: f32, y1: f32) -> bool {
    graphics.iter().any(|graphic| {
        let bounds = normalized_bounds(graphic.bounds);
        is_vertical_line(&bounds)
            && (bounds.x0 - x).abs() <= 1.0
            && bounds.y1.min(y1) - bounds.y0.max(y0) > 1.0
    })
}

/// 字間を空けた見出しの文字片ごとの、割り当てる列。
pub(super) fn columns<'a>(
    texts: impl Iterator<Item = &'a ParsedTextElement>,
    xs: &[i32],
    ys: &[i32],
    graphics: &[ParsedGraphicElement],
) -> BTreeMap<*const ParsedTextElement, usize> {
    let mut rows = BTreeMap::<usize, Vec<&ParsedTextElement>>::new();
    for text in texts {
        let y = (text.bounds.y0 + text.bounds.y1) / 2.0;
        if let Some(row) = row_index_for_y(y, ys) {
            rows.entry(row).or_default().push(text);
        }
    }
    let mut assigned = BTreeMap::new();
    for (row, mut all) in rows {
        let band = ys.len() - 2 - row;
        let (y0, y1) = (ys[band] as f32, ys[band + 1] as f32);
        all.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
        // 並びは同じ基線の字だけで作る（下の行の字「⑷」が見出しの文字片の間に入らない）。
        // 前後の字が離れているかは、行のすべての字で確かめる。
        let mut baselines = all.iter().map(|text| text.bounds.y0).collect::<Vec<_>>();
        baselines.sort_by(|a, b| b.total_cmp(a));
        baselines.dedup_by(|a, b| (*a - *b).abs() <= 1.0);
        for baseline in baselines {
            let texts = all
                .iter()
                .copied()
                .filter(|text| (text.bounds.y0 - baseline).abs() <= 1.0)
                .collect::<Vec<_>>();
            assign_runs(&texts, &all, xs, y0, y1, graphics, &mut assigned);
        }
    }
    assigned
}

/// 同じ基線の字 `texts` から字間を空けた並びを探し、列を割り当てる。
fn assign_runs(
    texts: &[&ParsedTextElement],
    all: &[&ParsedTextElement],
    xs: &[i32],
    y0: f32,
    y1: f32,
    graphics: &[ParsedGraphicElement],
    assigned: &mut BTreeMap<*const ParsedTextElement, usize>,
) {
    {
        let mut start = 0;
        while start < texts.len() {
            let mut end = start + 1;
            if is_spaced_glyph(texts[start]) {
                let pitch = texts
                    .get(start + 1)
                    .map(|next| next.bounds.x0 - texts[start].bounds.x1);
                while end < texts.len()
                    && is_spaced_glyph(texts[end])
                    && same_run(texts[end - 1], texts[end])
                    && pitch.is_some_and(|pitch| {
                        let gap = texts[end].bounds.x0 - texts[end - 1].bounds.x1;
                        (gap - pitch).abs() <= (pitch * (MAX_GAP_RATIO - 1.0)).max(0.5)
                    })
                {
                    end += 1;
                }
            }
            if end - start >= 2
                && isolated(all, &texts[start..end])
                && let Some(column) = run_column(&texts[start..end], xs, y0, y1, graphics)
            {
                for text in &texts[start..end] {
                    assigned.insert(std::ptr::from_ref(*text), column);
                }
            }
            start = end;
        }
    }
}

/// 並びの前後の同じ高さの文字が、並びの字間より離れているか（語の途中の字を並びに含めない）。
fn isolated(texts: &[&ParsedTextElement], run: &[&ParsedTextElement]) -> bool {
    let member = |text: &&ParsedTextElement| run.iter().any(|r| std::ptr::eq(*r, *text));
    let gap = run
        .windows(2)
        .map(|pair| pair[1].bounds.x0 - pair[0].bounds.x1)
        .fold(f32::INFINITY, f32::min);
    let level =
        |text: &ParsedTextElement| (text.bounds.y0 - run[0].bounds.y0).abs() <= run[0].font_size;
    let (left, right) = (run[0].bounds.x0, run[run.len() - 1].bounds.x1);
    texts
        .iter()
        .filter(|text| !member(text) && level(text))
        .all(|text| left - text.bounds.x1 > gap || text.bounds.x0 - right > gap)
}

/// 隣り合う 2 字が同じ基線の並び（接するか、字間を空けた並び）か。
fn same_run(left: &ParsedTextElement, right: &ParsedTextElement) -> bool {
    let size = left.font_size.max(1.0);
    let gap = right.bounds.x0 - left.bounds.x1;
    (left.bounds.y0 - right.bounds.y0).abs() <= 1.0 && gap >= -0.5 && gap <= size * MAX_GAP_EMS
}

/// 並びが列の境界をまたぎ、字間がそろい、またいだ境界に縦罫線がなければ、並びの中央の列。
fn run_column(
    run: &[&ParsedTextElement],
    xs: &[i32],
    y0: f32,
    y1: f32,
    graphics: &[ParsedGraphicElement],
) -> Option<usize> {
    let gaps = run
        .windows(2)
        .map(|pair| pair[1].bounds.x0 - pair[0].bounds.x1)
        .collect::<Vec<_>>();
    let smallest = gaps.iter().copied().fold(f32::INFINITY, f32::min);
    let largest = gaps.iter().copied().fold(0.0f32, f32::max);
    if largest > smallest * MAX_GAP_RATIO + 0.5 {
        return None;
    }
    let first = column_index_for_x((run[0].bounds.x0 + run[0].bounds.x1) / 2.0, xs)?;
    let last = run.last()?;
    let last = column_index_for_x((last.bounds.x0 + last.bounds.x1) / 2.0, xs)?;
    if first == last || (first + 1..=last).any(|k| ruled(graphics, xs[k] as f32, y0, y1)) {
        return None;
    }
    column_index_for_x((run[0].bounds.x0 + run.last()?.bounds.x1) / 2.0, xs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(text: &str, x0: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0,
                y0: 172.0,
                x1: x0 + 8.0,
                y1: 180.0,
            },
            font_size: 8.0,
            font_name: None,
            fill_color: None,
            text: text.to_string(),
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        }
    }

    fn rule(x: f32, y0: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds {
                x0: x,
                y0,
                x1: x,
                y1,
            },
            stroke_width: 0.36,
            dashed: false,
        }
    }

    fn label() -> Vec<ParsedTextElement> {
        vec![
            glyph("資", 70.0),
            glyph("産", 91.4),
            glyph("の", 112.7),
            glyph("部", 134.0),
        ]
    }

    /// 縦罫線の通らない見出しの行で列の境界をまたぐ字間を空けた見出しは、中央の列にまとめる。
    #[test]
    fn a_spaced_heading_across_an_open_boundary_goes_to_one_column() {
        let texts = label();
        let graphics = [rule(123.0, 58.0, 172.0)];
        let columns = columns(texts.iter(), &[55, 123, 157], &[58, 172, 181], &graphics);
        let assigned = texts
            .iter()
            .map(|text| columns.get(&std::ptr::from_ref(text)).copied())
            .collect::<Vec<_>>();
        assert_eq!(assigned, [Some(0); 4]);
    }

    /// 境界に縦罫線が通っていれば、別々のセルの字として残す。
    #[test]
    fn a_ruled_boundary_keeps_the_letters_apart() {
        let texts = label();
        let graphics = [rule(123.0, 58.0, 181.0)];
        let columns = columns(texts.iter(), &[55, 123, 157], &[58, 172, 181], &graphics);
        assert!(columns.is_empty());
    }

    /// 字間を 1em 以上空けた描画ごとの文字片（「Ⅰ資」「本金」）も、罫線の無い境界をまたげば一つの
    /// 列にまとめる。
    #[test]
    fn multi_character_pieces_of_a_spaced_group_heading_go_to_one_column() {
        let mut first = glyph("Ⅰ資", 256.5);
        first.bounds.x1 = 280.5;
        let mut second = glyph("本金", 292.5);
        second.bounds.x1 = 316.5;
        let texts = [first, second];
        let columns = columns(texts.iter(), &[240, 276, 330], &[58, 172, 181], &[]);
        let assigned = texts
            .iter()
            .map(|text| columns.get(&std::ptr::from_ref(text)).copied())
            .collect::<Vec<_>>();
        assert_eq!(assigned, [Some(1); 2]);
    }

    /// 接して続く見出しの文字片（「国内分配（」「MHz」「）」）は、下の行の字（「⑷」）が x の順で
    /// 間に入っても一つの列にまとめる。
    #[test]
    fn a_heading_with_a_unit_stays_in_one_column_past_the_line_below() {
        let piece = |text: &str, x0: f32, x1: f32, y0: f32| {
            let mut piece = glyph(text, x0);
            piece.bounds.x1 = x1;
            piece.bounds.y0 = y0;
            piece.bounds.y1 = y0 + 8.0;
            piece
        };
        let texts = [
            piece("国内分配（", 145.8, 185.8, 227.0),
            piece("MHz", 185.8, 204.7, 226.8),
            piece("）", 204.7, 212.7, 227.0),
            piece("⑷", 175.2, 183.2, 215.0),
        ];
        let columns = columns(texts.iter(), &[115, 179, 181, 243], &[205, 240], &[]);
        let assigned = texts[..3]
            .iter()
            .map(|text| columns.get(&std::ptr::from_ref(text)).copied())
            .collect::<Vec<_>>();
        assert!(
            assigned
                .iter()
                .all(|column| column.is_some() && *column == assigned[0])
        );
    }
}
