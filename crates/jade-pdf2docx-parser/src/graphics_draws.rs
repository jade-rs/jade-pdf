//! 罫線本文を借用byteで走査し、作業・結果配列の全容量を予約する。
use super::{
    DecodeBudget, ParsedBounds, ParsedFillElement, ParsedGraphicElement, concat_matrix,
    is_axis_aligned, normalized_bounds, thin_path_segments_to_line, thin_rect_to_line,
    transform_point, transform_rect_bounds,
};
use crate::syntax::{Lexer, Token};
use crate::{metadata, page_attributes::number_value, resource_resolver::ResourceResolver};

/// 塗りつぶした矩形と、その枠線。
#[derive(Default)]
pub(super) struct Boxes {
    /// 白以外で塗った矩形。
    pub(super) fills: Vec<ParsedFillElement>,
    /// 矩形に引いた枠線。塗らない矩形と白い塗りの矩形も含む。
    pub(super) outlines: Vec<SourceBoxOutline>,
    /// 直前に枠線を付けずに塗った矩形（ページ、範囲、塗り色）。続けて同じ矩形に引く線を枠線とみなす。
    painted: Option<(usize, [f32; 4], [u8; 3])>,
    /// 直前に読んだ命令列の終わりの、ページと線の設定。同じページの次の命令列へ引き継ぐ。
    pen: Option<(usize, Pen)>,
}

/// 枠線を描く設定。
#[derive(Clone, Copy)]
struct Pen {
    /// 線の色（RGB）。
    color: [u8; 3],
    /// 座標変換前の線幅。
    width: f32,
    /// 破線の刻み。実線では`None`。
    dash: Option<Dash>,
}

/// 破線の刻み（座標変換前）。
#[derive(Clone, Copy, Debug, PartialEq)]
struct Dash {
    /// 最初の線分の長さ。
    on: f32,
    /// 長さの違う線分を交互に描くか（一点鎖線など）。
    mixed: bool,
}

/// 枠線の破線の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceBoxDash {
    /// 線の太さほどの点。
    Dot,
    /// 短い線分。
    Short,
    /// 中ほどの長さの線分。
    Medium,
    /// 長い線分。
    Long,
    /// 長さの違う線分の繰り返し。
    Mixed,
}

impl Dash {
    /// 線の太さに対する線分の長さから、破線の種類を選ぶ。
    fn kind(self, width: f32) -> SourceBoxDash {
        match self.on / width {
            _ if self.mixed => SourceBoxDash::Mixed,
            ratio if ratio <= 1.5 => SourceBoxDash::Dot,
            ratio if ratio <= 3.5 => SourceBoxDash::Short,
            ratio if ratio <= 6.0 => SourceBoxDash::Medium,
            _ => SourceBoxDash::Long,
        }
    }
}

/// 枠線を引いた矩形。
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SourceBoxOutline {
    /// 0始まりのページ番号。
    pub page: usize,
    /// 枠線の中心が四辺にある矩形。
    pub bounds: ParsedBounds,
    /// 塗り色（RGB）。塗らない矩形では`None`。
    pub fill: Option<[u8; 3]>,
    /// 枠線の色（RGB）。
    pub color: [u8; 3],
    /// 枠線の幅（pt）。
    pub width: f32,
    /// 破線の種類。実線では`None`。
    #[serde(default)]
    pub dash: Option<SourceBoxDash>,
}

/// 矩形に引いた線を、枠線として記録する。一部が切り抜かれる矩形は記録しない。
fn emit_outline(
    budget: &DecodeBudget,
    outlines: &mut Vec<SourceBoxOutline>,
    page: usize,
    [x, y, w, h]: [f32; 4],
    fill: Option<[u8; 3]>,
    state: &State,
) -> Option<()> {
    let bounds = ParsedBounds {
        x0: x.min(x + w),
        y0: y.min(y + h),
        x1: x.max(x + w),
        y1: y.max(y + h),
    };
    let (horizontal, vertical) =
        super::stroked_rectangles::axis_stroke_widths(state.pen.width, state.matrix);
    let width = horizontal.max(vertical);
    let cut = state.clip.is_some_and(|[x0, y0, x1, y1]| {
        bounds.x0 < x0 || bounds.y0 < y0 || bounds.x1 > x1 || bounds.y1 > y1
    });
    if cut
        || state.pen.color.iter().all(|channel| *channel >= 250)
        || !(width.is_finite() && width > 0.0)
        || ![bounds.x0, bounds.y0, bounds.x1, bounds.y1]
            .iter()
            .all(|v| v.is_finite())
    {
        return Some(());
    }
    push(
        budget,
        outlines,
        SourceBoxOutline {
            page,
            bounds,
            fill,
            color: state.pen.color,
            width,
            dash: state.pen.dash.map(|dash| dash.kind(state.pen.width)),
        },
    )
}

/// q/Qで保存・復元する罫線描画状態。
#[derive(Clone, Copy)]
struct State {
    /// 現在の座標変換行列。
    matrix: [f32; 6],
    /// 現在の線幅。
    width: f32,
    /// 有効なPDF dash配列で描かれる線か。
    dashed: bool,
    /// Device色で確認した非strokeの白。未知の色命令で解除する。
    white_fill: bool,
    /// 現在の塗り色（RGB）。
    fill: [u8; 3],
    /// 枠線を描く設定。
    pen: Pen,
    /// 矩形の clip（ページ空間の x0, y0, x1, y1）。矩形でない clip は追わない。
    clip: Option<[f32; 4]>,
}

