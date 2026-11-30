//! 元の欄で確認した横位置を、Wordの編集可能なタブで保持する。
use super::*;
use docx_rs::TabValueType;

/// 境界だけがわずかに違う同じ行のwidgetを判定する許容値（point）。
const BASELINE_TOLERANCE: f32 = 0.15;

/// 実段組のないページで、大きな水平空隙によって割れたフォーム行を戻す。
pub(super) fn join(lines: &mut Vec<StructuredTextLine>) {
    let mut kept = 0;
    let mut previous: Option<RowSpan> = None;
    for index in 0..lines.len() {
        let current = RowSpan::from_line(&lines[index]);
        if let Some(joined) = previous
            .zip(current)
            .and_then(|(left, right)| left.followed_by(right))
        {
            let (earlier, remaining) = lines.split_at_mut(index);
            let left = &mut earlier[kept - 1];
            let right = &mut remaining[0];
            left.runs.append(&mut right.runs);
            left.text.push_str(&right.text);
            left.right_x = right.right_x;
            left.top_y = left.top_y.max(right.top_y);
            previous = Some(joined);
            continue;
        }
        if kept != index {
            lines.swap(kept, index);
        }
        previous = current;
        kept += 1;
    }
    lines.truncate(kept);
}

/// 連結済みの欄を再走査せず、フォーム行の範囲を比較する。
#[derive(Clone, Copy)]
struct RowSpan {
    /// 先頭欄の左端。
    left: f32,
    /// 末尾欄の右端。
    right: f32,
    /// 行の最も低い基線。
    low: f32,
    /// 行の最も高い基線。
    high: f32,
}

impl RowSpan {
    /// 行全体を構成する表示欄の範囲を一回の走査で求める。
    fn from_line(line: &StructuredTextLine) -> Option<Self> {
        let mut runs = line.runs.iter();
        let first = Self::from_anchor(anchor(runs.next()?)?);
        runs.try_fold(first, |span, run| {
            span.followed_by(Self::from_anchor(anchor(run)?))
        })
    }

    /// 単独のフォーム欄を一つの範囲として扱う。
    fn from_anchor(field: SourceWidgetAnchor) -> Self {
        Self {
            left: field.left,
            right: field.right,
            low: field.baseline,
            high: field.baseline,
        }
    }

    /// 欄の描画範囲が重ならず、全体が同じ基線にある場合に連結する。
    fn followed_by(self, next: Self) -> Option<Self> {
        let low = self.low.min(next.low);
        let high = self.high.max(next.high);
        (self.right <= next.left && high - low <= BASELINE_TOLERANCE).then_some(Self {
            left: self.left,
            right: next.right,
            low,
            high,
        })
    }
}

/// 全欄が共有する確認済みの基線を、段落の用紙配置へ渡す。
pub(super) fn baseline(line: &StructuredTextLine) -> Option<f32> {
    RowSpan::from_line(line).map(|span| span.high)
}

/// 欄の整列ごとの座標をtab stopにし、全runが次の列までに収まることを確認する。
pub(super) fn paragraph(
    line: &mut StructuredTextLine,
    origin_x: f32,
    page_width: f32,
) -> Option<Paragraph> {
    RowSpan::from_line(line)?;
    let (first, rest) = line.runs.split_first()?;
    if rest.is_empty() {
        return None;
    }
    let first_anchor = anchor(first)?;
    let origin = f64::from(pdf_points_to_indent_twips(origin_x)?);
    let limit = pdf_points_to_twips(page_width)? as f64;
    let first_start = (f64::from(first_anchor.left) * 20.).round();
    if first_start < origin {
        return None;
    }
    let mut last_edge = first_start + width(first, first_anchor)?;
    let mut paragraph = Paragraph::new().add_run(render(first));
    for run in rest {
        let field = anchor(run)?;
        let width = width(run, field)?;
        let (tab, position, offset) = match field.alignment {
            SourceWidgetAlignment::Left => (TabValueType::Left, field.left, 0.),
            SourceWidgetAlignment::Center => (
                TabValueType::Center,
                field.left * 0.5 + field.right * 0.5,
                width * 0.5,
            ),
            SourceWidgetAlignment::Right => (TabValueType::Right, field.right, width),
        };
        let position = (f64::from(position) * 20. - origin).round();
        let start = origin + position - offset;
        if !(1.0..=f64::from(i32::MAX)).contains(&position)
            || start <= last_edge
            || start + width > limit
        {
            return None;
        }
        paragraph =
            source_cell_tab_stops::add_tab(paragraph, position as usize, tab).add_run(render(run));
        last_edge = start + width;
    }
    line.left_x = first_anchor.left;
    line.alignment = ParagraphAlignment::Left;
    Some(paragraph)
}

/// 追加の位置調整・埋め込み幅・ルビが競合しない欄だけを選ぶ。
fn anchor(run: &StructuredTextRun) -> Option<SourceWidgetAnchor> {
    let style = &run.style;
    let StructuredSourceAnchor::Widget(field) = *style.source_anchor.as_deref()? else {
        return None;
    };
    (!style.font_embedded
        && style.ruby.is_none()
        && style.baseline_offset.is_none()
        && style.placement.is_none()
        && style.source_stretch.is_none()
        && !run.text.trim().is_empty()
        && [field.left, field.right, field.baseline]
            .into_iter()
            .all(f32::is_finite)
        && field.left >= 0.
        && field.right > field.left)
        .then_some(field)
}

/// 標準fontの原本の字幅に、Wordの半point単位への丸めを反映する。
fn width(run: &StructuredTextRun, field: SourceWidgetAnchor) -> Option<f64> {
    let size = f64::from(run.style.font_size);
    let word_size = pdf_font_size_to_half_points(run.style.font_size)? as f64 / 2.;
    let measured = (f64::from(field.right) - f64::from(field.left)) * 20.;
    // 隣のstopへ進めるかを判定する際はtwip丸めの余裕も含める。
    Some(measured * (word_size / size) + 1.)
}

/// 欄の両端の空白を整列へ引き継ぎ、編集可能な文字のrunを作る。
fn render(run: &StructuredTextRun) -> Run {
    let mut widget = run.clone();
    widget.text = widget.text.trim().to_owned();
    widget.style.synthetic_separator = false;
    docx_run_from_structured_run(&widget)
}
