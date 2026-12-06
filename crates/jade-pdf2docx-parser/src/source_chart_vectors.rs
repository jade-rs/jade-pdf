//! 色・座標・可視範囲が判明したグラフ描画と本文罫線を取り出す。
use super::{
    ParsedPageViewport,
    stroked_rectangles::{drawing_operand, joined, resources},
};
use crate::{
    ParsedBounds, ParsedGraphicElement, SourceChartGrid, content_clip,
    decode::DecodeBudget,
    form_clip::Clip,
    metadata,
    metadata_names::same_resource_name,
    metadata_workspace::try_push,
    resource_resolver::ResourceResolver,
    source_chart_grid_plan,
    syntax::{Lexer, Token},
    text_draws::Operand,
};

/// PDFの表示ページ座標のベクター命令。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SourceChartCommand {
    /// 新しい輪郭を開始する。
    Move([f32; 2]),
    /// 直線を追加する。
    Line([f32; 2]),
    /// 二つの制御点と終端を持つ三次曲線。
    Cubic([[f32; 2]; 3]),
    /// 現在の輪郭を閉じる。
    Close,
}

/// 可視の単色stroke。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceChartStroke {
    /// DeviceRGBの色。
    pub color: [u8; 3],
    /// 変換済みの線幅。
    pub width: f32,
    /// PDFの端形状（0はbutt、1はround、2はsquare）。
    pub cap: u8,
    /// PDFの接合形状（0はmiter、1はround、2はbevel）。
    pub join: u8,
    /// miter比。
    pub miter: f32,
}

/// 原本ページにある可視の単色描画。
#[derive(Debug, PartialEq)]
pub struct SourceChartPath {
    /// 原本ページ番号（0始まり）。
    pub page: usize,
    /// 全制御点を含む表示座標の矩形。
    pub bounds: ParsedBounds,
    /// 描画順の輪郭命令。
    pub commands: Vec<SourceChartCommand>,
    /// 単色の塗り。
    pub fill: Option<[u8; 3]>,
    /// 単色の線。
    pub stroke: Option<SourceChartStroke>,
}

const IDENTITY: [f32; 6] = [1., 0., 0., 1., 0., 0.];

/// q/Qで共有するグラフの描画状態。
#[derive(Clone, Copy)]
struct State {
    /// 原点への変換。
    matrix: [f32; 6],
    /// device colorと既定色空間を確認済みのfill。
    fill: Option<[u8; 3]>,
    /// device colorと既定色空間を確認済みのstroke。
    stroke: Option<[u8; 3]>,
    /// strokeのline width。
    width: f32,
    /// strokeのline join。
    join: Option<u8>,
    /// strokeのline cap。
    cap: Option<u8>,
    /// strokeのmiter limit。
    miter: f32,
    /// 実線であるか。
    solid: bool,
}

impl State {
    /// 原本の座標へ変換し、有限なpointだけ返す。
    fn point(self, x: f32, y: f32) -> Option<[f32; 2]> {
        let p = content_clip::transform([x as f64, y as f64], self.matrix).map(|v| v as f32);
        p.iter().all(|v| v.is_finite()).then_some(p)
    }

    /// 一様CTMを確認した場合に、線幅と同時に線端・接合の情報を返す。
    fn line(self) -> Option<SourceChartStroke> {
        let [a, b, c, d, _, _] = self.matrix.map(f64::from);
        let squared = a * a + b * b;
        let width = (squared.sqrt() * f64::from(self.width)) as f32;
        (self.solid
            && squared == c * c + d * d
            && a * c + b * d == 0.
            && (0.01..=12.).contains(&width)
            && (1.0..=100.).contains(&self.miter))
        .then_some(())?;
        Some(SourceChartStroke {
            color: self.stroke?,
            width,
            cap: self.cap?,
            join: self.join?,
            miter: self.miter,
        })
    }
}

