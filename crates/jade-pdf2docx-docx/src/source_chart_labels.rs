//! 並走するグラフの目盛りやラベルを、本文の行高を消費せず原本座標へ配置する。
use super::*;

/// グラフのグリッドと仕切り罫線から確認した配置領域。
pub(super) struct Layout {
    /// 隣接するグラフ。
    grids: Vec<jade_pdf2docx_parser::SourceChartGrid>,
    /// 上下の罫線と縦の仕切りで囲まれる見出し・項目の範囲。
    bands: Vec<ParsedBounds>,
    /// 左右の目盛りと両方の描画を確認済みの、一体として配置するグラフ枠。
    independent_scales: bool,
    /// 下軸の実線に十二個の月表示を照合できるプロット。
    month_axes: Vec<MonthAxis>,
    /// 連番の図見出しを確認できた、グラフの上の範囲。
    title_bands: Vec<ParsedBounds>,
}

struct MonthAxis {
    plot: ParsedBounds,
    ticks: [f32; 12],
}

const MONTH_LABELS: [&str; 12] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12月",
];

/// 隣接する二つのグリッドを原本に確認したページで、本文と独立したラベルを選ぶ。
pub(super) fn detect(
    graphics: &[ParsedGraphicElement],
    width: f32,
    has_chart_vectors: bool,
) -> Option<Layout> {
    let plan = jade_pdf2docx_parser::source_chart_grid_plan(graphics, width, has_chart_vectors);
    let grids = plan.grids;
    if let Some(frame) = plan.independent_scale_frame {
        return Some(Layout {
            grids,
            bands: vec![frame],
            independent_scales: true,
            month_axes: Vec::new(),
            title_bands: Vec::new(),
        });
    }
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
    Some(Layout {
        grids,
        bands,
        independent_scales: false,
        month_axes: Vec::new(),
        title_bands: Vec::new(),
    })
}

impl Layout {
    /// 実曲線を復元した独立のグラフでは、罫線表を除いた目盛りと凡例の領域を配置する。
    pub(super) fn from_tick_plots(
        axes: &jade_pdf2docx_parser::SourceTickChartAxes,
        graphics: &[ParsedGraphicElement],
        obstacles: impl Iterator<Item = ParsedBounds>,
        texts: &[&ParsedTextElement],
        spacing: &SourceCharacterSpacing,
    ) -> Option<Self> {
        let bands = axes
            .plot_bounds()
            .map(|plot| ParsedBounds {
                x0: plot.x0 - 18.,
                x1: plot.x1 + 7.,
                y0: plot.y0 - 14.,
                y1: plot.y1 + 4.,
            })
            .collect::<Vec<_>>();
        if bands.windows(2).any(|pair| pair[0].x1 >= pair[1].x0) {
            return None;
        }
        let mut title_bands = bands
            .iter()
            .map(|&band| ParsedBounds {
                y0: band.y1 + 10.,
                y1: band.y1 + 42.,
                ..band
            })
            .collect::<Vec<_>>();
        for obstacle in obstacles {
            let overlaps = |band: &ParsedBounds| bounds_overlap_with_tolerance(*band, obstacle, 0.);
            if bands.iter().any(overlaps) {
                return None;
            }
            if title_bands.iter().any(overlaps) {
                title_bands.clear();
            }
        }
        if !confirmed_title_row(&title_bands, texts, spacing) {
            title_bands.clear();
        }
        Some(Self {
            grids: Vec::new(),
            bands,
            independent_scales: false,
            month_axes: axes
                .plot_bounds()
                .filter_map(|plot| MonthAxis::detect(plot, graphics))
                .collect(),
            title_bands,
        })
    }

