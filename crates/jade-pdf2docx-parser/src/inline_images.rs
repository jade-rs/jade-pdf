//! 本文に直接書かれた画像（BI〜EI）を、通常の画像objectへ書き直す。
//!
//! 罫線・画像・診断の走査は、長さの決まらない画像本文の手前で止まる。解析前に外へ出すことで、
//! 画像だけでなく、その後ろに描かれた内容も通常どおり読めるようにする。
use crate::{
    decode::DecodeBudget,
    metadata,
    object_index::Objects,
    parser,
    syntax::{Lexer, Token, name_is, whitespace},
};
use std::collections::BTreeMap;

/// 番号と、追加または置換するobject本文。
pub(crate) type Replacements = BTreeMap<u32, Vec<u8>>;

/// 一つの本文から取り出した画像の、辞書部分と本文。
struct InlineImage<'a> {
    /// 省略名を正式名へ直した辞書の中身。
    dictionary: Vec<u8>,
    /// filterを適用したままの画像本文。
    data: &'a [u8],
}

/// 書き直す画像へ、文書内で重複しない番号と名前を割り当てる。
struct Writer {
    /// 次に使うobject番号。
    next: u32,
    /// 書き直した全object。
    objects: Replacements,
}

/// ページとForm内の画像を外へ出したobject群を返す。画像がなければNone。
/// `bytes` は、同じ予算で構造検査を終えていること。
pub(crate) fn externalize(
    budget: &DecodeBudget,
    bytes: &[u8],
    first_number: u32,
) -> Option<Replacements> {
    let source = parser::parser_source_with_compressed_objects(budget, bytes);
    let objects = crate::object_index::build(budget, &source)?;
    let resources = budget.page_resources_from_objects(&objects)?;
    let mut pages: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    for (page, content) in parser::extract_page_content_streams_with_page(budget, bytes) {
        let joined = pages.entry(page).or_default();
        joined.extend_from_slice(&content);
        joined.push(b'\n');
    }
    let mut writer = Writer {
        next: first_number,
        objects: BTreeMap::new(),
    };
    for (page, content) in &pages {
        let number = budget.page_number(*page)?;
        let resources = resources.get(*page).copied().flatten();
        let Some((content, resources)) = writer.rewrite(budget, &objects, content, resources)
        else {
            continue;
        };
        let (_, body) = *objects.get(&number)?;
        let contents = writer.next;
        writer.next = contents.checked_add(1)?;
        let mut page = dictionary_without(body, &[b"Contents", b"Resources"])?;
        page.extend_from_slice(format!("\n/Contents {contents} 0 R\n/Resources ").as_bytes());
        page.extend_from_slice(&resources);
        page.extend_from_slice(b"\n>>");
        writer.objects.insert(number, page);
        writer.objects.insert(contents, stream(b"", &content));
    }
    let offsets = parser::stream_object_offsets(budget, bytes);
    for (&number, &(_, body)) in objects.iter() {
        // Resourcesを省略したFormは呼び出し元の資源を使うので、書き足す場所を確定できない。
        if !metadata::value(body, b"Subtype").is_some_and(|value| metadata::is_name(value, b"Form"))
            || metadata::value(body, b"Resources").is_none()
        {
            continue;
        }
        let Some(content) = parser::form_stream_payload(budget, bytes, number, &offsets) else {
            continue;
        };
        let resources = attribute(&objects, body, b"Resources");
        let Some((content, resources)) = writer.rewrite(budget, &objects, &content, resources)
        else {
            continue;
        };
        let mut form =
            dictionary_without(body, &[b"Filter", b"DecodeParms", b"Length", b"Resources"])?;
        form.drain(..2);
        form.extend_from_slice(b"\n/Resources ");
        form.extend_from_slice(&resources);
        writer.objects.insert(number, stream(&form, &content));
    }
    (!budget.is_stopped() && !writer.objects.is_empty()).then_some(writer.objects)
}