/// まだpaintされていない輪郭。クリップ命令列と同じ座標を使う。
#[derive(Default)]
struct Path {
    /// paintまで保持する有界の命令列。
    commands: Vec<SourceChartCommand>,
    /// moveと制御点を含む外接矩形。
    bounds: Option<ParsedBounds>,
    /// 現在位置。省略形の曲線の始点にも使う。
    current: Option<[f32; 2]>,
    /// 現subpathの起点。
    first: Option<[f32; 2]>,
    /// 変更予定のclipをpath paintと区別する。
    clips: bool,
    /// 正しい図形として再現できない命令が出たか。
    invalid: bool,
}

impl Path {
    /// 一命令を確認済み座標で記録し、外接矩形を拡張する。
    fn push(&mut self, budget: &DecodeBudget, command: SourceChartCommand) -> Option<()> {
        if self.invalid {
            return Some(());
        }
        if self.commands.len() == 8192 {
            self.invalid = true;
            return Some(());
        }
        let one;
        let points: &[[f32; 2]] = match &command {
            SourceChartCommand::Move(p) | SourceChartCommand::Line(p) => {
                one = [*p];
                &one
            }
            SourceChartCommand::Cubic(points) => points,
            SourceChartCommand::Close => &[],
        };
        for p in points {
            super::source_diagonals::geometry::grow(&mut self.bounds, *p);
        }
        match command {
            SourceChartCommand::Move(p) => {
                self.first = Some(p);
                self.current = Some(p);
            }
            SourceChartCommand::Line(p) => self.current = Some(p),
            SourceChartCommand::Cubic(points) => self.current = Some(points[2]),
            SourceChartCommand::Close => self.current = self.first,
        }
        try_push(budget, &mut self.commands, command)
    }