    /// 一つの文字要素に結合された別々の図見出しを、実測断片の座標へ戻す。
    pub(super) fn split_title_fragments<'a>(
        &self,
        texts: &mut Vec<&'a ParsedTextElement>,
        spacing: &'a SourceCharacterSpacing,
    ) {
        if self.title_bands.is_empty() {
            return;
        }
        let before = std::mem::take(texts);
        texts.reserve(before.len());
        for text in before {
            if let Some(parts) = spacing.measured_text_fragments(text).filter(|parts| {
                parts.iter().all(|part| {
                    self.title_bands
                        .iter()
                        .any(|band| title_contains(*band, part))
                }) && parts
                    .iter()
                    .flat_map(|part| visible_chars(&part.text))
                    .eq(visible_chars(&text.text))
            }) {
                texts.extend(parts);
            } else {
                texts.push(text);
            }
        }
    }

    /// 月表示の文字列と外接矩形を、十二本の原本目盛りへ対応させる。
    pub(super) fn month_anchor(&self, text: &ParsedTextElement) -> Option<StructuredSourceAnchor> {
        let baseline = text.baseline_y?;
        let size = text.font_size;
        let axis = self.month_axes.iter().find(|axis| {
            (4. ..=12.).contains(&size)
                && (size..=2. * size).contains(&(axis.plot.y0 - baseline))
                && (0. ..=0.75 * size).contains(&(axis.ticks[0] - text.bounds.x0))
                && (0. ..=1.5 * size).contains(&(text.bounds.x1 - axis.ticks[11]))
        })?;
        let chars = text.text.chars().filter(|ch| !ch.is_whitespace());
        if !chars.eq(MONTH_LABELS.iter().flat_map(|label| label.chars())) {
            return None;
        }
        Some(StructuredSourceAnchor::ChartMonths {
            ticks: axis.ticks,
            baseline,
        })
    }

    /// 上枠の右寄せ注記に入る先行空白は、枠の右端を実測して置き換える。
    pub(super) fn right_caption(&self, text: &ParsedTextElement) -> Option<ParsedBounds> {
        if self.month_axes.is_empty() || !text.text.starts_with(' ') {
            return None;
        }
        let anchor = self.anchor(text, false)?;
        self.month_axes
            .iter()
            .any(|axis| {
                anchor.x0 >= axis.plot.x0
                    && (0. ..=8.).contains(&(axis.plot.x1 - anchor.x1))
                    && (0. ..=6.).contains(&(anchor.y0 - axis.plot.y1))
            })
            .then_some(anchor)
    }

    /// 水平の枠で区切られた複数パネルを持つ帳票では、前後の本文も原本ページへ配置する。
    pub(super) fn has_report_bands(&self) -> bool {
        if self.independent_scales {
            return true;
        }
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
        (valid
            && (enclosed
                || self
                    .title_bands
                    .iter()
                    .any(|band| title_contains(*band, text))
                || self.grids.iter().any(|grid| {
                    grid.left - 0.25 <= anchor.x0
                        && anchor.x1 <= grid.right + 27.
                        && grid.bounds_near_level(anchor, 12., 8.)
                })))
        .then_some(anchor)
    }
}

fn visible_chars(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().filter(|ch| !ch.is_whitespace())
}

fn title_contains(band: ParsedBounds, text: &ParsedTextElement) -> bool {
    text.baseline_y.is_some_and(|baseline| {
        band.x0 <= text.bounds.x0
            && text.bounds.x1 <= band.x1
            && (band.y0..=band.y1).contains(&baseline)
            && (7. ..=18.).contains(&text.font_size)
    })
}

/// グラフごとに一つずつ、同じ基線で昇順の「図n」を照合する。
fn confirmed_title_row(
    bands: &[ParsedBounds],
    texts: &[&ParsedTextElement],
    spacing: &SourceCharacterSpacing,
) -> bool {
    let Some(first) = bands.first() else {
        return false;
    };
    let mut markers = Vec::new();
    for &text in texts {
        if !text
            .baseline_y
            .is_some_and(|y| (first.y0 - 1. ..=first.y1 + 1.).contains(&y))
        {
            continue;
        }
        let parts = spacing
            .measured_text_fragments(text)
            .unwrap_or_else(|| std::slice::from_ref(text));
        for part in parts {
            let mut chars = visible_chars(&part.text);
            let (Some('図'), Some(number), None) = (chars.next(), chars.next(), chars.next())
            else {
                continue;
            };
            let value = match number {
                '1'..='9' => number as u32 - '0' as u32,
                '１'..='９' => number as u32 - '０' as u32,
                _ => continue,
            };
            if let Some(index) = bands.iter().position(|band| title_contains(*band, part))
                && let Some(baseline) = part.baseline_y
            {
                markers.push((index, value, baseline));
            }
        }
    }
    markers.sort_unstable_by_key(|marker| marker.0);
    markers.len() == bands.len()
        && markers
            .iter()
            .enumerate()
            .all(|(index, marker)| index == marker.0)
        && markers
            .windows(2)
            .all(|pair| pair[0].1 + 1 == pair[1].1 && (pair[0].2 - pair[1].2).abs() <= 1.)
}

