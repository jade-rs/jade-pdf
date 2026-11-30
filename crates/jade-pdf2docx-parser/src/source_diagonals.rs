//! 軸平行罫線と混ぜず、実際にstrokeされた黒い対角線の端点を保存する。
use super::{
    ParsedPageViewport,
    stroked_rectangles::{drawing_operand, joined, paint::Paint, resources},
};
use crate::{
    ParsedBounds, ParsedSourceDiagonal,
    decode::DecodeBudget,
    metadata_workspace::try_push,
    resource_resolver::ResourceResolver,
    syntax::{Lexer, Token},
    text_draws::Operand,
};

/// q/Qで戻す座標変換とstrokeの根拠。
#[derive(Clone, Copy)]
struct State {
    /// 現在の座標変換。
    matrix: [f32; 6],
    /// 現在の線幅。
    width: f32,
    /// 単純線分の端を定義できるPDF line cap。未知値はNone。
    cap: Option<u8>,
    /// 後続の黒塗りが元の黒strokeを消さないことの、strokeと独立な根拠。
    fill: Paint,
    /// 不透明な黒い実線の根拠。
    paint: Paint,
    /// 後続の文字の描画modeと、自己着色を行わない通常fontの根拠。
    text: rule_text::State,
}

/// 同一ページの連続Contentsでpath・q保存・描画順を維持する。
#[allow(clippy::too_many_arguments)]
fn scan<'a>(
    budget: &DecodeBudget,
    page: usize,
    content: &[u8],
    page_resources: Option<&'a [u8]>,
    resolver: &mut ResourceResolver<'_, 'a>,
    output: &mut Vec<ParsedSourceDiagonal>,
    vertical: bool,
) -> Option<()> {
    let clips = crate::content_clip::scan(budget, content, [1., 0., 0., 1., 0., 0.]);
    if budget.is_stopped() {
        return None;
    }
    if clips.unsupported {
        return Some(());
    }
    let Some(media) = budget.page_media_box(page) else {
        return Some(());
    };
    let page_clip =
        crate::form_clip::Clip::page(budget, Some(media), budget.page_crop_box(page).flatten())?;
    let mut state = State {
        matrix: [1., 0., 0., 1., 0., 0.],
        width: 1.,
        cap: Some(0),
        fill: Default::default(),
        paint: Default::default(),
        text: rule_text::State::initial(),
    };
    let mut saved = Vec::new();
    let mut segments = Vec::new();
    let mut current = None;
    let mut first = None;
    let mut curved = false;
    let mut has_segment = false;
    let mut bounds = None;
    let mut rectangle = None;
    let mut args = [Operand::Other; 6];
    let mut count = 0;
    let mut lexer = Lexer {
        bytes: content,
        cursor: 0,
    };
    while let Some((token, span)) = lexer.next_spanned() {
        if budget.is_stopped() {
            return None;
        }
        let Token::Word(word) = token else {
            let Some(value) = drawing_operand(&mut lexer, token, span.start) else {
                break;
            };
            if count < args.len() {
                args[count] = value;
                count += 1;
            } else {
                count = 0;
            }
            continue;
        };
        if let Some(value) = crate::syntax::number_word(word) {
            if count < args.len() {
                args[count] = Operand::Number(value);
                count += 1;
            } else {
                count = 0;
            }
            continue;
        }
        state.paint.apply(word, &args[..count]);
        let fill_word: Option<&[u8]> = match word {
            b"g" => Some(b"G"),
            b"rg" => Some(b"RG"),
            b"k" => Some(b"K"),
            b"cs" => Some(b"CS"),
            b"sc" => Some(b"SC"),
            b"scn" => Some(b"SCN"),
            _ => None,
        };
        if let Some(fill_word) = fill_word {
            state.fill.apply(fill_word, &args[..count]);
        }
        if vertical {
            state
                .text
                .apply(budget, resolver, page_resources, word, &args[..count]);
            if matches!(word, b"Tj" | b"TJ" | b"'" | b"\"")
                && !state.text.preserves(
                    state.fill.opaque_black()
                        && resources::native_device(
                            resolver,
                            page_resources,
                            state.fill.components(),
                        ),
                    state.paint.opaque_black()
                        && resources::native_device(
                            resolver,
                            page_resources,
                            state.paint.components(),
                        ),
                )
            {
                // glyphの実塗り範囲が未確認なら、旧罫線との非交差を推測しない。
                occlude(output, page, None);
            }
        }

        match (word, &args[..count]) {
            (b"q", []) => {
                budget.check_form_graphics_depth(saved.len() + 1)?;
                try_push(budget, &mut saved, state)?;
            }
            (b"Q", []) => {
                if let Some(previous) = saved.pop() {
                    state = previous;
                }
            }
            (
                b"cm",
                [
                    Operand::Number(a),
                    Operand::Number(b),
                    Operand::Number(c),
                    Operand::Number(d),
                    Operand::Number(e),
                    Operand::Number(f),
                ],
            ) => state.matrix = super::concat_matrix(state.matrix, [*a, *b, *c, *d, *e, *f]),
            (b"cm", _) => state.matrix = [f32::NAN; 6],
            (b"J", [Operand::Number(v)]) => {
                state.cap = match *v {
                    0. => Some(0),
                    1. => Some(1),
                    2. => Some(2),
                    _ => None,
                }
            }
            (b"J", _) => state.cap = None,
            (b"w", [Operand::Number(w)]) => state.width = *w,
            (b"w", _) => state.width = f32::NAN,
            (b"gs", [Operand::Name(name)]) => {
                // stroke用CAの解決をfill用caの根拠へ使わない。Qまでは未確認を保つ。
                if vertical {
                    state.fill.state(resources::resolve_fill_with_defaults(
                        budget,
                        resolver,
                        page_resources,
                        name,
                    ));
                } else {
                    state.fill.state(None);
                }
                let parameters = if vertical {
                    resources::resolve_with_defaults(budget, resolver, page_resources, name)
                } else {
                    resources::resolve(budget, resolver, page_resources, name)
                };
                state.paint.state(parameters)
            }
            (b"gs", _) => {
                state.paint.state(None);
                state.fill.state(None);
            }
            (b"m" | b"l", [Operand::Number(x), Operand::Number(y)]) => {
                rectangle = None;
                let next = point(state.matrix, *x, *y);
                if let Some(p) = next {
                    grow(&mut bounds, p);
                    if word == b"l" {
                        // 複数連結線のjoin/miter範囲を単純線分のclip根拠へ縮めない。
                        if has_segment {
                            curved = true;
                        }
                        has_segment = true;
                        if let Some(old) = current {
                            try_push(budget, &mut segments, (old, p))?;
                        }
                    } else {
                        has_segment = false;
                        first = Some(p);
                    }
                } else {
                    curved = true;
                }
                current = next;
            }
            (b"h", []) => {
                rectangle = None;
                curved = true;
                if let (Some(a), Some(b)) = (current, first) {
                    try_push(budget, &mut segments, (a, b))?;
                    current = first;
                }
            }
            (
                b"re",
                [
                    Operand::Number(x),
                    Operand::Number(y),
                    Operand::Number(w),
                    Operand::Number(h),
                ],
            ) => {
                rectangle = if bounds.is_none() && !curved && segments.is_empty() {
                    super::stroked_rectangles::rectangle(state.matrix, [*x, *y, *w, *h])
                } else {
                    None
                };
                for (x, y) in [(*x, *y), (*x + *w, *y), (*x, *y + *h), (*x + *w, *y + *h)] {
                    if let Some(p) = point(state.matrix, x, y) {
                        grow(&mut bounds, p);
                    } else {
                        curved = true;
                    }
                }
                current = None;
                first = None;
            }
            (b"m" | b"l" | b"re" | b"h", _) => {
                rectangle = None;
                curved = true;
                current = None;
            }
            (b"c" | b"v" | b"y", _) => {
                rectangle = None;
                curved = true;
                current = None;
            }
            (b"S", []) => {
                let black_is_preserved = if vertical {
                    state.paint.opaque_black()
                        && resources::native_device(
                            resolver,
                            page_resources,
                            state.paint.components(),
                        )
                } else {
                    !curved
                        && state.paint.supported()
                        && resources::native_device(
                            resolver,
                            page_resources,
                            state.paint.components(),
                        )
                };
                if !curved && black_is_preserved && state.paint.supported() {
                    if let Some(w) = width(state) {
                        for segment in segments.drain(..) {
                            let emit = if vertical {
                                geometry::emit_vertical
                            } else {
                                geometry::emit
                            };
                            emit(
                                budget,
                                output,
                                page,
                                segment,
                                w,
                                clips.get(span.start),
                                &page_clip,
                            )?;
                        }
                    }
                } else if vertical && !black_is_preserved {
                    // 後続の白strokeも元線を消し得る。未知の曲線・幅では狭い範囲を推測しない。
                    let covered = match (curved, bounds, width(state)) {
                        (false, Some(b), Some(pad)) => Some(ParsedBounds {
                            x0: b.x0 - pad,
                            x1: b.x1 + pad,
                            y0: b.y0 - pad,
                            y1: b.y1 + pad,
                        })
                        .filter(|b| [b.x0, b.x1, b.y0, b.y1].into_iter().all(f32::is_finite)),
                        _ => None,
                    };
                    occlude(output, page, covered);
                }
                segments.clear();
                current = None;
                first = None;
                curved = false;
                has_segment = false;
                bounds = None;
                rectangle = None;
            }
            (b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*", []) => {
                if vertical
                    && matches!(word, b"B" | b"B*" | b"b" | b"b*")
                    && !(state.paint.opaque_black()
                        && resources::native_device(
                            resolver,
                            page_resources,
                            state.paint.components(),
                        ))
                {
                    // 閉じたpathのjoin・miterを矩形内へ縮めず、未知のstroke遮蔽を取り消す。
                    occlude(output, page, None);
                }
                if !(state.fill.supported()
                    && resources::native_device(resolver, page_resources, state.fill.components()))
                {
                    occlude(output, page, if curved { None } else { bounds });
                } else if vertical
                    && matches!(word, b"f" | b"F" | b"f*")
                    && !curved
                    && let Some(rectangle) = rectangle
                {
                    filled_rules::emit(
                        budget,
                        output,
                        page,
                        rectangle,
                        clips.get(span.start),
                        &page_clip,
                    )?;
                }
                segments.clear();
                current = None;
                first = None;
                curved = false;
                has_segment = false;
                bounds = None;
                rectangle = None;
            }
            (b"n" | b"s", []) => {
                if vertical
                    && word == b"s"
                    && !(state.paint.opaque_black()
                        && resources::native_device(
                            resolver,
                            page_resources,
                            state.paint.components(),
                        ))
                {
                    occlude(output, page, None);
                }
                segments.clear();
                current = None;
                first = None;
                curved = false;
                has_segment = false;
                bounds = None;
                rectangle = None;
            }
            (b"Do", [Operand::Name(name)]) => {
                let covered =
                    form_bounds::resolve(budget, resolver, page_resources, name, state.matrix);
                occlude(output, page, covered);
            }
            (b"Do" | b"sh", _) => occlude(output, page, None),
            // Optional Contentの可視性は未確認なので、このページの対角線を推測しない。
            (b"BDC", [Operand::Name(name), _])
                if crate::metadata_names::resource_name_order(name, "OC").is_eq() =>
            {
                occlude(output, page, None);
                break;
            }
            (b"BI", []) => {
                occlude(output, page, None);
                break;
            }
            _ => {}
        }
        if let (b"gs", [Operand::Name(name)]) = (word, &args[..count])
            && let Some((width, cap)) =
                resources::resolved_diagonal_style(resolver, page_resources, name)
        {
            if let Some(width) = width {
                state.width = width;
            }
            if let Some(cap) = cap {
                state.cap = Some(cap);
            }
        }
        count = 0;
    }
    Some(())
}

