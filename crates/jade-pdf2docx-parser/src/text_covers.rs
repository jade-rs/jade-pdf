//! 後から不透明に塗られて見えない文字を、描画せずにページの命令列だけから判定する。
//!
//! Pdfiumを使えない経路（ブラウザー）のための判定で、不透明と証明できる矩形と画像だけを使う。
//! 透明・合成モード・切り抜きが読み取れない描画は、文字を隠すものとして扱わない。
use crate::{
    ParsedBounds,
    decode::DecodeBudget,
    metadata,
    metadata_workspace::try_push,
    parser::{self, image_draws::resources::keyword},
    resource_resolver::ResourceResolver,
    syntax::{Lexer, Token},
    text_cover_outline::{Builder, Outline},
};
use std::{cell::Cell, rc::Rc};

/// 文字を隠す図形とみなす辺の長さの下限（pt）。これより細い塗りは、文字に引いた取消線とみなす。
const MIN_COVER_PT: f32 = 3.0;
/// 画像がページの面積のこの割合以上を占めるなら、スキャンしたページとみなす。
const SCAN_RATIO: f32 = 0.5;
/// 1ページで使う塗りと画像の上限。多いページの塗りは、絵や地図の一部とみなす。
const MAX_COVERS: usize = 2_000;
/// 1ページで使う輪郭の線分の上限。
const MAX_PAGE_EDGES: usize = 50_000;
/// 1ページで読む部品の命令列の上限（byte）。同じ部品を何度も貼り付けたページの処理量を抑える。
const MAX_FORM_BYTES: usize = 4 << 20;
/// 部品の入れ子の上限。
const MAX_FORM_DEPTH: usize = 8;
/// 座標変換の初期値。
const IDENTITY: [f32; 6] = [1., 0., 0., 1., 0., 0.];

/// 不透明に描かれた範囲と、描画順。
struct Cover {
    /// ページ座標の範囲。
    bounds: ParsedBounds,
    /// 範囲が矩形でないときの輪郭と、矩形でない切り抜き。全ての内側だけが塗られる。
    outlines: Vec<Rc<Outline>>,
    /// 描画命令の直後のbyte位置。部品の中では、外側から順に各命令列での位置を並べる。
    end: Vec<usize>,
    /// 注釈が描いた範囲なら、その注釈の番号。
    annotation: Option<usize>,
}

/// q/Qで保存する描画状態。
#[derive(Clone)]
struct State {
    /// 現在のCTM。
    matrix: [f32; 6],
    /// 塗り色が、patternではないと分かっているか。
    solid: bool,
    /// 読み取れた塗り色。
    color: Option<[u8; 3]>,
    /// 透明・合成の設定が、不透明と確認できているか。
    opaque: bool,
    /// 矩形のclip。clipがなければ`None`。
    clip: Option<ParsedBounds>,
    /// 矩形でないclip。
    outlines: Vec<Rc<Outline>>,
    /// 形の分からないclipがあるか。
    unknown_clip: bool,
}

impl State {
    /// ページや注釈を描き始めるときの状態を作る。
    fn new(matrix: [f32; 6]) -> Self {
        Self {
            matrix,
            solid: true,
            color: Some([0; 3]),
            opaque: true,
            clip: None,
            outlines: Vec::new(),
            unknown_clip: false,
        }
    }

    /// 矩形のclipを加える。重ならないclipでは、幅か高さが負になって何も隠さない。
    fn narrow(&mut self, bounds: ParsedBounds) {
        let bounds = ordered(bounds);
        self.clip = Some(self.clip.map_or(bounds, |clip| intersection(clip, bounds)));
    }

    /// 輪郭のclipを加える。形が分からなければ、以後の塗りは使わない。
    fn narrow_to(&mut self, outline: Option<Rc<Outline>>) {
        let Some(outline) = outline else {
            self.unknown_clip = true;
            return;
        };
        self.narrow(outline.bounds());
        self.outlines.push(outline);
    }
}

/// 文字を隠していた注釈の範囲と色。
struct Annotation {
    /// ページ座標の範囲。
    bounds: ParsedBounds,
    /// 最後に塗った色。
    color: Option<[u8; 3]>,
    /// 文字を隠していたか。
    used: Cell<bool>,
}

/// ページの文字を隠しうる描画。
pub(crate) struct Covers {
    /// 描画順の範囲。
    covers: Vec<Cover>,
    /// 塗りを使った注釈。
    annotations: Vec<Annotation>,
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

