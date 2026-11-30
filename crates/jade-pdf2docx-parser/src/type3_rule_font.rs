//! Type3のFont辞書と使用されたCharProcから、字形の描画内容を検証する。
use crate::{
    decode::DecodeBudget,
    metadata,
    metadata_workspace::try_push,
    resource_resolver::ResourceResolver,
    syntax::{Lexer, Token, name_is, number_word},
};
use std::cell::OnceCell;

/// 対象のFont内でコードから確定した描画手続き。
#[derive(Debug)]
pub(in crate::parser) struct Font {
    /// nativeでも照合できる最新のFont object。
    pub(in crate::parser) object: u32,
    /// glyph空間を文字空間へ移す行列。
    pub(super) matrix: [f32; 6],
    /// Fontが明示したコードと、そのCharProcの参照。
    glyphs: Vec<(u8, Glyph)>,
}

/// 使用時だけCharProcを解き、同じ字形の再走査を避ける。
#[derive(Debug)]
struct Glyph {
    /// 有効streamのobject番号。
    procedure: u32,
    /// FontのWidthsで宣言された送り。
    width: f32,
    /// 実際に使用されたglyphの検証結果。
    checked: OnceCell<Option<Rule>>,
}

impl Glyph {
    /// 構造検査済みのstreamを借り、Flate以外の未知フィルタは推測しない。
    fn read(&self, budget: &DecodeBudget, bytes: &[u8]) -> Option<&Rule> {
        self.checked
            .get_or_init(|| {
                let index = budget.stream_index(bytes)?;
                let (dictionary, raw) = index.for_object(bytes, self.procedure)?;
                drop(index);
                if !metadata::dictionary_entries_complete(dictionary)
                    || metadata::value(dictionary, b"F").is_some()
                    || metadata::value(dictionary, b"DecodeParms")
                        .is_some_and(|value| !crate::page_attributes::is_null(value))
                {
                    return None;
                }
                let mut filters =
                    metadata::entries(dictionary)?.filter(|(key, _)| name_is(key, b"Filter"));
                let filter = filters.next().map(|(_, value)| value);
                if filters.next().is_some() {
                    return None;
                }
                let rule = match filter {
                    None => char_proc(raw),
                    Some(filter) if flate_filter(filter) => {
                        char_proc(&crate::decode::decode_zlib(raw, budget)?)
                    }
                    _ => None,
                };
                rule.filter(|rule| rule.advance == self.width)
            })
            .as_ref()
    }
}

/// 単独のFlate指定と、同じ要素一つだけの配列を受け入れる。
fn flate_filter(value: &[u8]) -> bool {
    if metadata::is_name(value, b"FlateDecode") {
        return true;
    }
    metadata::array_entries(value, 1).is_some_and(|mut values| {
        values
            .next()
            .flatten()
            .is_some_and(|value| metadata::is_name(value, b"FlateDecode"))
            && values.next().is_none()
    })
}

/// CharProcで宣言された幅と、一度の演算で塗られる矩形。
#[derive(Clone, Copy, Debug)]
pub(super) struct Rule {
    /// glyph空間における横方向の送り。
    pub(super) advance: f32,
    /// 原点、幅、高さを持つ塗り矩形。
    pub(super) rect: [f32; 4],
    /// 二重罫線の場合に限り、最初の矩形と重ならないもう一つの矩形。
    pub(super) second: Option<[f32; 4]>,
}

/// 一意なkeyだけを採用し、構文確認済みの辞書を借用する。
pub(super) fn value<'a>(dictionary: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let mut matches = metadata::entries(dictionary)?.filter(|(name, _)| name_is(name, key));
    let (_, found) = matches.next()?;
    matches.next().is_none().then_some(found)
}

/// 閉じ括弧と要素数を含め、指定数の有限値を取得する。
fn array<const N: usize>(value: &[u8]) -> Option<[f32; N]> {
    let mut entries = metadata::array_entries(value, N)?;
    let mut result = [0.; N];
    for number in &mut result {
        *number = crate::page_attributes::number_value(entries.next()??)?;
    }
    entries.next().is_none().then_some(result)
}

