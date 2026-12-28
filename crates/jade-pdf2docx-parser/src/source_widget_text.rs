//! appearanceを持たない表示用のtext widgetを、Wordで編集できる文字へ戻す。
use crate::{
    ParseError, ParseLimits, ParsedBounds, ParsedDocument, ParsedTextElement,
    SourceCharacterSpacing, SourceWidgetAlignment, SourceWidgetAnchor,
    decode::DecodeBudget,
    metadata::{self, ArrayValues},
    metadata_workspace,
    object_index::Objects,
    page_attributes,
    syntax::{Lexer, Token, integer},
};

/// 既定appearanceの再生成を指定した、空のAcroForm tree。
pub(crate) struct Form<'a> {
    /// 値ごとのappearanceのfallbackと、font resourceを持つ辞書。
    dictionary: &'a [u8],
}

/// 既存の本文と重複していないか調べるため、描画文字とwidgetの領域を保持する。
pub(crate) struct Widget {
    /// 表示原点へ補正済みの文字。
    text: ParsedTextElement,
    /// 同じページの既存本文と照合するwidget領域。
    rect: ParsedBounds,
    /// Wordのタブで保持する、欄内の可視文字位置。
    anchor: SourceWidgetAnchor,
}

impl<'a> Form<'a> {
    /// 画面に現れる孤立欄だけを対象とし、通常のfield treeやXFAとは競合させない。
    pub(crate) fn read(objects: &Objects<'a>, catalog: &'a [u8]) -> Option<Self> {
        let dictionary = resolve(objects, entry(catalog, b"AcroForm")??)?;
        if !metadata::dictionary_entries_complete(dictionary)
            || entry(dictionary, b"NeedAppearances")?? != b"true"
            || entry(dictionary, b"XFA")?.is_some()
            || ArrayValues::new(resolve(objects, entry(dictionary, b"Fields")??)?, 0)?
                .next_value()?
                .is_some()
        {
            return None;
        }
        Some(Self { dictionary })
    }

    /// ページが直接所有する欄を列挙し、表示外の座標・矛盾する参照を除外する。
    pub(crate) fn page(
        &self,
        budget: &DecodeBudget,
        limits: &ParseLimits,
        objects: &Objects<'a>,
        owner: (u32, u16),
        dictionary: &'a [u8],
        page: &page_attributes::Page,
        page_number: usize,
        output: &mut Vec<Widget>,
    ) -> Result<(), ParseError> {
        if page.rotation.rem_euclid(360) != 0 {
            return Ok(());
        }
        let Some(mut annots) = entry(dictionary, b"Annots")
            .flatten()
            .and_then(|value| resolve(objects, value))
            .and_then(|array| ArrayValues::new(array, limits.max_xref_entries))
        else {
            return Ok(());
        };
        let start = output.len();
        let mut seen = metadata_workspace::Set::default();
        loop {
            budget.check()?;
            let reference = match annots.next_value() {
                Some(Some(value)) => match metadata::reference_with_generation(value) {
                    Some(reference) => reference,
                    None => continue,
                },
                Some(None) => break,
                None => {
                    output.truncate(start);
                    break;
                }
            };
            if seen.contains(&reference) {
                continue;
            }
            let Some(widget) = checked_object(objects, reference).and_then(|annotation| {
                self.widget(
                    budget,
                    objects,
                    owner,
                    annotation,
                    page_number,
                    page.crop_box.unwrap_or(page.media_box),
                )
            }) else {
                continue;
            };
            seen.insert(budget, reference)?;
            metadata_workspace::push(budget, output, widget)?;
        }
        Ok(())
    }

