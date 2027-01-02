//! 明朝の原本の本文の行を、字の送りの違うヒラギノ明朝で組んでも原本の長さに収める。
//!
//! ヒラギノ明朝 ProN W3 の数字は 0.588em で、原本の明朝の半em（0.5em）より広い。原本は行に
//! 収めるために行の中の約物や括弧の前の空白も詰めて組む。全角で組むと、数字のある行
//! （官報 0315 の「0140102の項、0140103の項、」、0978 の「法第14条」）も、約物を詰めた行
//! （0103）も原本より長くなり、セルの中で折り返したり、横倒しのページで段の境の罫線に
//! かかったりする。字形は変えずに、行の字間だけで原本の長さにそろえる。
use super::*;
use source_line::SourceLine;

/// ヒラギノ明朝 ProN W3 の数字の送り（em）。
const HIRAGINO_DIGIT_EM: f32 = 0.588;
/// ヒラギノ明朝 ProN W3 の小数点・桁区切り（「.」「,」）と欧文の括弧の送り（em）と、原本の
/// 明朝の小数点の送り（1120 の小数点は四分）。
const HIRAGINO_POINT_EM: f32 = 0.314;
const SOURCE_POINT_EM: f32 = 0.25;
/// ヒラギノ明朝 ProN W3 の半角空白の送り（em）。
const HIRAGINO_SPACE_EM: f32 = 0.333;
/// 字間で詰める、はみ出しの上限（行の長さに対する比）。行の長さを合わせる
/// [`fit_to_source_extent`] と同じ。数字の送りの差（一字 0.088em）で説明できる分は数えない。
const MAX_EXCESS_RATIO: f32 = 0.15;
/// 行で合わせるときの、一字あたりのはみ出しの下限（twips）。これより小さいと、1 twip に
/// 切り上げた字間で詰めた分がはみ出しより大きくなる。
const MIN_EXCESS_TWIPS_PER_CHAR: f32 = 0.5;
/// 文字片を一つずつ合わせるときの、数字の最小の数と、はみ出しの下限（字の大きさに対する比）。
/// 段落の約物の詰めは run に字間のある段落を詰めないので、はみ出しの大きい文字片だけにする。
const FRAGMENT_MIN_DIGITS: usize = 3;
const FRAGMENT_MIN_EXCESS_EMS: f32 = 0.4;
/// 数字の無い全角の行を詰める、はみ出しの下限（字の大きさに対する比）。原本が行の中の約物を
/// 半角に詰めた行（0103）は半em以上短い。それより小さい差は字の箱の誤差（縦の行の末尾の
/// 「。」など）で、詰めると縦書きの section の約物の詰め（字間の無い段落だけを詰める）が外れる（0518）。
const FULL_WIDTH_MIN_EXCESS_EMS: f32 = 0.4;