    /// 塗り色の命令の引数をRGBにする。
    fn color(&self, word: &[u8]) -> Option<[u8; 3]> {
        let component = parser::pdf_color_component_to_u8;
        match word {
            b"g" => self.exactly::<1>().map(|[gray]| [component(gray); 3]),
            b"rg" => self.exactly::<3>().map(|color| color.map(component)),
            _ => self
                .exactly::<4>()
                .map(|[c, m, y, k]| parser::pdf_cmyk_to_rgb(c, m, y, k)),
        }
    }
}

impl Covers {
    /// ページの命令列・部品・注釈から、不透明な塗りと画像を集める。構文を追えないページでは何も使わない。
    pub(crate) fn scan(
        budget: &DecodeBudget,
        content: &[u8],
        page_box: [f32; 4],
        resources: Option<PageResources<'_, '_, '_>>,
    ) -> Option<Self> {
        let (dictionary, page) = resources
            .as_ref()
            .map(|resources| (resources.dictionary, resources.page))
            .unzip();
        let mut scanner = Scanner {
            budget,
            resources,
            covers: Vec::new(),
            images: Vec::new(),
            annotations: Vec::new(),
            position: Vec::new(),
            annotation: None,
            forms: Vec::new(),
            form_bytes: 0,
            edges: 0,
            text_seen: false,
        };
        scanner.content(content, dictionary, State::new(IDENTITY))?;
        if let Some(page) = page.flatten() {
            scanner.annotations(page);
        }
        let Scanner {
            mut covers,
            mut images,
            annotations,
            ..
        } = scanner;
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
        covers.sort_by(|left, right| left.end.cmp(&right.end));
        Some(Self {
            covers,
            annotations,
        })
    }

    /// 部品を呼び出した位置を添えて、その命令列から参照できるようにする。ページの命令列では空にする。
    pub(crate) fn inside<'c>(&'c self, path: &'c [usize]) -> View<'c> {
        View { covers: self, path }
    }

    /// 文字を隠していた注釈のうち、色の分かるものの範囲と色を返す。
    pub(crate) fn used_annotations(&self) -> impl Iterator<Item = (ParsedBounds, String)> + '_ {
        self.annotations
            .iter()
            .filter(|annotation| annotation.used.get())
            .filter_map(|annotation| {
                let [red, green, blue] = annotation.color?;
                Some((annotation.bounds, format!("{red:02X}{green:02X}{blue:02X}")))
            })
    }
}

/// 一つの命令列から見た、ページの文字を隠しうる描画。
#[derive(Clone, Copy)]
pub(crate) struct View<'c> {
    /// ページ全体の範囲。
    covers: &'c Covers,
    /// 部品を呼び出した、外側から順の命令の位置。
    path: &'c [usize],
}

impl<'c> View<'c> {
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
        let core = ParsedBounds {
            x0: glyph.x0 + width * 0.1,
            y0: glyph.y0 + height * 0.1,
            x1: glyph.x1 - width * 0.1,
            y1: glyph.y1 - height * 0.25,
        };
        let Some(cover) = self.after(position).find(|cover| {
            cover.bounds.x0 <= core.x0
                && cover.bounds.x1 >= core.x1
                && cover.bounds.y0 <= core.y0
                && cover.bounds.y1 >= core.y1
                && cover.outlines.iter().all(|outline| outline.contains(core))
        }) else {
            return false;
        };
        if let Some(annotation) = cover.annotation {
            self.covers.annotations[annotation].used.set(true);
        }
        true
    }

    /// 指定した位置より後に描かれたものを返す。
    fn after(&self, position: usize) -> impl Iterator<Item = &'c Cover> + use<'c> {
        let first = self.covers.covers.partition_point(|cover| {
            let text = self.path.iter().chain(std::iter::once(&position));
            cover.end.iter().cmp(text).is_le()
        });
        self.covers.covers[first..].iter()
    }
}