/// q保存の全slotを検査するための実際の状態容量。
#[cfg(test)]
pub(super) const SAVED_STATE_BYTES: usize = size_of::<State>();

impl Default for State {
    /// 恒等行列とPDFの既定線幅を返す。
    fn default() -> Self {
        Self {
            matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            width: 1.0,
            dashed: false,
            white_fill: false,
            fill: [0, 0, 0],
            pen: Pen {
                color: [0, 0, 0],
                width: 1.0,
                dash: None,
            },
            clip: None,
        }
    }
}

/// 初回4slot・倍増後の全容量を予約して値を移す。
fn push<T>(budget: &DecodeBudget, values: &mut Vec<T>, value: T) -> Option<()> {
    if budget.is_stopped() {
        return None;
    }
    if values.len() == values.capacity() {
        let capacity = values.capacity().saturating_mul(2).max(4);
        let mut replacement = budget.metadata_vector(capacity)?;
        replacement.append(values);
        *values = replacement;
    }
    values.push(value);
    Some(())
}

/// 現在のサブパスを始点に戻し、軸に平行な閉鎖辺を保持する。
fn close_subpath(
    budget: &DecodeBudget,
    segments: &mut Vec<ParsedBounds>,
    point: &mut Option<(f32, f32)>,
    start: Option<(f32, f32)>,
) -> Option<()> {
    if let (Some((x0, y0)), Some((x1, y1))) = (*point, start) {
        let closing = ParsedBounds { x0, y0, x1, y1 };
        if (x0, y0) != (x1, y1) && is_axis_aligned(closing) {
            push(budget, segments, closing)?;
        }
        *point = start;
    }
    Some(())
}

/// 塗りと線の色の演算子の成分から RGB を求める（成分の数が合わない場合は `None`）。
fn fill_color(word: &[u8], args: &[f32]) -> Option<[u8; 3]> {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let components = match word {
        b"g" | b"G" => 1,
        b"rg" | b"RG" => 3,
        b"k" | b"K" => 4,
        _ => args.len(),
    };
    let values = args.get(args.len().checked_sub(components)?..)?;
    match values {
        [gray] => Some([byte(*gray); 3]),
        [r, g, b] => Some([byte(*r), byte(*g), byte(*b)]),
        [c, m, y, k] => Some([
            byte((1.0 - c) * (1.0 - k)),
            byte((1.0 - m) * (1.0 - k)),
            byte((1.0 - y) * (1.0 - k)),
        ]),
        _ => None,
    }
}

/// 白以外で塗った面積のある矩形の、clipの内側を塗りつぶし要素として追記する。
fn emit_fill(
    budget: &DecodeBudget,
    fills: &mut Vec<ParsedFillElement>,
    page: usize,
    [x, y, w, h]: [f32; 4],
    color: [u8; 3],
    clip: Option<[f32; 4]>,
) -> Option<()> {
    let near_white = color.iter().all(|channel| *channel >= 250);
    if near_white || w.abs() < 2.0 || h.abs() < 2.0 || ![x, y, w, h].iter().all(|v| v.is_finite()) {
        return Some(());
    }
    let mut bounds = ParsedBounds {
        x0: x.min(x + w),
        y0: y.min(y + h),
        x1: x.max(x + w),
        y1: y.max(y + h),
    };
    if let Some([x0, y0, x1, y1]) = clip {
        bounds = ParsedBounds {
            x0: bounds.x0.max(x0),
            y0: bounds.y0.max(y0),
            x1: bounds.x1.min(x1),
            y1: bounds.y1.min(y1),
        };
        if bounds.x0 >= bounds.x1 || bounds.y0 >= bounds.y1 {
            return Some(());
        }
    }
    push(
        budget,
        fills,
        ParsedFillElement {
            page,
            bounds,
            color: format!("{:02X}{:02X}{:02X}", color[0], color[1], color[2]),
            over_text: false,
        },
    )
}

/// 軸に平行な線を矩形の clip の内側に切り詰める。clip の外の線は `None`。
fn clipped(bounds: ParsedBounds, clip: Option<[f32; 4]>) -> Option<ParsedBounds> {
    let Some([cx0, cy0, cx1, cy1]) = clip else {
        return Some(bounds);
    };
    let b = normalized_bounds(bounds);
    let (x0, x1) = (b.x0.max(cx0 - CLIP_SLACK_PT), b.x1.min(cx1 + CLIP_SLACK_PT));
    let (y0, y1) = (b.y0.max(cy0 - CLIP_SLACK_PT), b.y1.min(cy1 + CLIP_SLACK_PT));
    let vertical = (b.x0 - b.x1).abs() < f32::EPSILON;
    let horizontal = (b.y0 - b.y1).abs() < f32::EPSILON;
    if (vertical && (x0 > x1 + f32::EPSILON || y1 - y0 < MIN_CLIPPED_PT))
        || (horizontal && (y0 > y1 + f32::EPSILON || x1 - x0 < MIN_CLIPPED_PT))
    {
        return None;
    }
    if vertical {
        Some(ParsedBounds {
            x0: b.x0,
            y0,
            x1: b.x1,
            y1,
        })
    } else if horizontal {
        Some(ParsedBounds {
            x0,
            y0: b.y0,
            x1,
            y1: b.y1,
        })
    } else {
        Some(bounds)
    }
}

/// clip の端に接する線を残すゆとりと、切り詰めた線を残す長さの下限（pt）。
const CLIP_SLACK_PT: f32 = 0.5;
const MIN_CLIPPED_PT: f32 = 1.0;

