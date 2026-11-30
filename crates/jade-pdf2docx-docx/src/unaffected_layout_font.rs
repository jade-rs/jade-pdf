//! タブまたは段落端で独立する文字列に、どのlookupも作用しないときだけ幅を測る。
use ttf_parser::{Face, GlyphId, Tag, gpos::PositioningSubtable, gsub::SubstitutionSubtable};

/// 有効featureを推測せず、全GSUB/GPOS lookupの非作用を確認した独立列のem幅を返す。
pub(super) fn advance(bytes: &[u8], text: &str) -> Option<f64> {
    let face = Face::parse(bytes, 0).ok()?;
    for tag in [b"kern", b"fvar", b"morx", b"mort", b"kerx"] {
        if face.raw_face().table(Tag::from_bytes(tag)).is_some() {
            return None;
        }
    }
    let mut glyphs = [GlyphId(0); 128];
    let mut count = 0;
    let mut width = 0u64;
    for ch in text.chars() {
        // 結合文字へ正規化され得る仮名や互換文字を、この非shaping経路へ渡さない。
        if !stable_cjk(ch) {
            return None;
        }
        if count == glyphs.len() {
            return None;
        }
        let glyph = face.glyph_index(ch)?;
        if glyph.0 == 0 {
            return None;
        }
        width = width.checked_add(u64::from(face.glyph_hor_advance(glyph)?))?;
        glyphs[count] = glyph;
        count += 1;
    }
    if count == 0 || width == 0 {
        return None;
    }
    let glyphs = &glyphs[..count];
    let mut budget = 65536usize;
    for tag in [b"GSUB", b"GPOS"] {
        let Some(raw) = face.raw_face().table(Tag::from_bytes(tag)) else {
            continue;
        };
        preflight(raw, tag == b"GSUB")?;
        let table = if tag == b"GSUB" {
            face.tables().gsub?
        } else {
            face.tables().gpos?
        };
        layout_references(table, &mut budget)?;
        for i in 0..table.lookups.len() {
            let lookup = table.lookups.get(i)?;
            if lookup.flags.0 != 0 || lookup.mark_filtering_set.is_some() {
                return None;
            }
            for j in 0..lookup.subtables.len() {
                if tag == b"GSUB" {
                    let subtable: SubstitutionSubtable<'_> = lookup.subtables.get(j)?;
                    coverage(subtable.coverage(), face.number_of_glyphs(), &mut budget)?;
                    if let SubstitutionSubtable::Ligature(ligature) = subtable {
                        ligatures_unmatched(
                            ligature,
                            glyphs,
                            face.number_of_glyphs(),
                            &mut budget,
                        )?;
                    } else if covered(subtable.coverage(), glyphs, &mut budget)? {
                        return None;
                    }
                } else {
                    let subtable: PositioningSubtable<'_> = lookup.subtables.get(j)?;
                    coverage(subtable.coverage(), face.number_of_glyphs(), &mut budget)?;
                    if covered(subtable.coverage(), glyphs, &mut budget)? {
                        return None;
                    }
                }
            }
        }
    }
    Some(width as f64 / f64::from(face.units_per_em()))
}

