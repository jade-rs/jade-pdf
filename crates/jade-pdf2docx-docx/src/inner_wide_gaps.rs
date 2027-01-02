//! 一つの文字片の中で、原本が一字分以上空けた所に、同じ幅の全角の空白を入れる。
//!
//! 官報の決算公告の署名「代表取締役　川村　晃司」（官報 0629）や、特別清算の公告の「清算株式会社　株式会社…」
//! （官報 0813）は、空きを `TJ` の位置補正だけで作る。解析器はその空きに空白を足さないので、つないだ
//! 文字片は「代表取締役川村晃司」になり、姓名の区切りが失われていた。空きは字ごとの原点か描画の矩形で測る。
//! 文字片の中と末尾の抽出された半角空白は [`super::fragment_gaps`] が広げる。
use super::{
    ParsedGraphicElement, ParsedTextElement, SourceCharacterSpacing, is_vertical_line,
    normalized_bounds, spread_labels,
};

/// 全角の空白の数を決めるときの、空きの誤差（字の大きさに対する比）。
const GAP_SLACK_EMS: f32 = 0.25;
/// 空きの幅だけ全角の空白を入れる空白の数の上限。これより広い空きは別の欄の字との間とみて、区切りの空白を
/// 一つだけ入れる（官報 0125 の「【２段（ピット１段）昇降式】　台」。空白が無いと、幅だけから字を均等に空けた
/// 見出しに見える）。
const MAX_SPACES: u32 = 8;

/// 描画の始まりの字の位置と、描画の左端・右端（分からなければ `None`）。
pub(super) type DrawRange = (u32, (f32, Option<f32>));

/// 罫線で分けた文字片 `piece` の右端を、罫線の位置から最後の字の終わりへ戻し、描画の間の空きに全角の
/// 空白を入れる。`draws` は、分ける前の文字片の描画の始まりの字の位置と、描画の左右の端。右端の分からない
/// 描画（Pdfium の文字片。空けた字は一字ずつ別の描画になる）は、字を詰めて描いたとみる。全角の字だけの
/// 文字片に限る。
///
/// 右端が罫線のままだと、詰めて描いた見出し「当期末残高」（官報 0325）や「運営費交付金」（官報 0734）が、
/// 欄の幅いっぱいに均等に空けた見出しに見える。
pub(super) fn measure_piece(piece: &mut ParsedTextElement, draws: &[DrawRange]) {
    let bounds = piece.bounds;
    let size = piece.font_size;
    if size <= 0. || !piece.text.chars().all(spread_labels::is_full_width) {
        return;
    }
    let inside = |x: f32| x >= bounds.x0 - 0.5 && x < bounds.x1 - 0.5;
    let Some(first) = draws.iter().position(|(_, (x, _))| inside(*x)) else {
        return;
    };
    let base = draws[first].0;
    let draws = draws[first..]
        .iter()
        .take_while(|(_, (x, _))| inside(*x))
        .map(|(at, range)| (at - base, *range))
        .collect::<Vec<_>>();
    let chars = piece.text.chars().count() as u32;
    if draws.last().is_none_or(|(last, _)| *last >= chars) {
        return;
    }
    // 描画ごとの字の位置、左端、右端と、詰めて描いた幅。
    let measured = draws
        .iter()
        .enumerate()
        .map(|(index, &(at, (x0, x1)))| {
            let end = draws.get(index + 1).map_or(chars, |next| next.0);
            let solid = (end - at) as f32 * size;
            (at, x0, x1.unwrap_or(x0 + solid), solid)
        })
        .collect::<Vec<_>>();
    let right = measured[measured.len() - 1].2;
    piece.bounds.x1 = right.min(bounds.x1);
    // 字間を空けて描いた描画の空きは、字間として組む。
    if measured
        .iter()
        .any(|(_, x0, x1, solid)| (x1 - x0 - solid).abs() > 0.1 * size)
    {
        return;
    }
    let gaps = measured
        .windows(2)
        .map(|pair| (pair[1].0, (pair[1].1 - pair[0].2) / size))
        .collect::<Vec<_>>();
    // どの描画も一字のときだけ、均等に空けた見出しになりうる。
    if measured.len() == chars as usize && spread_labels::is_even(&piece.text, &gaps) {
        return;
    }
    let spaces = wide_gaps_between(&piece.text, &gaps);
    piece.text = with_spaces(&piece.text, &spaces);
}