/// 矩形clipで見えない部分を持つ罫線。
#[derive(Clone, Copy)]
struct Trim {
    /// 結果配列に入れた原本罫線の位置。
    index: usize,
    /// clip内の範囲。見えなければ `None`。
    visible: Option<ParsedBounds>,
    /// ページ空間での矩形clipの座標。同じ矩形で切られた罫線を識別する。
    clip: [f32; 4],
}

/// 有限座標だけを結果へ保存し、全slotを確保前に予約する。clip で見えない部分のある罫線は、
/// 元の長さのまま保存して `trims` に記録する（見えない部分が他の罫線をまたぐときだけ、後で
/// 切り詰める）。
#[allow(clippy::too_many_arguments)]
fn emit(
    budget: &DecodeBudget,
    output: &mut Vec<ParsedGraphicElement>,
    page: usize,
    bounds: ParsedBounds,
    width: f32,
    dashed: bool,
    clip: Option<[f32; 4]>,
    trims: &mut Vec<Trim>,
) -> Option<()> {
    if ![bounds.x0, bounds.y0, bounds.x1, bounds.y1, width]
        .iter()
        .all(|v| v.is_finite())
    {
        return Some(());
    }
    if let Some(clip) = clip {
        let visible = clipped(bounds, Some(clip));
        if visible != Some(bounds) {
            push(
                budget,
                trims,
                Trim {
                    index: output.len(),
                    visible,
                    clip,
                },
            )?;
        }
    }
    push(
        budget,
        output,
        ParsedGraphicElement {
            dashed,
            page,
            bounds,
            stroke_width: width,
        },
    )
}

/// 可視のstrokeと隙間を両方持つdash配列の刻みを読む。奇数長の配列は2回繰り返される。
fn dash_gaps<'a>(raw: &'a [u8], mut number: impl FnMut(&'a [u8]) -> Option<f32>) -> Option<Dash> {
    let mut positive = [false; 2];
    let mut count = 0usize;
    let mut first = None;
    let mut mixed = false;
    for entry in crate::metadata::array_entries(raw, usize::MAX)? {
        let value = entry.and_then(&mut number)?;
        if !value.is_finite() || value < 0.0 {
            return None;
        }
        positive[count % 2] |= value > 0.0;
        if count.is_multiple_of(2) {
            mixed |= *first.get_or_insert(value) != value;
        }
        count += 1;
    }
    let visible = if count.is_multiple_of(2) {
        positive[0] && positive[1]
    } else {
        positive[0] || positive[1]
    };
    visible.then_some(Dash { on: first?, mixed })
}

/// ExtGStateが上書きする罫線属性。Noneは直前の設定を維持する。
#[derive(Clone, Copy)]
pub(super) struct StrokeUpdate {
    /// 罫線の線幅。
    width: Option<f32>,
    /// 罫線の破線の刻み。内側の`None`は実線。
    dash: Option<Option<Dash>>,
}

/// 所属ページのExtGStateで指定された線幅とdashを解決する。
pub(super) fn resolve_stroke<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    name: &[u8],
) -> Option<StrokeUpdate> {
    let state = super::image_draws::resources::state_dictionary(budget, resolver, resources, name)?;
    let mut dash = None;
    let mut width = None;
    let mut unique_dash = true;
    let mut unique_width = true;
    for (key, value) in metadata::entries(state)? {
        if budget.is_stopped() {
            return None;
        }
        if crate::metadata_names::resource_name_order(key, "D").is_eq() {
            unique_dash &= dash.replace(value).is_none();
        } else if crate::metadata_names::resource_name_order(key, "LW").is_eq() {
            unique_width &= width.replace(value).is_none();
        }
    }
    Some(StrokeUpdate {
        width: width.filter(|_| unique_width).and_then(|value| {
            number_value(resolver.resolve(value)?.0).filter(|width| *width >= 0.)
        }),
        dash: dash.map(|value| dash_pattern(resolver, value).filter(|_| unique_dash)),
    })
}

/// 間接配列・各要素を解決し、有効なdashの刻みを読む。
fn dash_pattern<'a>(resolver: &mut ResourceResolver<'_, 'a>, value: &'a [u8]) -> Option<Dash> {
    let (value, _) = resolver.resolve(value)?;
    let mut entries = metadata::array_entries(value, 2)?;
    let (pattern, _) = resolver.resolve(entries.next()??)?;
    let (phase, _) = resolver.resolve(entries.next()??)?;
    if entries.next().is_some() || number_value(phase)? < 0.0 {
        return None;
    }
    dash_gaps(pattern, |entry| number_value(resolver.resolve(entry)?.0))
}