/// 同じ展開済みstreamと共有予算から、別配列の対角線を抽出する。
pub(super) fn append(
    budget: &DecodeBudget,
    source: &[u8],
    streams: &[(usize, Vec<u8>)],
    output: &mut Vec<ParsedSourceDiagonal>,
) -> Option<()> {
    let mut index = 0;
    let mut first = None;
    while index < streams.len() {
        let (page, content, end) = joined(budget, streams, index)?;
        index = end;
        if probe::has_candidate(budget, &content) {
            first = Some((page, content));
            break;
        }
    }
    let Some((page, content)) = first else {
        return Some(());
    };
    let objects = crate::object_index::build(budget, source)?;
    let mut resolver = ResourceResolver::new(&objects, budget);
    let page_resources = match budget.page_resources(source) {
        Some(p) => p,
        None => {
            let dictionaries = budget.page_dictionaries(source);
            let mut pages = budget.metadata_vector(dictionaries.len())?;
            for p in dictionaries {
                pages.push(resources::inherited(budget, &mut resolver, p)?);
            }
            pages
        }
    };
    scan(
        budget,
        page,
        &content,
        page_resources.get(page).copied().flatten(),
        &mut resolver,
        output,
        false,
    )?;
    while index < streams.len() {
        let (page, content, end) = joined(budget, streams, index)?;
        index = end;
        if probe::has_candidate(budget, &content) {
            scan(
                budget,
                page,
                &content,
                page_resources.get(page).copied().flatten(),
                &mut resolver,
                output,
                false,
            )?;
        }
    }
    Some(())
}

/// 分離候補が見つかったページだけを再検証し、縦線を公開対角線の配列へ混ぜない。
pub(super) fn vertical_rules(
    budget: &DecodeBudget,
    source: &[u8],
    page: usize,
    content: &[u8],
) -> Option<Vec<ParsedSourceDiagonal>> {
    if !super::page_background_group::supported(budget, source, page) {
        return None;
    }
    let objects = crate::object_index::build(budget, source)?;
    let mut resolver = ResourceResolver::new(&objects, budget);
    let pages = budget.page_resources(source)?;
    let resources = pages.get(page).copied().flatten();
    let mut output = Vec::new();
    scan(
        budget,
        page,
        content,
        resources,
        &mut resolver,
        &mut output,
        true,
    )?;
    Some(output)
}

#[path = "source_diagonal_geometry.rs"]
pub(super) mod geometry;
pub(super) use geometry::in_viewports;
use geometry::{grow, occlude, point, width};

#[path = "source_diagonal_probe.rs"]
mod probe;

#[path = "source_rule_fill.rs"]
mod filled_rules;

#[path = "source_rule_text.rs"]
mod rule_text;

#[path = "source_form_occlusion_bounds.rs"]
mod form_bounds;