/// 明朝の本文の行が、ヒラギノ明朝で原本の行の両端より長くなる分を詰める。行の字に均しても字が
/// 原本から大きくずれない行はすべての run に同じ字間を付け、ずれる行は原本が詰めた所に字間を
/// 寄せる（[`SourceLine::pieces`]）。文字片ごとではなく行で合わせるのは、原本が継ぎ目の約物を半角に詰めて
/// 次の文字片を前から描くから（0818）。行で合わせられないとき（欧文や字の大きさの違う文字片の
/// ある行）は、[`fragment_spacing`] の字間が残る。本文の行だけに使う。表のセルは文字片ごとに
/// 組み、段落の約物の詰め（`compress_horizontal_sections`）は字間の無い段落だけを詰めるので、
/// セルの一つの文字片に字間を付けると、同じセルの他の文字片が詰まらなくなる。
pub(super) fn fit(
    row: &[&ParsedTextElement],
    runs: &mut [StructuredTextRun],
    source: &SourceCharacterSpacing,
) {
    if runs.iter().any(|run| {
        run.style.placement.is_some()
            || run.style.ruby.is_some()
            || run.style.source_stretch.is_some()
    }) || row.len() != runs.len()
    {
        return;
    }
    // 文字片の前に足した空白は、書き出す形（全角か半角の空白）で行の字に数える。
    let texts = runs
        .iter()
        .map(|run| fragment_gaps::laid_text(run).into_owned())
        .collect::<Vec<_>>();
    // 行の両端の run は、原本の文字片の端の半角空白を落としてある（0713 の「（国 」）。
    let mut trims_ends = false;
    let leads = texts
        .iter()
        .zip(runs.iter())
        .zip(row)
        .enumerate()
        .map(|(index, ((text, run), own))| {
            let body = own.text.as_str();
            let lead = text.strip_suffix(body).or_else(|| {
                let body = if index == 0 {
                    body.trim_start_matches(' ')
                } else {
                    body
                };
                let body = if index + 1 == row.len() {
                    body.trim_end_matches(' ')
                } else {
                    body
                };
                trims_ends = true;
                text.strip_suffix(body)
            })?;
            (lead.is_empty() || run.style.synthetic_separator).then_some(lead)
        })
        .collect::<Option<Vec<_>>>();
    let Some(leads) = leads else {
        return;
    };
    let evened = runs.first().and_then(|run| run.style.source_spacing);
    if runs.iter().any(|run| run.style.source_spacing != evened)
        || evened.is_some()
            && (leads.iter().any(|lead| !lead.is_empty())
                || !compressed_at_punctuation(row)
                || row.iter().any(|text| source.get(text).is_some()))
    {
        return;
    }
    let Some(mut line) = mincho_line(row, &leads, source) else {
        return;
    };
    if trims_ends {
        line.trim_ends();
    }
    // 継ぎ目の約物を詰めた行は、詰めた幅をもう行に均してある（[`fit_to_source_extent`]）。
    // 均すと字がずれる行だけ、詰めた所に寄せる。
    if let Some(evened) = evened {
        if let Some(pieces) = line.pieces(evened) {
            for (run, pieces) in runs.iter_mut().zip(pieces) {
                run.style.spacing_pieces = pieces;
            }
        }
        return;
    }
    let tightened = line.remove_generated_spaces();
    if let Some(texts) = &tightened {
        for ((run, text), lead) in runs.iter_mut().zip(texts).zip(&leads) {
            match text.strip_prefix(lead) {
                Some(body) if !lead.is_empty() => run.text = format!(" {body}"),
                _ => {
                    run.text = text.clone();
                    run.style.synthetic_separator = false;
                    run.style.separator_ems = 0;
                }
            }
        }
    }
    // 空きを測れない見出しは、縦書きの行の欄の間の空きのことがある（官報 0518）。行を詰めるときは数えない。
    let measured = row
        .iter()
        .map(|text| spread_labels::char_gaps(text, source).is_some())
        .collect::<Vec<_>>();
    let labels = SpreadLabels::of(runs, &measured, line.size());
    let Some(spacing) = spacing(&line, 1, 0., labels)
        .or_else(|| spacing(&line, 0, FULL_WIDTH_MIN_EXCESS_EMS, labels))
    else {
        return;
    };
    // 見出しを広げると残りの字が触れるほど詰まる行は、見出しを詰めて組み、行の詰めは段落の約物に任せる
    // （官報 0235・0699 の回号の並び）。
    let limit = -source_line::MAX_PLAIN_SHRINK_EMS * line.size() * 20.;
    if labels.chars > 0 && (spacing as f32) < limit {
        for run in runs.iter_mut() {
            run.style.spread_spacing = None;
        }
        return;
    }
    // 字ごとの位置から詰めた所を求める方は、見出しの空きを扱わない。
    let pieces = (labels.chars == 0).then(|| line.pieces(spacing)).flatten();
    let texts = tightened.unwrap_or(texts);
    // 下線のある run の前の全角の空きは、後で別の run に分ける（`spaced_separator`）ので残す。
    let mut split_off = vec![0; runs.len()];
    for (index, (run, text)) in runs.iter_mut().zip(texts).enumerate() {
        let ems = run.style.separator_ems;
        if run.style.synthetic_separator
            && ems > 0
            && run.style.underline.is_some()
            && let Some(body) = text.strip_prefix(&"\u{3000}".repeat(ems))
        {
            split_off[index] = ems;
            run.text = format!(" {body}");
            continue;
        }
        run.text = text;
        run.style.synthetic_separator = false;
        run.style.separator_ems = 0;
    }
    for (index, run) in runs.iter_mut().enumerate() {
        if measured[index] && spread_labels::added_width(run).is_some() {
            continue;
        }
        run.style.spread_spacing = None;
        run.style.half_em_digit_spacing = Some(spacing);
        run.style.spacing_pieces = pieces
            .as_ref()
            .map(|pieces| without_leading(&pieces[index], split_off[index]))
            .unwrap_or_default();
    }
}