/// Fontが明示した符号とglyph名だけを照合して、実際の罫線手続きを読む。
pub(in crate::parser) fn read<'a>(
    budget: &DecodeBudget,
    dictionary: &'a [u8],
    object: u32,
    resolver: &mut ResourceResolver<'_, 'a>,
) -> Option<Font> {
    if !metadata::has_type(dictionary, b"Font")
        || !metadata::dictionary_entries_complete(dictionary)
        || !metadata::is_name(
            resolver.resolve(value(dictionary, b"Subtype")?)?.0,
            b"Type3",
        )
    {
        return None;
    }
    let matrix: [f32; 6] = array(resolver.resolve(value(dictionary, b"FontMatrix")?)?.0)?;
    if matrix[0] <= 0. || matrix[1] != 0. || matrix[2] != 0. || matrix[3] <= 0. {
        return None;
    }
    let encoding = resolver.resolve(value(dictionary, b"Encoding")?)?.0;
    let procedures = resolver.resolve(value(dictionary, b"CharProcs")?)?.0;
    if !metadata::dictionary_entries_complete(encoding)
        || !metadata::dictionary_entries_complete(procedures)
    {
        return None;
    }
    let differences = resolver.resolve(value(encoding, b"Differences")?)?.0;
    let first = number_byte(resolver.resolve(value(dictionary, b"FirstChar")?)?.0)?;
    let last = number_byte(resolver.resolve(value(dictionary, b"LastChar")?)?.0)?;
    let widths = resolver.resolve(value(dictionary, b"Widths")?)?.0;
    let width_count = usize::from(last.checked_sub(first)?) + 1;
    let mut declared = [0.; 256];
    let mut values = metadata::array_entries(widths, width_count)?;
    for width in &mut declared[usize::from(first)..=usize::from(last)] {
        *width = crate::page_attributes::number_value(values.next()??)?;
    }
    if values.next().is_some() {
        return None;
    }
    let mut code = None::<u16>;
    let mut seen = [false; 256];
    let mut glyphs = Vec::new();
    for entry in metadata::array_entries(differences, 512)? {
        if budget.is_stopped() {
            return None;
        }
        let entry = entry?;
        if let Some(start) = number_byte(entry) {
            code = Some(u16::from(start));
            continue;
        }
        let mut lexer = Lexer {
            bytes: entry,
            cursor: 0,
        };
        let Token::Name(name) = lexer.next()? else {
            return None;
        };
        if lexer.next().is_some() {
            return None;
        }
        let index = usize::from(code?);
        let duplicate = seen.get_mut(index)?;
        if *duplicate {
            return None;
        }
        *duplicate = true;
        code = Some(code? + 1);
        if index < usize::from(first) || index > usize::from(last) {
            continue;
        }
        // CharProcのnameもPDFのescape規則で比較し、重複名は採用しない。
        let mut matches = metadata::entries(procedures)?
            .filter(|(key, _)| crate::metadata_names::same_resource_name(key, name));
        let Some((_, procedure)) = matches.next() else {
            continue;
        };
        if matches.next().is_some() {
            continue;
        }
        let Some((_, Some(number))) = resolver.resolve(procedure) else {
            continue;
        };
        try_push(
            budget,
            &mut glyphs,
            (
                index as u8,
                Glyph {
                    procedure: number,
                    width: declared[index],
                    checked: OnceCell::new(),
                },
            ),
        )?;
    }
    glyphs.sort_unstable_by_key(|(code, _)| *code);
    (!glyphs.is_empty()).then_some(Font {
        object,
        matrix,
        glyphs,
    })
}

/// 文字コードの字句を0～255の整数として読む。
fn number_byte(value: &[u8]) -> Option<u8> {
    let word = crate::parser::image_draws::resources::keyword(value)?;
    std::str::from_utf8(word).ok()?.parse().ok()
}

/// 有限数を読み、次の演算子と一緒に返す。
fn operation<'a>(lexer: &mut Lexer<'a>, numbers: &mut [f32]) -> Option<(&'a [u8], usize)> {
    let mut count = 0;
    while let Token::Word(word) = lexer.next()? {
        if let Some(number) = number_word(word) {
            *numbers.get_mut(count)? = number;
            count += 1;
        } else {
            return Some((word, count));
        }
    }
    None
}