    /// 一行の可視欄に限り、明示された値・文字サイズ・色・整列を使う。
    fn widget(
        &self,
        budget: &DecodeBudget,
        objects: &Objects<'a>,
        owner: (u32, u16),
        annotation: &'a [u8],
        page: usize,
        display: [f32; 4],
    ) -> Option<Widget> {
        if entry(annotation, b"Subtype")?? != b"/Widget"
            || entry(annotation, b"FT")?? != b"/Tx"
            || !metadata::dictionary_entries_complete(annotation)
        {
            return None;
        }
        // Hidden・NoView・ToggleNoViewなどで表示が確定しない内容を本文へ公開しない。
        let annotation_flags = flags(annotation, b"F")?;
        let field_flags = flags(annotation, b"Ff")?;
        if annotation_flags & !4 != 0
            || field_flags & !3 != 0
            || [
                b"AP".as_slice(),
                b"Parent",
                b"Kids",
                b"MK",
                b"OC",
                b"AA",
                b"A",
                b"RV",
            ]
            .into_iter()
            .any(|key| !matches!(entry(annotation, key), Some(None)))
            || entry(annotation, b"P")?.is_some_and(|reference| {
                metadata::reference_with_generation(reference) != Some(owner)
            })
        {
            return None;
        }
        let rect = rectangle(entry(annotation, b"Rect")??, display)?;
        let raw_value = resolve(objects, entry(annotation, b"V")??)?;
        let mut value = read_string(budget, raw_value)?;
        if value.trim().is_empty() {
            return None;
        }
        let raw_da = entry(annotation, b"DA")?.or(entry(self.dictionary, b"DA")?)?;
        let raw_da = resolve(objects, raw_da)?;
        let da = crate::text::pdf_string_bytes(budget, raw_da)?;
        let style = Appearance::read(objects, self.dictionary, annotation, &da)?;
        let alignment = match flags(annotation, b"Q")? {
            0 => SourceWidgetAlignment::Left,
            1 => SourceWidgetAlignment::Center,
            2 => SourceWidgetAlignment::Right,
            _ => return None,
        };
        let height = rect.y1 - rect.y0;
        let padding = 2.;
        let inset = if alignment == SourceWidgetAlignment::Center {
            2. * padding
        } else {
            padding
        };
        let available = rect.x1 - rect.x0 - inset;
        let (end, width) = style.visible_prefix(&value, available);
        // 左揃えで欄からはみ出す末尾は、欄の内側にある字だけを保持する。
        if height < style.size || (end < value.len() && alignment != SourceWidgetAlignment::Left) {
            return None;
        }
        value.truncate(end);
        if value.trim().is_empty() {
            return None;
        }
        let free = available - width;
        let x0 = rect.x0
            + match alignment {
                SourceWidgetAlignment::Left => padding,
                SourceWidgetAlignment::Center => padding + free * 0.5,
                SourceWidgetAlignment::Right => free,
            };
        let y0 = rect.y0 + (height - style.size) * 0.5;
        let baseline = y0 + style.size * 0.2;
        let leading = value.len() - value.trim_start().len();
        let left = x0 + style.visible_prefix(&value[..leading], f32::INFINITY).1;
        let right = left + style.visible_prefix(value.trim(), f32::INFINITY).1;
        let font_name = crate::text_result_storage::copy(budget, Some(style.font.name()))?;
        let color = rgb(budget, style.color)?;
        Some(Widget {
            rect,
            anchor: SourceWidgetAnchor {
                left,
                right,
                baseline,
                alignment,
            },
            text: ParsedTextElement {
                horizontal_scale: None,
                underline: None,
                page,
                text: value,
                font_name,
                font_size: style.size,
                font_weight: Some(if style.font == Font::Bold { 700 } else { 400 }),
                fill_color: Some(color),
                bounds: ParsedBounds {
                    x0,
                    x1: x0 + width,
                    y0,
                    y1: y0 + style.size,
                },
                baseline_y: Some(baseline),
                fill_stroke_width: None,
                source_background: None,
            },
        })
    }
}