impl Writer {
    /// 本文の各画像を `Do` へ置き換え、画像を加えたResources辞書とともに返す。
    fn rewrite(
        &mut self,
        budget: &DecodeBudget,
        objects: &Objects<'_>,
        content: &[u8],
        resources: Option<&[u8]>,
    ) -> Option<(Vec<u8>, Vec<u8>)> {
        let resources = resources.unwrap_or(b"<< >>");
        let colors = attribute(objects, resources, b"ColorSpace");
        budget.charge_form_bytes(content.len())?;
        let mut output = Vec::new();
        let mut names = Vec::new();
        let mut cursor = 0;
        while let Some((start, end, image)) = next_image(&content[cursor..], colors) {
            budget.charge_form_bytes(image.data.len())?;
            let number = self.next;
            self.next = number.checked_add(1)?;
            output.extend_from_slice(&content[cursor..cursor + start]);
            output.extend_from_slice(format!("/JadeInline{number} Do\n").as_bytes());
            names.extend_from_slice(format!("\n/JadeInline{number} {number} 0 R").as_bytes());
            self.objects
                .insert(number, stream(&image.dictionary, image.data));
            cursor += end;
        }
        if names.is_empty() {
            return None;
        }
        output.extend_from_slice(&content[cursor..]);
        let mut merged = dictionary_without(resources, &[b"XObject"])?;
        merged.extend_from_slice(b"\n/XObject ");
        let existing = attribute(objects, resources, b"XObject").unwrap_or(b"<< >>");
        merged.extend_from_slice(&dictionary_without(existing, &[])?);
        merged.extend_from_slice(&names);
        merged.extend_from_slice(b"\n>> >>");
        Some((output, merged))
    }
}

/// 辞書の属性を一段だけ参照解決する。
fn attribute<'a>(objects: &Objects<'a>, dictionary: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    let value = metadata::value(dictionary, key)?;
    match metadata::reference(value) {
        Some(number) => objects.get(&number).map(|(_, body)| *body),
        None => Some(value),
    }
}

/// 指定キーを除いた辞書を、閉じ記号を付けずに複製する。
fn dictionary_without(dictionary: &[u8], removed: &[&[u8]]) -> Option<Vec<u8>> {
    let mut output = b"<<".to_vec();
    for (key, value) in metadata::entries(dictionary)? {
        if removed.iter().any(|name| name_is(key, name)) {
            continue;
        }
        output.extend_from_slice(b"\n/");
        output.extend_from_slice(key);
        output.push(b' ');
        output.extend_from_slice(value);
    }
    Some(output)
}

/// 辞書の中身と本文から、長さを確定したstream objectを作る。
fn stream(dictionary: &[u8], data: &[u8]) -> Vec<u8> {
    let mut output = b"<<".to_vec();
    output.extend_from_slice(dictionary);
    output.extend_from_slice(format!("\n/Length {} >>\nstream\n", data.len()).as_bytes());
    output.extend_from_slice(data);
    output.extend_from_slice(b"\nendstream");
    output
}

/// 次の完全な画像を、置き換える範囲とともに返す。境界を確定できなければ以降は変更しない。
fn next_image<'a>(
    content: &'a [u8],
    colors: Option<&[u8]>,
) -> Option<(usize, usize, InlineImage<'a>)> {
    let mut lexer = Lexer {
        bytes: content,
        cursor: 0,
    };
    let mut depth = 0usize;
    let mut begin = None;
    while let Some((token, span)) = lexer.next_spanned() {
        match token {
            Token::Open(_) => depth += 1,
            Token::Close(_) => depth = depth.saturating_sub(1),
            Token::Word(b"BI") if depth == 0 && begin.is_none() => {
                begin = Some((span.start, span.end));
            }
            Token::Word(b"ID") if depth == 0 => {
                let Some((start, attributes)) = begin else {
                    continue;
                };
                let dictionary = dictionary(&content[attributes..span.start], colors)?;
                let data = data_start(content, span.end);
                let (length, end) = data_end(&content[data..], &dictionary)?;
                let image = InlineImage {
                    dictionary,
                    data: &content[data..data + length],
                };
                return Some((start, data + end, image));
            }
            _ => {}
        }
    }
    None
}

/// `ID` に続く一つの空白を除く。CRLFは一つの改行として扱う。
fn data_start(content: &[u8], end: usize) -> usize {
    match content.get(end..) {
        Some([b'\r', b'\n', ..]) => end + 2,
        Some([byte, ..]) if whitespace(*byte) => end + 1,
        _ => end,
    }
}