/// 1ページの走査の状態。
struct Scanner<'s, 'r, 'o, 'a> {
    /// 解析全体の容量と停止状態。
    budget: &'s DecodeBudget,
    /// 資源の参照先。
    resources: Option<PageResources<'r, 'o, 'a>>,
    /// 集めた塗り。
    covers: Vec<Cover>,
    /// 集めた画像。
    images: Vec<Cover>,
    /// 塗りを使った注釈。
    annotations: Vec<Annotation>,
    /// 走査中の部品を呼び出した、外側から順の命令の位置。
    position: Vec<usize>,
    /// 走査中の注釈の番号。
    annotation: Option<usize>,
    /// 走査中の部品のobject番号。
    forms: Vec<u32>,
    /// 読んだ部品の命令列の合計。
    form_bytes: usize,
    /// 使った輪郭の線分の合計。
    edges: usize,
    /// 文字を描いた可能性があるか。文字より先に描いた背景の画像は、文字を隠さない。
    text_seen: bool,
}

impl<'a> Scanner<'_, '_, '_, 'a> {
    /// 一つの命令列を走査する。
    fn content(
        &mut self,
        content: &[u8],
        dictionary: Option<&'a [u8]>,
        mut state: State,
    ) -> Option<()> {
        let budget = self.budget;
        let mut lexer = Lexer {
            bytes: content,
            cursor: 0,
        };
        let mut arguments = Arguments::new();
        let mut saved = Vec::new();
        let mut rectangles: Vec<Option<ParsedBounds>> = Vec::new();
        let mut path = Builder::default();
        let mut irregular = false;
        // 次の描画命令で加えるclipが、偶奇規則か。
        let mut clipping = None;
        // 表示を切り替えられる内容の中では、描かれるとは限らない。
        let (mut marked, mut optional): (usize, Option<usize>) = (0, None);
        let mut depth = 0_usize;
        while let Some(token) = lexer.next() {
            if budget.is_stopped() || self.covers.len() + self.images.len() > MAX_COVERS {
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
                b"q" => try_push(budget, &mut saved, state.clone())?,
                b"Q" => state = saved.pop()?,
                b"cm" => {
                    state.matrix = parser::concat_matrix(state.matrix, arguments.exactly::<6>()?);
                }
                b"g" | b"rg" | b"k" => {
                    state.solid = true;
                    state.color = arguments.color(word);
                }
                b"cs" => {
                    state.solid = false;
                    state.color = None;
                }
                b"sc" | b"scn" => {
                    state.solid =
                        arguments.name.is_none() && !arguments.other && arguments.count > 0;
                    state.color = None;
                }
                b"gs" => {
                    // 一度でも確認できない設定があれば、同じq/Qの中では不透明とみなさない。
                    state.opaque &= arguments
                        .name
                        .zip(dictionary)
                        .zip(self.resources.as_mut())
                        .is_some_and(|((name, dictionary), resources)| {
                            resources.opaque_state(dictionary, name)
                        });
                }
                // 文字の形で切り抜く指定では、その後の塗りがどこに見えるか分からない。
                b"Tr" => {
                    state.unknown_clip |= !arguments.exactly::<1>().is_some_and(|[mode]| mode < 4.);
                }
                b"Tj" | b"TJ" | b"'" | b"\"" => self.text_seen = true,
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
                    let bounds = arguments.exactly::<4>()?;
                    path.rectangle(state.matrix, bounds);
                    try_push(budget, &mut rectangles, rectangle(state.matrix, bounds))?;
                }
                b"m" => {
                    irregular = true;
                    path.move_to(state.matrix, arguments.exactly::<2>()?);
                }
                b"l" => {
                    irregular = true;
                    path.line_to(state.matrix, arguments.exactly::<2>()?);
                }
                b"c" => {
                    irregular = true;
                    let [x1, y1, x2, y2, x3, y3] = arguments.exactly::<6>()?;
                    path.curve_to(state.matrix, Some([x1, y1]), [x2, y2], [x3, y3]);
                }
                b"v" | b"y" => {
                    irregular = true;
                    let [x1, y1, x2, y2] = arguments.exactly::<4>()?;
                    let (first, second) = if word == b"v" {
                        (None, [x1, y1])
                    } else {
                        (Some([x1, y1]), [x2, y2])
                    };
                    path.curve_to(state.matrix, first, second, [x2, y2]);
                }
                b"h" => path.close(),
                b"W" | b"W*" => clipping = Some(word == b"W*"),
                b"Do" => {
                    if let (Some(name), None, true, Some(dictionary)) =
                        (arguments.name, optional, state.opaque, dictionary)
                    {
                        self.object(lexer.cursor, name, dictionary, &state);
                    }
                    self.text_seen = true;
                }
                // 画素の列を命令として読まないよう、その前までの結果だけを使う。
                b"BI" => break,
                b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"S" | b"s" | b"n" => {
                    let fills = !matches!(word, b"S" | b"s" | b"n")
                        && state.solid
                        && state.opaque
                        && optional.is_none();
                    let even_odd = word.ends_with(b"*");
                    // 偶奇規則では、重なる矩形の内側が塗られない。
                    let plain = !irregular
                        && !(even_odd && rectangles.len() > 1)
                        && same_direction(&rectangles);
                    let outline = (!plain || clipping.is_some())
                        .then(|| path.finish(even_odd))
                        .flatten();
                    path = Builder::default();
                    if fills && plain {
                        for &bounds in rectangles.iter().flatten() {
                            self.cover(&state, bounds, None, lexer.cursor)?;
                        }
                    } else if fills && let Some(outline) = &outline {
                        self.cover(&state, outline.bounds(), Some(outline), lexer.cursor)?;
                    }
                    if let Some(even_odd) = clipping.take() {
                        match rectangles.as_slice() {
                            [Some(bounds)] if !irregular => state.narrow(*bounds),
                            _ => state.narrow_to(
                                outline.map(|outline| Rc::new(outline.with_rule(even_odd))),
                            ),
                        }
                    }
                    rectangles.clear();
                    irregular = false;
                }
                _ => {}
            }
            arguments = Arguments::new();
        }
        Some(())
    }

    /// 見える範囲を、後から描かれた塗りとして加える。
    fn cover(
        &mut self,
        state: &State,
        bounds: ParsedBounds,
        outline: Option<&Outline>,
        end: usize,
    ) -> Option<()> {
        let Some(cover) = self.visible(state, bounds, outline, end) else {
            return Some(());
        };
        if let Some(annotation) = cover.annotation {
            self.annotations[annotation].color = state.color;
        }
        try_push(self.budget, &mut self.covers, cover)
    }

    /// clipの内側に見える、文字を隠せる大きさの範囲を返す。
    fn visible(
        &mut self,
        state: &State,
        bounds: ParsedBounds,
        outline: Option<&Outline>,
        end: usize,
    ) -> Option<Cover> {
        if state.unknown_clip {
            return None;
        }
        let bounds = ordered(bounds);
        let bounds = state.clip.map_or(bounds, |clip| intersection(clip, bounds));
        if bounds.x1 - bounds.x0 < MIN_COVER_PT || bounds.y1 - bounds.y0 < MIN_COVER_PT {
            return None;
        }
        self.edges += outline.map_or(0, Outline::len);
        if self.edges > MAX_PAGE_EDGES {
            return None;
        }
        let mut outlines = state.outlines.clone();
        outlines.extend(outline.map(|outline| Rc::new(outline.clone())));
        let mut position = self.position.clone();
        position.push(end);
        Some(Cover {
            bounds,
            outlines,
            end: position,
            annotation: self.annotation,
        })
    }

    /// 不透明な状態で描かれたXObjectを調べる。中を追えない部品の塗りは使わない。
    fn object(&mut self, end: usize, name: &[u8], dictionary: &'a [u8], state: &State) {
        let Some(resources) = self.resources.as_mut() else {
            return;
        };
        let Some((object, number)) = resources.find(dictionary, b"XObject", name) else {
            return;
        };
        if resources.opaque_image(object) {
            if resources.baked || !self.text_seen {
                return;
            }
            let unit = [0., 0., 1., 1.];
            let mut path = Builder::default();
            path.rectangle(state.matrix, unit);
            let cover = match rectangle(state.matrix, unit) {
                Some(bounds) => self.visible(state, bounds, None, end),
                None => path
                    .finish(false)
                    .and_then(|outline| self.visible(state, outline.bounds(), Some(&outline), end)),
            };
            if let Some(cover) = cover {
                let _ = try_push(self.budget, &mut self.images, cover);
            }
        } else if let Some(number) = number {
            self.form(end, object, number, dictionary, state.clone());
        }
    }

    /// 部品の命令列を、呼び出したときの状態で走査する。途中で追えなくなれば、その部品の結果を捨てる。
    fn form(
        &mut self,
        end: usize,
        object: &'a [u8],
        number: u32,
        inherited: &'a [u8],
        mut state: State,
    ) -> Option<()> {
        let resources = self.resources.as_mut()?;
        if self.forms.len() >= MAX_FORM_DEPTH
            || self.forms.contains(&number)
            || !resources.plain_form(object)
        {
            return None;
        }
        let (matrix, clip) = resources.form_geometry(object)?;
        state.matrix = parser::concat_matrix(state.matrix, matrix);
        let dictionary = match metadata::value(object, b"Resources") {
            Some(value) => resources.resolver.resolve(value)?.0,
            None => inherited,
        };
        let content = (resources.load)(number)?;
        self.form_bytes = self.form_bytes.saturating_add(content.len());
        if self.form_bytes > MAX_FORM_BYTES {
            return None;
        }
        let corners = [clip[0], clip[1], clip[2] - clip[0], clip[3] - clip[1]];
        if let Some(bounds) = rectangle(state.matrix, corners) {
            state.narrow(bounds);
        } else {
            let mut path = Builder::default();
            path.rectangle(state.matrix, corners);
            state.narrow_to(path.finish(false).map(Rc::new));
        }
        let before = (self.covers.len(), self.images.len());
        self.forms.push(number);
        self.position.push(end);
        let scanned = self.content(&content, Some(dictionary), state);
        self.position.pop();
        self.forms.pop();
        if scanned.is_none() {
            self.covers.truncate(before.0);
            self.images.truncate(before.1);
        }
        scanned
    }

    /// 本文の上に図形や画像を描く注釈の外観を走査する。印を付けるだけの注釈と入力欄は除く。
    fn annotations(&mut self, page: &'a [u8]) -> Option<()> {
        // 注釈は、ページの全ての内容より後に描かれる。
        self.position.push(usize::MAX);
        self.text_seen = true;
        let resolver = &mut *self.resources.as_mut()?.resolver;
        let (list, _) = resolver.resolve(metadata::value(page, b"Annots")?)?;
        for (index, value) in metadata::array_entries(list, MAX_COVERS)?.enumerate() {
            let Some((object, number, bounds, matrix)) =
                self.resources.as_mut()?.appearance(value?)
            else {
                continue;
            };
            self.annotation = Some(self.annotations.len());
            try_push(
                self.budget,
                &mut self.annotations,
                Annotation {
                    bounds,
                    color: None,
                    used: Cell::new(false),
                },
            )?;
            self.form(index, object, number, b"<< >>", State::new(matrix));
        }
        Some(())
    }
}