/// 最外辞書直下の重複キーを拒否し、表示flagの競合を先勝ちで解決しない。
fn entry<'a>(dictionary: &'a [u8], key: &[u8]) -> Option<Option<&'a [u8]>> {
    let mut matches =
        metadata::entries(dictionary)?.filter(|(name, _)| crate::syntax::name_is(name, key));
    let value = matches.next().map(|(_, value)| value);
    matches.next().is_none().then_some(value)
}

/// 一つの参照だけを世代込みで解決し、別世代や追跡連鎖を使わない。
fn resolve<'a>(objects: &Objects<'a>, value: &'a [u8]) -> Option<&'a [u8]> {
    match metadata::reference_with_generation(value) {
        Some(reference) => checked_object(objects, reference),
        None => Some(value),
    }
}

/// 所属ページやAcroFormが指す有効objectだけを借用する。
fn checked_object<'a>(objects: &Objects<'a>, reference: (u32, u16)) -> Option<&'a [u8]> {
    let (generation, body) = objects.get(&reference.0)?;
    (*generation == reference.1).then_some(*body)
}

/// 整数flagと整列値を読み、省略時だけ既定値0を適用する。
fn flags(dictionary: &[u8], key: &[u8]) -> Option<usize> {
    entry(dictionary, key)?.map_or(Some(0), integer)
}

/// 反転座標を正規化し、欄全体がCropBoxの内側にある場合だけ可視候補にする。
fn rectangle(value: &[u8], area: [f32; 4]) -> Option<ParsedBounds> {
    let mut values = ArrayValues::new(value, 4)?;
    let mut point = || page_attributes::number_value(values.next_value()??);
    let (a, b, c, d) = (point()?, point()?, point()?, point()?);
    if values.next_value()?.is_some() {
        return None;
    }
    let (x0, y0, x1, y1) = (a.min(c), b.min(d), a.max(c), b.max(d));
    (x0 >= area[0] && y0 >= area[1] && x1 <= area[2] && y1 <= area[3] && x0 < x1 && y0 < y1)
        .then_some(ParsedBounds {
            x0: x0 - area[0],
            y0: y0 - area[1],
            x1: x1 - area[0],
            y1: y1 - area[1],
        })
}

/// PDF text stringを表示用Unicodeへ変換し、制御文字を含む一行欄を除外する。
fn read_string(budget: &DecodeBudget, value: &[u8]) -> Option<String> {
    let bytes = crate::text::pdf_string_bytes(budget, value)?;
    let mut output = budget.metadata_vector(bytes.len().saturating_mul(3))?;
    let mut push = |ch: char| {
        if ch.is_control() {
            return None;
        }
        output.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
        Some(())
    };
    if let Some(utf16) = bytes.strip_prefix(&[0xfe, 0xff]) {
        if !utf16.len().is_multiple_of(2) {
            return None;
        }
        for ch in char::decode_utf16(
            utf16
                .chunks_exact(2)
                .map(|b| u16::from_be_bytes([b[0], b[1]])),
        ) {
            push(ch.ok()?)?;
        }
    } else if let Some(utf8) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        for ch in std::str::from_utf8(utf8).ok()?.chars() {
            push(ch)?;
        }
    } else {
        for byte in bytes {
            push(pdf_doc_character(byte)?)?;
        }
    }
    String::from_utf8(output).ok()
}

/// PDFDocEncodingのLatin-1との差分をtext stringへ適用する。
fn pdf_doc_character(byte: u8) -> Option<char> {
    const SPECIAL: [char; 31] = [
        '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚',
        '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž',
    ];
    Some(match byte {
        0x18..=0x1f => ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'][usize::from(byte - 0x18)],
        0x80..=0x9e => SPECIAL[usize::from(byte - 0x80)],
        0xa0 => '€',
        0x7f | 0x9f | 0xad => return None,
        _ => char::from(byte),
    })
}

