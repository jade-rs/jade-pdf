//! 孤立した確認済みgridで、実際のfont ascentと原本baselineから一行段落を配置する。
use super::*;
use docx_rs::{
    DocumentChild, LineSpacingType, RunChild, TableCellContent, TableChild, TableRowChild,
};

/// 一セルで検証済みのfont参照と、丸め済みの原本基線余白。
struct CellPlan {
    /// 元のfontと区別した文書内family。
    family: String,
    /// Wordへ既に出している文字サイズのtwips。
    height: i32,
    /// 元の基線offsetからascentと半罫線を引いた非負のtwips。
    before: u32,
}

/// 全セル・元font・Word段落を検証してから、一度だけ本文と生成faceを切り替える。
pub(super) fn apply(
    docx: &mut Docx,
    parsed: &ParsedDocument,
    tables: &[PositionedTable],
    page: &StructuredTextPage,
    chrome: &RepeatedPageChrome,
) -> Option<Vec<ParsedEmbeddedFont>> {
    isolated_source_grid_origin::margins(parsed, tables, page, chrome)?;
    let source = tables.iter().find(|t| t.page == page.page)?;
    let indices = docx
        .document
        .children
        .iter()
        .enumerate()
        .filter_map(|(i, c)| matches!(c, DocumentChild::Table(_)).then_some(i))
        .collect::<Vec<_>>();
    let [index] = indices.as_slice() else {
        return None;
    };
    let DocumentChild::Table(table) = &docx.document.children[*index] else {
        return None;
    };
    if table.rows.len() != source.native_cells.len() {
        return None;
    }
    let mut usage = BTreeMap::<String, BTreeSet<char>>::new();
    for cell in source.native_cells.iter().flatten().flatten() {
        let (_, _, _, line) = native_table_text::single_baseline_line(cell)?;
        let name = line.runs.first()?.style.font_name.as_ref()?;
        let characters = usage.entry(name.clone()).or_default();
        for scalar in line.text.chars() {
            if !(' '..='~').contains(&scalar) {
                return None;
            }
            characters.insert(scalar);
        }
    }
    if usage.is_empty() {
        return None;
    }
    let mut fonts = Vec::new();
    let mut faces = BTreeMap::new();
    let mut originals = BTreeMap::<&str, Option<&ParsedEmbeddedFont>>::new();
    let mut original_names = BTreeSet::new();
    for font in &parsed.embedded_fonts {
        originals
            .entry(&font.font_name)
            .and_modify(|value| *value = None)
            .or_insert(Some(font));
        original_names.insert(font.font_name.to_ascii_lowercase());
    }
    for (index, (name, characters)) in usage.iter().enumerate() {
        let original = originals.get(name.as_str()).copied().flatten()?;
        let text = characters.iter().copied().collect::<String>();
        let hash = original.bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        });
        // SFNTとOOXMLで同じfamilyを選べるよう、Wordの31文字以内で生成する。
        let family = format!("JadeLM-{hash:016x}-{index:x}");
        if family.len() > 31 || original_names.contains(&family.to_ascii_lowercase()) {
            return None;
        }
        // 生成後の全bytesを元の保存量以内にし、解析時の累積font上限を増やさない。
        let normalized =
            source_cell_font_metrics::normalize(original, &text, &family, original.bytes.len())?;
        faces.insert(
            name.clone(),
            (
                normalized.font.font_name.clone(),
                normalized.ascent,
                normalized.descent,
                normalized.units,
            ),
        );
        fonts.push(normalized.font);
    }
    let border =
        f64::from(u32::try_from(table_border_size_for_pdf_rule(source.stroke_width)).ok()?) / 16.;
    let mut plans = Vec::new();
    for (row, cells) in table.rows.iter().zip(&source.native_cells) {
        let TableChild::TableRow(row) = row;
        if row.cells.len() != cells.len() {
            return None;
        }
        let mut plans_row = Vec::new();
        for (word, native) in row.cells.iter().zip(cells) {
            let TableRowChild::TableCell(word) = word;
            let Some(native) = native else { return None };
            let (top, bottom, baseline, line) = native_table_text::single_baseline_line(native)?;
            let first = &line.runs.first()?.style;
            let name = first.font_name.as_ref()?;
            let (family, ascent, descent, units) = faces.get(name)?;
            let half = pdf_font_size_to_half_points(first.font_size)?;
            let size = half as f64 / 2.;
            let before = f64::from(top)
                - f64::from(baseline)
                - size * f64::from(*ascent) / f64::from(*units)
                - border;
            let after = f64::from(baseline) + size * f64::from(*descent) / f64::from(*units)
                - f64::from(bottom)
                - border;
            if ![before, after, size].iter().all(|v| v.is_finite())
                || before < 0.
                || after < 0.
                || before * 20. > u32::MAX as f64
            {
                return None;
            }
            let [TableCellContent::Paragraph(p)] = word.children.as_slice() else {
                return None;
            };
            let mut actual = String::new();
            for child in &p.children {
                let ParagraphChild::Run(run) = child else {
                    return None;
                };
                for c in &run.children {
                    match c {
                        RunChild::Text(t) => {
                            actual.push_str(&quick_xml::escape::unescape(&t.text).ok()?)
                        }
                        RunChild::Tab(_) => actual.push('\t'),
                        _ => return None,
                    }
                }
                if run
                    .children
                    .iter()
                    .any(|c| matches!(c,RunChild::Text(t) if !t.text.is_empty()))
                    && (run.run_property.fonts.as_ref() != Some(&run_fonts(name))
                        || run.run_property.sz.as_ref() != Some(&docx_rs::Sz::new(half)))
                {
                    return None;
                }
            }
            let chars = |text: &str| {
                text.chars()
                    .filter(|c| !c.is_whitespace())
                    .collect::<String>()
            };
            if chars(&actual) != chars(&line.text) {
                return None;
            }
            plans_row.push(CellPlan {
                family: family.clone(),
                height: i32::try_from(half.checked_mul(10)?).ok()?,
                before: (before * 20.).round() as u32,
            });
        }
        plans.push(plans_row);
    }
    // 以下は上で検証した同じowned treeを、失敗しない走査で更新する。
    let DocumentChild::Table(table) = &mut docx.document.children[*index] else {
        unreachable!()
    };
    for (row, plans) in table.rows.iter_mut().zip(plans) {
        let TableChild::TableRow(row) = row;
        for (cell, plan) in row.cells.iter_mut().zip(plans) {
            let TableRowChild::TableCell(cell) = cell;
            cell.property = cell
                .property
                .clone()
                .vertical_align(VAlignType::Top)
                .margin_top(0, WidthType::Dxa)
                .margin_bottom(0, WidthType::Dxa);
            let TableCellContent::Paragraph(p) = &mut cell.children[0] else {
                unreachable!()
            };
            let mut mark = None;
            for child in &mut p.children {
                let ParagraphChild::Run(run) = child else {
                    unreachable!()
                };
                if run.run_property.fonts.is_some() {
                    run.run_property.fonts = Some(run_fonts(&plan.family));
                }
                if mark.is_none()
                    && run
                        .children
                        .iter()
                        .any(|c| matches!(c,RunChild::Text(t) if !t.text.is_empty()))
                {
                    mark = Some(run.run_property.clone());
                }
            }
            if let Some(mark) = mark {
                p.property.run_property = mark;
            }
            p.property.line_spacing = Some(
                LineSpacing::new()
                    .before(plan.before)
                    .after(0)
                    .line(plan.height)
                    .line_rule(LineSpacingType::AtLeast),
            );
        }
    }
    Some(fonts)
}
