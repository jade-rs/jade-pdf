//! Wordのrun font名の上限を満たし、埋め込みSFNTは原本のまま保持する。
use crate::ConvertError;
use jade_pdf2docx_parser::ParsedEmbeddedFont;
use quick_xml::{
    Reader, Writer,
    events::{BytesStart, Event, attributes::Attribute},
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

/// Wordが受け付けるrun font名の上限。
const LIMIT: usize = 31;
/// 既存のfamilyやType1由来のfamilyと区別する接頭辞。
const PREFIX: &str = "JadeSF-";

/// バイトで予備判定し、非ASCIIの名前だけUTF-16長さも確認する。
pub(super) fn overlong(name: &str) -> bool {
    name.len() > LIMIT && name.encode_utf16().take(LIMIT + 1).count() > LIMIT
}

/// 生成XMLに出現した元familyと、別名として使用済みの名前を集める。
pub(super) struct Scan<'a> {
    /// 上限を超える埋め込み元family。
    candidates: BTreeMap<&'a str, (usize, &'a [u8])>,
    /// 実際にrun fontとして選択された元family。
    selected: BTreeSet<&'a str>,
    /// 別名と競合し得る既存の名前をASCII小文字で保持する。
    occupied: BTreeSet<String>,
    /// 選択された元familyを含むZIP内の部品番号。
    parts: Vec<usize>,
}

impl<'a> Scan<'a> {
    /// 別名の必要な入力がなければXML追加走査を行わない。
    pub(super) fn new(fonts: &'a [ParsedEmbeddedFont]) -> Option<Self> {
        let mut candidates = BTreeMap::new();
        for (index, font) in fonts.iter().enumerate() {
            if overlong(&font.font_name) {
                // 同じ参照名に別のpayloadが渡されても、最初のfaceだけを使う。
                candidates
                    .entry(font.font_name.as_str())
                    .or_insert((index, font.bytes.as_slice()));
            }
        }
        if candidates.is_empty() {
            return None;
        }
        let mut scan = Self {
            candidates,
            selected: BTreeSet::new(),
            occupied: BTreeSet::new(),
            parts: Vec::new(),
        };
        for font in fonts {
            scan.reserve(&font.font_name);
        }
        Some(scan)
    }

    /// 表示用のfont属性を読む。本文の文字列やtheme指定は選択に含めない。
    pub(super) fn record(&mut self, index: usize, xml: &[u8]) -> Result<(), ConvertError> {
        let mut reader = Reader::from_reader(xml);
        let mut selected = false;
        loop {
            let event = reader.read_event().map_err(error)?;
            let tag = match &event {
                Event::Start(tag) | Event::Empty(tag) => tag,
                Event::Eof => break,
                _ => continue,
            };
            match tag.name().as_ref() {
                b"w:rFonts" => {
                    for attr in tag.attributes() {
                        let attr = attr.map_err(error)?;
                        if attr.value.len() < LIMIT || !is_family_slot(&attr) {
                            continue;
                        }
                        let value = decoded_name(&attr)?;
                        self.reserve(&value);
                        if let Some((&name, _)) = self.candidates.get_key_value(value.as_ref()) {
                            self.selected.insert(name);
                            selected = true;
                        }
                    }
                }
                b"w:font" => {
                    if let Some(attr) = tag.try_get_attribute(b"w:name").map_err(error)? {
                        self.reserve(&decoded_name(&attr)?);
                    }
                }
                _ => {}
            }
        }
        if selected {
            self.parts.push(index);
        }
        Ok(())
    }

    /// 別名形式と競合する長さの名前だけを記録する。
    fn reserve(&mut self, name: &str) {
        if name.len() == LIMIT
            && name.is_ascii()
            && name[..PREFIX.len()].eq_ignore_ascii_case(PREFIX)
        {
            self.occupied.insert(name.to_ascii_lowercase());
        }
    }

    /// 元familyの順序を固定し、異なるfaceや既存familyに同じ別名を割り当てない。
    pub(super) fn finish(mut self, used: &mut [bool]) -> Result<Aliases<'a>, ConvertError> {
        let mut renamed = BTreeMap::new();
        for name in self.selected {
            let (index, program) = self.candidates[name];
            let alias = unique_name(name, program, &mut self.occupied)?;
            renamed.insert(name, alias);
            used[index] = true;
        }
        Ok(Aliases {
            renamed,
            parts: self.parts,
        })
    }
}

/// DOCX内の参照だけを更新する確定済みの別名と部品一覧。
#[derive(Default)]
pub(super) struct Aliases<'a> {
    /// XML上の元familyから置換するASCII名。
    renamed: BTreeMap<&'a str, String>,
    /// 変更が必要な部品の番号を走査順で保持する。
    parts: Vec<usize>,
}