/// 数値の開始をPDFの空白またはコメントで区切った/LW字句の後から読む。
fn may_define_width(tail: &[u8]) -> bool {
    let value = match tail {
        [b'L', rest @ ..] | [b'#', b'4', b'C' | b'c', rest @ ..] => match rest {
            [b'W', value @ ..] | [b'#', b'5', b'7', value @ ..] => value,
            _ => return false,
        },
        _ => return false,
    };
    if !matches!(
        value.first(),
        Some(b'%' | b'\0' | b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
    ) {
        return false;
    }
    let mut lexer = Lexer {
        bytes: value,
        cursor: 0,
    };
    matches!(lexer.next(), Some(Token::Word(number)) if crate::syntax::number_word(number).is_some_and(|width| width >= 0.))
}

/// /Dまたは/LWを設定できる字句を調べ、無関係なPDFでの索引確保を避ける。
pub(super) fn may_define_stroke(source: &[u8]) -> bool {
    let mut offset = 0;
    source.split_inclusive(|&byte| byte == b'/').any(|segment| {
        offset += segment.len();
        if !segment.ends_with(b"/") {
            return false;
        }
        let tail = &source[offset..];
        if may_define_width(tail) {
            return true;
        }
        let Some(value) = tail
            .strip_prefix(b"D")
            .or_else(|| tail.strip_prefix(b"#44"))
            .filter(|value| {
                matches!(
                    value.first(),
                    Some(b'[' | b'%' | b'\0' | b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
                )
            })
        else {
            return false;
        };
        let mut lexer = Lexer { bytes: value, cursor: 0 };
        let outer_array = matches!(lexer.next(), Some(Token::Open(false)));
        if !outer_array {
            lexer.cursor = 0;
        } else {
            let mut nested = lexer.clone();
            if matches!(nested.next(), Some(Token::Open(false))) {
                return true;
            }
        }
        // /D自身または最初のpattern配列が間接参照の場合も解決対象となる。
        let reference = matches!(lexer.next(), Some(Token::Word(number)) if crate::syntax::number_word(number).is_some())
            && matches!(lexer.next(), Some(Token::Word(generation)) if crate::syntax::number_word(generation).is_some())
            && matches!(lexer.next(), Some(Token::Word(b"R")));
        reference
            && (!outer_array
                || matches!(lexer.next(), Some(Token::Word(phase)) if crate::syntax::number_word(phase).is_some()))
    })
}

/// ページをまたぐ結果配列へ追記する。失敗時は呼び出し元が全結果を破棄する。
#[cfg(test)]
pub(super) fn append(
    budget: &DecodeBudget,
    page: usize,
    content: &[u8],
    output: &mut Vec<ParsedGraphicElement>,
) -> Option<()> {
    append_filtered(
        budget,
        page,
        content,
        output,
        &mut Boxes::default(),
        |_| false,
        || false,
        |_, _| None,
        PageFrame::Upright(None),
    )
}

/// clip で隠れた罫線の先を切り詰める規則を選ぶ、ページの向きと大きさ。
#[derive(Clone, Copy)]
pub(crate) enum PageFrame {
    /// 横に倒して刷った横長のページ。一つの表を二つの clip で同じ位置から並べて見せたときと、
    /// 隠れた先が他の罫線をまたぐときだけ切り詰める。
    Rotated,
    /// 正立のページ。値は content 座標でのページの矩形（x0, y0, x1, y1）。分からなければ `None`。
    Upright(Option<[f32; 4]>),
}

/// 白の描画候補だけで所属ページの合成・色変換を遅延検証する。
#[allow(clippy::too_many_arguments)]
pub(super) fn append_filtered(
    budget: &DecodeBudget,
    page: usize,
    content: &[u8],
    output: &mut Vec<ParsedGraphicElement>,
    boxes: &mut Boxes,
    mut confirmed_white: impl FnMut(usize) -> bool,
    mut may_define_stroke: impl FnMut() -> bool,
    mut resolve_stroke: impl FnMut(usize, &[u8]) -> Option<StrokeUpdate>,
    frame: PageFrame,
) -> Option<()> {
    if budget.is_stopped() {
        return None;
    }
    let mut lexer = Lexer {
        bytes: content,
        cursor: 0,
    };
    let mut operands = [0.0f32; 6];
    let mut count = 0usize;
    let mut depth = 0usize;
    let mut array_start = None;
    let mut dash_operand = None;
    let mut name_operand = None;
    let mut recent_strokes = [None; 2];
    let mut state = State::default();
    if let Some((_, pen)) = boxes.pen.filter(|(previous, _)| *previous == page) {
        state.pen = pen;
    }
    let mut saved = Vec::new();
    let mut point = None;
    let mut start = None;
    let mut segments = Vec::new();
    let mut rectangles = Vec::new();
    // 曲線を直線近似しない。途中の線分だけから罫線を推測することも避ける。
    let mut curved = false;
    // W・W* で予約した clip（次のpath終端で効く）。矩形 1 つでない clip は `Some(None)`。
    let mut pending_clip: Option<Option<[f32; 4]>> = None;
    let first_output = output.len();
    let mut trims = Vec::new();
    while let Some(token) = lexer.next() {
        match token {
            Token::Open(dictionary) => {
                if depth == 0 {
                    array_start = (!dictionary).then_some(lexer.cursor - 1);
                    dash_operand = None;
                    name_operand = None;
                }
                depth = depth.saturating_add(1);
                count = 0;
                continue;
            }
            Token::Close(dictionary) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    dash_operand = array_start
                        .take()
                        .filter(|_| !dictionary)
                        .map(|start| &content[start..lexer.cursor]);
                }
                count = 0;
                continue;
            }
            _ if depth > 0 => continue,
            _ => {}
        }
        let Token::Word(word) = token else {
            name_operand = if let Token::Name(name) = token {
                Some(name)
            } else {
                None
            };
            count = 0;
            dash_operand = None;
            continue;
        };
        if let Some(number) = crate::syntax::number_word(word) {
            name_operand = None;
            if count == 6 {
                operands.copy_within(1..6, 0);
                count = 5;
            }
            operands[count] = number;
            count += 1;
            continue;
        }
        let args = &operands[..count];
        match word {
            b"g" => state.white_fill = args.len() == 1 && args[0] >= 1.0,
            b"rg" => state.white_fill = args.len() == 3 && args.iter().all(|v| *v >= 1.0),
            b"k" => state.white_fill = args.len() == 4 && args.iter().all(|v| *v <= 0.0),
            b"cs" | b"sc" | b"scn" => state.white_fill = false,
            _ => {}
        }
        // 塗り色。色空間名は見ず、成分の数でグレー・RGB・CMYK を判別する。
        if matches!(word, b"g" | b"rg" | b"k" | b"sc" | b"scn")
            && let Some(color) = fill_color(word, args)
        {
            state.fill = color;
        }
        match word {
            // 成分を読めない色空間に替えた線の色は、その色空間の初期値（黒）とみなす。
            b"CS" => state.pen.color = [0, 0, 0],
            b"G" | b"RG" | b"K" | b"SC" | b"SCN" => {
                if let Some(color) = fill_color(word, args) {
                    state.pen.color = color;
                }
            }
            _ => {}
        }
        match word {
            b"m" | b"l" if count >= 2 => {
                let (x, y) = transform_point(state.matrix, args[count - 2], args[count - 1]);
                if x.is_finite() && y.is_finite() {
                    if word == b"l"
                        && let Some((x0, y0)) = point
                    {
                        push(
                            budget,
                            &mut segments,
                            ParsedBounds {
                                x0,
                                y0,
                                x1: x,
                                y1: y,
                            },
                        )?;
                    }
                    point = Some((x, y));
                } else {
                    point = None;
                }
                if word == b"m" {
                    start = point;
                }
            }
            b"re" if count >= 4 => {
                let a = &args[count - 4..];
                let b = transform_rect_bounds(state.matrix, a[0], a[1], a[2], a[3]);
                let rect = [b.x0, b.y0, b.x1 - b.x0, b.y1 - b.y0];
                let origin = transform_point(state.matrix, a[0], a[1]);
                point = (origin.0.is_finite()
                    && origin.1.is_finite()
                    && rect.iter().all(|v| v.is_finite()))
                .then_some(origin);
                start = point;
                if point.is_some() {
                    push(budget, &mut rectangles, rect)?;
                }
            }
            b"h" if !curved => close_subpath(budget, &mut segments, &mut point, start)?,
            b"c" | b"v" | b"y" => {
                curved = true;
                point = None;
            }
            b"cm" if count == 6 => {
                state.matrix = concat_matrix(state.matrix, operands);
            }
            b"W" | b"W*" => {
                // 面積の無い clip（描画を消すためでなく置かれたもの）は追わない。
                pending_clip = Some(match (rectangles.as_slice(), segments.is_empty(), curved) {
                    ([[x, y, w, h]], true, false) if w.abs() >= 1.0 && h.abs() >= 1.0 => {
                        Some([x.min(x + w), y.min(y + h), x.max(x + w), y.max(y + h)])
                    }
                    _ => None,
                });
            }
            b"q" => push(budget, &mut saved, state)?,
            b"Q" => {
                if let Some(previous) = saved.pop() {
                    state = previous;
                }
            }
            b"w" if count > 0 => {
                state.width = args[count - 1];
                state.pen.width = state.width;
            }
            b"d" => {
                state.pen.dash = dash_operand
                    .filter(|_| count == 1 && args[0].is_finite() && args[0] >= 0.0)
                    .and_then(|raw| dash_gaps(raw, number_value));
                state.dashed = state.pen.dash.is_some();
            }
            b"gs" if name_operand.is_some() && (state.dashed || may_define_stroke()) => {
                // 連続または交互に使うResourceを、描画ごとに走査し直さない。
                let resolved = name_operand.and_then(|name| {
                    if let Some((cached, result)) = recent_strokes[0]
                        && cached == name
                    {
                        return result;
                    }
                    if let Some((cached, result)) = recent_strokes[1]
                        && cached == name
                    {
                        recent_strokes.swap(0, 1);
                        return result;
                    }
                    let result = resolve_stroke(page, name);
                    recent_strokes[1] = recent_strokes[0];
                    recent_strokes[0] = Some((name, result));
                    result
                });
                if let Some(update) = resolved {
                    if let Some(width) = update.width {
                        state.width = width;
                        state.pen.width = width;
                    }
                    if let Some(dash) = update.dash {
                        state.pen.dash = dash;
                        state.dashed = dash.is_some();
                    }
                } else {
                    state.pen.dash = None;
                    state.dashed = false;
                }
            }
            b"gs" => {
                state.pen.dash = None;
                state.dashed = false;
            }
            b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" => {
                if !curved {
                    if matches!(word, b"s" | b"b" | b"b*") {
                        close_subpath(budget, &mut segments, &mut point, start)?;
                    }
                    if matches!(word, b"B" | b"B*" | b"b" | b"b*") {
                        for rect in &rectangles {
                            let (fills, outlines) = (&mut boxes.fills, &mut boxes.outlines);
                            emit_fill(budget, fills, page, *rect, state.fill, state.clip)?;
                            emit_outline(budget, outlines, page, *rect, Some(state.fill), &state)?;
                        }
                    } else {
                        for rect in &rectangles {
                            // 同じ矩形を塗った直後の線は、その塗りの枠線とみなす。
                            let fill = boxes
                                .painted
                                .filter(|(painted, same, _)| *painted == page && same == rect)
                                .map(|(_, _, fill)| fill);
                            emit_outline(budget, &mut boxes.outlines, page, *rect, fill, &state)?;
                        }
                    }
                    if !segments.is_empty() {
                        let (horizontal, vertical) = super::stroked_rectangles::axis_stroke_widths(
                            state.width,
                            state.matrix,
                        );
                        for segment in segments.drain(..) {
                            let width = if (segment.x0 - segment.x1).abs() < f32::EPSILON {
                                vertical
                            } else if (segment.y0 - segment.y1).abs() < f32::EPSILON {
                                horizontal
                            } else {
                                continue;
                            };
                            emit(
                                budget,
                                output,
                                page,
                                normalized_bounds(segment),
                                width,
                                state.dashed,
                                state.clip,
                                &mut trims,
                            )?;
                        }
                    }
                } else {
                    segments.clear();
                }
                rectangles.clear();
                point = None;
                start = None;
                curved = false;
            }
            b"f" | b"f*" | b"F" => {
                boxes.painted = match rectangles.as_slice() {
                    [rect] if !curved && segments.is_empty() => Some((page, *rect, state.fill)),
                    _ => None,
                };
                for [x, y, w, h] in rectangles.drain(..) {
                    if curved {
                        continue;
                    }
                    if let Some((bounds, width)) = thin_rect_to_line(x, y, w, h) {
                        if !(state.white_fill && confirmed_white(lexer.cursor)) {
                            emit(
                                budget, output, page, bounds, width, false, state.clip, &mut trims,
                            )?;
                        }
                        if budget.is_stopped() {
                            return None;
                        }
                    } else {
                        let fills = &mut boxes.fills;
                        emit_fill(budget, fills, page, [x, y, w, h], state.fill, state.clip)?;
                    }
                }
                if !curved && let Some((bounds, width)) = thin_path_segments_to_line(&segments) {
                    if !(state.white_fill && confirmed_white(lexer.cursor)) {
                        emit(
                            budget, output, page, bounds, width, false, state.clip, &mut trims,
                        )?;
                    }
                    if budget.is_stopped() {
                        return None;
                    }
                }
                segments.clear();
                point = None;
                start = None;
                curved = false;
            }
            b"n" => {
                segments.clear();
                rectangles.clear();
                point = None;
                start = None;
                curved = false;
            }
            // 未対応のinline画像のbinary本文を命令として解釈しない。
            b"BI" => break,
            _ => {}
        }
        // path終端で、予約した矩形の clip を今の clip と重ねる。
        if matches!(
            word,
            b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" | b"f" | b"f*" | b"F" | b"n"
        ) && let Some(clip) = pending_clip.take()
            && let Some([x0, y0, x1, y1]) = clip
        {
            state.clip = Some(match state.clip {
                Some([a0, b0, a1, b1]) => [x0.max(a0), y0.max(b0), x1.min(a1), y1.min(b1)],
                None => [x0, y0, x1, y1],
            });
        }
        count = 0;
        dash_operand = None;
        name_operand = None;
    }
    boxes.pen = Some((page, state.pen));
    match frame {
        PageFrame::Rotated => {
            // 一つの表を二つの clip で同じ位置から並べて見せたのでなければ、またぐ先だけ切り詰める。
            if !apply_parallel_trims(output, &trims) {
                apply_crossing_trims(output, first_output, &trims, false);
            }
        }
        PageFrame::Upright(page_box) => {
            if !apply_parallel_trims(output, &trims) {
                // 二つの欄に流した表の clip（隠れた先が次の欄に続く）でなければ、外枠と、隠れた先が
                // 届く隣の罫線で切り詰める。
                apply_closing_border_trims(output, first_output, &mut trims);
                apply_crossing_trims(output, first_output, &trims, true);
                if let Some(page_box) = page_box {
                    apply_off_page_trims(output, &trims, page_box);
                }
            }
        }
    }
    Some(())
}