/// 画像などのXObjectを描く命令がありうるか。
pub(crate) fn uses_objects(content: &[u8]) -> bool {
    content.windows(2).any(|bytes| bytes == b"Do")
}

/// 所属ページの資源と注釈の参照先。
pub(crate) struct PageResources<'r, 'o, 'a> {
    /// ページの資源辞書。
    pub(crate) dictionary: &'a [u8],
    /// ページの辞書。注釈を調べないなら`None`。
    pub(crate) page: Option<&'a [u8]>,
    /// 画像が、下の文字を焼き込んでいることがあるか（[`bakes_text_into_images`]）。
    pub(crate) baked: bool,
    /// 間接参照の解決。
    pub(crate) resolver: &'r mut ResourceResolver<'o, 'a>,
    /// object番号から、部品の展開済みの命令列を返す。
    pub(crate) load: &'r mut dyn FnMut(u32) -> Option<Rc<Vec<u8>>>,
}

/// 半透明の図を、下の文字ごと不透明な画像に焼き込むソフトで作られたPDFか。
///
/// その画像の下の文字は絵として見えているが、描画せずには確かめられないため、隠れた文字とみなさない。
pub(crate) fn bakes_text_into_images(source: &[u8]) -> bool {
    const PRODUCER: &str = "Microsoft: Print To PDF";
    let wide: Vec<u8> = PRODUCER.encode_utf16().flat_map(u16::to_be_bytes).collect();
    [PRODUCER.as_bytes(), &wide]
        .iter()
        .any(|name| memchr::memmem::find(source, name).is_some())
}

