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
    ops::Range,
};

/// Wordが受け付けるrun font名の上限。
const LIMIT: usize = 31;
/// 既存のfamilyやType1由来のfamilyと区別する接頭辞。
const PREFIX: &str = "JadeSF-";
/// 通常の文書で再利用するタグ位置の上限。超過partだけは従来通り全体を読み直す。
const SAVED_TAG_LIMIT: usize = 4096;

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
    /// 部品番号と、置換するタグの範囲。上限を超えた部品の範囲はNone。
    parts: BTreeMap<usize, Option<Vec<Range<usize>>>>,
    /// 文書全体で今後保存できるタグ範囲の数。
    remaining_tags: usize,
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
            parts: BTreeMap::new(),
            remaining_tags: SAVED_TAG_LIMIT,
        };
        for font in fonts {
            scan.reserve(&font.font_name);
        }
        Some(scan)
    }

    /// 表示用のfont属性を読む。本文の文字列やtheme指定は選択に含めない。
    pub(super) fn record(&mut self, index: usize, xml: &[u8]) -> Result<(), ConvertError> {
        let mut reader = Reader::from_reader(xml);
        let mut tags = Some(Vec::new());
        loop {
            let start = reader.buffer_position() as usize;
            let event = reader.read_event().map_err(error)?;
            let tag = match &event {
                Event::Start(tag) | Event::Empty(tag) => tag,
                Event::Eof => break,
                _ => continue,
            };
            if self.record_tag(tag)?
                && let Some(offsets) = tags.as_mut()
            {
                if offsets.len() == self.remaining_tags {
                    tags = None;
                } else {
                    offsets.push(start..reader.buffer_position() as usize);
                }
            }
        }
        if let Some(offsets) = &tags {
            if offsets.is_empty() {
                return Ok(());
            }
            self.remaining_tags -= offsets.len();
        }
        self.parts.insert(index, tags);
        Ok(())
    }

    /// 元familyの選択と別名との衝突を記録し、置換対象のタグかを返す。
    fn record_tag(&mut self, tag: &BytesStart<'_>) -> Result<bool, ConvertError> {
        let mut selected = false;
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
        Ok(selected)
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
    /// 対象タグの範囲を部品ごとに保持する。Noneの場合は再走査する。
    parts: BTreeMap<usize, Option<Vec<Range<usize>>>>,
}