/// 行の中の、均等に空けた見出し。見出しは原本の字間で組むので、行を詰める字に数えない。段落の約物の
/// 詰めは字間のある段落を詰めないので、見出しのある行はここで原本の長さに収める（官報 0235 の「１ 名 称
/// 及 び 記 号 利付国庫債券（２年）（第479回）…」）。
#[derive(Debug, Clone, Copy, Default)]
struct SpreadLabels {
    /// 見出しの字の数。
    chars: usize,
    /// 見出しの字の間の空きと、LibreOffice が行の数字と全角の字の間に空ける幅の合計（pt）。見出しの無い
    /// 行では 0。
    width: f32,
}

impl SpreadLabels {
    /// 字の大きさ `size` の行の run の中の、空きを測れた（`measured`）見出しを数える。
    fn of(runs: &[StructuredTextRun], measured: &[bool], size: f32) -> Self {
        let labels = runs
            .iter()
            .zip(measured)
            .filter(|(_, measured)| **measured)
            .filter_map(|(run, _)| Some((run, spread_labels::added_width(run)?)))
            .fold(Self::default(), |sum, (run, width)| Self {
                chars: sum.chars + fragment_gaps::laid_text(run).trim_end().chars().count(),
                width: sum.width + width,
            });
        if labels.chars == 0 {
            return labels;
        }
        let inside = runs
            .iter()
            .zip(measured)
            .filter(|(run, measured)| **measured && spread_labels::added_width(run).is_some())
            .map(|(run, _)| fragment_gaps::office_digit_gaps(std::slice::from_ref(run)))
            .sum::<usize>();
        // 見出しの中の数字の両脇の幅は、見出しの空きに含まれる。
        let gaps = (fragment_gaps::office_digit_gaps(runs) - inside) as f32;
        Self {
            width: labels.width + gaps * source_line::OFFICE_DIGIT_GAP_EMS * size,
            ..labels
        }
    }
}

/// 字ごとの字間 `pieces` から、先頭の `count` 字の分を除く。
fn without_leading(pieces: &[(usize, i32)], mut count: usize) -> source_line::Pieces {
    pieces
        .iter()
        .filter_map(|&(own, spacing)| {
            let dropped = own.min(count);
            count -= dropped;
            (own > dropped).then_some((own - dropped, spacing))
        })
        .collect()
}

/// 一つの文字片を、その文字片の両端に合わせる字間（はみ出しの大きいものだけ）。
pub(super) fn fragment_spacing(
    text: &ParsedTextElement,
    source: &SourceCharacterSpacing,
) -> Option<i32> {
    spacing(
        &mincho_line(&[text], &[""], source)?,
        FRAGMENT_MIN_DIGITS,
        FRAGMENT_MIN_EXCESS_EMS,
        SpreadLabels::default(),
    )
}

/// 字ごとの字間 `spacing_pieces` を持つ run を、字間ごとの run に分ける。持たない run は `None`。
pub(super) fn split_pieces(run: &StructuredTextRun) -> Option<Vec<StructuredTextRun>> {
    let pieces = &run.style.spacing_pieces;
    if pieces.is_empty()
        || run.style.font_embedded && run.style.source_spacing.is_none()
        || pieces.iter().map(|(count, _)| count).sum::<usize>() != run.text.chars().count()
    {
        return None;
    }
    let mut chars = run.text.chars();
    Some(
        pieces
            .iter()
            .map(|&(count, spacing)| {
                let mut piece = run.clone();
                piece.text = chars.by_ref().take(count).collect();
                let spacing = (spacing != 0).then_some(spacing);
                if run.style.source_spacing.is_some() {
                    piece.style.source_spacing = spacing;
                } else {
                    piece.style.half_em_digit_spacing = spacing;
                }
                piece.style.spacing_pieces = Vec::new();
                piece
            })
            .collect(),
    )
}

