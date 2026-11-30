//! 並走するグラフの目盛りやラベルを、本文の行高を消費せず原本座標へ配置する。
use super::*;

/// 左右端が異なる多数の線を含む図では、グリッドの組合せ探索を抑える。
const MAX_GRID_SPANS: usize = 128;

/// 同じ左右端に描かれた水平のグリッド線。
struct Grid {
    /// グリッドの左端。
    left: f32,
    /// グリッドの右端。
    right: f32,
    /// 下から上へのグリッド線の高さ。
    levels: Vec<f32>,
}

/// グラフのグリッドと仕切り罫線から確認した配置領域。
pub(super) struct Layout {
    /// 隣接するグラフ。
    grids: Vec<Grid>,
    /// 上下の罫線と縦の仕切りで囲まれる見出し・項目の範囲。
    bands: Vec<ParsedBounds>,
}

/// 隣接する二つのグリッドを原本に確認したページで、本文と独立したラベルを選ぶ。
pub(super) fn detect(graphics: &[ParsedGraphicElement], width: f32) -> Option<Layout> {
    if graphics.len() < 8 {
        return None;
    }
    let mut groups = BTreeMap::<(u32, u32), Grid>::new();
    for graphic in graphics {
        let ParsedBounds { x0, x1, y0, y1 } = graphic.bounds;
        let span = x1 - x0;
        if y0 != y1
            || !y0.is_finite()
            || !x0.is_finite()
            || x0 < 0.
            || x1 > width
            || !(64. ..=width / 3.).contains(&span)
            || !(0.1..=2.).contains(&graphic.stroke_width)
        {
            continue;
        }
        groups
            .entry((x0.to_bits(), x1.to_bits()))
            .or_insert_with(|| Grid {
                left: x0,
                right: x1,
                levels: Vec::new(),
            })
            .levels
            .push(y0);
        if groups.len() > MAX_GRID_SPANS {
            return None;
        }
    }
    let mut groups = groups.into_values().collect::<Vec<_>>();
    groups.retain_mut(|grid| {
        grid.levels.sort_unstable_by(f32::total_cmp);
        grid.levels.dedup();
        grid.levels.len() >= 4
    });
    let mut paired = vec![false; groups.len()];
    for (i, left) in groups.iter().enumerate() {
        let first = groups.partition_point(|right| right.left < left.right + 4.);
        for (j, right) in groups.iter().enumerate().skip(first) {
            if right.left > left.right + 60. {
                break;
            }
            if matched_levels(&left.levels, &right.levels) {
                paired[i] = true;
                paired[j] = true;
            }
        }
    }
    let grids: Vec<_> = groups
        .into_iter()
        .zip(paired)
        .filter_map(|(grid, paired)| paired.then_some(grid))
        .collect();
    let first = grids.first()?;
    let last = grids.last()?;
    let mut boundaries = graphics
        .iter()
        .filter(|rule| {
            let bounds = rule.bounds;
            bounds.y0 == bounds.y1
                && bounds.y0.is_finite()
                && bounds.x0 + 40. < first.left
                && bounds.x1 >= last.right
                && rule.stroke_width > 0.
        })
        .map(|rule| rule.bounds)
        .collect::<Vec<_>>();
    boundaries.sort_unstable_by(|left, right| left.y0.total_cmp(&right.y0));
    let mut bands = Vec::new();
    let boundary = |y: f32| {
        let index = boundaries.partition_point(|rule| rule.y0 < y - 0.1);
        boundaries.get(index).filter(|rule| rule.y0 <= y + 0.1)
    };
    for divider in graphics {
        let ParsedBounds { x0, x1, y0, y1 } = divider.bounds;
        if x0 != x1
            || !(1. ..=15.).contains(&(first.left - x0))
            || !(40. ..=200.).contains(&(y1 - y0))
            || grids.iter().any(|grid| {
                let start = grid.levels.partition_point(|&y| y < y0);
                let end = grid.levels.partition_point(|&y| y <= y1);
                end - start < 3
            })
        {
            continue;
        }
        if let Some((bottom, top)) = boundary(y0).zip(boundary(y1)) {
            bands.push(ParsedBounds {
                x0: bottom.x0.max(top.x0),
                x1: bottom.x1.min(top.x1),
                y0,
                y1,
            });
        }
    }
    bands.sort_unstable_by(|left, right| left.y0.total_cmp(&right.y0));
    Some(Layout { grids, bands })
}