/// 隠れた先がページの外まで伸びた罫線を、見える範囲に切り詰める。
///
/// ページより大きく組んだ表を clip で欄の分だけ見せたもので、隠れた先はこのページの表の一部では
/// ない。残すと表の範囲が隠れた先にある隣の本文に重なる。
fn apply_off_page_trims(output: &mut [ParsedGraphicElement], trims: &[Trim], page_box: [f32; 4]) {
    let [px0, py0, px1, py1] = page_box;
    for trim in trims {
        let (Some(visible), Some(rule)) = (trim.visible, output.get_mut(trim.index)) else {
            continue;
        };
        let r = normalized_bounds(rule.bounds);
        if r.x0 < px0 - CLIP_SLACK_PT
            || r.x1 > px1 + CLIP_SLACK_PT
            || r.y0 < py0 - CLIP_SLACK_PT
            || r.y1 > py1 + CLIP_SLACK_PT
        {
            rule.bounds = visible;
        }
    }
}

/// clip で見えない部分が、このstreamの他の罫線をまたぐ（別の表の中まで伸びて隠された）罫線だけを
/// 見える範囲に切り詰める。何もまたがない見えない部分（ページの余白へ伸びた表の縦罫線など）は
/// 元の長さのまま残す。
///
/// 正立のページ（`upright`）では、隠れた先に端を置く罫線（T 字の交点）もまたぐ罫線とみなし、
/// 見える部分が 2 本以上の直交する罫線と交わる（それだけで格子をなす）罫線に限る。見える部分に
/// 格子の無い罫線は、二つの欄に流した表の続きを隠れた先に持つことがある（官報 0200）。
fn apply_crossing_trims(
    output: &mut Vec<ParsedGraphicElement>,
    first: usize,
    trims: &[Trim],
    upright: bool,
) {
    let touches =
        |from: f32, to: f32, at: f32| from <= at + CROSS_SLACK_PT && to >= at - CROSS_SLACK_PT;
    let reaches = |from: f32, to: f32, at: f32| {
        if upright {
            touches(from, to, at)
        } else {
            from < at - CROSS_SLACK_PT && to > at + CROSS_SLACK_PT
        }
    };
    let gridded = |index: usize, visible: Option<ParsedBounds>| {
        let Some(v) = visible else { return false };
        let rule = normalized_bounds(output[index].bounds);
        let vertical = rule.x0 == rule.x1;
        let crossings = output[first..].iter().filter(|other| {
            let o = normalized_bounds(other.bounds);
            if vertical {
                o.y0 == o.y1 && (v.y0..=v.y1).contains(&o.y0) && touches(o.x0, o.x1, rule.x0)
            } else {
                o.x0 == o.x1 && (v.x0..=v.x1).contains(&o.x0) && touches(o.y0, o.y1, rule.y0)
            }
        });
        crossings.count() >= 2
    };
    let crosses_hidden_part = |index: usize, visible: Option<ParsedBounds>| {
        let rule = normalized_bounds(output[index].bounds);
        let vertical = (rule.x0 - rule.x1).abs() < f32::EPSILON;
        let (start, end) = if vertical {
            (rule.y0, rule.y1)
        } else {
            (rule.x0, rule.x1)
        };
        let hidden = |at: f32| match visible {
            Some(v) => {
                let (from, to) = if vertical { (v.y0, v.y1) } else { (v.x0, v.x1) };
                at < from - CROSS_SLACK_PT || at > to + CROSS_SLACK_PT
            }
            None => true,
        };
        output[first..].iter().enumerate().any(|(offset, other)| {
            let other_index = first + offset;
            let o = normalized_bounds(other.bounds);
            if other_index == index {
                return false;
            }
            if vertical {
                (o.y0 - o.y1).abs() < f32::EPSILON
                    && o.y0 > start
                    && o.y0 < end
                    && hidden(o.y0)
                    && reaches(o.x0, o.x1, rule.x0)
            } else {
                (o.x0 - o.x1).abs() < f32::EPSILON
                    && o.x0 > start
                    && o.x0 < end
                    && hidden(o.x0)
                    && reaches(o.y0, o.y1, rule.y0)
            }
        })
    };
    let decisions = trims
        .iter()
        .filter(|trim| {
            trim.index < output.len()
                && (!upright || gridded(trim.index, trim.visible))
                && crosses_hidden_part(trim.index, trim.visible)
        })
        .copied()
        .collect::<Vec<_>>();
    let mut removed = Vec::new();
    for trim in decisions {
        match trim.visible {
            Some(bounds) => output[trim.index].bounds = bounds,
            None => removed.push(trim.index),
        }
    }
    removed.sort_unstable();
    for index in removed.into_iter().rev() {
        output.remove(index);
    }
}