impl MonthAxis {
    fn detect(plot: ParsedBounds, graphics: &[ParsedGraphicElement]) -> Option<Self> {
        let mut ticks = graphics
            .iter()
            .filter_map(|line| {
                let b = line.bounds;
                (!line.dashed
                    && line.stroke_width > 0.
                    && b.x0 == b.x1
                    && b.x0 > plot.x0
                    && b.x0 <= plot.x1
                    && b.y0 == plot.y0
                    && (1. ..=4.).contains(&(b.y1 - b.y0)))
                .then_some(b.x0)
            })
            .collect::<Vec<_>>();
        ticks.sort_unstable_by(f32::total_cmp);
        ticks.dedup();
        let ticks: [f32; 12] = ticks.try_into().ok()?;
        let pitch = (plot.x1 - plot.x0) / 12.;
        (ticks
            .iter()
            .enumerate()
            .all(|(i, tick)| (*tick - plot.x0 - (i + 1) as f32 * pitch).abs() <= 0.5))
        .then_some(Self { plot, ticks })
    }
}

/// 一行を全部配置できる場合に、近接する書式の断片を同じフレームへまとめる。
pub(super) fn paragraphs(line: &StructuredTextLine, page: &ParsedPage) -> Option<Vec<Paragraph>> {
    let mut runs = line.runs.iter();
    let (width, height) = parsed_page_display_size_points(page);
    match runs.clone().next()?.style.source_anchor.as_deref()? {
        StructuredSourceAnchor::ChartMonths { .. } => {
            return month_paragraphs(runs, width, height);
        }
        StructuredSourceAnchor::ChartCaption(_) => {
            return runs.map(|run| caption_paragraph(run, height)).collect();
        }
        _ => {}
    }
    let mut group = FragmentGroup::new(runs.next()?)?;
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

fn caption_paragraph(run: &StructuredTextRun, height: f32) -> Option<Paragraph> {
    let StructuredSourceAnchor::ChartCaption(bounds) = run.style.source_anchor.as_deref()? else {
        return None;
    };
    if run.style.placement.is_some()
        || run.style.ruby.is_some()
        || run.style.source_stretch.is_some()
    {
        return None;
    }
    let mut caption = run.clone();
    caption.text = run.text.trim().to_owned();
    caption.style.synthetic_separator = false;
    let paragraph = Paragraph::new()
        .align(AlignmentType::Right)
        .add_run(docx_run_from_structured_run(&caption));
    frame(
        paragraph,
        bounds.x0,
        bounds.x1,
        bounds.y0,
        run.style.font_size,
        height,
    )
}

fn month_paragraphs<'a>(
    runs: impl Iterator<Item = &'a StructuredTextRun>,
    width: f32,
    height: f32,
) -> Option<Vec<Paragraph>> {
    let mut paragraphs = Vec::new();
    for run in runs {
        let style = &run.style;
        let StructuredSourceAnchor::ChartMonths { ticks, baseline } =
            style.source_anchor.as_deref()?
        else {
            return None;
        };
        if style.ruby.is_some() || style.placement.is_some() || style.source_stretch.is_some() {
            return None;
        }
        let size = style.font_size;
        let half = size * 1.5;
        let mut label = run.clone();
        label.style.synthetic_separator = false;
        label.style.source_spacing = None;
        for (&tick, text) in ticks.iter().zip(MONTH_LABELS) {
            if half > tick || tick + half > width {
                return None;
            }
            text.clone_into(&mut label.text);
            let paragraph = Paragraph::new()
                .align(AlignmentType::Center)
                .add_run(docx_run_from_structured_run(&label));
            paragraphs.push(frame(
                paragraph,
                tick - half,
                tick + half,
                *baseline,
                size,
                height,
            )?);
        }
    }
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
    let StructuredSourceAnchor::Frame(bounds) = *style.source_anchor.as_deref()? else {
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