impl Layout {
    /// 水平の枠で区切られた複数パネルを持つ帳票では、前後の本文も原本ページへ配置する。
    pub(super) fn has_report_bands(&self) -> bool {
        let mut lowest = BTreeMap::<(u32, u32), f32>::new();
        for band in &self.bands {
            let top = lowest
                .entry((band.x0.to_bits(), band.x1.to_bits()))
                .or_insert(band.y1);
            if *top <= band.y0 {
                return true;
            }
            *top = top.min(band.y1);
        }
        false
    }

    /// 確認したグラフや枠に収まり、基線を原本で照合できるラベルの座標。
    pub(super) fn anchor(&self, text: &ParsedTextElement, report: bool) -> Option<ParsedBounds> {
        let bounds = text.bounds;
        let baseline = text.baseline_y?;
        let valid = [bounds.x0, bounds.x1, bounds.y0, bounds.y1, baseline]
            .into_iter()
            .all(f32::is_finite)
            && (bounds.y0 - baseline).abs() <= text.font_size * 0.5
            && bounds.x1 > bounds.x0
            && (4. ..=24.).contains(&text.font_size);
        let enclosed = self.bands.iter().any(|band| {
            band.x0 - 0.25 <= bounds.x0
                && bounds.x1 <= band.x1 + 0.25
                && (report || (band.y0 <= baseline && baseline <= band.y1 + 8.))
        });
        let anchor = ParsedBounds {
            y0: baseline,
            ..bounds
        };
        (valid && (enclosed || self.grids.iter().any(|grid| grid.contains(anchor))))
            .then_some(anchor)
    }
}

/// 高さの近い線が両方に複数あり、一行の下線同士の偶然の一致ではないことを確かめる。
fn matched_levels(left: &[f32], right: &[f32]) -> bool {
    let mut matches = 0;
    let mut right = right.iter().copied().peekable();
    for &y in left {
        while right.peek().is_some_and(|other| *other < y - 3.) {
            right.next();
        }
        if right.next_if(|other| *other <= y + 3.).is_some() {
            matches += 1;
            if matches == 4 {
                return true;
            }
        }
    }
    false
}

/// 一行を全部配置できる場合に、近接する書式の断片を同じフレームへまとめる。
pub(super) fn paragraphs(line: &StructuredTextLine, page: &ParsedPage) -> Option<Vec<Paragraph>> {
    let mut runs = line.runs.iter();
    let mut group = FragmentGroup::new(runs.next()?)?;
    let (width, height) = parsed_page_display_size_points(page);
    let mut paragraphs = Vec::new();
    for run in runs {
        let bounds = chart_bounds(run)?;
        if group.includes(run, bounds) {
            group.append(run, bounds);
        } else {
            paragraphs.push(group.frame(width, height)?);
            group = FragmentGroup::new(run)?;
        }
    }
    paragraphs.push(group.frame(width, height)?);
    Some(paragraphs)
}

/// 一つの基線上で隣り合う書式の断片。Word内でもインラインの並びを保つ。
struct FragmentGroup {
    /// 配置左端。
    left: f32,
    /// 原本の最右端。
    right: f32,
    /// 確認済みの基線。
    baseline: f32,
    /// groupの最大font size。
    size: f32,
    /// 直前の文字列の末尾に明示の空白があるか。
    ends_with_space: bool,
    /// 文字と書式を順に追加する。
    paragraph: Paragraph,
}

impl FragmentGroup {
    /// 次の独立したフレームを先頭文字から始める。
    fn new(run: &StructuredTextRun) -> Option<Self> {
        let bounds = chart_bounds(run)?;
        let mut first = run.clone();
        if first.style.synthetic_separator {
            first.text = first.text.strip_prefix(' ')?.to_owned();
            first.style.synthetic_separator = false;
        }
        Some(Self {
            left: bounds.x0,
            right: bounds.x1,
            baseline: bounds.y0,
            size: run.style.font_size,
            ends_with_space: first.text.ends_with(char::is_whitespace),
            paragraph: Paragraph::new().add_run(docx_run_from_structured_run(&first)),
        })
    }

