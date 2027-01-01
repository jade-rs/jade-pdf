//! 後から不透明に塗られて見えない文字を、描画せずにページの命令列だけから判定する。
//!
//! Pdfiumを使えない経路（ブラウザー）のための判定で、不透明と証明できる矩形と画像だけを使う。
//! 透明・合成モード・切り抜きが読み取れない描画は、文字を隠すものとして扱わない。
use crate::{
    ParsedBounds,
    decode::DecodeBudget,
    metadata, metadata_names,
    metadata_workspace::try_push,
    parser::{self, image_draws::resources::keyword},
    resource_resolver::ResourceResolver,
    syntax::{Lexer, Token},
};

/// 文字を隠す図形とみなす辺の長さの下限（pt）。これより細い塗りは、文字に引いた取消線とみなす。
const MIN_COVER_PT: f32 = 3.0;
/// 画像がページの面積のこの割合以上を占めるなら、スキャンしたページとみなす。
const SCAN_RATIO: f32 = 0.5;
/// 1ページで使う塗りと画像の上限。多いページの塗りは、絵や地図の一部とみなす。
const MAX_COVERS: usize = 2_000;

/// 不透明に描かれた範囲と、命令列での終わりの位置。
#[derive(Clone, Copy)]
struct Cover {
    /// ページ座標の範囲。
    bounds: ParsedBounds,
    /// 描画命令の直後のbyte位置。
    end: usize,
}

/// q/Qで保存する描画状態。
#[derive(Clone, Copy)]
struct State {
    /// 現在のCTM。
    matrix: [f32; 6],
    /// 塗り色が、patternではないと分かっているか。
    solid: bool,
    /// 透明・合成の設定が、不透明と確認できているか。
    opaque: bool,
    /// 矩形のclip。clipがなければ`None`。
    clip: Option<ParsedBounds>,
    /// 矩形でないclipがあるか。
    unknown_clip: bool,
}

/// ページの文字を隠しうる描画。
pub(crate) struct Covers {
    /// 描画順の範囲。
    covers: Vec<Cover>,
}

/// 命令の直前の引数。
struct Arguments<'a> {
    /// 直前の数値。
    numbers: [f32; 6],
    /// 直前に続いた数値の個数。
    count: usize,
    /// 直前の名前。
    name: Option<&'a [u8]>,
    /// 数値と名前以外の引数があったか。
    other: bool,
}

impl<'a> Arguments<'a> {
    /// 引数のない状態を作る。
    fn new() -> Self {
        Self {
            numbers: [0.0; 6],
            count: 0,
            name: None,
            other: false,
        }
    }

    /// 引数が指定した個数の有限な数だけなら返す。
    fn exactly<const N: usize>(&self) -> Option<[f32; N]> {
        let values: [f32; N] = self.numbers.get(..N)?.try_into().ok()?;
        (self.count == N
            && self.name.is_none()
            && !self.other
            && values.iter().all(|value| value.is_finite()))
        .then_some(values)
    }
}