impl Aliases<'_> {
    /// 選択される元familyに別名が割り当てられているかを返す。
    pub(super) fn get(&self, name: &str) -> Option<&str> {
        self.renamed.get(name).map(String::as_str)
    }

    /// 他の部品は既存のストリーミング転送のまま通す。
    pub(super) fn applies_to(&self, index: usize) -> bool {
        self.parts.binary_search(&index).is_ok()
    }

    /// 一致するrun font属性だけを置き換え、周辺のXMLは元のbyte列を使う。
    pub(super) fn rewrite(&self, xml: &[u8]) -> Result<Vec<u8>, ConvertError> {
        let mut reader = Reader::from_reader(xml);
        let mut output = Writer::new(Vec::with_capacity(xml.len()));
        let mut copied = 0;
        loop {
            let start = reader.buffer_position() as usize;
            let event = reader.read_event().map_err(error)?;
            let tag = match &event {
                Event::Start(tag) | Event::Empty(tag) if tag.name().as_ref() == b"w:rFonts" => tag,
                Event::Eof => break,
                _ => continue,
            };
            if let Some(tag) = self.replacement(tag)? {
                output.get_mut().extend_from_slice(&xml[copied..start]);
                output
                    .write_event(if matches!(event, Event::Empty(_)) {
                        Event::Empty(tag)
                    } else {
                        Event::Start(tag)
                    })
                    .map_err(error)?;
                copied = reader.buffer_position() as usize;
            }
        }
        output.get_mut().extend_from_slice(&xml[copied..]);
        Ok(output.into_inner())
    }

    /// 一致する属性のためだけにタグを再構成する。
    fn replacement<'a>(
        &self,
        tag: &'a BytesStart<'_>,
    ) -> Result<Option<BytesStart<'a>>, ConvertError> {
        let mut changed = false;
        for attr in tag.attributes() {
            if self.value(&attr.map_err(error)?)?.is_some() {
                changed = true;
                break;
            }
        }
        if !changed {
            return Ok(None);
        }
        let mut replacement = tag.borrow();
        replacement.clear_attributes();
        for attr in tag.attributes() {
            let attr = attr.map_err(error)?;
            if let Some(alias) = self.value(&attr)? {
                replacement.push_attribute((attr.key.as_ref(), alias.as_bytes()));
            } else {
                replacement.push_attribute(attr);
            }
        }
        Ok(Some(replacement))
    }

    /// Wordの4つの明示family属性だけを、エスケープを外した上で照合する。
    fn value(&self, attr: &Attribute<'_>) -> Result<Option<&str>, ConvertError> {
        if attr.value.len() <= LIMIT || !is_family_slot(attr) {
            return Ok(None);
        }
        Ok(self.get(&decoded_name(attr)?))
    }
}

/// UTF-8の生成XMLから、実際にWordが読む文字列へ戻す。
fn decoded_name<'a>(attr: &'a Attribute<'_>) -> Result<Cow<'a, str>, ConvertError> {
    let value = std::str::from_utf8(attr.value.as_ref()).map_err(error)?;
    quick_xml::escape::unescape(value).map_err(error)
}

/// 全script共通の4つの属性。theme名には別名を設定しない。
fn is_family_slot(attribute: &Attribute<'_>) -> bool {
    matches!(
        attribute.key.as_ref(),
        b"w:ascii" | b"w:hAnsi" | b"w:eastAsia" | b"w:cs"
    )
}

/// 別々の文書で同名のsubsetが混同されないよう、元familyとfont本体で識別する。
fn unique_name(
    name: &str,
    program: &[u8],
    occupied: &mut BTreeSet<String>,
) -> Result<String, ConvertError> {
    let mut hash = hmac_sha256::Hash::new();
    hash.update(&(name.len() as u64).to_be_bytes());
    hash.update(name.as_bytes());
    hash.update(program);
    let digest = hash.finalize();
    let mut preferred = String::with_capacity(LIMIT);
    preferred.push_str(PREFIX);
    for byte in &digest[..12] {
        write!(&mut preferred, "{byte:02x}").expect("writing to String cannot fail");
    }
    if occupied.insert(preferred.to_ascii_lowercase()) {
        return Ok(preferred);
    }
    let prefix = &preferred[..LIMIT - 8];
    let limit = u32::try_from(occupied.len()).map_err(error)?;
    for index in 0..=limit {
        let alias = format!("{prefix}{index:08x}");
        if occupied.insert(alias.to_ascii_lowercase()) {
            return Ok(alias);
        }
    }
    Err(error("no unused alias for embedded font"))
}

/// XMLと別名のエラーを同じ梱包エラーに揃える。
fn error(cause: impl std::fmt::Display) -> ConvertError {
    ConvertError::Pack(format!("Word source font name: {cause}"))
}