/// 文字片 `text` の描画の始まり `starts` に、分かれば描画の右端を添える（[`measure_piece`] に渡す）。
pub(super) fn draw_ranges(
    text: &ParsedTextElement,
    starts: &[(u32, f32)],
    spacing: &SourceCharacterSpacing,
) -> Vec<DrawRange> {
    let boxes = spacing
        .draw_boxes(text)
        .filter(|boxes| boxes.len() == starts.len());
    starts
        .iter()
        .enumerate()
        .map(|(index, &(at, x))| {
            let end = boxes.map(|boxes| normalized_bounds(boxes[index]).x1);
            (at, (x, end))
        })
        .collect()
}

/// 字数からの推定で罫線ごとに分けた文字片 `pieces` のうち、全角の字だけの文字片の左右の端を、罫線の位置から
/// 字の端へ戻す。`text` は分ける前の文字片。
///
/// 字の原点が分かれば、その最初と最後の字に合わせる。分からなければ、最後の文字片を除いて、詰めて組んだ幅と
/// みる。右端が罫線のままだと、詰めて描いた科目「運営費交付金」（官報 0734）が、欄の幅いっぱいに均等に
/// 空けた見出しに見える。
pub(super) fn measure_estimated(
    text: &ParsedTextElement,
    pieces: &mut [ParsedTextElement],
    spacing: &SourceCharacterSpacing,
) {
    let size = text.font_size;
    if size <= 0. || pieces.len() < 2 {
        return;
    }
    let chars = text
        .text
        .chars()
        .enumerate()
        .filter(|(_, ch)| !ch.is_whitespace())
        .map(|(at, _)| at as u32)
        .collect::<Vec<_>>();
    let origins = spacing.glyph_origins(text);
    let origin = |at: Option<&u32>| {
        let (at, origins) = (at?, origins?);
        let found = origins.binary_search_by_key(at, |origin| origin.0).ok()?;
        Some(origins[found].1.x0)
    };
    let last = pieces.len() - 1;
    let mut first_char = 0;
    for (index, piece) in pieces.iter_mut().enumerate() {
        let count = piece.text.chars().filter(|ch| !ch.is_whitespace()).count();
        let (from, to) = (first_char, first_char + count);
        first_char = to;
        if count == 0 || !piece.text.chars().all(spread_labels::is_full_width) {
            continue;
        }
        let bounds = piece.bounds;
        if let (Some(x0), Some(x1)) = (
            origin(chars.get(from)),
            origin(chars.get(to - 1)).map(|x| x + size),
        ) {
            if index > 0 {
                piece.bounds.x0 = x0;
            }
            if index < last {
                piece.bounds.x1 = x1;
            }
        } else if index < last {
            piece.bounds.x1 = bounds.x1.min(bounds.x0 + count as f32 * size);
        }
    }
}

/// 横に並ぶ文字片の全角の字の間に、原本の空きに当たる全角の空白を入れる。
pub(super) fn insert(texts: &mut [ParsedTextElement], spacing: &mut SourceCharacterSpacing) {
    insert_where(texts, spacing, |_| true);
}

/// 縦の罫線をまたがない文字片にだけ、空白を入れる。罫線で文字片を分ける前に組む公告の枠の字に使う。
/// またぐ文字片は、分けた後で [`insert`] が入れる。
pub(super) fn insert_beside_rules(
    texts: &mut [ParsedTextElement],
    graphics: &[ParsedGraphicElement],
    spacing: &mut SourceCharacterSpacing,
) {
    let rules = graphics
        .iter()
        .map(|graphic| (graphic.page, normalized_bounds(graphic.bounds)))
        .filter(|(_, bounds)| is_vertical_line(bounds))
        .collect::<Vec<_>>();
    insert_where(texts, spacing, |text| {
        let bounds = normalized_bounds(text.bounds);
        let y = (bounds.y0 + bounds.y1) / 2.0;
        !rules.iter().any(|(page, rule)| {
            *page == text.page
                && bounds.x0 < rule.x0
                && rule.x0 < bounds.x1
                && rule.y0 <= y
                && y <= rule.y1
        })
    });
}