/// 幅指定から、一つの矩形または重ならない平行な二本を塗るまでを検証する。
fn char_proc(payload: &[u8]) -> Option<Rule> {
    let mut lexer = Lexer {
        bytes: payload,
        cursor: 0,
    };
    let mut operands = [0.; 6];
    let metrics = operation(&mut lexer, &mut operands)?;
    let advance = operands[0];
    if !matches!(metrics, (b"d0", 2) | (b"d1", 6)) || advance < 0. || operands[1] != 0. {
        return None;
    }
    let bbox = (metrics.0 == b"d1").then(|| [operands[2], operands[3], operands[4], operands[5]]);
    let mut values = [0.; 4];
    let shape = operation(&mut lexer, &mut values)?;
    let rect = rectangle(&mut lexer, shape, values, bbox)?;
    let mut paint = operation(&mut lexer, &mut values)?;
    let second = if matches!(paint, (b"re", 4) | (b"m", 2)) {
        let next = rectangle(&mut lexer, paint, values, bbox)?;
        let [x, y, w, h] = rect;
        let [nx, ny, nw, nh] = next;
        // 同じ区間を描く互いに離れた二本は、巻き数や偶奇規則に関係なく両方が塗られる。
        if !((x == nx && w == nw && double_spacing(y, h, ny, nh))
            || (y == ny && h == nh && double_spacing(x, w, nx, nw)))
        {
            return None;
        }
        paint = operation(&mut lexer, &mut [])?;
        Some(next)
    } else {
        None
    };
    (matches!(paint, (b"f" | b"F" | b"f*", 0)) && lexer.next().is_none()).then_some(Rule {
        advance,
        rect,
        second,
    })
}

/// 同じ太さの線に、線幅の二倍以下の隙間があることを確認する。
fn double_spacing(a: f32, width: f32, b: f32, other_width: f32) -> bool {
    let gap = (a - b).abs() - width;
    width == other_width && gap > 0. && gap <= width * 2.
}

/// 一つの閉じた矩形を読み、宣言された字形の範囲を越えないことを確認する。
fn rectangle(
    lexer: &mut Lexer<'_>,
    shape: (&[u8], usize),
    values: [f32; 4],
    bbox: Option<[f32; 4]>,
) -> Option<[f32; 4]> {
    let rect = match shape {
        (b"re", 4) => {
            let [x, y, w, h] = values;
            [x.min(x + w), y.min(y + h), w.abs(), h.abs()]
        }
        (b"m", 2) => rectangle_path(lexer, [values[0], values[1]])?,
        _ => return None,
    };
    let [x, y, w, h] = rect;
    let x1 = x + w;
    let y1 = y + h;
    (w > 0.
        && h > 0.
        && x1.is_finite()
        && y1.is_finite()
        && bbox.is_none_or(|b| b[0] <= x && b[1] <= y && x1 <= b[2] && y1 <= b[3]))
    .then_some(rect)
}

/// 順序と対辺を照合し、明示・暗黙どちらの閉じ方でも同じ軸平行矩形だけを返す。
fn rectangle_path(lexer: &mut Lexer<'_>, start: [f32; 2]) -> Option<[f32; 4]> {
    let mut points = [start; 4];
    for point in &mut points[1..] {
        if operation(lexer, point) != Some((b"l", 2)) {
            return None;
        }
    }
    let [a, b, c, d] = points;
    let other_corners = [[a[0], c[1]], [c[0], a[1]]];
    if a[0] == c[0] || a[1] == c[1] || ([b, d] != other_corners && [d, b] != other_corners) {
        return None;
    }
    let mut tail = [0.; 4];
    let mut after_path = lexer.cursor;
    if operation(lexer, &mut tail) == Some((b"l", 2)) && tail[..2] == start {
        after_path = lexer.cursor;
    } else {
        lexer.cursor = after_path;
    }
    if operation(lexer, &mut tail) != Some((b"h", 0)) {
        lexer.cursor = after_path;
    }
    Some([
        a[0].min(c[0]),
        a[1].min(c[1]),
        (a[0] - c[0]).abs(),
        (a[1] - c[1]).abs(),
    ])
}

impl Font {
    /// 描画で指定されたコードに対応する有効な矩形だけを返す。
    pub(super) fn rule(&self, budget: &DecodeBudget, bytes: &[u8], code: u8) -> Option<&Rule> {
        let index = self
            .glyphs
            .binary_search_by_key(&code, |(code, _)| *code)
            .ok()?;
        self.glyphs[index].1.read(budget, bytes)
    }
}
