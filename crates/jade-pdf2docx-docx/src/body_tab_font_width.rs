//! Wordのタブまでに収まるか照合する埋め込みfontの文字幅上限。
use jade_pdf2docx_parser::ParsedEmbeddedFont;
use std::collections::BTreeMap;
use ttf_parser::{
    Face, GlyphId, Tag,
    gsub::{LigatureSubstitution, SingleSubstitution, SubstitutionSubtable},
    kern,
    opentype_layout::Coverage,
};

/// 同じページで使う埋め込みfontの検証結果を、runごとに再計算しない。
pub(super) struct Widths<'a> {
    /// PDFから保存されたWord用のfont。
    fonts: &'a [ParsedEmbeddedFont],
    /// 名前ごとに、読めないfontも含めた検証結果を保持する。
    faces: BTreeMap<&'a str, Option<MeasuredFace<'a>>>,
}

impl<'a> Widths<'a> {
    /// 候補がないページではfontを解析しない。
    pub(super) fn new(fonts: &'a [ParsedEmbeddedFont]) -> Self {
        Self {
            fonts,
            faces: BTreeMap::new(),
        }
    }

    /// Wordへ渡す文字列の幅上限をemで取得する。
    pub(super) fn advance(&mut self, name: &str, text: &str) -> Option<f64> {
        if let Some(face) = self.faces.get(name) {
            return face.as_ref()?.advance(text);
        }
        let font = self.fonts.iter().find(|font| font.font_name == name)?;
        let face = MeasuredFace::new(&font.bytes);
        let result = face.as_ref().and_then(|face| face.advance(text));
        self.faces.insert(&font.font_name, face);
        result
    }
}

/// 単純fontの実幅、または字形置換を含めた検証済みの上限。
struct MeasuredFace<'a> {
    /// Wordの文字に対応するcmapと横advance。
    face: Face<'a>,
    /// 単純font以外は横書きLatin文字だけに適用する上限。
    upper: Option<ShapedWidths>,
}

impl<'a> MeasuredFace<'a> {
    /// 幅を安全に評価できないOpenType/AATの構成を除く。
    fn new(bytes: &'a [u8]) -> Option<Self> {
        let face = Face::parse(bytes, 0).ok()?;
        let present = |tag| face.raw_face().table(Tag::from_bytes(tag)).is_some();
        if [b"fvar", b"morx", b"mort", b"kerx", b"trak", b"Silf"]
            .into_iter()
            .any(present)
        {
            return None;
        }
        if present(b"GPOS")
            && !face
                .tables()
                .gpos
                .is_some_and(|table| table.lookups.is_empty())
        {
            return None;
        }
        let upper = if present(b"GSUB") || present(b"kern") {
            Some(ShapedWidths::new(&face)?)
        } else {
            None
        };
        Some(Self { face, upper })
    }

    /// cmapに存在する一行分の文字の横幅を合計する。
    fn advance(&self, text: &str) -> Option<f64> {
        if text.is_empty() || text.chars().count() > 1024 {
            return None;
        }
        let total = text.chars().try_fold(0u64, |sum, ch| {
            let glyph = self.face.glyph_index(ch).filter(|g| g.0 != 0)?;
            let width = match self.upper.as_ref() {
                Some(upper) if matches!(ch, ' '..='~' | '\u{00a0}'..='\u{00ff}') => {
                    u32::from(*upper.glyphs.get(usize::from(glyph.0))?) + upper.extra
                }
                Some(_) => return None,
                None => u32::from(self.face.glyph_hor_advance(glyph)?),
            };
            Some(sum + u64::from(width))
        })?;
        (total > 0).then_some(total as f64 / f64::from(self.face.units_per_em()))
    }
}

/// 単一置換で幅を増やさず、合字・字詰めも含めて上から覆う見積もり。
struct ShapedWidths {
    /// 単一置換で結ばれた字形群の最大advance。
    glyphs: Vec<u16>,
    /// 見積もりに加える、合字と正のカーニングの字形当たりの余裕。
    extra: u32,
}