    /// 長方形を正規の閉じた輪郭として記録する。
    fn rect(
        &mut self,
        budget: &DecodeBudget,
        state: State,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) -> Option<()> {
        for (i, (x, y)) in [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
            .into_iter()
            .enumerate()
        {
            if let Some(p) = state.point(x, y) {
                self.push(
                    budget,
                    if i == 0 {
                        SourceChartCommand::Move(p)
                    } else {
                        SourceChartCommand::Line(p)
                    },
                )?;
            } else {
                self.invalid = true;
                return Some(());
            }
        }
        self.push(budget, SourceChartCommand::Close)
    }

    /// paint後も未採用の作業領域を次の輪郭へ使う。
    fn clear(&mut self) {
        self.commands.clear();
        self.bounds = None;
        self.current = None;
        self.first = None;
        self.clips = false;
        self.invalid = false;
    }
}

/// 確認済みのグリッド内部にあるpaintの座標を選ぶ。
fn in_plot(grids: &[SourceChartGrid], b: ParsedBounds) -> bool {
    grids.iter().any(|grid| {
        if b.x0 < grid.left - 0.005 || b.x1 > grid.right + 0.005 {
            return false;
        }
        let start = grid.levels.partition_point(|&level| level < b.y0 - 24.);
        let end = grid.levels.partition_point(|&level| level <= b.y1 + 24.);
        end >= start + 2
            && grid.levels[start..end].windows(2).any(|pair| {
                pair[1] - pair[0] <= 25. && pair[0] <= b.y0 + 3. && pair[1] >= b.y1 - 3.
            })
            || end >= start + 3
                && grid.levels[start] <= b.y0 + 3.
                && grid.levels[end - 1] >= b.y1 - 3.
                && grid.levels[start..end]
                    .windows(2)
                    .all(|pair| pair[1] - pair[0] <= 25.)
    })
}

/// 8bitのdevice色を範囲検査して作る。
fn channel(v: f32) -> Option<u8> {
    (0. ..=1.).contains(&v).then_some((v * 255.).round() as u8)
}

#[path = "source_chart_clip.rs"]
mod chart_clip;

/// 単独で本文を区切れる長さの水平線を候補にする。
fn horizontal_rule_bounds(bounds: ParsedBounds) -> bool {
    bounds.y0 == bounds.y1 && bounds.x1 - bounds.x0 >= 48.
}

/// clipに含まれるpaintだけを確定し、順序付きの出力に移す。
#[allow(clippy::too_many_arguments)]
fn emit(
    budget: &DecodeBudget,
    path: &mut Path,
    state: State,
    page: usize,
    grids: &[SourceChartGrid],
    clip: Option<&Clip>,
    page_clip: &Clip,
    fill: bool,
    stroke: bool,
    capture_body: bool,
    output: &mut Collection,
) -> Option<()> {
    let Some(b) = path.bounds else {
        return Some(());
    };
    if path.invalid || path.clips || path.commands.len() < 2 {
        return Some(());
    }
    let chart = in_plot(grids, b);
    if !chart
        && (!capture_body
            || fill
            || !stroke
            || !horizontal_rule_bounds(b)
            || !matches!(
                path.commands.as_slice(),
                [SourceChartCommand::Move(_), SourceChartCommand::Line(_)]
            ))
    {
        return Some(());
    }
    if fill
        && path
            .commands
            .iter()
            .filter(|c| matches!(c, SourceChartCommand::Move(_)))
            .count()
            != 1
    {
        return Some(());
    }
    let fill = if fill {
        let Some(fill) = state.fill else {
            return Some(());
        };
        Some(fill)
    } else {
        None
    };
    let stroke = if stroke {
        let Some(stroke) = state.line() else {
            return Some(());
        };
        Some(stroke)
    } else {
        None
    };
    // clipが切らなければ、元の命令をそのまま移せる。
    let pad = stroke.map_or(0., |line| {
        line.width / 2.
            * if line.join == 0 && path.commands.len() > 2 {
                line.miter
            } else {
                1.42
            }
    });
    let region = [b.x0 - pad, b.y0 - pad, b.x1 + pad, b.y1 + pad];
    if page_clip.contains_rect(region, IDENTITY)
        && clip.is_none_or(|c| c.contains_rect(region, IDENTITY))
    {
        return append(
            budget,
            page,
            b,
            std::mem::take(&mut path.commands),
            fill,
            stroke,
            if chart {
                &mut output.paths
            } else {
                &mut output.body_rules
            },
        );
    }
    if !chart {
        let Some((bounds, line)) = stroke
            .and_then(|line| chart_clip::body_rule(b, line, page_clip, clip))
            .filter(|(bounds, _)| horizontal_rule_bounds(*bounds))
        else {
            return Some(());
        };
        path.commands[0] = SourceChartCommand::Move([bounds.x0, bounds.y0]);
        path.commands[1] = SourceChartCommand::Line([bounds.x1, bounds.y1]);
        return append(
            budget,
            page,
            bounds,
            std::mem::take(&mut path.commands),
            None,
            Some(line),
            &mut output.body_rules,
        );
    }
    for (fill, stroke, clipped) in [
        (
            fill,
            None,
            if fill.is_some() {
                Some(chart_clip::fill(budget, &path.commands, page_clip, clip)?)
            } else {
                None
            },
        ),
        (
            None,
            stroke,
            if stroke.is_some() {
                Some(chart_clip::stroke(
                    budget,
                    &path.commands,
                    page_clip,
                    clip,
                    pad,
                )?)
            } else {
                None
            },
        ),
    ] {
        if let Some(clipped) = clipped.flatten()
            && let Some(bounds) = clipped.bounds
        {
            append(
                budget,
                page,
                bounds,
                clipped.commands,
                fill,
                stroke,
                &mut output.paths,
            )?;
        }
    }
    Some(())
}

/// 完成した一つのpaintを原本の順に渡す。
fn append(
    budget: &DecodeBudget,
    page: usize,
    bounds: ParsedBounds,
    commands: Vec<SourceChartCommand>,
    fill: Option<[u8; 3]>,
    stroke: Option<SourceChartStroke>,
    output: &mut Vec<SourceChartPath>,
) -> Option<()> {
    try_push(
        budget,
        output,
        SourceChartPath {
            page,
            bounds,
            commands,
            fill,
            stroke,
        },
    )
}

/// ページに所属する描画Resourceと、下地を照合する用紙寸法。
struct PaintResources<'a, 'objects, 'bytes> {
    /// 間接Resourceの参照をたどるページ内キャッシュ。
    resolver: &'a mut ResourceResolver<'objects, 'bytes>,
    /// 継承も解決したページのResources辞書。
    page: Option<&'bytes [u8]>,
    /// 回転のない原本の幅と高さ。
    size: [f32; 2],
}