impl Covers {
    /// ページの命令列から、不透明な塗りと画像を集める。構文を追えないページでは何も使わない。
    pub(crate) fn scan(
        budget: &DecodeBudget,
        content: &[u8],
        page_box: [f32; 4],
        mut resources: Option<PageResources<'_, '_, '_>>,
    ) -> Option<Self> {
        let mut lexer = Lexer {
            bytes: content,
            cursor: 0,
        };
        let mut arguments = Arguments::new();
        let mut state = State {
            matrix: [1., 0., 0., 1., 0., 0.],
            solid: true,
            opaque: true,
            clip: None,
            unknown_clip: false,
        };
        let mut saved = Vec::new();
        let mut rectangles: Vec<Option<ParsedBounds>> = Vec::new();
        let mut irregular = false;
        let mut clipping = false;
        // 表示を切り替えられる内容の中では、描かれるとは限らない。
        let (mut marked, mut optional): (usize, Option<usize>) = (0, None);
        let (mut covers, mut images) = (Vec::new(), Vec::new());
        let mut depth = 0_usize;
        while let Some(token) = lexer.next() {
            if budget.is_stopped() || covers.len() + images.len() > MAX_COVERS {
                return None;
            }
            let word = match token {
                Token::Open(_) => {
                    depth += 1;
                    arguments.other = true;
                    continue;
                }
                Token::Close(_) => {
                    depth = depth.checked_sub(1)?;
                    continue;
                }
                _ if depth > 0 => continue,
                Token::Word(word) => word,
                Token::Name(name) => {
                    arguments.name = arguments.name.or(Some(name));
                    continue;
                }
                _ => {
                    arguments.other = true;
                    continue;
                }
            };
            if let Some(number) = crate::syntax::number_word(word) {
                if arguments.count == 6 {
                    arguments.other = true;
                } else {
                    arguments.numbers[arguments.count] = number;
                    arguments.count += 1;
                }
                continue;
            }
            match word {
                b"q" => try_push(budget, &mut saved, state)?,
                b"Q" => state = saved.pop()?,
                b"cm" => {
                    state.matrix = parser::concat_matrix(state.matrix, arguments.exactly::<6>()?);
                }
                b"g" | b"rg" | b"k" => state.solid = true,
                b"cs" => state.solid = false,
                b"sc" | b"scn" => {
                    state.solid =
                        arguments.name.is_none() && !arguments.other && arguments.count > 0;
                }
                b"gs" => {
                    // 一度でも確認できない設定があれば、同じq/Qの中では不透明とみなさない。
                    state.opaque &= arguments
                        .name
                        .zip(resources.as_mut())
                        .is_some_and(|(name, resources)| resources.opaque_state(name));
                }
                // 文字の形で切り抜く指定では、その後の塗りがどこに見えるか分からない。
                b"Tr" => {
                    state.unknown_clip |= !arguments.exactly::<1>().is_some_and(|[mode]| mode < 4.);
                }
                b"BMC" | b"BDC" => {
                    marked += 1;
                    if word == b"BDC" && arguments.name == Some(b"OC") && optional.is_none() {
                        optional = Some(marked);
                    }
                }
                b"EMC" => {
                    if optional == Some(marked) {
                        optional = None;
                    }
                    marked = marked.checked_sub(1)?;
                }
                b"re" => {
                    let [x, y, width, height] = arguments.exactly::<4>()?;
                    try_push(
                        budget,
                        &mut rectangles,
                        rectangle(state.matrix, x, y, width, height),
                    )?;
                }
                b"m" | b"l" | b"c" | b"v" | b"y" => irregular = true,
                b"W" | b"W*" => clipping = true,
                b"Do" => {
                    if let (Some(name), None, Some(resources)) =
                        (arguments.name, optional, resources.as_mut())
                        && state.opaque
                        && let Some(bounds) = rectangle(state.matrix, 0., 0., 1., 1.)
                        && let Some(bounds) = visible(&state, bounds)
                        && resources.opaque_image(name)
                    {
                        let end = lexer.cursor;
                        try_push(budget, &mut images, Cover { bounds, end })?;
                    }
                }
                // 画素の列を命令として読まないよう、その前までの結果だけを使う。
                b"BI" => break,
                b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"S" | b"s" | b"n" => {
                    let fills = !matches!(word, b"S" | b"s" | b"n");
                    // 偶奇規則では、重なる矩形の内側が塗られない。
                    let holes = word.ends_with(b"*") && rectangles.len() > 1;
                    if fills
                        && !irregular
                        && !holes
                        && same_direction(&rectangles)
                        && state.solid
                        && state.opaque
                        && optional.is_none()
                    {
                        for bounds in rectangles.iter().flatten() {
                            if let Some(bounds) = visible(&state, *bounds) {
                                let end = lexer.cursor;
                                try_push(budget, &mut covers, Cover { bounds, end })?;
                            }
                        }
                    }
                    if std::mem::take(&mut clipping) {
                        match rectangles.as_slice() {
                            [Some(bounds)] if !irregular => {
                                let bounds = ordered(*bounds);
                                state.clip = Some(state.clip.map_or(bounds, |clip| {
                                    // 重ならないclipでは、幅か高さが負になって何も隠さない。
                                    intersection(clip, bounds)
                                }));
                            }
                            _ => state.unknown_clip = true,
                        }
                    }
                    rectangles.clear();
                    irregular = false;
                }
                _ => {}
            }
            arguments = Arguments::new();
        }
        let [x0, y0, x1, y1] = page_box;
        let page = ParsedBounds { x0, y0, x1, y1 };
        let area = |bounds: ParsedBounds| {
            (bounds.x1 - bounds.x0).max(0.0) * (bounds.y1 - bounds.y0).max(0.0)
        };
        let drawn: f32 = images
            .iter()
            .map(|image: &Cover| area(intersection(image.bounds, page)))
            .sum();
        if drawn < SCAN_RATIO * area(page) {
            covers.append(&mut images);
        }
        covers.sort_by_key(|cover| cover.end);
        Some(Self { covers })
    }