    /// 間に独立した余白がある列や、基線が違う目盛りは別々に配置する。
    fn includes(&self, run: &StructuredTextRun, bounds: ParsedBounds) -> bool {
        (self.baseline - bounds.y0).abs() <= 0.15
            && bounds.x0 >= self.left - 0.25
            && bounds.x0 - self.right <= self.size.max(run.style.font_size) * 0.7
    }

    /// 独立したフレームにせずに次の文字を追加する。
    fn append(&mut self, run: &StructuredTextRun, bounds: ParsedBounds) {
        let gap = bounds.x0 - self.right;
        self.right = self.right.max(bounds.x1);
        self.size = self.size.max(run.style.font_size);
        let mut paragraph = std::mem::take(&mut self.paragraph);
        if gap > self.size * 0.35
            && !self.ends_with_space
            && !run.text.starts_with(char::is_whitespace)
        {
            // 別々のPDF描画命令が作った単語間の余白を、フレーム内の文字間にも残す。
            paragraph = paragraph
                .add_run(text_run(" ").size(pdf_font_size_to_half_points(self.size).unwrap_or(20)));
        }
        self.ends_with_space = run.text.ends_with(char::is_whitespace);
        self.paragraph = paragraph.add_run(docx_run_from_structured_run(run));
    }

    /// 代替fontでも折り返さない余裕を持たせ、確認済みの基線で用紙へ固定する。
    fn frame(self, width: f32, height: f32) -> Option<Paragraph> {
        let right = (self.right + (self.right - self.left).max(self.size * 2.)).min(width);
        frame(
            self.paragraph,
            self.left,
            right,
            self.baseline,
            self.size,
            height,
        )
    }
}

/// 別のルビや垂直位置補正が必要なrunは、従来どおり本文の段落を使う。
fn chart_bounds(run: &StructuredTextRun) -> Option<ParsedBounds> {
    let style = &run.style;
    let StructuredSourceAnchor::Chart(bounds) = *style.source_anchor.as_deref()? else {
        return None;
    };
    (!run.text.trim().is_empty()
        && !run.text.chars().any(char::is_control)
        && style.ruby.is_none()
        && style.baseline_offset.is_none()
        && style.placement.is_none()
        && style.source_stretch.is_none())
    .then_some(bounds)
}

/// タブや書式を保持した段落を、表示座標の原点と基線で用紙に固定する。
pub(super) fn frame(
    paragraph: Paragraph,
    left: f32,
    right: f32,
    baseline: f32,
    size: f32,
    page_height: f32,
) -> Option<Paragraph> {
    let pitch = i32::try_from(pdf_font_size_to_half_points(size)?.checked_mul(10)?).ok()?;
    let x = pdf_points_to_indent_twips(left)?;
    let y = pdf_points_to_indent_twips(page_height - baseline)?.checked_sub(pitch * 4 / 5)?;
    let width = pdf_points_to_indent_twips(right)?.checked_sub(x)?;
    if y < 0 || width <= 0 {
        return None;
    }
    Some(
        paragraph
            .h_anchor("page")
            .v_anchor("page")
            .frame_x(x)
            .frame_y(y)
            .frame_width(u32::try_from(width).ok()?)
            .frame_height(u32::try_from(pitch).ok()?)
            .h_rule("atLeast")
            .wrap("none")
            .line_spacing(native_line_pitch::spacing_twips(pitch, 0, 0)?),
    )
}

impl Grid {
    /// グリッドの横範囲・目盛りの余白に収まり、近くに水平線があるラベルだけ扱う。
    fn contains(&self, bounds: ParsedBounds) -> bool {
        if bounds.x0 < self.left - 0.25 || bounds.x1 > self.right + 27. {
            return false;
        }
        // 上端の目盛りの一段上にある短いグラフ見出しも、本文から独立している。
        let index = self.levels.partition_point(|&y| y < bounds.y0 - 12.);
        self.levels.get(index).is_some_and(|&y| y <= bounds.y0 + 8.)
    }
}
