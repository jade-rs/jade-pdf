//! 背景画像と段の罫線がある横長ページの本文を、原本の位置に置く。
use super::*;
use landscape_positioned_page::{Plan, quarter_turn_page};

/// 通常の本文行を保ち、原本の位置に置く場合だけ使う別の行分割を持つ。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Prepared {
    /// 元のページ全面を覆う背景画像の番号。
    pub(super) image: usize,
    /// 元の横位置を保持するため、大きな空白でも分けた行。
    pub(super) lines: Option<Vec<StructuredTextLine>>,
}

/// 一枚の背景と、本文の左右に文字を持つ原本の長い段間罫を確かめる。
pub(super) fn background_and_divider(
    parsed: &ParsedDocument,
    page_number: usize,
) -> Option<(usize, f32)> {
    let page = quarter_turn_page(parsed, page_number)?;
    let mut images = parsed
        .image_elements
        .iter()
        .enumerate()
        .filter(|(_, image)| image.page == page_number);
    let (index, image) = images.next()?;
    if images.next().is_some() || !image_anchor::matches_rotated_background(image, page) {
        return None;
    }
    let (width, height) = parsed_page_display_size_points(page);
    parsed
        .graphics
        .iter()
        .filter(|rule| rule.page == page_number && !rule.dashed && rule.stroke_width > 0.)
        .map(|rule| normalized_bounds(rule.bounds))
        .filter(|rule| {
            is_vertical_line(rule)
                && (0.18 * width..=0.82 * width).contains(&rule.x0)
                && 0. <= rule.y0
                && rule.y1 <= height
                && rule.y1 - rule.y0 >= height * 0.75
        })
        .any(|rule| {
            let mut left = 0;
            let mut right = 0;
            for fragment in parsed.text_elements.iter().filter(|t| {
                t.page == page_number
                    && !t.text.trim().is_empty()
                    && rule.y0 <= t.bounds.y0
                    && t.bounds.y1 <= rule.y1
            }) {
                left += usize::from(fragment.bounds.x1 < rule.x0);
                right += usize::from(fragment.bounds.x0 > rule.x1);
                if left >= 8 && right >= 8 {
                    return true;
                }
            }
            false
        })
        .then_some((index, height))
}

/// 大きく離れた本文断片を分け、横長の用紙上端に移した柱は一つの行に保つ。
pub(super) fn split_cuts(
    rows: &[Vec<&ParsedTextElement>],
    original: &[Vec<f32>],
    height: f32,
) -> Option<Vec<Vec<f32>>> {
    let mut gaps = Vec::new();
    let mut column_starts = BTreeMap::<i32, usize>::new();
    for (index, row) in rows.iter().enumerate() {
        if row.iter().any(|fragment| fragment.bounds.y1 > height) {
            continue;
        }
        let mut rightmost: Option<&ParsedTextElement> = None;
        for &fragment in row.iter().filter(|text| !text.text.trim().is_empty()) {
            if let Some(previous) = rightmost {
                let start = previous.bounds.x1;
                let end = fragment.bounds.x0;
                let em = fragment.font_size.max(previous.font_size);
                if end - start > 1.
                    && let Some(column) = pdf_points_to_indent_twips(end)
                {
                    let large = end - start > 2.5 * em;
                    if large {
                        *column_starts.entry(column).or_default() += 1;
                    }
                    gaps.push((index, start, end, column, large));
                }
            }
            if rightmost.is_none_or(|previous| previous.bounds.x1 < fragment.bounds.x1) {
                rightmost = Some(fragment);
            }
        }
    }
    let mut split: Option<Vec<Vec<f32>>> = None;
    for (row, start, end, column, large) in gaps {
        // 幅の短い空白でも、大きな空白で始まる同じ欄が原本に繰り返されれば境界を使う。
        if (large || column_starts.get(&column).is_some_and(|&count| count >= 3))
            && !original[row].iter().any(|&cut| start < cut && cut < end)
        {
            split.get_or_insert_with(|| original.to_vec())[row].push(f32::midpoint(start, end));
        }
    }
    split.map(|mut split| {
        for cuts in &mut split {
            cuts.sort_by(f32::total_cmp);
        }
        split
    })
}

/// 各本文行が原本の用紙内に収まる場合に、流し込みによる不要な改ページを避ける。
pub(super) fn plan<'a>(parsed: &'a ParsedDocument, text: &StructuredTextPage) -> Option<Plan<'a>> {
    let prepared = text.landscape_prose.as_ref()?;
    let page = quarter_turn_page(parsed, text.page)?;
    let (width, height) = parsed_page_display_size_points(page);
    let lines = prepared.lines.as_deref().unwrap_or(&text.lines);
    let paragraphs = landscape_positioned_page::paragraphs(lines, width, height, |_| false)?;
    Some(Plan {
        page,
        images: vec![prepared.image],
        paragraphs,
        tables: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 行の分割を確認する幅と高さの文字片を作る。
    fn fragment(text: &str, x0: f32, x1: f32, y1: f32) -> ParsedTextElement {
        ParsedTextElement {
            page: 0,
            text: text.to_owned(),
            bounds: ParsedBounds {
                x0,
                y0: y1 - 8.,
                x1,
                y1,
            },
            font_name: None,
            font_size: 8.,
            font_weight: None,
            fill_stroke_width: None,
            fill_color: None,
            baseline_y: None,
            source_background: None,
        }
    }

    /// 原本の大きな空白を保ち、柱と既存の段間を重ねて分けない。
    #[test]
    fn preserves_distinct_fragments_without_splitting_the_running_head() {
        let left = fragment("本文", 30., 46., 100.);
        let word = fragment("続き", 50., 66., 100.);
        let space = fragment("　", 90., 107., 100.);
        let right = fragment("別の欄", 120., 145., 100.);
        let header_left = fragment("日付", 40., 56., 605.);
        let header_right = fragment("柱", 300., 308., 603.);
        let rows = [
            vec![&left, &word, &space, &right],
            vec![&left, &right],
            vec![&header_left, &header_right],
        ];
        let original = [vec![], vec![100.], vec![]];
        let cuts = split_cuts(&rows, &original, 595.).unwrap();
        assert_eq!(cuts, [vec![93.], vec![100.], vec![]]);
    }

    /// 大きな空白で始まる欄を三行で確認した場合だけ、前の欄が長い行も同じ位置で分ける。
    #[test]
    fn repeated_field_starts_preserve_a_narrower_gap() {
        let short = fragment("短い名前", 30., 62., 100.);
        let short_second = fragment("短い名前", 30., 62., 90.);
        let short_third = fragment("短い名前", 30., 62., 85.);
        let long = fragment("十分に長い名前", 30., 91., 80.);
        let address = fragment("住所", 100., 116., 100.);
        let second = fragment("住所", 100., 116., 90.);
        let third = fragment("住所", 100., 116., 85.);
        let last = fragment("住所", 100., 116., 80.);
        let rows = [
            vec![&short, &address],
            vec![&short_second, &second],
            vec![&short_third, &third],
            vec![&long, &last],
        ];
        let original = vec![Vec::new(); rows.len()];
        let cuts = split_cuts(&rows[1..], &original[1..], 595.).unwrap();
        assert!(cuts[2].is_empty());
        let cuts = split_cuts(&rows, &original, 595.).unwrap();
        assert_eq!(cuts[3], [95.5]);
    }
}