/// `accept` の文字片に空白を入れる。`accept` は、広い空きのある文字片だけで確かめる。
fn insert_where(
    texts: &mut [ParsedTextElement],
    spacing: &mut SourceCharacterSpacing,
    accept: impl Fn(&ParsedTextElement) -> bool,
) {
    for text in texts {
        let gaps = spread_labels::char_gaps(text, spacing)
            .map(|gaps| wide_gaps(&text.text, &gaps))
            .unwrap_or_default();
        if gaps.is_empty() || !accept(text) {
            continue;
        }
        spacing.insert_spaces(text, &gaps);
        text.text = with_spaces(&text.text, &gaps);
    }
}

/// 字の間の空き `gaps`（[`spread_labels::char_gaps`]）から、全角の空白を入れる字の位置と、その字の前に
/// 入れる数（位置の順）を決める。字の間がどこも同じ空きの文字片は、字間で組む見出し
/// （[`spread_labels`]）なので空。
fn wide_gaps(text: &str, gaps: &[(u32, f32)]) -> Vec<(u32, u32)> {
    if spread_labels::is_even(text, gaps) {
        return Vec::new();
    }
    wide_gaps_between(text, gaps)
}

/// 空き `gaps` のうち、一字分以上の空きの位置と、入れる全角の空白の数。
fn wide_gaps_between(text: &str, gaps: &[(u32, f32)]) -> Vec<(u32, u32)> {
    let chars = text.chars().collect::<Vec<_>>();
    gaps.iter()
        .filter_map(|&(at, ems)| {
            let left = chars.get((at as usize).checked_sub(1)?)?;
            let right = chars.get(at as usize)?;
            let count = if ems > MAX_SPACES as f32 {
                return (!left.is_whitespace()
                    && !right.is_whitespace()
                    && spread_labels::is_full_width(*left)
                    && spread_labels::is_full_width(*right))
                .then_some((at, 1));
            } else {
                ems.round()
            };
            (!left.is_whitespace()
                && !right.is_whitespace()
                && (spread_labels::is_full_width(*left) || spread_labels::is_full_width(*right))
                && count >= 1.
                && (ems - count).abs() <= GAP_SLACK_EMS)
                .then_some((at, count as u32))
        })
        .collect()
}

/// 字の位置 `gaps` の前に全角の空白を入れた文字列。
fn with_spaces(text: &str, gaps: &[(u32, u32)]) -> String {
    let mut gaps = gaps.iter().peekable();
    let mut spaced = String::with_capacity(text.len() + 3 * gaps.len());
    for (at, ch) in text.chars().enumerate() {
        if let Some((_, count)) = gaps.next_if(|(gap, _)| *gap as usize == at) {
            spaced.extend(std::iter::repeat_n('\u{3000}', *count as usize));
        }
        spaced.push(ch);
    }
    spaced
}

#[cfg(test)]
mod tests {
    use super::super::ParsedBounds;
    use super::*;

