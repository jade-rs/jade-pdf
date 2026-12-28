//! 添字復元をまたいで、本文の水平分割の根拠を保持する。
use super::{ParsedTextElement, TextRowSegment, text_column_gutter};

/// 数値の断片も同じ行の欄とみる、行の中の欄の値（数値・「－」・「〃」）の最小の数。
const MIN_TABLE_ROW_VALUES: usize = 3;

/// 添字を復元する前の本文行から、元の水平分割位置を確定する。
pub(super) fn cuts(
    row: &[&ParsedTextElement],
    gutter: Option<text_column_gutter::Gutter>,
) -> Vec<f32> {
    let Some(first) = row.first() else {
        return Vec::new();
    };
    // 段の区切りの罫線がある行も、罫線の外の広い空き（同じ囲みの中で左右に並ぶ見出しと所在地など）
    // では分ける。
    if let Some(rule) = gutter.filter(|gutter| gutter.source_rule) {
        let mut cuts = gap_cuts(row, None);
        if rule.contains(first) {
            cuts.retain(|cut| (cut - rule.x).abs() > RULE_CUT_SLACK_PT);
            cuts.push(rule.x);
            cuts.sort_by(f32::total_cmp);
        }
        return cuts;
    }
    gap_cuts(row, gutter)
}

/// 段の区切りの罫線と同じ分割とみる、空きの中央と罫線の差（pt）。
const RULE_CUT_SLACK_PT: f32 = 12.0;

/// 字の高さに比べて広い空きと、推定した段間で行を分ける位置。
fn gap_cuts(row: &[&ParsedTextElement], gutter: Option<text_column_gutter::Gutter>) -> Vec<f32> {
    let Some(first) = row.first() else {
        return Vec::new();
    };
    let avg_height = row
        .iter()
        .map(|text| (text.bounds.y1 - text.bounds.y0).abs().max(1.0))
        .sum::<f32>()
        / row.len() as f32;
    let mut right = first.bounds.x1;
    let numeric_only = numeric_row(row);
    // 一覧の欄の「〃」（上と同じ）・「－」は、離れていても同じ行の欄（行を分けると一行ごとに行が
    // 増える。官報 0678 の型式承認の一覧）。数値だけの断片も、数値の欄が 3 つ以上並ぶ統計表の行では
    // 同じ行の欄（官報 0718）。
    let dash = |text: &ParsedTextElement| matches!(text.text.trim(), "－" | "―" | "‐" | "—" | "-");
    let filler =
        |text: &ParsedTextElement| matches!(text.text.trim(), "〃" | "同" | "同上") || dash(text);
    let digit = |c: char| c.is_ascii_digit() || ('０'..='９').contains(&c);
    let number = |text: &ParsedTextElement, accounting: bool| {
        let body = text.text.trim();
        !body.is_empty()
            && body.chars().all(|c| {
                digit(c)
                    || matches!(c, ',' | '，' | '.' | '．' | '△' | '▲')
                    || (accounting && matches!(c, '（' | '）' | '(' | ')'))
            })
    };
    let compact_dash =
        |head: &ParsedTextElement, hyphen: &ParsedTextElement, tail: &ParsedTextElement| {
            dash(hyphen)
                && hyphen.bounds.x0 - head.bounds.x1 <= avg_height * 0.5
                && tail.bounds.x0 - hyphen.bounds.x1 <= avg_height * 0.5
        };
    let single = |text: &ParsedTextElement| {
        let body = text.text.trim();
        !body.is_empty() && body.chars().nth(1).is_none()
    };
    // 「資　金　調　達」のような均等割付は、実際に同じ3文字の組に含まれる間隔だけをつなぐ。
    let evenly_spaced = |pieces: &[&ParsedTextElement]| {
        let [first, middle, last] = pieces else {
            return false;
        };
        let first_gap = middle.bounds.x0 - first.bounds.x1;
        let second_gap = last.bounds.x0 - middle.bounds.x1;
        first_gap > 0.0
            && (first_gap - second_gap).abs() <= 0.1 * first_gap.max(second_gap)
            && pieces
                .iter()
                .all(|text| single(text) && !filler(text) && !number(text, true))
    };
    let mut accounting = None;
    let mut table_row = None;
    let mut cuts = Vec::new();
    for (index, text) in row.iter().enumerate().skip(1) {
        let mut keep_wide_gap = || {
            if filler(text) {
                return false;
            }
            // 番地つきの一覧では、括弧入りの通番や1文字の断片を数表の欄とみなさない。
            let accounting = *accounting.get_or_insert_with(|| {
                !row.windows(3).any(|parts| {
                    let [head, hyphen, tail] = parts else {
                        return false;
                    };
                    compact_dash(head, hyphen, tail)
                        && head.text.trim_end().chars().next_back().is_some_and(digit)
                        && tail.text.trim_start().chars().next().is_some_and(digit)
                })
            });
            let number = |text: &ParsedTextElement| number(text, accounting);
            let table_row = *table_row.get_or_insert_with(|| {
                row.iter()
                    .filter(|text| filler(text) || number(text))
                    .take(MIN_TABLE_ROW_VALUES)
                    .count()
                    == MIN_TABLE_ROW_VALUES
            });
            // 「12－８」のように密着した番地は一つの値で、左隣の欄まで連結する根拠にしない。
            let compact_identifier = || {
                row.get(index + 1)
                    .zip(row.get(index + 2))
                    .is_some_and(|(hyphen, tail)| compact_dash(text, hyphen, tail) && number(tail))
            };
            let shares_spaced_label = || {
                index
                    .checked_sub(2)
                    .and_then(|left| row.get(left..=index))
                    .is_some_and(evenly_spaced)
                    || row.get(index - 1..=index + 1).is_some_and(evenly_spaced)
            };
            (!table_row || !(number(text) || (accounting && single(text))) || compact_identifier())
                && !shares_spaced_label()
        };
        if (text.bounds.x0 - right > avg_height * 8.0 && keep_wide_gap())
            || gutter.is_some_and(|g| {
                g.cuts_row(first) && right < g.x && g.x < text.bounds.x0 && !numeric_only
            })
        {
            cuts.push(right / 2.0 + text.bounds.x0 / 2.0);
        }
        right = right.max(text.bounds.x1);
    }
    cuts
}