impl PaintResources<'_, '_, '_> {
    /// 用紙の原点から全面を描くImageを確認する。Formは他の描画を含むので扱わない。
    fn is_page_image(&mut self, name: &[u8], matrix: [f32; 6]) -> bool {
        let [width, height] = self.size;
        if matrix != [width, 0., 0., height, 0., 0.] {
            return false;
        }
        let image = self.page.and_then(|page| {
            let table = unique_named_value(page, b"XObject")?;
            let (table, _) = self.resolver.resolve(table)?;
            let image = unique_named_value(table, name)?;
            let (object, number) = self.resolver.resolve(image)?;
            number?;
            let dict = metadata::dictionary_iter(object).next()?;
            unique_named_value(dict, b"Subtype")
        });
        image.is_some_and(|value| metadata::is_name(value, b"Image"))
    }

    /// 不透明な既定の線・塗りを保つと判明した設定だけを通す。
    fn has_neutral_graphics_state(&mut self, budget: &DecodeBudget, name: &[u8]) -> bool {
        let Some(state) =
            super::image_draws::resources::state_dictionary(budget, self.resolver, self.page, name)
        else {
            return false;
        };
        let Some(entries) = metadata::entries(state) else {
            return false;
        };
        let mut seen = 0;
        for (key, value) in entries {
            let Some((value, _)) = self.resolver.resolve(value) else {
                return false;
            };
            use super::image_draws::resources::{alpha, keyword};
            let bit = if same_resource_name(key, b"Type") && metadata::is_name(value, b"ExtGState")
            {
                1
            } else if same_resource_name(key, b"SA") && keyword(value) == Some(b"false") {
                2
            } else if same_resource_name(key, b"SM") && keyword(value).and_then(alpha).is_some() {
                4
            } else {
                return false;
            };
            if seen & bit != 0 {
                return false;
            }
            seen |= bit;
        }
        true
    }
}

/// 重複や不完全なResource表で、候補を先頭の記述へ丸めない。
fn unique_named_value<'a>(dictionary: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    if !metadata::dictionary_entries_complete(dictionary) {
        return None;
    }
    let mut matches = metadata::entries(dictionary)?
        .filter_map(|(name, value)| same_resource_name(name, key).then_some(value));
    let value = matches.next()?;
    matches.next().is_none().then_some(value)
}

