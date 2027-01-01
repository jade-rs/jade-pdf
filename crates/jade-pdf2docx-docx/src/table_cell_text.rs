//! 縦罫線をまたいで 1 要素にまとまった PDF 文字片を、罫線ごとの断片へ分ける。

use jade_pdf2docx_parser::ParsedBounds;

/// セルへ割り当てた 1 つの文字断片。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CellFragment {
    /// 断片の外接矩形（PDF 座標、y 上向き）。
    pub(crate) bounds: ParsedBounds,
    /// 抽出した文字列。前後の空白は語間の手がかりとして保持する。
    pub(crate) text: String,
    /// 断片の font size（pt）。0 以下の場合は矩形の高さで代用する。
    pub(crate) font_size: f32,
}

impl CellFragment {
    /// 行判定・空白判定に使う実効的な文字サイズ。
    fn size(&self) -> f32 {
        let height = (self.bounds.y1 - self.bounds.y0).abs();
        if self.font_size.is_finite() && self.font_size > 0.0 {
            self.font_size
        } else {
            height.max(1.0)
        }
    }
}

/// 和文の文字（かな・漢字・全角記号）か判定する。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,
        0x3000..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// 列境界をまたぐ 1 つのテキスト要素を、境界ごとの断片へ分ける。
///
/// 文字ごとの位置は分からないため、全角を 1、半角を 0.55 とした字幅の比で推定する。
/// 空白があれば境界に最も近い空白で分け（推定がずれても語の途中で切らない）、
/// 空白がなければ推定位置で分ける。
///
/// `even_pitch` は字が全角の送りで並ぶ文字片（回した縦書きの行）。両端の空白では分けない。
pub(crate) fn split_across_boundaries(
    fragment: &CellFragment,
    boundaries: &[f32],
    even_pitch: bool,
) -> Vec<CellFragment> {
    let bounds = fragment.bounds;
    let inside = boundaries
        .iter()
        .copied()
        .filter(|boundary| *boundary > bounds.x0 + 1.0 && *boundary < bounds.x1 - 1.0)
        .collect::<Vec<_>>();
    let chars = fragment.text.chars().collect::<Vec<_>>();
    if inside.is_empty() || chars.len() < 2 {
        return vec![fragment.clone()];
    }
    // 字は公称幅（全角 1 em、半角 0.55 em）とし、矩形の残りの幅を空白へ配分する。
    // 空白がない、または字の公称幅の合計が矩形より広い場合は比例配分にする。
    let em = fragment.size();
    let nominal = chars
        .iter()
        .map(|ch| {
            if ch.is_whitespace() {
                0.0
            } else if is_cjk(*ch) {
                em
            } else {
                0.55 * em
            }
        })
        .collect::<Vec<f32>>();
    let span = bounds.x1 - bounds.x0;
    let glyphs = nominal.iter().sum::<f32>();
    let spaces = chars.iter().filter(|ch| ch.is_whitespace()).count();
    let widths = if spaces > 0 && glyphs < span {
        let extra = (span - glyphs) / spaces as f32;
        chars
            .iter()
            .zip(&nominal)
            .map(|(ch, width)| if ch.is_whitespace() { extra } else { *width })
            .collect::<Vec<_>>()
    } else {
        let total = nominal.iter().sum::<f32>().max(f32::EPSILON);
        nominal
            .iter()
            .zip(&chars)
            .map(|(width, ch)| {
                let width = if ch.is_whitespace() { 0.4 * em } else { *width };
                width * span / total
            })
            .collect::<Vec<_>>()
    };
    // edges[i] は i 文字目の左端の推定 x。
    let mut edges = Vec::with_capacity(chars.len() + 1);
    let mut x = bounds.x0;
    for width in &widths {
        edges.push(x);
        x += width;
    }
    edges.push(bounds.x1);
    let content_start = chars.iter().position(|ch| !ch.is_whitespace()).unwrap_or(0);
    let content_end = chars
        .iter()
        .rposition(|ch| !ch.is_whitespace())
        .map_or(0, |index| index + 1);
    // 字形の範囲（始め括弧の字形は字の枠の後ろ半分、終わり括弧は前半分にある）。
    let half_em_bracket = |index: usize, marks: &str| {
        if chars.get(index).is_some_and(|ch| marks.contains(*ch)) {
            0.5 * em
        } else {
            0.0
        }
    };
    let ink_start = edges[content_start] + half_em_bracket(content_start, "「『（［〔【｛〈《");
    let ink_end =
        edges[content_end] - half_em_bracket(content_end.wrapping_sub(1), "」』）］〕】｝〉》");
    let mut cuts = Vec::new();
    let mut kept_whole = false;
    // 字間を空けた科目と右寄せの金額を一つの文字片に組んだ行（「流動資産855流動負債84」）は、
    // 字の位置を字数から推定できない。字の種類（漢字・かなと数字）が変わる位置が罫線と同じ数
    // あれば、そこで分ける。
    let mut switches = kind_switches(&chars);
    // 負の数の「－」「△」で始まる金額を並べた行（「－134,277,215,841－2,393,807,008」）は、
    // 数字の後ろの負号の前で分ける。
    if switches.is_empty() {
        switches = sign_switches(&chars);
    }
    let inside = if !switches.is_empty() && switches.len() == inside.len() {
        cuts.extend(switches.into_iter().zip(inside.iter().copied()));
        Vec::new()
    } else {
        inside
    };
    for boundary in inside {
        let space = (0..chars.len())
            .filter(|index| chars[*index].is_whitespace())
            .map(|index| {
                (
                    index,
                    ((edges[index] + edges[index + 1]) / 2.0 - boundary).abs(),
                )
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index);
        // 全角の送りの文字片の両端の空白は字の間ではない。罫線が字の上を通るときにそこで分ける
        // と字の外接矩形が片方の列に縮むので、分けずに元の位置のまま残す（罫線が両端の空白の
        // 上を通るときは、これまでどおりその空白で分ける）。
        if even_pitch
            && space.is_some_and(|index| index < content_start || index >= content_end)
            && ink_start + 0.5 * em < boundary
            && boundary < ink_end - 0.5 * em
        {
            kept_whole = true;
            continue;
        }
        let cut = space.unwrap_or_else(|| {
            (1..chars.len())
                .min_by(|a, b| {
                    (edges[*a] - boundary)
                        .abs()
                        .total_cmp(&(edges[*b] - boundary).abs())
                })
                .unwrap_or(1)
        });
        // 空白の無い文字列は、罫線の両側に 1 字ほどの字がある場合だけ字の間で分ける
        // （罫線にわずかにかかっただけの数字などは分けない）。閉じ括弧と開き括弧の間（二重罫線の
        // 両側の半角の括弧「)(」）は、両端の字の幅の 4 分の 3 で測る。
        let (first, last) = if matches!(chars.get(cut.wrapping_sub(1)), Some(')' | '）'))
            && matches!(chars.get(cut), Some('(' | '（'))
        {
            (0.75 * widths[0], 0.75 * widths[chars.len() - 1])
        } else {
            (0.9 * em, 0.9 * em)
        };
        if space.is_none() && (boundary - bounds.x0 < first || bounds.x1 - boundary < last) {
            continue;
        }
        if !cuts.iter().any(|(existing, _)| *existing == cut) {
            cuts.push((cut, boundary));
        }
    }
    // 両端の空白で分けなかった文字片は、空白（原本の字の間の空き）ごとそのまま残す。
    if kept_whole && cuts.is_empty() {
        return vec![fragment.clone()];
    }
    cuts.sort_by_key(|(cut, _)| *cut);
    let mut pieces = Vec::new();
    let mut start = 0usize;
    let mut left_limit = f32::NEG_INFINITY;
    for (cut, right_limit) in cuts
        .into_iter()
        .chain(std::iter::once((chars.len(), f32::INFINITY)))
    {
        let text = chars[start..cut].iter().collect::<String>();
        if !text.trim().is_empty() {
            let first = start
                + chars[start..cut]
                    .iter()
                    .take_while(|ch| ch.is_whitespace())
                    .count();
            let last = cut
                - chars[start..cut]
                    .iter()
                    .rev()
                    .take_while(|ch| ch.is_whitespace())
                    .count();
            // 推定位置がずれても、分けた境界の間（同じ列）に収める。
            let x0 = edges[first].clamp(left_limit, right_limit);
            let x1 = edges[last].clamp(left_limit, right_limit);
            let (x0, x1) = if x1 - x0 < 0.5 {
                let left = left_limit.max(bounds.x0);
                let right = right_limit.min(bounds.x1);
                (left, right)
            } else {
                (x0, x1)
            };
            pieces.push(CellFragment {
                bounds: ParsedBounds {
                    x0,
                    y0: bounds.y0,
                    x1,
                    y1: bounds.y1,
                },
                text: text.trim().to_string(),
                font_size: fragment.font_size,
            });
        }
        start = cut;
        left_limit = right_limit;
    }
    pieces
}

/// 数字の直後で、数字の前に付いた負号（「－」「△」「▲」）の位置。
fn sign_switches(chars: &[char]) -> Vec<usize> {
    let digit = |index: usize| {
        chars
            .get(index)
            .is_some_and(|ch| ch.is_ascii_digit() || matches!(ch, ',' | '\u{EA75}'))
    };
    (1..chars.len())
        .filter(|&index| {
            matches!(chars[index], '－' | '△' | '▲')
                && digit(index - 1)
                && chars.get(index + 1).is_some_and(char::is_ascii_digit)
        })
        .collect()
}

/// 字の種類（漢字・かなと数字）が変わる位置（新しい種類の字の番号。前に付く括弧・三角を含める）。
/// 金額に付く「円」は数字の側に含める。記号（全角の負号など）と全角の数字（「第１」などの見出しの字）はどちらの種類にもしない。
fn kind_switches(chars: &[char]) -> Vec<usize> {
    let kind = |ch: char| {
        if ch.is_ascii_digit() || matches!(ch, ',' | '.' | '円') {
            Some(true)
        } else if matches!(ch as u32, 0x3041..=0x30FA | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF)
        {
            Some(false)
        } else {
            None
        }
    };
    // 末尾の「－」は金額の欄の零（「固定負債　－」）。
    let zero = chars
        .iter()
        .rposition(|ch| !ch.is_whitespace())
        .filter(|&last| matches!(chars[last], '－' | '―' | '‐' | '—'));
    let kind_at = |index: usize| {
        if zero == Some(index) {
            Some(true)
        } else if chars[index] == '円'
            && !index
                .checked_sub(1)
                .is_some_and(|previous| chars[previous].is_ascii_digit())
        {
            // 「円」は金額の直後だけ金額の字（「円滑化」の「円」は科目の字）。
            Some(false)
        } else {
            kind(chars[index])
        }
    };
    // 数字に助数詞・位取りが続く字（「1980番地」「第99回」「第 19 期」「1,666千円」）は住所や番号、単位の付いた
    // 値で、字間を空けた科目と金額の並びではない。
    let counter = |index: usize| {
        chars[index + 1..]
            .iter()
            .find(|ch| !ch.is_whitespace())
            .is_some_and(|ch| "番号回期年月日丁条項目歳人件個本枚台階千万億".contains(*ch))
    };
    if (0..chars.len()).any(|index| chars[index].is_ascii_digit() && counter(index)) {
        return Vec::new();
    }
    // 科目と金額の並びは、科目（漢字・かな）に金額が続く。前の列の金額の続き（「549流動負債20651」）
    // から始まることもある。
    let kinds = (0..chars.len()).filter_map(kind_at).collect::<Vec<_>>();
    // 桁区切りのある金額で始まり科目が続く文字片（「657,820,447,189住宅宅地債券」）も、前の列の
    // 金額と科目の並び。
    let leading_amount = {
        let lead = chars
            .iter()
            .take_while(|ch| ch.is_ascii_digit() || matches!(ch, ',' | '\u{EA75}' | '△' | '▲'))
            .collect::<String>();
        // 金額の後ろは科目の字（「円」などの単位が続けば一つの値）。
        let next = chars.get(lead.chars().count()).copied();
        lead.chars().filter(char::is_ascii_digit).count() >= 4
            && lead.contains([',', '\u{EA75}'])
            && next.is_some_and(|ch| kind(ch) == Some(false))
    };
    if !kinds.windows(2).any(|pair| !pair[0] && pair[1]) && !leading_amount {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut previous = None;
    for index in 0..chars.len() {
        let Some(current) = kind_at(index) else {
            continue;
        };
        if previous.is_some_and(|previous| previous != current) {
            let mut start = index;
            while start > 0 && "(（△▲".contains(chars[start - 1]) {
                start -= 1;
            }
            out.push(start);
        }
        previous = Some(current);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 罫線が行頭の空白の上を通る文字片と一字だけの文字片も、字を失わずに扱う。
    #[test]
    fn a_rule_over_a_leading_space_or_a_single_character_keeps_the_text() {
        for (text, rule) in [(" 合計", 102.0), ("計", 115.0)] {
            let fragment = CellFragment {
                bounds: ParsedBounds {
                    x0: 100.0,
                    y0: 0.0,
                    x1: 130.0,
                    y1: 10.0,
                },
                text: text.to_string(),
                font_size: 10.0,
            };
            let pieces = split_across_boundaries(&fragment, &[rule], false);
            let joined = pieces
                .iter()
                .map(|piece| piece.text.trim())
                .collect::<String>();
            assert_eq!(joined, text.trim());
        }
    }

    /// 空白で区切られた複数列の文字列を、各列境界の近くの空白で分ける。
    #[test]
    fn splits_text_crossing_column_rules_at_spaces() {
        let fragment = CellFragment {
            bounds: ParsedBounds {
                x0: 91.0,
                y0: 0.0,
                x1: 251.0,
                y1: 8.0,
            },
            text: "１ 小学校費 教職員数 普通態容補正".into(),
            font_size: 8.0,
        };
        let pieces = split_across_boundaries(&fragment, &[87.0, 155.0, 199.0, 419.0], false);
        let texts = pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["１ 小学校費", "教職員数", "普通態容補正"]);
        let center = (pieces[1].bounds.x0 + pieces[1].bounds.x1) / 2.0;
        assert!(center > 155.0 && center < 199.0, "{:?}", pieces[1].bounds);
    }

    /// 縦書きの行の末尾の空白では分けない（分けると字の外接矩形が片方の列へ縮む）。
    #[test]
    fn trailing_space_is_not_a_split_point() {
        let fragment = CellFragment {
            bounds: ParsedBounds {
                x0: 667.4,
                y0: 0.0,
                x1: 684.0,
                y1: 8.0,
            },
            text: "九合 ".into(),
            font_size: 8.0,
        };
        let pieces = split_across_boundaries(&fragment, &[675.5], true);
        assert_eq!(pieces, vec![fragment.clone()]);
        // 横書きの文字片はこれまでどおり空白で分ける。
        assert_eq!(
            split_across_boundaries(&fragment, &[675.5], false)[0]
                .bounds
                .x1,
            675.5
        );
    }

    /// 字間を空けた科目と金額を一つにした文字片は、字の種類が変わる位置で罫線ごとに分ける。
    #[test]
    fn spaced_items_and_amounts_split_where_the_kind_changes() {
        let fragment = CellFragment {
            bounds: ParsedBounds {
                x0: 70.0,
                y0: 0.0,
                x1: 227.5,
                y1: 8.0,
            },
            text: "流動資産855流動負債84".into(),
            font_size: 8.0,
        };
        let pieces = split_across_boundaries(&fragment, &[123.0, 148.0, 201.0], false);
        let texts = pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["流動資産", "855", "流動負債", "84"]);
    }

    /// 前の列の金額の続きから始まる文字片も、字の種類が変わる位置で分ける。
    #[test]
    fn a_fragment_starting_with_an_amount_tail_splits_where_the_kind_changes() {
        let fragment = CellFragment {
            bounds: ParsedBounds {
                x0: 498.5,
                y0: 0.0,
                x1: 595.5,
                y1: 8.0,
            },
            text: "549流動負債20651".into(),
            font_size: 8.0,
        };
        let pieces = split_across_boundaries(&fragment, &[505.0, 560.0], false);
        let texts = pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["549", "流動負債", "20651"]);
    }

    /// 末尾の「－」（金額の欄の零）も金額として、科目との境で分ける。
    #[test]
    fn a_trailing_zero_dash_splits_from_the_item_name() {
        let fragment = CellFragment {
            bounds: ParsedBounds {
                x0: 425.5,
                y0: 0.0,
                x1: 535.5,
                y1: 8.0,
            },
            text: "固定負債－".into(),
            font_size: 8.0,
        };
        let pieces = split_across_boundaries(&fragment, &[490.0], false);
        let texts = pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec!["固定負債", "－"]);
    }

    /// 二重罫線の両側の半角の括弧「)(」は、括弧の間で分ける。
    #[test]
    fn brackets_on_both_sides_of_a_double_rule_split() {
        let fragment = CellFragment {
            bounds: ParsedBounds {
                x0: 697.27,
                y0: 0.0,
                x1: 704.0,
                y1: 8.0,
            },
            text: ")(".into(),
            font_size: 8.0,
        };
        let pieces = split_across_boundaries(&fragment, &[700.29, 701.0], false);
        let texts = pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, vec![")", "("]);
    }

    /// 桁区切りのある金額（前の列の金額）で始まり科目が続く文字片は、金額と科目の境で分ける。
    /// 金額に単位が続く値（「5,000円以下の部分」）は分けない。
    #[test]
    fn a_fragment_starting_with_a_grouped_amount_splits_before_the_name() {
        let split = |text: &str| {
            let fragment = CellFragment {
                bounds: ParsedBounds {
                    x0: 186.3,
                    y0: 0.0,
                    x1: 298.0,
                    y1: 8.0,
                },
                text: text.into(),
                font_size: 8.0,
            };
            split_across_boundaries(&fragment, &[241.0], false)
                .into_iter()
                .map(|piece| piece.text)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            split("657,820,447,189住宅宅地債券"),
            ["657,820,447,189", "住宅宅地債券"]
        );
        assert_ne!(split("5,000円以下の部分"), ["5,000円", "以下の部分"]);
    }

    /// 科目の中の「円」（「円滑化」）は金額の字にしない。
    #[test]
    fn yen_inside_an_item_name_is_not_an_amount() {
        let fragment = CellFragment {
            bounds: ParsedBounds {
                x0: 176.3,
                y0: 0.0,
                x1: 346.1,
                y1: 8.0,
            },
            text: "17,966,236,336,976預り住宅金融円滑化緊急対".into(),
            font_size: 8.0,
        };
        let pieces = split_across_boundaries(&fragment, &[241.0], false);
        let texts = pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, ["17,966,236,336,976", "預り住宅金融円滑化緊急対"]);
    }

    /// 負号で始まる金額を並べた文字片は、負号の前で分ける。
    #[test]
    fn negative_amounts_in_one_fragment_split_before_their_signs() {
        let fragment = CellFragment {
            bounds: ParsedBounds {
                x0: 234.5,
                y0: 0.0,
                x1: 456.5,
                y1: 8.0,
            },
            text: "－134,277,215,841－2,393,807,008－12,916,400,119".into(),
            font_size: 8.0,
        };
        let pieces = split_across_boundaries(&fragment, &[310.0, 385.0], false);
        let texts = pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            texts,
            ["－134,277,215,841", "－2,393,807,008", "－12,916,400,119"]
        );
    }

    /// 境界をまたがない要素はそのまま返す。
    #[test]
    fn keeps_fragment_inside_one_column() {
        let fragment = CellFragment {
            bounds: ParsedBounds {
                x0: 10.0,
                y0: 0.0,
                x1: 50.0,
                y1: 8.0,
            },
            text: "inside".into(),
            font_size: 8.0,
        };
        assert_eq!(
            split_across_boundaries(&fragment, &[0.0, 60.0], false).len(),
            1
        );
    }
}