    /// 一字ごとの原点（字の大きさとの比）を持つ 8pt の文字片。
    fn text(body: &str, ems: &[f32]) -> (ParsedTextElement, Vec<(u32, ParsedBounds)>) {
        let at = |x: f32| ParsedBounds {
            x0: x,
            y0: 741.,
            x1: x,
            y1: 741.,
        };
        let element = ParsedTextElement {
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
                x0: 445.,
                y0: 741.,
                x1: 453. + ems.last().unwrap() * 8.,
                y1: 749.,
            },
        };
        let origins = ems
            .iter()
            .enumerate()
            .map(|(k, em)| (k as u32, at(445. + em * 8.)))
            .collect();
        (element, origins)
    }

    /// 官報 0629 の署名は、肩書きと姓と名の間を一字ずつ空ける。字の原点は足した後も引ける。
    #[test]
    fn a_signature_drawn_in_one_piece_gets_its_wide_gaps() {
        let (element, origins) = text("代表取締役川村晃司", &[0., 1., 2., 3., 4., 6., 7., 9., 10.]);
        let mut spacing = SourceCharacterSpacing::from_glyph_origins([(&element, origins)]);
        let mut texts = [element];
        insert(&mut texts, &mut spacing);
        assert_eq!(texts[0].text, "代表取締役\u{3000}川村\u{3000}晃司");
        let origins = spacing.glyph_origins(&texts[0]).unwrap();
        assert_eq!(origins[5].0, 6);
        assert_eq!(origins[8].0, 10);
    }

    /// 数字の横に寝かせて描いた仮名（官報 0818 の「0140029の項、0140031の項、」）は、原点が字の右端にある。数字の後ろが
    /// 一字分空いて見えるが、次の数字の前では重なるので、空白を入れない。
    #[test]
    fn letters_turned_beside_numbers_get_no_spaces() {
        let (element, origins) = text("29の項、31の項", &[0., 0.5, 2., 3., 3.5, 2.5, 3., 4.5, 5.5]);
        let mut spacing = SourceCharacterSpacing::from_glyph_origins([(&element, origins)]);
        let mut texts = [element];
        insert(&mut texts, &mut spacing);
        assert_eq!(texts[0].text, "29の項、31の項");
    }

    /// 数字と寝かせた仮名だけの文字片は、次の数字との重なりが無い。最後の字の原点が文字片の右端にある。
    #[test]
    fn letters_turned_after_one_number_get_no_spaces() {
        let (mut element, origins) = text("29の項、", &[0., 0.5, 2., 3., 4.]);
        element.bounds.x1 = 445. + 4. * 8.;
        let mut spacing = SourceCharacterSpacing::from_glyph_origins([(&element, origins)]);
        let mut texts = [element];
        insert(&mut texts, &mut spacing);
        assert_eq!(texts[0].text, "29の項、");
    }

    /// 均等に空けた見出しと、詰めて描いた語には空白を入れない。
    #[test]
    fn even_labels_and_solid_words_get_no_spaces() {
        for ems in [[0., 2., 4., 6.], [0., 1., 2., 3.], [0., 1., 2.5, 3.5]] {
            let (element, origins) = text("流動資産", &ems);
            let source = SourceCharacterSpacing::from_glyph_origins([(&element, origins)]);
            let gaps = spread_labels::char_gaps(&element, &source).unwrap();
            assert_eq!(wide_gaps(&element.text, &gaps), []);
        }
    }

    /// 字ごとの原点の無い文書では、描画の矩形の間の空きを使う（官報 0813 の「清算株式会社　株式会社…」）。
    #[test]
    fn gaps_between_draws_count_when_there_are_no_glyph_origins() {
        let (mut element, _) = text("清算株式会社株式会社Ｋ商", &[13.]);
        element.bounds.x0 = 437.;
        element.bounds.x1 = 541.;
        let draw = |x0: f32, x1: f32| ParsedBounds {
            x0,
            x1,
            ..element.bounds
        };
        let draws = vec![(0, draw(437., 485.)), (6, draw(493., 541.))];
        let mut spacing = SourceCharacterSpacing::from_draws([(&element, draws)]);
        let mut texts = [element];
        insert(&mut texts, &mut spacing);
        assert_eq!(texts[0].text, "清算株式会社\u{3000}株式会社Ｋ商");
        assert_eq!(spacing.draw_starts(&texts[0]).unwrap()[1].0, 7);
    }

    /// 罫線をまたぐ文字片は、罫線で分けるまで空白を入れない。二度入れても空白は増えない。
    #[test]
    fn a_piece_across_a_rule_waits_until_it_is_split() {
        let ems = [0., 1., 2., 3., 4., 6., 7., 9., 10.];
        let rule = |x: f32| ParsedGraphicElement {
            page: 0,
            dashed: false,
            stroke_width: 0.5,
            bounds: ParsedBounds {
                x0: x,
                y0: 700.,
                x1: x,
                y1: 800.,
            },
        };
        for (x, expected) in [
            (489., "代表取締役川村晃司"),
            (600., "代表取締役\u{3000}川村\u{3000}晃司"),
        ] {
            let (element, origins) = text("代表取締役川村晃司", &ems);
            let mut spacing = SourceCharacterSpacing::from_glyph_origins([(&element, origins)]);
            let mut texts = [element];
            insert_beside_rules(&mut texts, &[rule(x)], &mut spacing);
            assert_eq!(texts[0].text, expected);
            insert(&mut texts, &mut spacing);
            assert_eq!(texts[0].text, "代表取締役\u{3000}川村\u{3000}晃司");
        }
    }

    /// 広い空きの後の別の欄の字は、一つの空白で区切る（官報 0125）。数字の前の空きには入れない。
    #[test]
    fn a_very_wide_gap_becomes_one_separator() {
        assert_eq!(wide_gaps_between("昇降式台", &[(3, 15.)]), [(3, 1)]);
        assert_eq!(wide_gaps_between("昇降式12", &[(3, 15.)]), []);
        assert_eq!(wide_gaps_between("昇降式台", &[(3, 2.)]), [(3, 2)]);
    }

    /// 官報 0325 の行の全体を描いた文字片は、罫線で分けた後、字の終わりまでの幅と、番号の後の空きを持つ。
    /// 空けて描いた見出しの文字列は変えない。字間を空けた一つの描画（官報 1222 の「流動資産」）は、描画の
    /// 右端まで続く。
    #[test]
    fn a_piece_cut_at_a_rule_ends_at_its_last_character() {
        for (body, draws, expected, end) in [
            (
                "当期末残高",
                vec![(0, (71., None)), (5, (171., None))],
                "当期末残高",
                111.,
            ),
            (
                "Ⅲ連結剰余金",
                vec![(0, (71., Some(79.))), (1, (87., None)), (6, (171., None))],
                "Ⅲ\u{3000}連結剰余金",
                127.,
            ),
            (
                "負債合計",
                [71., 95., 119., 143., 171.]
                    .into_iter()
                    .enumerate()
                    .map(|(at, x)| (at as u32, (x, None)))
                    .collect(),
                "負債合計",
                151.,
            ),
            (
                "流動資産",
                vec![(0, (71., Some(111.))), (4, (171., Some(183.)))],
                "流動資産",
                111.,
            ),
        ] {
            let (mut piece, _) = text(body, &[0.]);
            (piece.bounds.x0, piece.bounds.x1) = (71., 168.);
            measure_piece(&mut piece, &draws);
            assert_eq!(piece.text, expected);
            assert_eq!(piece.bounds.x1, end);
        }
    }

    /// 字数からの推定で分けた文字片は、字の原点が分かればその位置に、分からなければ詰めた幅に収める
    /// （官報 0734 の「運営費交付金」）。
    #[test]
    fn an_estimated_piece_ends_at_its_last_character() {
        for (ems, source) in [
            ([0., 1., 2., 3., 10., 10.5], false),
            ([0., 2., 4., 6., 10., 10.5], true),
        ] {
            let (whole, origins) = text("施設整備12", &ems);
            let spacing = if source {
                SourceCharacterSpacing::from_glyph_origins([(&whole, origins)])
            } else {
                SourceCharacterSpacing::default()
            };
            let mut pieces = [whole.clone(), whole.clone()];
            (pieces[0].text, pieces[0].bounds.x1) = ("施設整備".into(), 520.);
            (pieces[1].text, pieces[1].bounds.x0) = ("12".into(), 520.);
            let end = if source {
                453. + 6. * 8.
            } else {
                445. + 4. * 8.
            };
            measure_estimated(&whole, &mut pieces, &spacing);
            assert_eq!(pieces[0].bounds.x1, end);
            assert_eq!(pieces[1].bounds.x0, 520.);
        }
    }

    /// 空きの多い長い文字片でも、字の位置を字数に比例する時間でずらす。
    #[test]
    fn many_gaps_are_inserted_in_linear_time() {
        let mut x = 0.;
        let ems = (0..200_000)
            .map(|k| {
                x += if k % 2 == 0 { 2. } else { 1. };
                x
            })
            .collect::<Vec<_>>();
        let (element, origins) = text(&"字".repeat(ems.len()), &ems);
        let mut spacing = SourceCharacterSpacing::from_glyph_origins([(&element, origins)]);
        let gaps = (1..100_000).map(|k| (2 * k, 1)).collect::<Vec<_>>();
        let started = std::time::Instant::now();
        spacing.insert_spaces(&element, &gaps);
        assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    }
}