/// q/Q、CTM、色、pathを正式なページ内容の順に読み、未確認な合成を除く。
#[allow(clippy::too_many_arguments)]
fn scan(
    budget: &DecodeBudget,
    content: &[u8],
    page: usize,
    grids: &[SourceChartGrid],
    page_clip: &Clip,
    device_gray: bool,
    device_rgb: bool,
    capture_body: bool,
    resources: &mut PaintResources<'_, '_, '_>,
    output: &mut Collection,
) -> Option<()> {
    let clips = content_clip::scan(budget, content, IDENTITY);
    if clips.unsupported {
        return Some(());
    }
    let mut state = State {
        matrix: IDENTITY,
        fill: device_gray.then_some([0; 3]),
        stroke: device_gray.then_some([0; 3]),
        width: 1.,
        cap: Some(0),
        join: Some(0),
        miter: 10.,
        solid: true,
    };
    let mut saved = Vec::new();
    let mut path = Path::default();
    let mut args = [Operand::Other; 6];
    let mut count = 0;
    let mut lexer = Lexer {
        bytes: content,
        cursor: 0,
    };
    let path_start = output.paths.len();
    let rule_start = output.body_rules.len();
    let mut opening = capture_body;
    loop {
        let Some((token, span)) = lexer.next_spanned() else {
            return Some(());
        };
        if budget.is_stopped() {
            return None;
        }
        let number = match token {
            Token::Word(word) => crate::syntax::number_word(word),
            _ => None,
        };
        let word = match token {
            Token::Word(word) if number.is_none() => word,
            _ => {
                let value = number
                    .map(Operand::Number)
                    .or_else(|| drawing_operand(&mut lexer, token, span.start));
                let Some(value) = value else {
                    break;
                };
                if count < args.len() {
                    args[count] = value;
                    count += 1;
                } else {
                    count = 0;
                }
                continue;
            }
        };
        use Operand::{Array, Number as N};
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
            (b"cm", [N(a), N(b), N(c), N(d), N(e), N(f)]) => {
                state.matrix = super::concat_matrix(state.matrix, [*a, *b, *c, *d, *e, *f])
            }
            (b"cm", _) => state.matrix = [f32::NAN; 6],
            (b"w", [N(w)]) => state.width = *w,
            (b"J", [N(v)]) => state.cap = [0., 1., 2.].iter().position(|n| n == v).map(|v| v as u8),
            (b"j", [N(v)]) => {
                state.join = [0., 1., 2.].iter().position(|n| n == v).map(|v| v as u8)
            }
            (b"M", [N(v)]) => state.miter = *v,
            (b"d", [Array(array), N(_)]) => {
                state.solid = array
                    .iter()
                    .all(|b| b.is_ascii_whitespace() || matches!(b, b'[' | b']'))
            }
            (b"d", _) => state.solid = false,
            (b"g" | b"G", [N(gray)]) if device_gray => {
                let color = channel(*gray).map(|v| [v; 3]);
                if word == b"g" {
                    state.fill = color;
                } else {
                    state.stroke = color;
                }
            }
            (b"rg" | b"RG", [N(r), N(g), N(b)]) if device_rgb => {
                let color = channel(*r)
                    .zip(channel(*g))
                    .zip(channel(*b))
                    .map(|((r, g), b)| [r, g, b]);
                if word == b"rg" {
                    state.fill = color;
                } else {
                    state.stroke = color;
                }
            }
            (b"g" | b"rg" | b"k" | b"cs" | b"sc" | b"scn", _) => state.fill = None,
            (b"G" | b"RG" | b"K" | b"CS" | b"SC" | b"SCN", _) => state.stroke = None,
            (b"m" | b"l", [N(x), N(y)]) => {
                if let Some(point) = state.point(*x, *y) {
                    let command = if word == b"m" {
                        Some(SourceChartCommand::Move(point))
                    } else {
                        path.current.map(|_| SourceChartCommand::Line(point))
                    };
                    if let Some(command) = command {
                        path.push(budget, command)?;
                    } else {
                        path.invalid = true;
                    }
                } else {
                    path.invalid = true;
                }
            }
            (b"re", [N(x), N(y), N(w), N(h)]) => path.rect(budget, state, *x, *y, *w, *h)?,
            (b"c", [N(x1), N(y1), N(x2), N(y2), N(x3), N(y3)]) => {
                if let Some((a, (b, c))) = state
                    .point(*x1, *y1)
                    .zip(state.point(*x2, *y2).zip(state.point(*x3, *y3)))
                    && path.current.is_some()
                {
                    path.push(budget, SourceChartCommand::Cubic([a, b, c]))?;
                } else {
                    path.invalid = true;
                }
            }
            (b"v" | b"y", [N(x1), N(y1), N(x2), N(y2)]) => {
                if let Some((a, (b, c))) = path
                    .current
                    .zip(state.point(*x1, *y1).zip(state.point(*x2, *y2)))
                {
                    let points = if word == b"v" { [a, b, c] } else { [b, c, c] };
                    path.push(budget, SourceChartCommand::Cubic(points))?;
                } else {
                    path.invalid = true;
                }
            }
            (b"h", []) => path.push(budget, SourceChartCommand::Close)?,
            (b"W" | b"W*", []) => path.clips = true,
            (b"m" | b"l" | b"re" | b"c" | b"v" | b"y" | b"h", _) => path.invalid = true,
            (b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*", []) => {
                if matches!(word, b"s" | b"b" | b"b*") {
                    path.push(budget, SourceChartCommand::Close)?;
                }
                let fill = !matches!(word, b"S" | b"s");
                if fill && capture_body {
                    // 後続の塗りで隠れうる線は、用紙の罫線として再出力しない。
                    output
                        .body_rules
                        .extract_if(rule_start.., |rule| may_cover_rule(&path, rule))
                        .for_each(drop);
                }
                emit(
                    budget,
                    &mut path,
                    state,
                    page,
                    grids,
                    clips.get(span.start),
                    page_clip,
                    fill,
                    !matches!(word, b"f" | b"F" | b"f*"),
                    capture_body,
                    output,
                )?;
                path.clear();
            }
            (b"n", []) => path.clear(),
            (b"Do", [Operand::Name(name)])
                if opening && resources.is_page_image(name, state.matrix) => {}
            (b"gs", [Operand::Name(name)])
                if capture_body && resources.has_neutral_graphics_state(budget, name) => {}
            (b"Do" | b"sh" | b"BI" | b"gs", _) => {
                // クリップ内で他の描画が覆った位置や表示条件は未確認。
                break;
            }
            (b"BDC", [Operand::Name(name), _])
                if crate::metadata_names::resource_name_order(name, "OC").is_eq() =>
            {
                break;
            }
            _ => {}
        }
        opening &= matches!(
            (word, &args[..count]),
            (b"q" | b"Q", []) | (b"cm", [N(_), N(_), N(_), N(_), N(_), N(_)])
        );
        count = 0;
    }
    output.paths.truncate(path_start);
    output.body_rules.truncate(rule_start);
    Some(())
}