/// 省略されたキーと値を正式名へ直す。色空間の資源名は、その定義に置き換える。
fn dictionary(source: &[u8], colors: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut wrapped = b"<<".to_vec();
    wrapped.extend_from_slice(source);
    wrapped.extend_from_slice(b">>");
    if !metadata::dictionary_entries_complete(&wrapped) {
        return None;
    }
    let mut output = b"\n/Type /XObject\n/Subtype /Image".to_vec();
    let mut mask = false;
    let mut depth = false;
    for (key, value) in metadata::entries(&wrapped)? {
        let key = full_name(key, &KEYS);
        if [b"Type".as_slice(), b"Subtype", b"Length", b"L"].contains(&key) {
            continue;
        }
        mask |= key == b"ImageMask" && value == b"true";
        depth |= key == b"BitsPerComponent";
        output.extend_from_slice(b"\n/");
        output.extend_from_slice(key);
        output.push(b' ');
        match key {
            b"ColorSpace" => {
                let named = value
                    .strip_prefix(b"/")
                    .filter(|name| full_name(name, &COLORS) == *name)
                    .and_then(|name| metadata::value(colors?, name));
                match named {
                    Some(definition) => output.extend_from_slice(definition),
                    None => replace_names(value, &COLORS, &mut output),
                }
            }
            b"Filter" => replace_names(value, &FILTERS, &mut output),
            _ => output.extend_from_slice(value),
        }
    }
    if mask && !depth {
        output.extend_from_slice(b"\n/BitsPerComponent 1");
    }
    Some(output)
}

/// 辞書キーの省略名。
const KEYS: [(&[u8], &[u8]); 9] = [
    (b"BPC", b"BitsPerComponent"),
    (b"CS", b"ColorSpace"),
    (b"D", b"Decode"),
    (b"DP", b"DecodeParms"),
    (b"F", b"Filter"),
    (b"H", b"Height"),
    (b"IM", b"ImageMask"),
    (b"I", b"Interpolate"),
    (b"W", b"Width"),
];

/// 色空間の省略名。
const COLORS: [(&[u8], &[u8]); 4] = [
    (b"G", b"DeviceGray"),
    (b"RGB", b"DeviceRGB"),
    (b"CMYK", b"DeviceCMYK"),
    (b"I", b"Indexed"),
];

/// filterの省略名。
const FILTERS: [(&[u8], &[u8]); 7] = [
    (b"AHx", b"ASCIIHexDecode"),
    (b"A85", b"ASCII85Decode"),
    (b"LZW", b"LZWDecode"),
    (b"Fl", b"FlateDecode"),
    (b"RL", b"RunLengthDecode"),
    (b"CCF", b"CCITTFaxDecode"),
    (b"DCT", b"DCTDecode"),
];