impl<'a> PageResources<'_, '_, 'a> {
    /// 資源辞書の種類と名前から、資源の本文とobject番号を取り出す。
    fn find(
        &mut self,
        dictionary: &'a [u8],
        kind: &[u8],
        name: &[u8],
    ) -> Option<(&'a [u8], Option<u32>)> {
        let group = self.resolver.named(dictionary, kind)?;
        let (group, _) = self.resolver.resolve(group)?;
        let value = self.resolver.named(group, name)?;
        self.resolver.resolve(value)
    }

    /// 配列の数値を、参照を解決して読む。
    fn numbers<const N: usize>(&mut self, dictionary: &'a [u8], key: &[u8]) -> Option<[f32; N]> {
        crate::form_content::numbers(metadata::value(dictionary, key)?, self.resolver)
    }

    /// 部品のMatrixと、左下と右上の順のBBoxを読む。
    fn form_geometry(&mut self, form: &'a [u8]) -> Option<([f32; 6], [f32; 4])> {
        let matrix = match metadata::value(form, b"Matrix") {
            Some(_) => self.numbers(form, b"Matrix")?,
            None => IDENTITY,
        };
        let [x0, y0, x1, y1] = self.numbers(form, b"BBox")?;
        Some((matrix, [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]))
    }

    /// 中の不透明な塗りが、そのままページに見える部品か。
    fn plain_form(&mut self, form: &'a [u8]) -> bool {
        metadata::value(form, b"Subtype").is_some_and(|value| metadata::is_name(value, b"Form"))
            && metadata::value(form, b"OC").is_none()
            && self.absent_or(form, b"Group", |group| {
                // 後の半透明の描画が、先の塗りを置き換えることがある。
                metadata::value(group, b"K").is_none()
            })
    }