/// 後続の塗り範囲と線のインクが重なりうるかを保守的に判定する。
fn may_cover_rule(path: &Path, rule: &SourceChartPath) -> bool {
    if path.invalid {
        return true;
    }
    path.bounds.is_some_and(|paint| {
        let b = rule.bounds;
        let pad = rule.stroke.map_or(0., |line| line.width / 2.);
        b.x0 - pad <= paint.x1
            && b.x1 + pad >= paint.x0
            && b.y0 - pad <= paint.y1
            && b.y1 + pad >= paint.y0
    })
}

/// 軸の罫線だけが並ぶページに新しい図形を足さないため、実データの痕跡を確認する。
fn has_chart_marks<'a>(paths: impl IntoIterator<Item = &'a SourceChartPath>) -> bool {
    let mut fills = 0;
    for path in paths {
        // 塗りを使って作った横罫（細い矩形）はデータの棒ではない。
        if path.fill.is_some()
            && path.bounds.y1 - path.bounds.y0 >= 1.25
            && path.bounds.x1 - path.bounds.x0 >= 0.3
        {
            fills += 1;
        }
        if fills >= 3 {
            return true;
        }
        let mut point: Option<[f32; 2]> = None;
        for command in &path.commands {
            match *command {
                SourceChartCommand::Move(p) => point = Some(p),
                SourceChartCommand::Line(p) => {
                    if point.is_some_and(|old| {
                        (old[0] - p[0]).abs() > 0.125 && (old[1] - p[1]).abs() > 0.125
                    }) {
                        return true;
                    }
                    point = Some(p);
                }
                SourceChartCommand::Cubic(_) => return true,
                SourceChartCommand::Close => point = None,
            }
        }
    }
    false
}

/// 出力できる原本ベクターと、グラフ確認を通過した元グリッド。
#[derive(Default)]
pub(super) struct Collection {
    /// 原本の表示位置に置く可視ベクター。
    pub(super) paths: Vec<SourceChartPath>,
    /// 本文の行間に置けるかを後段で確認する水平線。
    pub(super) body_rules: Vec<SourceChartPath>,
    /// page順の、ラベル位置にも使う確認済みグリッド。
    pub(super) label_grids: Vec<(usize, Vec<SourceChartGrid>)>,
}

/// 元のページ番号をキーにグラフの確認済みグリッドを借用する。
pub(super) fn label_grids_for_page(
    grids: &[(usize, Vec<SourceChartGrid>)],
    page: usize,
) -> &[SourceChartGrid] {
    grids
        .binary_search_by_key(&page, |(number, _)| *number)
        .map_or(&[], |index| &grids[index].1)
}