impl ShapedWidths {
    /// 対応した置換を任意の順に適用しても、元の文字の幅上限を超えないようにする。
    fn new(face: &Face<'_>) -> Option<Self> {
        let count = face.number_of_glyphs();
        let mut parents = (0..count).collect::<Vec<_>>();
        let mut ligatures = Vec::new();
        // 科学組版などの大規模な置換表は計測しない。幅の未確認時は既存の縦並びを使う。
        let mut remaining = 65_536usize;
        if face.raw_face().table(Tag::from_bytes(b"GSUB")).is_some() {
            let lookups = face.tables().gsub?.lookups;
            for index in 0..lookups.len() {
                let subtables = lookups.get(index)?.subtables;
                for index in 0..subtables.len() {
                    remaining = remaining.checked_sub(1)?;
                    match subtables.get::<SubstitutionSubtable<'_>>(index)? {
                        SubstitutionSubtable::Single(single) => {
                            visit_coverage(single.coverage(), count, |from, index| {
                                remaining = remaining.checked_sub(1)?;
                                let to = match single {
                                    SingleSubstitution::Format1 { delta, .. } => {
                                        GlyphId(from.0.wrapping_add_signed(delta))
                                    }
                                    SingleSubstitution::Format2 { substitutes, .. } => {
                                        substitutes.get(index)?
                                    }
                                };
                                let a = root(&mut parents, from.0)?;
                                let b = root(&mut parents, to.0)?;
                                parents[usize::from(a.max(b))] = a.min(b);
                                Some(())
                            })?;
                        }
                        SubstitutionSubtable::Ligature(table) => ligatures.push(table),
                        _ => return None,
                    }
                }
            }
        }
        let mut maxima = vec![0; usize::from(count)];
        for glyph in 0..count {
            let width = face.glyph_hor_advance(GlyphId(glyph))?;
            let highest = &mut maxima[usize::from(root(&mut parents, glyph)?)];
            *highest = (*highest).max(width);
        }
        let glyphs = (0..count)
            .map(|glyph| root(&mut parents, glyph).map(|parent| maxima[usize::from(parent)]))
            .collect::<Option<Vec<_>>>()?;
        let ligature_extra = ligatures.into_iter().try_fold(0, |largest, table| {
            Some(largest.max(ligature_extra(table, &glyphs, &mut remaining)?))
        })?;
        Some(Self {
            glyphs,
            extra: ligature_extra + kern_extra(face)?,
        })
    }
}

/// 単一置換で結んだ字形群の代表を返し、経路を短くする。
fn root(parents: &mut [u16], mut glyph: u16) -> Option<u16> {
    while glyph != *parents.get(usize::from(glyph))? {
        let parent = parents[usize::from(glyph)];
        parents[usize::from(glyph)] = parents[usize::from(parent)];
        glyph = parent;
    }
    Some(glyph)
}

/// OpenTypeのCoverageを、入力字形と対応indexの順で走査する。
fn visit_coverage(
    coverage: Coverage<'_>,
    count: u16,
    mut visit: impl FnMut(GlyphId, u16) -> Option<()>,
) -> Option<()> {
    let mut previous = None;
    let mut index = 0u16;
    let mut record = |glyph: GlyphId, expected| {
        if glyph.0 >= count || previous.is_some_and(|p| p >= glyph) || index != expected {
            return None;
        }
        visit(glyph, index)?;
        index = index.checked_add(1)?;
        previous = Some(glyph);
        Some(())
    };
    match coverage {
        Coverage::Format1 { glyphs } => {
            for index in 0..glyphs.len() {
                record(glyphs.get(index)?, index)?;
            }
        }
        Coverage::Format2 { records } => {
            for range in records {
                if range.start > range.end {
                    return None;
                }
                for glyph in range.start.0..=range.end.0 {
                    record(
                        GlyphId(glyph),
                        range.value.checked_add(glyph - range.start.0)?,
                    )?;
                }
            }
        }
    }
    Some(())
}

/// 合字の幅が増える分を、減る字形数で割って切り上げる。
fn ligature_extra(
    table: LigatureSubstitution<'_>,
    widths: &[u16],
    remaining: &mut usize,
) -> Option<u32> {
    let mut extra = 0;
    visit_coverage(
        table.coverage,
        u16::try_from(widths.len()).ok()?,
        |first, index| {
            *remaining = remaining.checked_sub(1)?;
            let entries = table.ligature_sets.get(index)?;
            for index in 0..entries.len() {
                let entry = entries.get(index)?;
                *remaining = remaining.checked_sub(usize::from(entry.components.len()) + 1)?;
                let count = u32::from(entry.components.len());
                if count == 0 {
                    return None;
                }
                let components = entry
                    .components
                    .into_iter()
                    .try_fold(u32::from(widths[usize::from(first.0)]), |sum, glyph| {
                        Some(sum + u32::from(*widths.get(usize::from(glyph.0))?))
                    })?;
                let result = u32::from(*widths.get(usize::from(entry.glyph.0))?);
                extra = extra.max(result.saturating_sub(components).div_ceil(count));
            }
            Some(())
        },
    )?;
    Some(extra)
}