    /// 命令列の指定した位置より後に描かれたものが、文字列の範囲に触れるか。
    pub(crate) fn touches(&self, position: usize, bounds: ParsedBounds) -> bool {
        self.after(position).any(|cover| {
            let shared = intersection(cover.bounds, bounds);
            shared.x0 < shared.x1 && shared.y0 < shared.y1
        })
    }

    /// 命令列の指定した位置に描いた1文字が、後から描かれた一つのものに隠れているか。
    pub(crate) fn hides(&self, position: usize, glyph: ParsedBounds) -> bool {
        let glyph = ordered(glyph);
        let (width, height) = (glyph.x1 - glyph.x0, glyph.y1 - glyph.y0);
        // 文字の枠は基線から文字サイズの高さまでなので、字形のない縁の余白は比べない。
        self.after(position).any(|cover| {
            cover.bounds.x0 <= glyph.x0 + width * 0.1
                && cover.bounds.x1 >= glyph.x1 - width * 0.1
                && cover.bounds.y0 <= glyph.y0 + height * 0.1
                && cover.bounds.y1 >= glyph.y1 - height * 0.25
        })
    }

    /// 指定した位置より後に描かれたものを返す。
    fn after(&self, position: usize) -> impl Iterator<Item = &Cover> {
        let first = self.covers.partition_point(|cover| cover.end <= position);
        self.covers[first..].iter()
    }
}

/// 画像などのXObjectを描く命令がありうるか。
pub(crate) fn uses_objects(content: &[u8]) -> bool {
    content.windows(2).any(|bytes| bytes == b"Do")
}

/// 所属ページの資源辞書で名前を解決する。
pub(crate) struct PageResources<'r, 'o, 'a> {
    /// ページの資源辞書。
    pub(crate) dictionary: &'a [u8],
    /// 間接参照の解決。
    pub(crate) resolver: &'r mut ResourceResolver<'o, 'a>,
}