/// 代替が既知の標準font。明示appearanceの幅を推定できないfaceは対象外。
#[derive(Clone, Copy, PartialEq)]
enum Font {
    /// Helveticaと同じ横幅の標準sans。
    Regular,
    /// Helvetica-Boldと同じ横幅の標準sans。
    Bold,
    /// 固定幅の標準Courier。
    Courier,
}

impl Font {
    /// font resourceの標準face、またはPDF viewerが解決する標準別名を確認する。
    fn read(name: &[u8]) -> Option<Self> {
        Some(match name.strip_prefix(b"/").unwrap_or(name) {
            b"Helvetica" | b"Helv" | b"Arial" | b"ArialMT" => Self::Regular,
            b"Helvetica-Bold" | b"Arial,Bold" | b"Arial-BoldMT" => Self::Bold,
            b"Courier" | b"Cour" => Self::Courier,
            _ => return None,
        })
    }

    /// 既存のWord font代替表で同じ標準faceへ結びつく名前。
    fn name(self) -> &'static str {
        match self {
            Self::Regular => "Helvetica",
            Self::Bold => "Helvetica-Bold",
            Self::Courier => "Courier",
        }
    }
}

/// 可視な通常本文として解釈できる既定appearance。
struct Appearance {
    /// 明示された標準font。
    font: Font,
    /// 明示された正のpointサイズ。
    size: f32,
    /// PDF device色の三成分。
    color: [f32; 3],
}

impl Appearance {
    /// 単一Tfと通常の塗り色だけを受け付け、別描画や描画モードを推測しない。
    fn read(objects: &Objects<'_>, form: &[u8], annotation: &[u8], raw: &[u8]) -> Option<Self> {
        let mut lexer = Lexer {
            bytes: raw,
            cursor: 0,
        };
        let Token::Name(name) = lexer.next()? else {
            return None;
        };
        let size = number(&mut lexer)?;
        if size <= 0. || !matches!(lexer.next(), Some(Token::Word(b"Tf"))) {
            return None;
        }
        let font_resource = [annotation, form].into_iter().find_map(|dictionary| {
            let resources = resolve(objects, metadata::value(dictionary, b"DR")?)?;
            let fonts = resolve(objects, metadata::value(resources, b"Font")?)?;
            resolve(objects, metadata::value(fonts, name)?)
        });
        let font = if let Some(resource) = font_resource {
            if metadata::value(resource, b"FontDescriptor").is_some()
                || metadata::value(resource, b"Widths").is_some()
            {
                return None;
            }
            Font::read(metadata::value(resource, b"BaseFont")?)?
        } else if name == b"Arial,Bold" {
            // resourceのない旧形式のArial別名は、標準Helveticaで再描画する。
            Font::Regular
        } else {
            Font::read(name)?
        };
        let color = if let Some(token) = lexer.next() {
            let Token::Word(component) = token else {
                return None;
            };
            let first = crate::syntax::number_word(component)?;
            match lexer.next()? {
                Token::Word(b"g") => [first; 3],
                Token::Word(second) => {
                    let second = crate::syntax::number_word(second)?;
                    let third = number(&mut lexer)?;
                    if !matches!(lexer.next(), Some(Token::Word(b"rg"))) {
                        return None;
                    }
                    [first, second, third]
                }
                _ => return None,
            }
        } else {
            [0.; 3]
        };
        (lexer.next().is_none() && color.iter().all(|c| (0. ..=1.).contains(c))).then_some(Self {
            font,
            size,
            color,
        })
    }

    /// 原本欄に収まる完全な文字だけを数え、その境界と既定fontのadvanceを返す。
    fn visible_prefix(&self, value: &str, available: f32) -> (usize, f32) {
        let mut width = 0.;
        let scale = self.size / 1000.;
        for (index, ch) in value.char_indices() {
            let after = width + f32::from(self.glyph_width(ch)) * scale;
            if after > available {
                return (index, width);
            }
            width = after;
        }
        (value.len(), width)
    }