/// 通常の統合漢字と、結合濁点・半濁点へ分解されない全角仮名に対象を限定する。
fn stable_cjk(ch: char) -> bool {
    matches!(ch, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{3041}'..='\u{3096}' | '\u{30a1}'..='\u{30fa}')
        && !"がぎぐげござじずぜぞだぢづでどばびぶべぼぱぴぷぺぽゔガギグゲゴザジズゼゾダヂヅデドバビブベボパピプペポヴヷヸヹヺ".contains(ch)
}

/// 拡張lookupの再帰をreaderへ渡さず、version・数・境界を先に制限する。
fn preflight(raw: &[u8], gsub: bool) -> Option<()> {
    if raw.get(..4)? != [0, 1, 0, 0] {
        return None;
    }
    for offset in [4, 6, 8] {
        if word(raw, offset)? < 10 {
            return None;
        }
    }
    let list = raw.get(usize::from(word(raw, 8)?)..)?;
    let count = usize::from(word(list, 0)?);
    if count > 32 {
        return None;
    }
    let directory_end = 2 + count * 2;
    list.get(..directory_end)?;
    for i in 0..count {
        let start = usize::from(word(list, 2 + i * 2)?);
        if start < directory_end {
            return None;
        }
        let lookup = list.get(start..)?;
        let kind = word(lookup, 0)?;
        if !(1..=if gsub { 6 } else { 8 }).contains(&kind) {
            return None;
        }
        let subtables = usize::from(word(lookup, 4)?);
        if subtables == 0 || subtables > 32 {
            return None;
        }
        let end = 6 + subtables * 2;
        lookup.get(..end)?;
        for j in 0..subtables {
            let at = usize::from(word(lookup, 6 + j * 2)?);
            if at < end {
                return None;
            }
            lookup.get(at..at.checked_add(2)?)?;
        }
    }
    Some(())
}

/// script・language・featureの参照も有界に読み、不正なtableから部分的に証明しない。
fn layout_references(
    table: ttf_parser::opentype_layout::LayoutTable<'_>,
    budget: &mut usize,
) -> Option<()> {
    if table.scripts.is_empty() || table.scripts.len() > 32 || table.features.len() > 64 {
        return None;
    }
    let mut prior = None;
    for i in 0..table.scripts.len() {
        spend(budget)?;
        let script = table.scripts.get(i)?;
        if prior.is_some_and(|tag| tag >= script.tag) || script.languages.len() > 32 {
            return None;
        }
        prior = Some(script.tag);
        language_references(script.default_language?, table.features.len(), budget)?;
        let mut previous_language = None;
        for j in 0..script.languages.len() {
            let language = script.languages.get(j)?;
            if previous_language.is_some_and(|tag| tag >= language.tag) {
                return None;
            }
            previous_language = Some(language.tag);
            language_references(language, table.features.len(), budget)?;
        }
    }
    for i in 0..table.features.len() {
        spend(budget)?;
        let feature = table.features.get(i)?;
        if feature.lookup_indices.len() > 32 {
            return None;
        }
        for j in 0..feature.lookup_indices.len() {
            spend(budget)?;
            if feature.lookup_indices.get(j)? >= table.lookups.len() {
                return None;
            }
        }
    }
    Some(())
}

/// 既定・個別言語の必須featureと任意featureを、実在するindexへ限定する。
fn language_references(
    language: ttf_parser::opentype_layout::LanguageSystem<'_>,
    count: u16,
    budget: &mut usize,
) -> Option<()> {
    spend(budget)?;
    if language.feature_indices.len() > 64 || language.required_feature.is_some_and(|i| i >= count)
    {
        return None;
    }
    for i in 0..language.feature_indices.len() {
        spend(budget)?;
        if language.feature_indices.get(i)? >= count {
            return None;
        }
    }
    Some(())
}

/// 非整列・重複・範囲外・不連続indexのcoverageを、非作用の証明に使わない。
fn coverage(
    value: ttf_parser::opentype_layout::Coverage<'_>,
    glyph_count: u16,
    budget: &mut usize,
) -> Option<()> {
    use ttf_parser::opentype_layout::Coverage;
    let mut prior = None;
    match value {
        Coverage::Format1 { glyphs } => {
            for i in 0..glyphs.len() {
                spend(budget)?;
                let glyph = glyphs.get(i)?.0;
                if glyph >= glyph_count || prior.is_some_and(|p| p >= glyph) {
                    return None;
                }
                prior = Some(glyph);
            }
        }
        Coverage::Format2 { records } => {
            let mut index = 0u32;
            for i in 0..records.len() {
                spend(budget)?;
                let r = records.get(i)?;
                if r.start.0 > r.end.0
                    || r.end.0 >= glyph_count
                    || prior.is_some_and(|p| p >= r.start.0)
                    || u32::from(r.value) != index
                {
                    return None;
                }
                index = index.checked_add(u32::from(r.end.0 - r.start.0) + 1)?;
                if index > 65535 {
                    return None;
                }
                prior = Some(r.end.0);
            }
        }
    }
    Some(())
}

/// 検証済みcoverageが入力列の一glyphにでも作用し得るかを返す。
fn covered(
    value: ttf_parser::opentype_layout::Coverage<'_>,
    glyphs: &[GlyphId],
    budget: &mut usize,
) -> Option<bool> {
    for glyph in glyphs {
        spend(budget)?;
        if value.contains(*glyph) {
            return Some(true);
        }
    }
    Some(false)
}

/// flagsが0の合字候補を全て確認し、入力に完全一致する規則が一つもないことを要求する。
fn ligatures_unmatched(
    table: ttf_parser::gsub::LigatureSubstitution<'_>,
    glyphs: &[GlyphId],
    glyph_count: u16,
    budget: &mut usize,
) -> Option<()> {
    for (at, glyph) in glyphs.iter().enumerate() {
        spend(budget)?;
        let Some(index) = table.coverage.get(*glyph) else {
            continue;
        };
        let set = table.ligature_sets.get(index)?;
        if set.len() > 32 {
            return None;
        }
        for i in 0..set.len() {
            spend(budget)?;
            let rule = set.get(i)?;
            if rule.glyph.0 >= glyph_count
                || rule.components.is_empty()
                || rule.components.len() > 32
            {
                return None;
            }
            let mut matches = true;
            for j in 0..rule.components.len() {
                spend(budget)?;
                let component = rule.components.get(j)?;
                if component.0 >= glyph_count {
                    return None;
                }
                matches &= glyphs.get(at + 1 + usize::from(j)) == Some(&component);
            }
            if matches {
                return None;
            }
        }
    }
    Some(())
}

/// 全lookupに共有する作業量を一回ずつ消費し、上限で証明を打ち切る。
fn spend(budget: &mut usize) -> Option<()> {
    *budget = budget.checked_sub(1)?;
    Some(())
}

/// big-endianの16bit値を、境界を保って読む。
fn word(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?,
    ))
}