/// clip の端に置いた表の外枠の罫線より外へ伸ばして隠した平行な罫線を、外枠で切り詰める。
///
/// 外枠は、同じ clip の端（[`CLIP_SLACK_PT`] と [`CROSS_SLACK_PT`] のゆとり）にある垂直な罫線で、
/// 隠れた側の [`MIN_CLOSED_RULES`] 本以上の平行な罫線に接するもの。外枠より外の隠れた部分は
/// 表の一部ではなく、残すと表の範囲が隣の本文に重なる。切り詰めた罫線は `trims` から除く。
fn apply_closing_border_trims(
    output: &mut [ParsedGraphicElement],
    first: usize,
    trims: &mut Vec<Trim>,
) {
    // 隠れた側の見える端（clip の端）と、その端で罫線に接する垂直な罫線の位置。
    let closing = |trim: &Trim| -> Option<(bool, usize)> {
        let rule = output.get(trim.index)?;
        let visible = trim.visible?;
        if rule.dashed {
            return None;
        }
        let r = normalized_bounds(rule.bounds);
        let vertical = r.x0 == r.x1;
        if !vertical && r.y0 != r.y1 {
            return None;
        }
        let (start, end, at) = if vertical {
            (r.y0, r.y1, r.x0)
        } else {
            (r.x0, r.x1, r.y0)
        };
        let (from, to) = if vertical {
            (visible.y0, visible.y1)
        } else {
            (visible.x0, visible.x1)
        };
        // 片側だけが隠れた罫線に限る。
        let hidden_start = from > start + CLIP_SLACK_PT;
        let hidden_end = to < end - CLIP_SLACK_PT;
        if hidden_start == hidden_end {
            return None;
        }
        let edge = if hidden_start {
            from + CLIP_SLACK_PT
        } else {
            to - CLIP_SLACK_PT
        };
        let border = output[first..].iter().position(|other| {
            let o = normalized_bounds(other.bounds);
            let (o_at, o_from, o_to, perpendicular) = if vertical {
                (o.y0, o.x0, o.x1, o.y0 == o.y1)
            } else {
                (o.x0, o.y0, o.y1, o.x0 == o.x1)
            };
            perpendicular
                && (o_at - edge).abs() <= CLIP_SLACK_PT + CROSS_SLACK_PT
                && o_from <= at + CROSS_SLACK_PT
                && o_to >= at - CROSS_SLACK_PT
        })?;
        Some((hidden_start, first + border))
    };
    let decisions = trims.iter().map(|trim| closing(trim)).collect::<Vec<_>>();
    let closed = |key: &Option<(bool, usize)>| {
        key.is_some() && decisions.iter().filter(|other| *other == key).count() >= MIN_CLOSED_RULES
    };
    let mut kept = Vec::with_capacity(trims.len());
    for (trim, key) in trims.iter().zip(&decisions) {
        let (Some(visible), true) = (trim.visible, closed(key)) else {
            kept.push(*trim);
            continue;
        };
        let rule = &mut output[trim.index];
        let r = normalized_bounds(rule.bounds);
        let hidden_start = key.is_some_and(|(start, _)| start);
        rule.bounds = if r.x0 == r.x1 {
            ParsedBounds {
                y0: if hidden_start { visible.y0 } else { r.y0 },
                y1: if hidden_start { r.y1 } else { visible.y1 },
                ..r
            }
        } else {
            ParsedBounds {
                x0: if hidden_start { visible.x0 } else { r.x0 },
                x1: if hidden_start { r.x1 } else { visible.x1 },
                ..r
            }
        };
    }
    *trims = kept;
}

