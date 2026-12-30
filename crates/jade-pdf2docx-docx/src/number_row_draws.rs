//! 横長のページの、罫線のない数表の一行をつないだ文字片を、数値の欄ごとの描画で分ける。
//!
//! 官報の財政資金の収支表は一行の見出しと数値を一つずつ描く。解析器が一行を一つの文字片につなぐと
//! 欄の左右端が無くなり、数値の列を揃えられない（官報 0319 の「官業収入 54,375,414 4,093,658 …」）。
use super::{
    ParsedBounds, ParsedDocument, ParsedTextElement, SourceCharacterSpacing, WithDrawStarts,
    inner_text_gaps, normalized_bounds, numeric_row_tabs, parsed_page_display_size_points,
    table_grid,
};
use std::collections::{BTreeMap, BTreeSet};

/// 欄の端とみなす、字の大きさに対する描画の間の空きの倍率。
const VALUE_GAP_EMS: f32 = 0.15;
/// 一つだけ離れて置かれた数値の欄の手前の、字の大きさに対する空きの倍率。
const CELL_GAP_EMS: f32 = 1.5;
/// 数表のページか、数表の見出しとみなす、数表の行の文字片の最小の数。
const MIN_NUMBER_ROWS: usize = 3;

/// 表示用紙が横長のページの、縦罫線 `rules`（ページごと）に区切られない数表の行の文字片を、数値の欄の
/// 端で分ける。
///
/// 数表の行は、数値の欄どうしが隣り合うか、前から 1.5 字より離れた数値の欄が二つ以上ある文字片の行。
/// 数表の行が続くページの見出しの行も、離れた欄の間で分ける（「所管　歳出予算現額」）。
/// 見出しと金額だけの行（官報 1053 の「材料費 8,108,250」）は、同じ右端の金額が 3 つ以上並ぶページで分ける。
/// 数値の途中で切れて数値で終わる文字片（「雑収入8」）も、数値の欄の端で分ける。
/// 縦罫線が横切る文字片（囲みの中の左右の「業務費 73,177｜運営費交付金収益 18,750」、官報 0673）は、
/// 同じ欄の中で離れて置いた金額の手前だけで分ける。罫線の所は、後の処理が罫線で分ける。
pub(super) fn split(
    texts: Vec<WithDrawStarts>,
    parsed: &ParsedDocument,
    rules: &BTreeMap<usize, Vec<table_grid::Rule>>,
    spacing: &SourceCharacterSpacing,
) -> Vec<WithDrawStarts> {
    let landscape = parsed
        .pages
        .iter()
        .filter(|page| {
            let (width, height) = parsed_page_display_size_points(page);
            width > height
        })
        .map(|page| page.page_number)
        .collect::<BTreeSet<_>>();
    if landscape.is_empty() {
        return texts;
    }
    let groups = texts
        .iter()
        .map(|(text, starts)| {
            Groups::new(
                text,
                starts
                    .as_deref()
                    .filter(|_| landscape.contains(&text.page))?,
                spacing.draw_boxes(text)?,
            )
        })
        .collect::<Vec<_>>();
    let crossings = texts
        .iter()
        .zip(&groups)
        .map(|((text, _), groups)| match groups {
            Some(_) => crossings(text, rules),
            None => Vec::new(),
        })
        .collect::<Vec<_>>();
    let mut rows = BTreeMap::<usize, Vec<ParsedBounds>>::new();
    for (((text, _), groups), crossings) in texts.iter().zip(&groups).zip(&crossings) {
        if crossings.is_empty() && groups.as_ref().is_some_and(Groups::is_number_row) {
            rows.entry(text.page)
                .or_default()
                .push(normalized_bounds(text.bounds));
        }
    }
    let mut ends = BTreeMap::<usize, Vec<f32>>::new();
    for ((text, _), groups) in texts.iter().zip(&groups) {
        if let Some(groups) = groups {
            ends.entry(text.page)
                .or_default()
                .extend(groups.amount_ends());
        }
    }
    for ends in ends.values_mut() {
        ends.sort_by(f32::total_cmp);
    }
    // 金額の列のあるページでは、列に一つだけの合計の行も分ける。
    let amount_pages = texts
        .iter()
        .zip(&groups)
        .filter(|((text, _), groups)| {
            groups
                .as_ref()
                .is_some_and(|groups| groups.ends_in_column(&ends[&text.page]))
        })
        .map(|((text, _), _)| text.page)
        .collect::<BTreeSet<_>>();
    texts
        .into_iter()
        .zip(groups)
        .zip(crossings)
        .flat_map(|(((text, starts), groups), crossings)| {
            let rows = rows.get(&text.page).map_or(&[][..], Vec::as_slice);
            let table_page = rows.len() >= MIN_NUMBER_ROWS;
            let pieces = groups.and_then(|groups| {
                if !crossings.is_empty() {
                    let cuts = groups.cell_amount_cuts(&crossings);
                    return inner_text_gaps::cut(&text, starts.as_deref()?, &groups.boxes, cuts);
                }
                let mut cuts = Vec::new();
                if groups.is_number_row() || (table_page && groups.is_labelled_number()) {
                    cuts.extend(groups.cuts());
                } else if amount_pages.contains(&text.page)
                    && groups.labelled_amount_end().is_some()
                {
                    cuts.extend(groups.amount_cuts());
                }
                if is_over_rows(&text, rows) {
                    cuts.extend(groups.heading_cuts());
                }
                cuts.sort_unstable();
                cuts.dedup();
                inner_text_gaps::cut(&text, starts.as_deref()?, &groups.boxes, cuts)
            });
            pieces.unwrap_or_else(|| vec![(text, starts)])
        })
        .collect()
}