impl<'a> PageResources<'_, '_, 'a> {
    /// 種類と名前から資源の辞書を取り出す。
    fn find(&mut self, kind: &[u8], name: &[u8]) -> Option<&'a [u8]> {
        let (group, _) = self
            .resolver
            .resolve(metadata::value(self.dictionary, kind)?)?;
        let (_, value) = metadata::entries(group)?
            .find(|(key, _)| metadata_names::same_resource_name(key, name))?;
        Some(self.resolver.resolve(value)?.0)
    }

    /// 項目がないか、指定した条件に合うか。
    fn absent_or(
        &mut self,
        dictionary: &'a [u8],
        key: &[u8],
        accepts: impl FnOnce(&[u8]) -> bool,
    ) -> bool {
        metadata::value(dictionary, key).is_none_or(|value| {
            self.resolver
                .resolve(value)
                .is_some_and(|(value, _)| accepts(value))
        })
    }

    /// 塗りの不透明度・合成モード・ソフトマスク・重ね刷りを調べる。
    fn opaque_state(&mut self, name: &[u8]) -> bool {
        let Some(state) = self.find(b"ExtGState", name) else {
            return false;
        };
        self.absent_or(state, b"ca", |value| {
            crate::page_attributes::number_value(value) == Some(1.0)
        }) && self.absent_or(state, b"BM", |value| {
            metadata::is_name(value, b"Normal") || metadata::is_name(value, b"Compatible")
        }) && self.absent_or(state, b"SMask", |value| metadata::is_name(value, b"None"))
            && [b"OP".as_slice(), b"op"].iter().all(|key| {
                self.absent_or(state, key, |value| {
                    keyword(value) == Some(b"false".as_slice())
                })
            })
    }

    /// 透明な画素を持てない画像かを調べる。
    fn opaque_image(&mut self, name: &[u8]) -> bool {
        let Some(image) = self.find(b"XObject", name) else {
            return false;
        };
        metadata::value(image, b"Subtype").is_some_and(|value| metadata::is_name(value, b"Image"))
            && ["SMask", "Mask", "SMaskInData", "OC"]
                .iter()
                .all(|key| metadata::value(image, key.as_bytes()).is_none())
            && self.absent_or(image, b"ImageMask", |value| {
                keyword(value) == Some(b"false".as_slice())
            })
    }
}

/// 軸に平行なままの矩形を、面積の符号を残してページ座標へ移す。傾いた矩形は`None`にする。
fn rectangle(matrix: [f32; 6], x: f32, y: f32, width: f32, height: f32) -> Option<ParsedBounds> {
    let (x0, y0) = parser::transform_point(matrix, x, y);
    let (x1, y1) = parser::transform_point(matrix, x + width, y + height);
    let straight = (matrix[1] == 0. && matrix[2] == 0.) || (matrix[0] == 0. && matrix[3] == 0.);
    (straight && [x0, y0, x1, y1].iter().all(|value| value.is_finite())).then_some(ParsedBounds {
        x0,
        y0,
        x1,
        y1,
    })
}

/// 全ての矩形を同じ向きに描いているか。逆向きに重ねた矩形の内側は塗られない。
fn same_direction(rectangles: &[Option<ParsedBounds>]) -> bool {
    let mut signs = rectangles
        .iter()
        .flatten()
        .map(|bounds| (bounds.x1 > bounds.x0) == (bounds.y1 > bounds.y0));
    let first = signs.next();
    rectangles.iter().all(Option::is_some) && signs.all(|sign| Some(sign) == first)
}

/// clipの内側に見える、文字を隠せる大きさの範囲を返す。
fn visible(state: &State, bounds: ParsedBounds) -> Option<ParsedBounds> {
    if state.unknown_clip {
        return None;
    }
    let bounds = ordered(bounds);
    let bounds = state.clip.map_or(bounds, |clip| intersection(clip, bounds));
    (bounds.x1 - bounds.x0 >= MIN_COVER_PT && bounds.y1 - bounds.y0 >= MIN_COVER_PT)
        .then_some(bounds)
}

/// 左下と右上の順に並べる。
fn ordered(bounds: ParsedBounds) -> ParsedBounds {
    ParsedBounds {
        x0: bounds.x0.min(bounds.x1),
        y0: bounds.y0.min(bounds.y1),
        x1: bounds.x0.max(bounds.x1),
        y1: bounds.y0.max(bounds.y1),
    }
}

/// 共通の範囲を返す。重ならなければ幅か高さが負になる。
fn intersection(left: ParsedBounds, right: ParsedBounds) -> ParsedBounds {
    ParsedBounds {
        x0: left.x0.max(right.x0),
        y0: left.y0.max(right.y0),
        x1: left.x1.min(right.x1),
        y1: left.y1.min(right.y1),
    }
}