/// 外枠で切り詰めるのに要る、同じ外枠に接して隠れた平行な罫線の数。
const MIN_CLOSED_RULES: usize = 3;

/// 同じ矩形、向き、原本区間、表示区間を持つ罫線をひとまとめにするキー。
type ParallelClipSpan = ([u32; 4], bool, [u32; 4]);

/// 切られ方と、同じ場所の重ね描きを除くための罫線の固定座標を返す。
fn parallel_clip_key(
    output: &[ParsedGraphicElement],
    trim: &Trim,
) -> Option<(ParallelClipSpan, u32)> {
    let rule = output.get(trim.index)?;
    let visible = trim.visible?;
    if rule.dashed {
        return None;
    }
    let source = normalized_bounds(rule.bounds);
    let vertical = source.x0 == source.x1;
    let (coordinate, extent) = if vertical {
        (source.x0, [source.y0, source.y1, visible.y0, visible.y1])
    } else if source.y0 == source.y1 {
        (source.y0, [source.x0, source.x1, visible.x0, visible.x1])
    } else {
        return None;
    };
    Some((
        (
            trim.clip.map(f32::to_bits),
            vertical,
            extent.map(f32::to_bits),
        ),
        coordinate.to_bits(),
    ))
}

/// 二つの欄に同じ長さの表が流れ、原本の罫線を別々の端で切るclipを照合する。
fn paired_clip_spans(first: ParallelClipSpan, second: ParallelClipSpan) -> bool {
    let (first_clip, vertical, first_extent) = first;
    let (second_clip, other_vertical, second_extent) = second;
    let [start, end, visible_start, visible_end] = first_extent.map(f32::from_bits);
    let [
        other_start,
        other_end,
        other_visible_start,
        other_visible_end,
    ] = second_extent.map(f32::from_bits);
    let first_clip = first_clip.map(f32::from_bits);
    let second_clip = second_clip.map(f32::from_bits);
    let across = usize::from(!vertical);
    let end_clipped =
        |start, end, visible_start, visible_end| match (visible_start > start, visible_end < end) {
            (true, false) => Some(false),
            (false, true) => Some(true),
            _ => None,
        };
    vertical == other_vertical
        && (first_clip[across + 2] <= second_clip[across]
            || second_clip[across + 2] <= first_clip[across])
        && ((end - start) - (other_end - other_start)).abs() <= CROSS_SLACK_PT
        && ((visible_start - other_visible_start).abs() <= CROSS_SLACK_PT
            || (visible_end - other_visible_end).abs() <= CROSS_SLACK_PT)
        && matches!(
            (
                end_clipped(start, end, visible_start, visible_end),
                end_clipped(
                    other_start,
                    other_end,
                    other_visible_start,
                    other_visible_end
                ),
            ),
            (Some(false), Some(true)) | (Some(true), Some(false))
        )
}