/// 文字片の幅の半分以上にかかる数表の行 `rows` が続くか。表の見出しがそうなる。
/// 罫線のある表の一つの欄に数値が二つずつ並ぶだけのページ（官報 0712）の「（単位：百万円）」は、
/// その表の見出しではない。
fn is_over_rows(text: &ParsedTextElement, rows: &[ParsedBounds]) -> bool {
    let bounds = normalized_bounds(text.bounds);
    rows.iter()
        .filter(|row| row.x1.min(bounds.x1) - row.x0.max(bounds.x0) >= (bounds.x1 - bounds.x0) / 2.)
        .count()
        >= MIN_NUMBER_ROWS
}

/// 同じ罫線とみなす x の差（pt）。
const SAME_RULE_PT: f32 = 0.1;

/// 文字片を横切る縦罫線の x（昇順）。同じ位置に重ねて引いた罫線は一度だけ調べる。
fn crossings(text: &ParsedTextElement, rules: &BTreeMap<usize, Vec<table_grid::Rule>>) -> Vec<f32> {
    let bounds = normalized_bounds(text.bounds);
    let Some(rules) = rules.get(&text.page) else {
        return Vec::new();
    };
    let mut positions = rules
        .iter()
        .map(|rule| rule.at)
        .filter(|&at| at > bounds.x0 + 1. && at < bounds.x1 - 1.)
        .collect::<Vec<_>>();
    positions.sort_by(f32::total_cmp);
    positions.dedup_by(|at, kept| *at - *kept < SAME_RULE_PT);
    positions.retain(|&at| table_grid::is_ruled(rules, at, bounds.y0, bounds.y1));
    positions
}

/// 描画の組の字の種類。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// 数値と、数値の代わりの「－」。
    Number,
    /// 数値から離れた減の印。
    Sign,
    /// 見出しなどの字。
    Text,
}

/// 続けて描いた描画の組。
struct Group {
    /// 最初の描画の番号。
    first: usize,
    /// 前の組との空き（字の大きさに対する倍率）。
    gap: f32,
    /// 字の種類。
    kind: Kind,
    /// 1 字だけか。
    single: bool,
}