/// ヒラギノ明朝 ProN W3 で組んだ字の送り（em）と、そのうち原本の明朝の送りとの差で説明できる
/// 分（em）。送りを見積もれない字（欧文の字や、読みを挟む印 U+FFF9〜FFFB など）は None。
/// 全角の記号（※・Ⅰ・①・□・✓ など）はヒラギノで 1em。
pub(super) fn hiragino_advance(ch: char) -> Option<(f32, f32)> {
    match ch {
        '0'..='9' => Some((HIRAGINO_DIGIT_EM, HIRAGINO_DIGIT_EM - 0.5)),
        '.' | ',' => Some((HIRAGINO_POINT_EM, HIRAGINO_POINT_EM - SOURCE_POINT_EM)),
        '(' | ')' => Some((HIRAGINO_POINT_EM, 0.)),
        ' ' => Some((HIRAGINO_SPACE_EM, 0.)),
        '\u{FFF9}'..='\u{FFFB}' => None,
        '\u{203B}'
        | '\u{2160}'..='\u{217F}'
        | '\u{2460}'..='\u{24FF}'
        | '\u{25A0}'..='\u{27BF}'
        | '\u{3000}'.. => Some((1., 0.)),
        _ => None,
    }
}

/// 大きさのそろった、太くない明朝の文字片の並びを、原本の位置と一緒に読む。`leads` は文字片ごとの、
/// 前に足した空白。
fn mincho_line(
    row: &[&ParsedTextElement],
    leads: &[&str],
    source: &SourceCharacterSpacing,
) -> Option<SourceLine> {
    let size = row.first()?.font_size;
    if !size.is_finite()
        || size <= 0.
        || row.iter().any(|text| {
            (text.font_size - size).abs() > 0.01
                || text.font_weight.is_some_and(|weight| weight > 500)
                || text.font_name.as_deref().is_none_or(|name| {
                    docx_font_name_from_pdf_font_name(name) != "Hiragino Mincho ProN"
                })
        })
    {
        return None;
    }
    Some(SourceLine::read(row, leads, size, source))
}