/// 別々の欄に三本以上の罫線があり、両欄で表の端を確認できたときだけ切り詰める。切り詰めたか
/// を返す。切り詰めないときに見える範囲の記録が後の規則へ残るよう、`trims` は書き換えない。
fn apply_parallel_trims(output: &mut [ParsedGraphicElement], trims: &[Trim]) -> bool {
    if trims.len() < 6 {
        return false;
    }
    let mut trims = trims.to_vec();
    trims.sort_unstable_by_key(|trim| parallel_clip_key(output, trim));
    let mut spans = [None, None];
    for group in trims.chunk_by_mut(|a, b| {
        parallel_clip_key(output, a).map(|(span, _)| span)
            == parallel_clip_key(output, b).map(|(span, _)| span)
    }) {
        let distinct = group
            .windows(2)
            .filter(|pair| {
                parallel_clip_key(output, &pair[0]) != parallel_clip_key(output, &pair[1])
            })
            .take(2)
            .count();
        if distinct < 2 {
            group.iter_mut().for_each(|trim| trim.visible = None);
        } else if let Some(slot) = spans.iter_mut().find(|slot| slot.is_none()) {
            *slot = parallel_clip_key(output, &group[0]).map(|(span, _)| span);
        } else {
            return false;
        }
    }
    let [Some(first), Some(second)] = spans else {
        return false;
    };
    if !paired_clip_spans(first, second) {
        return false;
    }
    for trim in trims {
        if let Some(bounds) = trim.visible {
            output[trim.index].bounds = bounds;
        }
    }
    true
}

/// 隠れた部分が他の罫線をまたぐとみなす、交点の罫線の端からのゆとり（pt）。
const CROSS_SLACK_PT: f32 = 1.0;

#[cfg(test)]
#[path = "graphics_draws_tests.rs"]
mod tests;