impl Aliases<'_> {
    /// 選択される元familyに別名が割り当てられているかを返す。
    pub(super) fn get(&self, name: &str) -> Option<&str> {
        self.renamed.get(name).map(String::as_str)
    }

    /// 他の部品は既存のストリーミング転送のまま通す。
    pub(super) fn applies_to(&self, index: usize) -> bool {
        self.parts.contains_key(&index)
    }

    /// 先の走査で特定したタグだけを処理し、周辺のXMLは元のbyte列を使う。
    pub(super) fn rewrite(&self, index: usize, xml: &[u8]) -> Result<Vec<u8>, ConvertError> {
        let tags = self
            .parts
            .get(&index)
            .ok_or_else(|| error("missing font alias part"))?;
        let Some(tags) = tags else {
            return self.rewrite_all(xml);
        };

        let mut output = Writer::new(Vec::with_capacity(xml.len()));
        let mut copied = 0;
        for range in tags {
            let bytes = xml
                .get(range.clone())
                .ok_or_else(|| error("invalid font alias tag range"))?;
            let mut reader = Reader::from_reader(bytes);
            let event = reader.read_event().map_err(error)?;
            output
                .get_mut()
                .extend_from_slice(&xml[copied..range.start]);
            let tag = self
                .replace_event(&event)?
                .ok_or_else(|| error("recorded font alias tag did not match"))?;
            output.write_event(tag).map_err(error)?;
            copied = range.end;
        }
        output.get_mut().extend_from_slice(&xml[copied..]);
        Ok(output.into_inner())
    }

    /// 位置を保存しなかった大きい部品は、従来通り逐次走査する。
    fn rewrite_all(&self, xml: &[u8]) -> Result<Vec<u8>, ConvertError> {
        let mut reader = Reader::from_reader(xml);
        let mut output = Writer::new(Vec::with_capacity(xml.len()));
        let mut copied = 0;
        loop {
            let start = reader.buffer_position() as usize;
            let event = reader.read_event().map_err(error)?;
            if matches!(event, Event::Eof) {
                break;
            }
            if let Some(tag) = self.replace_event(&event)? {
                output.get_mut().extend_from_slice(&xml[copied..start]);
                output.write_event(tag).map_err(error)?;
                copied = reader.buffer_position() as usize;
            }
        }
        output.get_mut().extend_from_slice(&xml[copied..]);
        Ok(output.into_inner())
    }

    /// 要素の開始形式を保ったままrun fontの属性に別名を適用する。
    fn replace_event<'a>(&self, event: &'a Event<'_>) -> Result<Option<Event<'a>>, ConvertError> {
        match event {
            Event::Start(tag) if tag.name().as_ref() == b"w:rFonts" => {
                Ok(self.replacement(tag)?.map(Event::Start))
            }
            Event::Empty(tag) if tag.name().as_ref() == b"w:rFonts" => {
                Ok(self.replacement(tag)?.map(Event::Empty))
            }
            _ => Ok(None),
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 保存した範囲と再走査が同じXMLを返し、範囲の予算とfamilyの予約を共有する。
    #[test]
    fn saved_tag_ranges_preserve_full_scan_output() {
        let raw = "ABCDEE+Long Embedded Font & With Escaped Name";
        let fonts = [ParsedEmbeddedFont {
            font_name: raw.into(),
            bytes: vec![1, 2, 3],
        }];
        let escaped = "ABCDEE+Long Embedded Font &amp; With Escaped Name";
        let empty = format!(r#"<w:rFonts w:ascii="{escaped}" w:hAnsiTheme="minorHAnsi" />"#);
        let explicit = format!(r#"<w:rFonts w:cs='{escaped}' ></w:rFonts>"#);
        let xml = format!(
            "<?xml version=\"1.0\"?><w:p><!-- {empty} --><w:t>{escaped}</w:t>{empty}{explicit}</w:p>"
        );
        let too_many = format!("<w:p>{}</w:p>", empty.repeat(SAVED_TAG_LIMIT));
        let exact = format!("<w:p>{}</w:p>", empty.repeat(SAVED_TAG_LIMIT - 2));
        let other = format!("<w:p>{empty}</w:p>");
        let preferred = unique_name(raw, &fonts[0].bytes, &mut BTreeSet::new()).unwrap();
        let late_font_table = format!(
            r#"<w:fonts><w:font w:name="{}" /></w:fonts>"#,
            preferred.to_ascii_uppercase()
        );

        let mut scan = Scan::new(&fonts).unwrap();
        scan.record(1, xml.as_bytes()).unwrap();
        scan.record(2, too_many.as_bytes()).unwrap();
        scan.record(3, exact.as_bytes()).unwrap();
        scan.record(4, other.as_bytes()).unwrap();
        scan.record(5, late_font_table.as_bytes()).unwrap();
        let mut used = [false];
        let aliases = scan.finish(&mut used).unwrap();

        assert_eq!(used, [true]);
        assert_eq!(aliases.parts[&1].as_ref().unwrap().len(), 2);
        assert!(aliases.parts[&2].is_none());
        assert_eq!(
            aliases.parts[&3].as_ref().unwrap().len(),
            SAVED_TAG_LIMIT - 2
        );
        assert!(aliases.parts[&4].is_none());
        assert!(!aliases.applies_to(5));
        let alias = aliases.get(raw).unwrap();
        assert!(!alias.eq_ignore_ascii_case(&preferred));
        for (index, part) in [xml, too_many, exact, other].iter().enumerate() {
            let output = aliases.rewrite(index + 1, part.as_bytes()).unwrap();
            assert_eq!(output, aliases.rewrite_all(part.as_bytes()).unwrap());
            if index == 0 {
                let result = String::from_utf8(output).unwrap();
                assert!(result.contains(&format!("<!-- {empty} -->")));
                assert!(result.contains(&format!("<w:t>{escaped}</w:t>")));
                assert!(
                    result.contains(&format!("w:ascii=\"{alias}\" w:hAnsiTheme=\"minorHAnsi\""))
                );
                assert!(result.contains(&format!("w:cs=\"{alias}\"")));
            }
        }
    }
}