/// 既展開データを再利用し、対象の描画を持つページだけ走査する。
pub(super) fn collect(
    budget: &DecodeBudget,
    source: &[u8],
    streams: &[(usize, Vec<u8>)],
    graphics: &[ParsedGraphicElement],
    viewports: &[ParsedPageViewport],
) -> Option<Collection> {
    let mut output = Collection::default();
    // 複数ページの本文はWord側で再び改ページされるため、元のページ位置には固定しない。
    let capture_body = viewports.len() == 1;
    if graphics.is_empty() || (!capture_body && graphics.len() < 8) || !budget.has_page_tree() {
        return Some(output);
    }
    let mut resources = None;
    let mut objects = None;
    let mut i = 0;
    while let Some((page, _)) = streams.get(i) {
        let page = *page;
        let next = i + streams[i..].partition_point(|(n, _)| *n == page);
        let start = i;
        i = next;
        let Some(viewport) = viewports.get(page) else {
            continue;
        };
        // 今回はpageに対する表示原点と座標が同じ、回転していないページを扱う。
        if viewport.page.page_number != page
            || viewport.page.rotation != 0
            || viewport.origin_x != 0.
            || viewport.origin_y != 0.
        {
            continue;
        }
        let lo = graphics.partition_point(|g| g.page < page);
        let hi = graphics.partition_point(|g| g.page <= page);
        let page_graphics = &graphics[lo..hi];
        let plan = source_chart_grid_plan(page_graphics, viewport.page.width, true);
        let grids = plan.grids;
        if grids.is_empty()
            && !(capture_body
                && page_graphics
                    .iter()
                    .any(|g| horizontal_rule_bounds(g.bounds)))
        {
            continue;
        }
        let (actual, content, _) = joined(budget, streams, start)?;
        debug_assert_eq!(page, actual);
        let Some(media) = budget.page_media_box(page) else {
            continue;
        };
        let page_clip = Clip::page(budget, Some(media), budget.page_crop_box(page).flatten())?;
        if objects.is_none() {
            objects = Some(crate::object_index::build(budget, source)?);
            resources = budget.page_resources(source);
        }
        let mut resolver = ResourceResolver::new(objects.as_ref()?, budget);
        let page_resources = resources
            .as_ref()
            .and_then(|pages| pages.get(page))
            .copied()
            .flatten();
        let gray = resources::native_device(&mut resolver, page_resources, Some(1));
        let rgb = resources::native_device(&mut resolver, page_resources, Some(3));
        for dimension in [viewport.page.width, viewport.page.height] {
            if !dimension.is_finite() || dimension <= 0. {
                return Some(Collection::default());
            }
        }
        let start = output.paths.len();
        scan(
            budget,
            &content,
            page,
            &grids,
            &page_clip,
            gray,
            rgb,
            capture_body,
            &mut PaintResources {
                resolver: &mut resolver,
                page: page_resources,
                size: [viewport.page.width, viewport.page.height],
            },
            &mut output,
        )?;
        let paths = &output.paths[start..];
        let has_data = if plan.independent_scale_frame.is_some() {
            grids.iter().all(|grid| {
                has_chart_marks(paths.iter().filter(|p| {
                    p.bounds.x0 >= grid.left - 0.005 && p.bounds.x1 <= grid.right + 0.005
                }))
            })
        } else {
            has_chart_marks(paths)
        };
        if has_data {
            // 既に作った計画を再計算せず、文字抽出まで延長する分を予約する。
            let bytes = grids.capacity() as u64 * std::mem::size_of::<SourceChartGrid>() as u64
                + grids
                    .iter()
                    .map(|grid| grid.levels.capacity() as u64 * 4)
                    .sum::<u64>();
            budget.charge_metadata_workspace_bytes(bytes)?;
            try_push(budget, &mut output.label_grids, (page, grids))?;
        } else {
            output.paths.truncate(start);
        }
    }
    output.label_grids.sort_unstable_by_key(|(page, _)| *page);
    Some(output)
}