/// 数値・符号・単位記号だけの短い二断片を、散文の狭い段間の根拠から除く。
pub(super) fn numeric_pair(left: &str, right: &str) -> bool {
    numeric_fragment(left) && numeric_fragment(right)
}

/// 行全体が数値表記の場合だけ散文の段間から除き、散文内の年・巻号は除かない。
pub(super) fn numeric_row(row: &[&ParsedTextElement]) -> bool {
    !row.is_empty() && row.iter().all(|text| numeric_fragment(&text.text))
}

/// 値の妥当性は推測せず、数字を含む短い非散文の表記だけを確認する。
pub(super) fn numeric_fragment(text: &str) -> bool {
    text.len() <= 128
        && text.bytes().any(|c| c.is_ascii_digit())
        && text.chars().all(|c| {
            c.is_ascii_digit()
                || c.is_whitespace()
                || matches!(c, '+' | '-' | '−' | '.' | ',' | '%' | '(' | ')')
        })
}

/// 復元した添字で尺度を再推定せず、元の行の分割位置を使う。
pub(super) fn split<'a>(
    row: &[&'a ParsedTextElement],
    gutter: Option<text_column_gutter::Gutter>,
    cuts: &[f32],
) -> Vec<TextRowSegment<'a>> {
    let Some(first) = row.first() else {
        return Vec::new();
    };
    let mut segments: Vec<Vec<&ParsedTextElement>> = vec![vec![*first]];
    let mut bin = cuts.partition_point(|cut| *cut <= first.bounds.x0);
    for text in row.iter().copied().skip(1) {
        let next = cuts.partition_point(|cut| *cut <= text.bounds.x0);
        if next != bin {
            segments.push(vec![text]);
        } else if let Some(segment) = segments.last_mut() {
            segment.push(text);
        }
        bin = next;
    }
    let split_from_row = segments.len() > 1 || gutter.is_some_and(|gutter| gutter.contains(first));
    segments
        .into_iter()
        .map(|texts| TextRowSegment {
            texts,
            split_from_row,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jade_pdf2docx_parser::ParsedBounds;
    use proptest::prelude::*;

    /// 既知の原点・em高を持つ所有断片を作り、製品の段組推定から期待値を逆算しない。
    fn text(left: f32, right: f32, y: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            page: 0,
            text: "376".into(),
            font_name: None,
            font_size: 10.,
            font_weight: None,
            fill_color: None,
            baseline_y: Some(y),
            bounds: ParsedBounds {
                x0: left,
                x1: right,
                y0: y,
                y1: y + 10.,
            },
        }
    }

    /// 四行で確認した本文の段間だけを作り、上下の短い数値行は根拠へ混ぜない。
    fn body() -> Vec<Vec<ParsedTextElement>> {
        (0..4)
            .map(|i| {
                let mut row = vec![
                    text(90., 294., 700. - i as f32 * 20.),
                    text(318., 522., 700. - i as f32 * 20.),
                ];
                row[0].text = "left prose content".into();
                row[1].text = "right prose content".into();
                row
            })
            .collect()
    }

    /// 一覧の欄の「〃」・「－」・数値は、前の欄から離れていても同じ行に残す（官報 0678）。ほかの
    /// 字は従来どおり広い間隔で分ける。
    #[test]
    fn a_distant_ditto_dash_or_number_stays_in_its_row() {
        let mut row = vec![
            text(61., 101., 700.),
            text(181., 253., 700.),
            text(340., 348., 700.),
        ];
        row[0].text = "第2822号".into();
        row[1].text = "ＦＲＮ－ＳＡ－20".into();
        row[2].text = "〃".into();
        let refs = row.iter().collect::<Vec<_>>();
        assert!(cuts(&refs, None).is_empty());
        row[2].text = "－".into();
        let refs = row.iter().collect::<Vec<_>>();
        assert!(cuts(&refs, None).is_empty());
        // 数値の欄が少ない行の数値は、従来どおり広い間隔で分ける。
        row[2].text = "△1,500".into();
        let refs = row.iter().collect::<Vec<_>>();
        assert_eq!(cuts(&refs, None), vec![296.5]);
        let mut table = vec![
            text(61., 101., 700.),
            text(200., 230., 700.),
            text(320., 350., 700.),
            text(440., 470., 700.),
        ];
        table[0].text = "当座預金".into();
        table[1].text = "1,500".into();
        table[2].text = "－".into();
        table[3].text = "△1,500".into();
        let refs = table.iter().collect::<Vec<_>>();
        assert!(cuts(&refs, None).is_empty());
        row[2].text = "本文".into();
        let refs = row.iter().collect::<Vec<_>>();
        assert_eq!(cuts(&refs, None), vec![296.5]);
    }

    /// 隣の欄の「12－８」は住所の一部で、数値3欄として広い欄間を閉じない。
    #[test]
    fn a_compact_hyphenated_identifier_does_not_close_a_wide_cut() {
        let mut row = [
            text(204., 212., 524.),
            text(217., 249., 524.),
            text(369., 385., 524.),
            text(385., 393., 524.),
            text(393., 401., 524.),
        ];
        for (fragment, value) in row.iter_mut().zip(["⑼", "6520", "12", "－", "８"]) {
            fragment.text = value.into();
        }
        let refs = row.iter().collect::<Vec<_>>();
        assert_eq!(cuts(&refs, None), vec![309.0]);
    }

    /// 等間隔のラベルが左右に並ぶとき、ラベル内の空白だけをつなぐ。
    #[test]
    fn separate_spaced_labels_keep_the_cut_between_them() {
        let mut row = [61., 161., 261., 411., 511., 611.].map(|x| text(x, x + 8., 700.));
        for (piece, value) in row.iter_mut().zip(["資", "金", "額", "内", "訳", "欄"]) {
            piece.text = value.into();
        }
        assert_eq!(cuts(&row.iter().collect::<Vec<_>>(), None), vec![340.0]);
    }

    /// 番地を含む登録一覧では、丸括弧や丸付きの通番を統計表の欄に見立てない。
    #[test]
    fn an_address_register_keeps_the_cut_before_its_index() {
        for index in ["⑵", "（12）"] {
            let mut row = [
                text(60., 70., 524.),
                text(180., 194., 524.),
                text(194., 220., 524.),
                text(250., 262., 524.),
                text(262., 274., 524.),
                text(274., 290., 524.),
            ];
            for (fragment, value) in row
                .iter_mut()
                .zip(["会社", index, "0012", "町21", "－", "３"])
            {
                fragment.text = value.into();
            }
            let refs = row.iter().collect::<Vec<_>>();
            assert_eq!(cuts(&refs, None), vec![125.0], "{index}");
        }
    }

    /// 均等に割り付けた見出しの字（3 字以上同じ間隔）と、統計表の行の 1 字の欄・括弧付きの数値は、
    /// 離れていても同じ行に残す（官報 0362）。2 字だけ離れた字は従来どおり分ける。
    #[test]
    fn spaced_labels_and_table_row_cells_stay_in_their_row() {
        let mut label = [0., 100., 200., 300.]
            .into_iter()
            .map(|x| text(61. + x, 69. + x, 700.))
            .collect::<Vec<_>>();
        for (piece, body) in label.iter_mut().zip(["資", "金", "調", "達"]) {
            piece.text = body.into();
        }
        assert!(cuts(&label.iter().collect::<Vec<_>>(), None).is_empty());
        let pair = &label[..2];
        assert_eq!(cuts(&pair.iter().collect::<Vec<_>>(), None), vec![115.0]);
        let mut total = vec![text(61., 69., 700.), text(161., 169., 700.)];
        total[0].text = "合".into();
        total[1].text = "計".into();
        for (index, x) in [260., 360., 460.].into_iter().enumerate() {
            let mut value = text(x, x + 30., 700.);
            value.text = ["41,557", "（911,391）", "△217,552"][index].into();
            total.push(value);
        }
        assert!(cuts(&total.iter().collect::<Vec<_>>(), None).is_empty());
    }

    /// 段の区切りの罫線がある行も、罫線の外の広い空き（同じ囲みの左右の所在地と見出し）で分ける。
    /// 罫線の近くの空きは罫線の位置で一度だけ分ける。
    #[test]
    fn a_source_rule_row_is_also_cut_at_wide_gaps() {
        let mut row = vec![
            text(61., 180., 700.),
            text(286., 380., 700.),
            text(440., 520., 700.),
        ];
        row[0].text = "東京都千代田区丸の内二丁目".into();
        row[1].text = "損益計算書の要旨".into();
        row[2].text = "第８期決算公告".into();
        let refs = row.iter().collect::<Vec<_>>();
        let rule = text_column_gutter::Gutter::source_rule_for_test(420.0, 600.0, 800.0);
        assert_eq!(cuts(&refs, Some(rule)), vec![233.0, 420.0]);
    }

    /// 本文の外にある全幅数値行は狭い段間で割らず、本文内と従来の広い間隔は分割する。
    #[test]
    fn narrow_body_gutter_does_not_split_leading_or_trailing_numeric_rows() {
        let rows = body();
        let refs = rows
            .iter()
            .map(|row| row.iter().collect())
            .collect::<Vec<_>>();
        let gutter = text_column_gutter::infer(&refs, 612.).unwrap();
        for y in [740., 600.] {
            let row = [text(280., 298., y), text(314., 332., y)];
            assert!(
                cuts(&row.iter().collect::<Vec<_>>(), Some(gutter)).is_empty(),
                "outside body at y={y}"
            );
        }
        let mut within = [text(280., 298., 680.), text(314., 332., 680.)];
        within[0].text = "left prose".into();
        within[1].text = "right prose".into();
        assert!(!cuts(&within.iter().collect::<Vec<_>>(), Some(gutter)).is_empty());
        let wide = [text(90., 108., 740.), text(318., 336., 740.)];
        assert!(!cuts(&wide.iter().collect::<Vec<_>>(), Some(gutter)).is_empty());
    }

    /// 本文と同じ高さでも、数値の表記だけの隙間を散文の段間へ昇格しない。
    #[test]
    fn numeric_fields_do_not_supply_narrow_prose_column_cuts() {
        let rows = body();
        let refs = rows
            .iter()
            .map(|row| row.iter().collect())
            .collect::<Vec<_>>();
        let gutter = text_column_gutter::infer(&refs, 612.).unwrap();
        for (left, right) in [
            ("224", "144"),
            ("224", "7 - 6.67%"),
            ("21.0", "−2.4"),
            ("1,234", "(4.82%)"),
        ] {
            let mut row = [text(280., 298., 680.), text(314., 332., 680.)];
            row[0].text = left.into();
            row[1].text = right.into();
            assert!(
                cuts(&row.iter().collect::<Vec<_>>(), Some(gutter)).is_empty(),
                "{left} | {right}"
            );
        }
        for (left, right) in [
            ("left prose", "144"),
            ("224", "右段本文"),
            ("1e3", "144"),
            ("NaN", "144"),
        ] {
            let mut row = [text(280., 298., 680.), text(314., 332., 680.)];
            row[0].text = left.into();
            row[1].text = right.into();
            assert!(
                !cuts(&row.iter().collect::<Vec<_>>(), Some(gutter)).is_empty(),
                "{left} | {right}"
            );
        }
    }

    /// 散文行に含まれる年や巻号だけを見て、別段の参考文献の末尾を左段へ結合しない。
    #[test]
    fn numeric_suffixes_inside_prose_rows_keep_the_column_cut() {
        let rows = body();
        let refs = rows
            .iter()
            .map(|row| row.iter().collect())
            .collect::<Vec<_>>();
        let gutter = text_column_gutter::infer(&refs, 612.).unwrap();
        let mut row = [
            text(90., 250., 680.),
            text(260., 298., 680.),
            text(314., 400., 680.),
        ];
        row[0].text = "Reference in left column".into();
        row[1].text = "2016.".into();
        row[2].text = "6181, 2018.".into();
        assert!(!cuts(&row.iter().collect::<Vec<_>>(), Some(gutter)).is_empty());
    }

    /// 二段の本文の上に、同じ段間位置へ数値欄を持つ表と全幅captionを配置する。
    fn numerical_table_above_body() -> Vec<Vec<ParsedTextElement>> {
        let mut source = body();
        for text in source.iter_mut().flatten() {
            text.bounds.y0 -= 300.;
            text.bounds.y1 -= 300.;
            text.baseline_y = text.baseline_y.map(|y| y - 300.);
        }
        for i in 0..4 {
            let y = 740. - i as f32 * 20.;
            let mut row = vec![text(90., 230., y), text(240., 280., y), text(320., 522., y)];
            row[0].text = "Model label".into();
            source.push(row);
        }
        let mut caption = text(90., 522., 560.);
        caption.text = "Full width caption above prose".into();
        source.push(vec![caption]);
        source
    }

    /// 表の数値欄と本文の段間が重なっても、新しい本文段組を上の図表へ延ばさない。
    #[test]
    fn refined_prose_gutter_does_not_cut_the_leading_full_width_figure() {
        let source = numerical_table_above_body();
        let refs = source
            .iter()
            .map(|row| row.iter().collect())
            .collect::<Vec<_>>();
        let gutter = text_column_gutter::infer(&refs, 612.)
            .expect("only verified prose supplies body scope");
        let mut figure = [text(280., 298., 600.), text(314., 332., 600.)];
        figure[0].text = "FLOPS label".into();
        figure[1].text = "FLOPS label".into();
        assert!(cuts(&figure.iter().collect::<Vec<_>>(), Some(gutter)).is_empty());
        let legacy = body();
        let refs = legacy
            .iter()
            .map(|row| row.iter().collect())
            .collect::<Vec<_>>();
        let legacy_gutter = text_column_gutter::infer(&refs, 612.).unwrap();
        assert!(
            !cuts(&figure.iter().collect::<Vec<_>>(), Some(legacy_gutter)).is_empty(),
            "retain established legacy cuts outside body"
        );
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]
        /// 座標の倍率・移動・行順によらず、新規の狭い段間を確認済み本文区間へ限定する。
        #[test]
        fn refined_gutter_scope_is_stable_under_affine_changes(scale in 0.5f32..2., shift in -10f32..10.) {
            let transform = |text: &mut ParsedTextElement| {
                text.bounds.x0 = (text.bounds.x0 + shift) * scale;
                text.bounds.x1 = (text.bounds.x1 + shift) * scale;
                text.bounds.y0 = (text.bounds.y0 + shift) * scale;
                text.bounds.y1 = (text.bounds.y1 + shift) * scale;
                text.baseline_y = text.baseline_y.map(|y| (y + shift) * scale);
                text.font_size *= scale;
            };
            let mut source = numerical_table_above_body();
            for text in source.iter_mut().flatten() { transform(text); }
            for reverse in [false, true] {
                if reverse { source.reverse(); }
                let refs = source.iter().map(|row| row.iter().collect()).collect::<Vec<_>>();
                let gutter = text_column_gutter::infer(&refs, 612. * scale).unwrap();
                for (y, should_split) in [(600., false), (380., true)] {
                    let mut row = [text(280., 298., y), text(314., 332., y)];
                    row[0].text = "left prose".into(); row[1].text = "right prose".into();
                    for text in &mut row { transform(text); }
                    prop_assert_eq!(!cuts(&row.iter().collect::<Vec<_>>(), Some(gutter)).is_empty(), should_split);
                }
            }
        }

        /// 一様倍率と平行移動によらず、上下の全幅数値行を本文の段組へ混ぜない。
        #[test]
        fn numeric_rows_do_not_become_prose_columns_under_affine_changes(scale in 0.5f32..2., shift in -10f32..10.) {
            let transform = |text: &mut ParsedTextElement| {
                text.bounds.x0 = (text.bounds.x0 + shift) * scale;
                text.bounds.x1 = (text.bounds.x1 + shift) * scale;
                text.bounds.y0 = (text.bounds.y0 + shift) * scale;
                text.bounds.y1 = (text.bounds.y1 + shift) * scale;
                text.baseline_y = text.baseline_y.map(|y| (y + shift) * scale);
                text.font_size *= scale;
            };
            let mut rows = body();
            for text in rows.iter_mut().flatten() { transform(text); }
            let refs = rows.iter().map(|row| row.iter().collect()).collect::<Vec<_>>();
            let gutter = text_column_gutter::infer(&refs, 612. * scale).unwrap();
            for (y, should_split) in [(740., false), (600., false), (680., true)] {
                let mut row = [text(280., 298., y), text(314., 332., y)];
                if should_split { row[0].text = "left prose".into(); row[1].text = "right prose".into(); }
                for text in &mut row { transform(text); }
                prop_assert_eq!(!cuts(&row.iter().collect::<Vec<_>>(), Some(gutter)).is_empty(), should_split);
            }
        }
    }
}