/// 行を詰める字間（twips、負）。`min_digits` 字以上の数字があり、はみ出しが字の
/// 大きさの `min_excess_ems` 倍以上の時だけ。全角の字は一emで見積もる（官報は行末や継ぎ目の
/// 読点を半角に詰めて組むので、原本はさらに短い）。`labels` の字は詰めない。
fn spacing(
    line: &SourceLine,
    min_digits: usize,
    min_excess_ems: f32,
    labels: SpreadLabels,
) -> Option<i32> {
    let size = line.size();
    // 行の両端の半角空白は文字片の外接に入らない（「ＪＤ5702 」）ので、見積もりに数えない。
    // 全角空白は外接に入る（0077 の「生第67084号　　」）。
    let (mut count, mut digits, mut estimate_ems, mut explained_ems) = (0usize, 0usize, 0., 0.);
    for ch in line.text() {
        let (advance, explained) = hiragino_advance(ch)?;
        count += 1;
        digits += usize::from(ch.is_ascii_digit());
        estimate_ems += advance;
        explained_ems += explained;
    }
    let extent = line.extent();
    let estimate = size * estimate_ems + labels.width;
    let count = count.checked_sub(labels.chars).filter(|count| *count > 0)?;
    let excess = estimate - extent;
    let per_char = excess * 20. / count as f32;
    if digits < min_digits
        || !extent.is_finite()
        || excess < min_excess_ems * size
        || per_char < MIN_EXCESS_TWIPS_PER_CHAR
        || excess - size * explained_ems > MAX_EXCESS_RATIO * estimate
    {
        return None;
    }
    Some(-(per_char.ceil() as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(body: &str, x0: f32, width: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            page: 0,
            text: body.into(),
            font_name: Some("DFHSMinchoRPro6N-W3".into()),
            font_size: 8.,
            font_weight: None,
            fill_color: None,
            baseline_y: None,
            bounds: ParsedBounds {
                x0,
                y0: 300.,
                x1: x0 + width,
                y1: 308.,
            },
        }
    }

    /// 本文の行として文字片を組み、各 run の字間を返す。
    fn row_spacing(row: &[ParsedTextElement]) -> Vec<Option<i32>> {
        let segment = TextRowSegment {
            texts: row.iter().collect(),
            split_from_row: false,
        };
        structured_text_line_from_segment(&segment, &[], 600.)
            .map(|line| line.runs)
            .unwrap_or_default()
            .iter()
            .map(|run| run.style.half_em_digit_spacing)
            .collect()
    }

    /// 均等に空けた見出しのある行（官報 0235 の「１ 名 称 及 び 記 号 利付国庫債券（２年）…」）は、見出しの
    /// 空きも行の長さに数え、見出しの字間を残して、ほかの字で詰める。空きを測れない見出しは数えない。
    #[test]
    fn a_line_with_a_spread_label_is_fitted_by_its_other_characters() {
        let styles = |last: f32, measured: bool| {
            let row = [
                text("名称及び記号", 77., 72.),
                text("利付国庫債券（２年）", 157., 80.),
                text("（第479回）", 229., 44.),
                text("、利付国庫債券（５年）", 269., last),
            ];
            let origins = (0..6)
                .map(|k| {
                    let x = 77. + 12.8 * k as f32;
                    (
                        k,
                        ParsedBounds {
                            x0: x,
                            x1: x,
                            y0: 300.,
                            y1: 300.,
                        },
                    )
                })
                .collect();
            let source = if measured {
                SourceCharacterSpacing::from_glyph_origins([(&row[0], origins)])
            } else {
                SourceCharacterSpacing::default()
            };
            let segment = TextRowSegment {
                texts: row.iter().collect(),
                split_from_row: false,
            };
            structured_text_line_with_guides(
                &segment,
                &[],
                &segment.texts,
                600.,
                None,
                &source,
                None,
            )
            .unwrap()
            .runs
            .into_iter()
            .map(|run| (run.style.spread_spacing, run.style.half_em_digit_spacing))
            .collect::<Vec<_>>()
        };
        // 見出しは 72pt、残りは空きの 1 字と 28 字で 222pt。LibreOffice が数字の両脇に空ける 3.2pt も
        // 足し、原本の 286pt を越える 11pt を 29 字で詰める。
        let fitted = styles(94., true);
        assert_eq!(fitted[0], (Some(96), None));
        assert_eq!(fitted[1..], [(None, Some(-8)); 3]);
        // 残りの字が触れるほど詰める行は、見出しの字間を付けない。
        assert_eq!(styles(84., true), [(None, None); 4]);
        // 空きを測れない見出しは詰めた字と数え、行が原本に収まれば何も詰めない。
        assert!(
            styles(94., false)
                .iter()
                .all(|(_, fitted)| fitted.is_none())
        );
    }

    /// 前に空白を足した見出しも字間を残し、見出しの中の数字の両脇の空きは二度数えない。
    #[test]
    fn a_label_after_a_separator_or_with_digits_keeps_its_spacing() {
        let fitted = |row: &[ParsedTextElement], label: usize, xs: &[f32]| {
            let at = |x| ParsedBounds {
                x0: x,
                x1: x,
                y0: 300.,
                y1: 300.,
            };
            let origins = xs.iter().enumerate().map(|(k, x)| (k as u32, at(*x)));
            let source =
                SourceCharacterSpacing::from_glyph_origins([(&row[label], origins.collect())]);
            let segment = TextRowSegment {
                texts: row.iter().collect(),
                split_from_row: false,
            };
            structured_text_line_with_guides(
                &segment,
                &[],
                &segment.texts,
                600.,
                None,
                &source,
                None,
            )
            .unwrap()
            .runs
        };
        let body = "あ".repeat(20);
        let runs = fitted(
            &[text(&body, 0., 156.), text("名称", 164., 20.)],
            1,
            &[164., 176.],
        );
        assert_eq!(runs[0].style.half_em_digit_spacing, Some(-4));
        assert_eq!(runs[1].style.half_em_digit_spacing, None);
        let pieces = spread_labels::split(&runs[1]).unwrap();
        let laid = pieces
            .iter()
            .map(|piece| (piece.text.as_str(), piece.style.source_spacing))
            .collect::<Vec<_>>();
        assert_eq!(laid, [("\u{3000}", None), ("名", Some(80)), ("称", None)]);
        // 見出しは 5.176em と空き 16pt（空きに数字の両脇の幅を含む）で、続く 20 字の余りは 1.4pt。
        let runs = fitted(
            &[text("第75期", 0., 40.), text(&body, 40., 160.)],
            0,
            &[0., 16., 20., 32.],
        );
        assert_eq!(runs[1].style.half_em_digit_spacing, Some(-2));
    }

    /// 一つの文字片の字間。
    fn own_spacing(text: &ParsedTextElement) -> Option<i32> {
        fragment_spacing(text, &SourceCharacterSpacing::default())
    }

    /// 14 字の半em数字と 6 字の全角（8pt）は原本で 104pt。ヒラギノでは 9.9pt 長くなるので、
    /// 20 字に分けて一字 0.5pt（10 twips）詰める。
    #[test]
    fn half_em_digits_in_a_mincho_run_are_tightened_to_the_source_length() {
        assert_eq!(
            row_spacing(&[text("0140102の項、0140103の項、", 100., 104.)]),
            [Some(-10)]
        );
    }

    /// 官報 0713：行の最後の文字片の後ろに文字抽出が付けた半角空白（「（国 」）は run に残らない。
    /// 空白の無い行と同じに、原本の行の長さに合わせる。
    #[test]
    fn a_space_after_the_last_fragment_does_not_keep_the_line_loose() {
        let row = |last: &str| {
            row_spacing(&[
                text("国立大学法人会計基準（", 445., 88.),
                text("「", 529., 8.),
                text("「国立大学法人会計基準」及び", 533., 112.),
                text("「国立大学法人会計基準注解」", 641., 112.),
                text("報告書」", 749., 32.),
                text(last, 773., 16.),
            ])
        };
        assert_eq!(row("（国 "), [Some(-11); 6]);
    }

    /// 官報 0318：文字の中に持つ読み（U+FFF9 親字 U+FFFA 読み U+FFFB）は行の長さに入らない。読みと
    /// 印を全角と数えて、原本より短く詰めない。
    #[test]
    fn an_inline_reading_does_not_tighten_the_line() {
        let spacing = row_spacing(&[
            text("004 ", 87.2, 12.),
            text(
                "歯科用14カラット金合金\u{FFF9}鉤\u{FFFA}こう\u{FFFB}用線（金58",
                107.2,
                136.,
            ),
            text(".", 240.2, 8.),
            text("33％以上） ", 245.2, 40.),
        ]);
        assert_eq!(spacing, [None; 4]);
    }

    /// ほとんどが数字の行は、数字の送りの差だけで run の長さの 15% に届く。28 字の半em数字と
    /// 12 字の全角は、読点を詰めた原本で 190pt、ヒラギノでは 227.7pt。
    #[test]
    fn runs_made_mostly_of_digits_are_tightened_too() {
        let body = "1086から1090まで、1093から1095まで、1098、1099、1101";
        assert_eq!(row_spacing(&[text(body, 100., 190.)]), [Some(-19)]);
    }

    /// 数字が 2 字だけの行も、ヒラギノの数字の分（2 × 0.088em = 1.4pt）だけ原本より長い。
    /// 横倒しのページで段の境の罫線にかかるので、21 字に分けて一字 2 twips 詰める（0978）。
    #[test]
    fn a_line_with_a_few_digits_is_tightened_to_the_source_length() {
        assert_eq!(
            row_spacing(&[text("きる者（法第14条第１号の規定により文部科", 77., 160.)]),
            [Some(-2)]
        );
    }

    /// 原本は文字片の継ぎ目の読点を半角に詰め、次の文字片を 3pt 前から描く（0818）。文字片ごとに
    /// 合わせると継ぎ目の分だけ行が長いので、行の両端の長さ（99pt）に合わせる。
    #[test]
    fn fragments_joined_after_a_half_width_mark_are_fitted_as_one_line() {
        assert_eq!(
            row_spacing(&[
                text("0140029の項、", 311.2, 51.),
                text("0140031の項、", 359.2, 51.),
            ]),
            [Some(-15), Some(-15)]
        );
    }

    /// 行で合わせられない行（字の大きさの違う文字片がある）でも、数字の文字片は自分の両端に合わせる。
    #[test]
    fn a_line_that_cannot_be_fitted_whole_keeps_the_fit_of_its_digit_fragment() {
        let mut heading = text("見出し", 70., 30.);
        heading.font_size = 10.;
        assert_eq!(
            row_spacing(&[heading, text("0140102の項、0140103の項、", 100., 104.)]),
            [None, Some(-10)]
        );
    }

    /// ヒラギノの数字の差が一字 0.5 twip に満たない長い行は、詰めると原本より短くなるので変えない。
    #[test]
    fn a_shortfall_below_half_a_twip_per_character_is_left_alone() {
        let body = "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほ1";
        assert_eq!(row_spacing(&[text(body, 100., 244.)]), [None]);
    }

    /// 原本は行に収めるために文字片の中の読点を半角に詰める（0103 の 43 字を 42em の 336pt に
    /// 組む）。数字の無い全角だけの行も、全角で組むと 1em 長く段の境の罫線にかかるので、
    /// 43 字に分けて一字 4 twips 詰める。
    #[test]
    fn a_full_width_line_with_marks_compressed_inside_a_fragment_is_fitted() {
        let body = "また、食料の生産から消費等に至るまでの食の循環において、温室効果ガスの排出、化学農薬・";
        assert_eq!(row_spacing(&[text(body, 85., 336.)]), [Some(-4)]);
    }

    /// 原本は括弧の前の空白（文字片の中の半角空白）を詰めて組む（0416 の「製剤基準 （平成」）。
    /// 空白をヒラギノの送り（0.333em）で見積もり、行の両端の 722.4pt に合わせて 92 字に分けて
    /// 一字 2 twips 詰める。
    #[test]
    fn a_line_with_a_space_before_a_bracket_is_fitted() {
        assert_eq!(
            row_spacing(&[
                text(
                    "医薬品、医療機器等の品質、有効性及び安全性の確保等に関する法律",
                    69.6,
                    247.
                ),
                text(
                    "（昭和三十五年法律第百四十五号）第四十二条第一項の規定に基づき、生物学的製剤基準 （平成十六年厚生労働省告示第百五十五号）",
                    322.7,
                    469.3,
                ),
            ]),
            [Some(-2), Some(-2)]
        );
    }

    /// 欧文の括弧（ヒラギノで 0.314em）と全角の記号（⑴・①・※・□、ヒラギノで 1em）のある行も
    /// 見積もって合わせる（0017 の「(イ)(ア)を満たした者」、0112 の「⑴継続企業の前提」）。
    #[test]
    fn a_line_with_ascii_brackets_or_full_width_symbols_is_fitted() {
        assert_eq!(
            row_spacing(&[text("(イ)(ア)を満たした者のうち", 100., 94.)]),
            [Some(-6)]
        );
        assert_eq!(
            row_spacing(&[text("⑴継続企業の前提（会社計算規則", 100., 116.)]),
            [Some(-6)]
        );
    }

    /// 文字片の末尾の空白は文字片の外接に入らない（0232 の「ＪＤ5702 」は 429〜461pt）。末尾の空白を
    /// 見積もりに数えると、原本どおりの長さの文字片を詰めてしまう。
    #[test]
    fn a_trailing_space_outside_the_fragment_bounds_is_not_counted() {
        assert_eq!(own_spacing(&text("ＪＤ5702 ", 429., 32.)), None);
    }

    /// 末尾の全角空白は文字片の外接に入るので数える（0077 の「生第67084号　　」は 3 字・5 桁・
    /// 全角空白 2 字で 60pt。ヒラギノの 63.5pt を 10 字に分けて一字 8 twips 詰める）。
    #[test]
    fn a_trailing_ideographic_space_inside_the_fragment_bounds_is_counted() {
        assert_eq!(
            own_spacing(&text("生第67084号\u{3000}\u{3000}", 100., 60.)),
            Some(-8)
        );
    }

    /// 字の箱の誤差ほどの差（12 字で 1pt）しかない全角の行は詰めない（0518 の縦の行）。
    #[test]
    fn a_full_width_line_short_by_less_than_half_an_em_is_left_alone() {
        assert_eq!(
            row_spacing(&[text("規定に基づき、告示する。", 100., 95.)]),
            [None]
        );
    }

    /// 小数点（DynaFont の私用領域の字から戻した「.」）はヒラギノで 0.314em。原本は「0」
    /// 「.」「217」を 18pt に組むので、ヒラギノの 21.3pt を 5 字に分けて一字 14 twips 詰める（1120）。
    #[test]
    fn a_decimal_number_is_fitted_with_its_point() {
        assert_eq!(
            row_spacing(&[
                text("0", 399.2, 4.),
                text(".", 400.2, 8.),
                text("217", 405.2, 12.),
            ]),
            [Some(-14), Some(-14), Some(-14)]
        );
    }

    #[test]
    fn runs_whose_source_digits_are_not_half_em_keep_their_spacing() {
        assert_eq!(
            row_spacing(&[text("0140102の項、0140103の項、", 100., 118.)]),
            [None]
        );
        assert_eq!(row_spacing(&[text("令和八年", 100., 32.)]), [None]);
        assert_eq!(row_spacing(&[text("12の項", 100., 20.)]), [None]);
    }
}