    /// ASCIIと標準Latin glyphの幅を使い、その他は一emで見積もる。
    fn glyph_width(&self, ch: char) -> u16 {
        if self.font == Font::Courier {
            return if ch.is_ascii() { 600 } else { 1000 };
        }
        let base = match ch {
            'À'..='Å' => 'A',
            'Ç' => 'C',
            'È'..='Ë' => 'E',
            'Ì'..='Ï' => 'I',
            'Ñ' => 'N',
            'Ò'..='Ö' => 'O',
            'Ù'..='Ü' => 'U',
            'Ý' => 'Y',
            'à'..='å' => 'a',
            'ç' => 'c',
            'è'..='ë' => 'e',
            'ì'..='ï' => 'i',
            'ñ' => 'n',
            'ò'..='ö' => 'o',
            'ù'..='ü' => 'u',
            'ý' | 'ÿ' => 'y',
            '®' | '©' => return 737,
            _ => ch,
        };
        if self.font == Font::Bold {
            crate::font_widths::helvetica_bold_glyph_width(base)
        } else {
            crate::font_widths::helvetica_glyph_width(base)
        }
        .unwrap_or(1000)
    }
}

/// 借用tokenから有効なPDF数値を読む。
fn number(lexer: &mut Lexer<'_>) -> Option<f32> {
    let Token::Word(word) = lexer.next()? else {
        return None;
    };
    crate::syntax::number_word(word)
}

/// 既存IRのRGB属性形式で、容量予約後に色を保持する。
fn rgb(budget: &DecodeBudget, color: [f32; 3]) -> Option<String> {
    let hex = b"0123456789ABCDEF";
    let mut bytes = budget.metadata_vector(6)?;
    for c in color {
        let c = (c * 255.).round() as usize;
        bytes.extend_from_slice(&[hex[c >> 4], hex[c & 15]]);
    }
    String::from_utf8(bytes).ok()
}

/// 同じ欄に既に描画された同値を避け、別の場所にある同じ文言は保持する。
pub(crate) fn append(
    budget: &DecodeBudget,
    parsed: &mut ParsedDocument,
    spacing: &mut SourceCharacterSpacing,
) -> Result<(), ParseError> {
    let widgets = budget.take_widget_text();
    if widgets.is_empty() {
        return Ok(());
    }
    let added = {
        let mut index = metadata_workspace::vector(budget, parsed.text_elements.len())?;
        index.extend(&parsed.text_elements);
        index.sort_unstable_by(|a, b| (a.page, a.text.trim()).cmp(&(b.page, b.text.trim())));
        let mut added = metadata_workspace::vector(budget, widgets.len())?;
        for widget in widgets {
            budget.check()?;
            let key = (widget.text.page, widget.text.text.trim());
            let start = index.partition_point(|value| (value.page, value.text.trim()) < key);
            let present = index[start..]
                .iter()
                .take_while(|value| (value.page, value.text.trim()) == key)
                .any(|value| inside(value.bounds, widget.rect));
            if !present {
                if budget.capture_character_spacing {
                    spacing.push_widget_anchor(budget, &widget.text, widget.anchor);
                    budget.check()?;
                }
                added.push(widget.text);
            }
        }
        added
    };
    if !added.is_empty() {
        spacing.sort_widget_anchors();
        crate::text_result_storage::append(budget, &mut parsed.text_elements, added);
        budget.check()?;
        parsed.text_preview =
            crate::text::preview_from_text_elements(budget, &parsed.text_elements);
        budget.check()?;
    }
    Ok(())
}

/// 既存字面が同じ欄に収まる場合だけ物理的に同じ値とみなす。
fn inside(text: ParsedBounds, field: ParsedBounds) -> bool {
    let tolerance = 0.5;
    text.x0 >= field.x0 - tolerance
        && text.x1 <= field.x1 + tolerance
        && text.y0 >= field.y0 - tolerance
        && text.y1 <= field.y1 + tolerance
}