    /// 表示される注釈の外観の、本文・object番号・ページでの範囲・座標変換を返す。
    fn appearance(
        &mut self,
        annotation: &'a [u8],
    ) -> Option<(&'a [u8], u32, ParsedBounds, [f32; 6])> {
        /// 非表示（Hidden）と、画面に出さない（NoView）のflag。
        const HIDDEN_FLAGS: u32 = 2 | 32;
        let (annotation, _) = self.resolver.resolve(annotation)?;
        let covers = metadata::value(annotation, b"Subtype").is_some_and(|value| {
            [
                b"Square".as_slice(),
                b"Circle",
                b"Polygon",
                b"Ink",
                b"Stamp",
                b"FreeText",
                b"Redact",
            ]
            .iter()
            .any(|kind| metadata::is_name(value, kind))
        });
        let plain = ["OC", "BM", "CA", "ca"]
            .iter()
            .all(|key| metadata::value(annotation, key.as_bytes()).is_none());
        let shown = self.absent_or(annotation, b"F", |value| {
            crate::page_attributes::number_value(value)
                .is_some_and(|flags| flags as u32 & HIDDEN_FLAGS == 0)
        });
        if !(covers && plain && shown) {
            return None;
        }
        let (appearances, _) = self.resolver.resolve(metadata::value(annotation, b"AP")?)?;
        let (form, number) = self.resolver.resolve(metadata::value(appearances, b"N")?)?;
        let rect: [f32; 4] = self.numbers(annotation, b"Rect")?;
        let [x0, y0, x1, y1] = rect;
        let rect = ordered(ParsedBounds { x0, y0, x1, y1 });
        let (matrix, [x0, y0, x1, y1]) = self.form_geometry(form)?;
        let drawn = parser::transform_rect_bounds(matrix, x0, y0, x1 - x0, y1 - y0);
        let (width, height) = (drawn.x1 - drawn.x0, drawn.y1 - drawn.y0);
        let scale = [(rect.x1 - rect.x0) / width, (rect.y1 - rect.y0) / height];
        let placed = [
            scale[0],
            0.,
            0.,
            scale[1],
            rect.x0 - drawn.x0 * scale[0],
            rect.y0 - drawn.y0 * scale[1],
        ];
        placed
            .iter()
            .all(|value| value.is_finite())
            .then_some((form, number?, rect, placed))
    }

    /// 項目がないか、指定した条件に合うか。
    fn absent_or(
        &mut self,
        dictionary: &'a [u8],
        key: &[u8],
        accepts: impl FnOnce(&'a [u8]) -> bool,
    ) -> bool {
        metadata::value(dictionary, key).is_none_or(|value| {
            self.resolver
                .resolve(value)
                .is_some_and(|(value, _)| accepts(value))
        })
    }

    /// 塗りの不透明度・合成モード・ソフトマスク・重ね刷りを調べる。
    fn opaque_state(&mut self, dictionary: &'a [u8], name: &[u8]) -> bool {
        let Some((state, _)) = self.find(dictionary, b"ExtGState", name) else {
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
    fn opaque_image(&mut self, image: &'a [u8]) -> bool {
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
fn rectangle(matrix: [f32; 6], [x, y, width, height]: [f32; 4]) -> Option<ParsedBounds> {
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