/// 一般的な一つの横書きkern format 0の最大正調整量を取得する。
fn kern_extra(face: &Face<'_>) -> Option<u32> {
    let Some(raw) = face.raw_face().table(Tag::from_bytes(b"kern")) else {
        return Some(0);
    };
    if raw.get(..4)? != [0, 0, 0, 1] {
        return None;
    }
    let table = face.tables().kern?.subtables.into_iter().next()?;
    let kern::Format::Format0(table0) = table.format else {
        return None;
    };
    if !table.horizontal || table.has_cross_stream {
        return None;
    }
    Some(
        table0
            .pairs
            .into_iter()
            .map(|pair| u32::from(pair.value.max(0) as u16))
            .max()
            .unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 所有字形Aに、指定した置換・カーニング表と二つの異なる横幅を加える。
    fn owned_layout_font(gsub: &[u8]) -> Vec<u8> {
        let original = crate::source_grid_selection_tests::owned_character_font("OwnedTabs", 65);
        let face = Face::parse(&original.bytes, 0).unwrap();
        let mut tables = face
            .raw_face()
            .table_records
            .into_iter()
            .map(|record| {
                let mut data = face.raw_face().table(record.tag).unwrap().to_vec();
                match &record.tag.to_bytes() {
                    b"hhea" => data[34..36].copy_from_slice(&2u16.to_be_bytes()),
                    b"hmtx" => data = vec![5, 120, 0, 0, 2, 88, 0, 0],
                    _ => {}
                }
                (record.tag.to_bytes(), data)
            })
            .collect::<Vec<_>>();
        let kern = vec![
            0, 0, 0, 1, 0, 0, 0, 20, 0, 1, 0, 1, 0, 6, 0, 0, 0, 0, 0, 1, 0, 1, 0, 50,
        ];
        tables.extend([(*b"GSUB", gsub.to_vec()), (*b"kern", kern)]);
        tables.sort_unstable_by_key(|(tag, _)| *tag);
        let mut output = vec![0; 12 + 16 * tables.len()];
        output[..4].copy_from_slice(&original.bytes[..4]);
        output[4..6].copy_from_slice(&(tables.len() as u16).to_be_bytes());
        for (index, (tag, data)) in tables.into_iter().enumerate() {
            let at = 12 + 16 * index;
            let start = output.len() as u32;
            output[at..at + 4].copy_from_slice(&tag);
            output[at + 8..at + 12].copy_from_slice(&start.to_be_bytes());
            output[at + 12..at + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
            output.extend(data);
            output.resize(output.len().next_multiple_of(4), 0);
        }
        output
    }

    /// 単一置換で増えた幅と正のカーニングを、タブの占有上限に含める。
    #[test]
    fn expanding_single_substitution_and_positive_kern_count_toward_width() {
        let gsub = [
            0, 1, 0, 0, 0, 10, 0, 12, 0, 14, 0, 0, 0, 0, 0, 1, 0, 4, 0, 1, 0, 0, 0, 1, 0, 8, 0, 2,
            0, 8, 0, 1, 0, 0, 0, 1, 0, 1, 0, 1,
        ];
        let bytes = owned_layout_font(&gsub);
        let measured = MeasuredFace::new(&bytes).unwrap();
        assert_eq!(measured.face.glyph_hor_advance(GlyphId(1)), Some(600));
        assert_eq!(
            measured.advance("AA"),
            Some(2900. / f64::from(measured.face.units_per_em()))
        );
    }

    /// 合字自体が元の字形の合計より広い場合も、縮んだ字形数に応じて余裕を取る。
    #[test]
    fn expanding_ligature_is_bounded_without_assuming_it_is_applied() {
        let gsub = [
            0, 1, 0, 0, 0, 10, 0, 12, 0, 14, 0, 0, 0, 0, 0, 1, 0, 4, 0, 4, 0, 0, 0, 1, 0, 8, 0, 1,
            0, 8, 0, 1, 0, 14, 0, 1, 0, 1, 0, 1, 0, 1, 0, 4, 0, 0, 0, 2, 0, 1,
        ];
        let bytes = owned_layout_font(&gsub);
        let measured = MeasuredFace::new(&bytes).unwrap();
        assert_eq!(
            measured.advance("AA"),
            Some(1700. / f64::from(measured.face.units_per_em()))
        );
    }
}