/// 一つの文字片の、空きで離れた描画の組。
struct Groups {
    /// 描画ごとの矩形。
    boxes: Vec<ParsedBounds>,
    /// 左からの組。
    groups: Vec<Group>,
}

impl Groups {
    /// 描画の始まり `starts` と矩形 `boxes`（同じ順と数）から組を作る。
    fn new(
        text: &ParsedTextElement,
        starts: &[(u32, f32)],
        boxes: &[ParsedBounds],
    ) -> Option<Self> {
        if boxes.len() != starts.len()
            || starts.windows(2).any(|pair| pair[0].0 >= pair[1].0)
            || text.font_size.abs() <= 0.
        {
            return None;
        }
        let boxes = boxes
            .iter()
            .copied()
            .map(normalized_bounds)
            .collect::<Vec<_>>();
        // 桁区切りの「,」などの、空きの無い描画は前の組に続ける。
        let mut firsts = vec![(0, 0.)];
        firsts.extend((1..boxes.len()).filter_map(|k| {
            let gap = (boxes[k].x0 - boxes[k - 1].x1) / text.font_size.abs();
            (gap > VALUE_GAP_EMS).then_some((k, gap))
        }));
        let chars = text.text.chars().collect::<Vec<_>>();
        let groups = firsts
            .iter()
            .enumerate()
            .map(|(index, &(first, gap))| {
                let from = starts[first].0 as usize;
                let to = firsts
                    .get(index + 1)
                    .map_or(chars.len(), |&(next, _)| starts[next].0 as usize);
                let body = chars.get(from..to)?;
                Some(Group {
                    first,
                    gap,
                    kind: kind(body),
                    single: body.len() == 1,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self { boxes, groups })
    }

    /// 数表の行か。「令和 8 年 10 月」のように字と数字が交互に並ぶ本文と、「△ 3,559」のように印の
    /// 付いた一つの金額は、数表の行ではない。
    fn is_number_row(&self) -> bool {
        let numbers = |min_gap: f32| {
            self.groups
                .iter()
                .filter(|group| group.kind == Kind::Number && group.gap >= min_gap)
                .count()
        };
        let neighbours = self
            .groups
            .windows(2)
            .any(|pair| pair.iter().all(|group| group.kind != Kind::Text));
        numbers(CELL_GAP_EMS) >= 2 || (neighbours && numbers(0.) >= 2)
    }

    /// 見出しと数値の欄からなる文字片か。一行の途中で切れた「雑 収 入 8」もそうなる。印と金額だけの
    /// 「△ 3,559」は含まない。
    fn is_labelled_number(&self) -> bool {
        self.groups.iter().any(|group| group.kind == Kind::Text)
            && self
                .groups
                .last()
                .is_some_and(|group| group.kind != Kind::Text)
    }

    /// 組の右端。
    fn end(&self, index: usize) -> f32 {
        let next = self
            .groups
            .get(index + 1)
            .map_or(self.boxes.len(), |group| group.first);
        self.boxes[next - 1].x1
    }

    /// 文字片の先頭か、見出しから離れた所にある金額の右端。
    fn amount_ends(&self) -> impl Iterator<Item = f32> + '_ {
        (0..self.groups.len()).filter_map(|index| {
            let group = &self.groups[index];
            let separate = index == 0
                || group.gap >= CELL_GAP_EMS
                || self.groups[index - 1].kind != Kind::Text;
            (group.kind == Kind::Number && separate).then(|| self.end(index))
        })
    }

    /// 見出しの後に離れて置いた金額で終わる文字片の、金額の右端。
    fn labelled_amount_end(&self) -> Option<f32> {
        let end = self.end(self.groups.len() - 1);
        (self.is_labelled_number()
            && self.amount_ends().last() == Some(end)
            && !self.amount_cuts().is_empty())
        .then_some(end)
    }

    /// 見出しの後の金額の右端が、同じページの金額の列 `ends`（昇順）にそろうか。
    fn ends_in_column(&self, ends: &[f32]) -> bool {
        self.labelled_amount_end().is_some_and(|end| {
            let first =
                ends.partition_point(|other| *other < end - numeric_row_tabs::COLUMN_EDGE_PT);
            ends[first..]
                .iter()
                .take_while(|other| **other <= end + numeric_row_tabs::COLUMN_EDGE_PT)
                .take(MIN_NUMBER_ROWS)
                .count()
                == MIN_NUMBER_ROWS
        })
    }

    /// 離れて置いた金額と、その印の手前の、分ける描画の番号。見出しの中の数字（「第 3 期」）は分けない。
    fn amount_cuts(&self) -> Vec<usize> {
        self.cuts_where(|left, right| {
            right.kind != Kind::Text && (left.kind != Kind::Text || right.gap >= CELL_GAP_EMS)
        })
    }

    /// 縦罫線 `rules`（x）が横切る文字片の、同じ欄の中で離れて置いた金額の手前の、分ける描画の番号。
    /// 金額の後にすぐ字が続くもの（均等割付の「令和　８　年」）は分けない。
    fn cell_amount_cuts(&self, rules: &[f32]) -> Vec<usize> {
        // 次の組との空きに罫線があるか、後ろに組が無いか。
        let ruled = |index: usize| {
            self.groups.get(index + 1).is_none_or(|next| {
                let middle = (self.end(index) + self.boxes[next.first].x0) / 2.;
                let half = (middle - self.end(index)).max(0.) + 1.;
                rules.iter().any(|rule| (rule - middle).abs() <= half)
            })
        };
        (1..self.groups.len())
            .filter(|&index| {
                let (left, group) = (&self.groups[index - 1], &self.groups[index]);
                group.kind != Kind::Text
                    && left.kind != Kind::Sign
                    && group.gap >= CELL_GAP_EMS
                    && !ruled(index - 1)
                    && (ruled(index) || self.groups[index + 1].kind != Kind::Text)
            })
            .map(|index| self.groups[index].first)
            .collect()
    }

    /// 見出しの行の、離れた欄を分ける描画の番号。均等割付の 1 字ずつの間は分けない。
    fn heading_cuts(&self) -> Vec<usize> {
        self.cuts_where(|left, right| right.gap >= CELL_GAP_EMS && !(left.single && right.single))
    }

    /// 数値の組の前後の、分ける描画の番号。
    fn cuts(&self) -> Vec<usize> {
        self.cuts_where(|left, right| left.kind != Kind::Text || right.kind != Kind::Text)
    }

    /// 隣り合う組が条件に合う境の、分ける描画の番号。
    fn cuts_where(&self, matches: impl Fn(&Group, &Group) -> bool) -> Vec<usize> {
        self.groups
            .windows(2)
            .filter(|pair| matches(&pair[0], &pair[1]))
            .map(|pair| pair[1].first)
            .collect()
    }
}

/// 減の印「△」の外字。
const MINUS_MARK: char = '\u{e888}';
/// 数値の代わりの「－」の外字。
const DASH_MARK: char = '\u{e61c}';

/// 組の字の種類。桁区切り・小数点・印は、まだ字に置き換えていない外字のことがある。
fn kind(body: &[char]) -> Kind {
    let known = body
        .iter()
        .filter(|c| !('\u{e000}'..='\u{f8ff}').contains(*c))
        .collect::<String>();
    if numeric_row_tabs::is_number(&known) || body.iter().all(|&c| c == DASH_MARK) {
        Kind::Number
    } else if body.iter().all(|&c| c == MINUS_MARK) {
        Kind::Sign
    } else {
        Kind::Text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 描画ごとの字と左右端から、一行をつないだ文字片と描画の始まり・矩形を作る。
    fn row(draws: &[(&str, f32, f32)]) -> (ParsedTextElement, Vec<(u32, f32)>, Vec<ParsedBounds>) {
        let bounds = |x0, x1| ParsedBounds {
            x0,
            y0: 530.,
            x1,
            y1: 538.,
        };
        let mut text = String::new();
        let mut starts = Vec::new();
        for &(body, x0, _) in draws {
            starts.push((text.chars().count() as u32, x0));
            text.push_str(body);
        }
        let element = ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            baseline_y: None,
            page: 0,
            bounds: bounds(draws[0].1, draws[draws.len() - 1].2),
            font_size: 8.,
            font_name: Some("Mincho".into()),
            fill_color: None,
            text,
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
        };
        let boxes = draws.iter().map(|&(_, x0, x1)| bounds(x0, x1)).collect();
        (element, starts, boxes)
    }

    /// 官報 0319 の一行。見出しと数値を欄ごとに分け、見出しの字と桁区切りはつないだままにする。
    #[test]
    fn a_joined_number_row_is_cut_at_its_columns() {
        let (text, starts, boxes) = row(&[
            ("官", 69., 77.),
            ("業", 87., 95.),
            ("54", 133., 141.),
            ("\u{ea75}", 138., 146.),
            ("375 ", 143., 155.),
            ("4,093 ", 197., 217.),
        ]);
        let groups = Groups::new(&text, &starts, &boxes).unwrap();
        assert!(groups.is_number_row());
        let pieces = inner_text_gaps::cut(&text, &starts, &boxes, groups.cuts()).unwrap();
        let pieces = pieces
            .iter()
            .map(|(piece, _)| (piece.text.as_str(), piece.bounds.x0, piece.bounds.x1))
            .collect::<Vec<_>>();
        assert_eq!(
            pieces,
            [
                ("官業", 69., 95.),
                ("54\u{ea75}375", 133., 155.),
                ("4,093", 197., 217.)
            ]
        );
    }

    /// 字と数字が交互に並ぶ日付は分けない。
    #[test]
    fn a_spaced_date_is_not_cut() {
        let (text, starts, boxes) = row(&[
            ("令和", 60., 76.),
            ("8", 79., 83.),
            ("年", 86., 94.),
            ("10", 97., 105.),
            ("月", 108., 116.),
        ]);
        assert!(!Groups::new(&text, &starts, &boxes).unwrap().is_number_row());
    }

    /// 官報 0673 の一行。左右の見出しの後の、離れた数値の欄二つで数表の行とみなす。
    #[test]
    fn two_labelled_amounts_far_apart_make_a_number_row() {
        let (text, starts, boxes) = row(&[
            ("経費", 89., 105.),
            ("5", 219., 223.),
            ("\u{ea75}", 220., 228.),
            ("255", 225., 237.),
            ("研究収益", 260., 292.),
            ("13", 386., 394.),
        ]);
        let groups = Groups::new(&text, &starts, &boxes).unwrap();
        assert!(groups.is_number_row());
        assert_eq!(groups.cuts(), [1, 4, 5]);
    }

    /// 官報 0319・1161 の、途中で切れた行「歳 出 5」と、数値の無い欄の「－ － △」。
    #[test]
    fn broken_rows_and_value_marks_are_cut_too() {
        let (text, starts, boxes) = row(&[("歳", 77., 85.), ("出", 109., 117.), ("5", 123., 127.)]);
        let groups = Groups::new(&text, &starts, &boxes).unwrap();
        assert!(!groups.is_number_row() && groups.is_labelled_number());
        assert_eq!(groups.cuts(), [2]);
        let (text, starts, boxes) = row(&[
            ("\u{e61c}", 221., 229.),
            ("\u{e61c}", 273., 281.),
            ("\u{e888}", 335., 343.),
        ]);
        let groups = Groups::new(&text, &starts, &boxes).unwrap();
        assert_eq!(groups.cuts(), [1, 2]);
    }

    /// 官報 0712: 減の印の付いた一つの金額だけのセルは、数表の行に数えない。
    #[test]
    fn a_signed_amount_is_not_a_number_row() {
        let (text, starts, boxes) = row(&[("\u{e888}", 390., 398.), ("3,559", 404., 424.)]);
        let groups = Groups::new(&text, &starts, &boxes).unwrap();
        assert!(!groups.is_number_row());
        assert!(!groups.is_labelled_number());
    }

    /// 官報 1053: 「材料費 8,108,250」は、右端のそろう金額がほかに二つあれば金額の前で分ける。
    #[test]
    fn a_labelled_amount_is_cut_in_its_column() {
        let (text, starts, boxes) = row(&[
            ("材料費", 108., 132.),
            ("\u{e888}", 180., 188.),
            ("8,108,250", 205., 241.),
        ]);
        let groups = Groups::new(&text, &starts, &boxes).unwrap();
        assert_eq!(groups.amount_cuts(), [1, 2]);
        assert!(groups.ends_in_column(&[240., 241., 241.5]));
        // 列に一つだけの合計（1053 の「経常費用合計」）は、列とはしないが金額の右端を持つ。
        assert!(!groups.ends_in_column(&[241., 312., 312.]));
        assert_eq!(groups.labelled_amount_end(), Some(241.));
        // 本文の中の数字は金額の欄ではない。
        let (text, starts, boxes) = row(&[("第", 108., 116.), ("3", 118., 122.)]);
        let groups = Groups::new(&text, &starts, &boxes).unwrap();
        assert_eq!(groups.labelled_amount_end(), None);
    }

    /// 官報 0319 の見出し「所 管　歳出予算現額」。均等割付の「所 管」はつないだままにする。
    #[test]
    fn a_heading_is_cut_between_far_cells_only() {
        let (text, starts, boxes) = row(&[
            ("所", 69., 77.),
            ("管", 101., 109.),
            ("歳出予算現額", 125., 173.),
        ]);
        let groups = Groups::new(&text, &starts, &boxes).unwrap();
        assert!(!groups.is_number_row());
        assert_eq!(groups.heading_cuts(), [2]);
        let row = |x0, x1| ParsedBounds {
            x0,
            y0: 530.,
            x1,
            y1: 538.,
        };
        assert!(is_over_rows(&text, &[row(61., 421.); 3]));
        assert!(!is_over_rows(&text, &[row(150., 421.); 3]));
        // 罫線のある表の行は、罫線で分ける処理に任せる（官報 0712）。
        let rule = |at| {
            let rule = table_grid::Rule {
                at,
                start: 500.,
                end: 560.,
            };
            BTreeMap::from([(text.page, vec![rule])])
        };
        assert_eq!(crossings(&text, &rule(117.)), [117.]);
        assert!(crossings(&text, &rule(180.)).is_empty());
        // 重ねて引いた罫線は一度だけ調べる。
        let mut repeated = rule(117.);
        let same = repeated[&text.page][0];
        repeated.insert(text.page, vec![same; 50]);
        assert_eq!(crossings(&text, &repeated), [117.]);
    }

    /// 官報 0673 の囲みの一行。中央の罫線の左右それぞれの金額を見出しから分け、罫線の所は分けない。
    #[test]
    fn amounts_on_both_sides_of_a_rule_are_cut_from_their_labels() {
        let (text, starts, boxes) = row(&[
            ("業務費", 81., 105.),
            ("73", 214., 222.),
            ("177", 224., 236.),
            ("運営費収益", 253., 293.),
            ("18", 386., 394.),
        ]);
        let groups = Groups::new(&text, &starts, &boxes).unwrap();
        assert_eq!(groups.cell_amount_cuts(&[239.]), [1, 4]);
        // 罫線ごとに一つの数値の表（0712）と、均等割付の年は分けない。
        assert!(groups.cell_amount_cuts(&[150., 239., 340.]).is_empty());
        let (text, starts, boxes) = row(&[
            ("令和", 60., 76.),
            ("8", 100., 104.),
            ("年", 130., 138.),
            ("金額", 160., 176.),
        ]);
        let groups = Groups::new(&text, &starts, &boxes).unwrap();
        assert!(groups.cell_amount_cuts(&[150.]).is_empty());
    }
}