/// 省略名なら正式名を返す。
fn full_name<'a>(name: &'a [u8], names: &[(&[u8], &'static [u8])]) -> &'a [u8] {
    names
        .iter()
        .find_map(|(short, full)| (*short == name).then_some(*full))
        .unwrap_or(name)
}

/// 単独の名前または配列内の名前を正式名へ置き換え、他の値は変えない。
fn replace_names(value: &[u8], names: &[(&[u8], &'static [u8])], output: &mut Vec<u8>) {
    let mut lexer = Lexer {
        bytes: value,
        cursor: 0,
    };
    let mut copied = 0;
    while let Some((token, span)) = lexer.next_spanned() {
        if let Token::Name(name) = token {
            output.extend_from_slice(&value[copied..=span.start]);
            output.extend_from_slice(full_name(name, names));
            copied = span.end;
        }
    }
    output.extend_from_slice(&value[copied..]);
}

/// 画像本文の長さと、`EI` を含む終端を返す。
fn data_end(bytes: &[u8], dictionary: &[u8]) -> Option<(usize, usize)> {
    if let Some(length) = raw_length(dictionary)
        && let Some(rest) = bytes.get(length..)
    {
        let blank = rest.iter().take_while(|byte| whitespace(**byte)).count();
        if is_end(rest, blank) {
            return Some((length, length + blank + b"EI".len()));
        }
    }
    if let Some(length) = flate_length(bytes, dictionary) {
        let rest = &bytes[length..];
        let blank = rest.iter().take_while(|byte| whitespace(**byte)).count();
        if is_end(rest, blank) {
            return Some((length, length + blank + b"EI".len()));
        }
    }
    let position = memchr::memmem::find_iter(bytes, b"EI").find(|&position| {
        let separated = position == 0 || matches!(bytes[position - 1], b'>' | b'\0'..=b' ');
        separated && is_end(bytes, position)
    })?;
    // 終端を読み落として次の画像まで含めると、間の描画が失われる。
    if holds_image(&bytes[..position]) {
        return None;
    }
    let newline = match &bytes[..position] {
        [.., b'\r', b'\n'] => 2,
        [.., byte] if whitespace(*byte) => 1,
        _ => 0,
    };
    Some((position - newline, position + b"EI".len()))
}

/// 最初の段がFlateの画像で、圧縮データが自ら示す終わりまでの長さを返す。
fn flate_length(bytes: &[u8], dictionary: &[u8]) -> Option<usize> {
    let mut wrapped = b"<<".to_vec();
    wrapped.extend_from_slice(dictionary);
    wrapped.extend_from_slice(b">>");
    let filter = metadata::value(&wrapped, b"Filter")?;
    let first = match metadata::array_entries(filter, 1) {
        Some(mut entries) => entries.next()??,
        None => filter,
    };
    if !metadata::is_name(first, b"FlateDecode") {
        return None;
    }
    let mut decoder = flate2::read::ZlibDecoder::new(bytes);
    let mut output = std::io::Read::take(&mut decoder, MAX_FLATE_BYTES);
    let written = std::io::copy(&mut output, &mut std::io::sink()).ok()?;
    (written < MAX_FLATE_BYTES)
        .then(|| usize::try_from(decoder.total_in()).ok())
        .flatten()
        .filter(|length| *length <= bytes.len())
}

/// 終わりを探すために展開する、一つの画像の最大byte数。
const MAX_FLATE_BYTES: u64 = 4 * 1024 * 1024;

/// 別の画像の始まりを含むか。
fn holds_image(data: &[u8]) -> bool {
    memchr::memmem::find_iter(data, b"BI").any(|position| {
        let rest = &data[position + b"BI".len()..];
        let blank = rest.iter().take_while(|byte| whitespace(**byte)).count();
        (position == 0 || whitespace(data[position - 1]))
            && blank > 0
            && rest.get(blank) == Some(&b'/')
            && rest
                .windows(4)
                .any(|word| whitespace(word[0]) && &word[1..3] == b"ID" && whitespace(word[3]))
    })
}

/// `EI` の直後が区切りで、続く本文が文字だけなら終端とみなす。
fn is_end(bytes: &[u8], position: usize) -> bool {
    let Some(rest) = bytes
        .get(position..)
        .and_then(|rest| rest.strip_prefix(b"EI"))
    else {
        return false;
    };
    rest.first().is_none_or(|byte| whitespace(*byte))
        && rest
            .iter()
            .take(16)
            .all(|byte| matches!(byte, b' '..=b'~') || whitespace(*byte) && *byte != 0)
}

/// filterのない画像の長さを、宣言された寸法と色成分から求める。
fn raw_length(dictionary: &[u8]) -> Option<usize> {
    let mut wrapped = b"<<".to_vec();
    wrapped.extend_from_slice(dictionary);
    wrapped.extend_from_slice(b">>");
    if metadata::value(&wrapped, b"Filter").is_some() {
        return None;
    }
    let number = |key: &[u8]| -> Option<usize> {
        std::str::from_utf8(metadata::value(&wrapped, key)?)
            .ok()?
            .parse()
            .ok()
    };
    let color = metadata::value(&wrapped, b"ColorSpace");
    let components = match color {
        None => 1,
        Some(color) if metadata::is_name(color, b"DeviceGray") => 1,
        Some(color) if metadata::is_name(color, b"DeviceRGB") => 3,
        Some(color) if metadata::is_name(color, b"DeviceCMYK") => 4,
        Some(color) => {
            let mut entries = metadata::array_entries(color, 4)?;
            metadata::is_name(entries.next()??, b"Indexed").then_some(1)?
        }
    };
    number(b"Width")?
        .checked_mul(number(b"BitsPerComponent")?)?
        .checked_mul(components)?
        .div_ceil(8)
        .checked_mul(number(b"Height")?)
}

#[cfg(test)]
#[path = "inline_images_tests.rs"]
mod tests;
