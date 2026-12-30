//! 推定表のセル文字列に完全一致する原本runだけへ書式を対応させる。
use super::*;

/// 原文と完全一致したrunと、同じ行内での原本上端の差。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Cell {
    /// セル本文に対応する原本run。
    runs: Vec<StructuredTextRun>,
    /// 行上端より下へ置く余白。元の座標差だけをtwipsに丸める。
    before_twips: u32,
    /// 原本の開始位置と、分離した符号の後に置く編集用タブ。
    position: Option<Position>,
    /// 金額runに指定する原本の字面幅。
    fitted_amount_width: Option<usize>,
}

/// 罫線のない金額表で確認したセルの水平位置。
#[derive(Debug, Clone, PartialEq)]
enum Position {
    /// セル左からの位置と、分離した符号に続くタブ。
    Left {
        /// セル左端から最初のrunまでの距離。
        indent: i32,
        /// 符号の直後に置く、セル左端からのタブ位置。
        tab: Option<usize>,
    },
    /// セル右端から原本の字面右端までの距離。
    Right(i32),
}

/// セルの文字・書式を照合し、行全体ではなくそのセルの元の上端を保持する。
pub(super) fn cell(
    parsed: &ParsedDocument,
    page_graphics: &[ParsedGraphicElement],
    texts: &[&ParsedTextElement],
    expected: &str,
    row_top: f32,
) -> Option<Cell> {
    let runs = runs(parsed, page_graphics, texts, expected)?;
    let top = texts.iter().try_fold(f32::NEG_INFINITY, |top, text| {
        text.bounds
            .y1
            .is_finite()
            .then_some(top.max(text.bounds.y1))
    })?;
    let before_twips = if texts.is_empty() {
        0
    } else {
        u32::try_from(pdf_points_to_twips((row_top - top).max(0.0))?).ok()?
    };
    Some(Cell {
        runs,
        before_twips,
        position: None,
        fitted_amount_width: None,
    })
}

/// 元のセル原点を基準に、符号から金額への距離を独立したタブへ渡す。
pub(super) fn aligned_accounting_cell(
    parsed: &ParsedDocument,
    texts: &[&ParsedTextElement],
    expected: &str,
    row_top: f32,
    left: f32,
    amount_x: Option<f32>,
) -> Option<Cell> {
    let mut cell = cell(parsed, &[], texts, expected, row_top)?;
    if amount_x.is_some() && cell.runs.len() != 2 {
        return None;
    }
    let indent = pdf_points_to_indent_twips(texts.first()?.bounds.x0 - left)?;
    let tab = match amount_x {
        Some(x) => Some(pdf_points_to_twips(x - left)?),
        None => None,
    };
    cell.position = Some(Position::Left { indent, tab });
    Some(cell)
}

/// 右揃えの字面を原本右端へ戻し、Wordの段落としても右揃えにする。
pub(super) fn right_aligned_cell(
    parsed: &ParsedDocument,
    texts: &[&ParsedTextElement],
    expected: &str,
    row_top: f32,
    right_inset: f32,
) -> Option<Cell> {
    let mut cell = cell(parsed, &[], texts, expected, row_top)?;
    cell.position = Some(Position::Right(pdf_points_to_indent_twips(right_inset)?));
    Some(cell)
}

/// 原本の埋め込み金額を一つの幅に保ち、符号の後ろは金額の右端をタブで指す。
pub(super) fn fit_accounting_amount(
    mut cell: Cell,
    amount: &[&ParsedTextElement],
    left: f32,
) -> Option<Cell> {
    let run = cell.runs.last()?;
    if !run.style.font_embedded {
        return Some(cell);
    }
    let [amount] = amount else {
        return None;
    };
    if run.text != amount.text.trim() {
        return None;
    }
    let width =
        pdf_points_to_twips(amount.bounds.x1 - amount.bounds.x0).filter(|width| *width > 0)?;
    if let Position::Left {
        tab: tab @ Some(_), ..
    } = cell.position.as_mut()?
    {
        *tab = Some(pdf_points_to_twips(amount.bounds.x1 - left)?);
    }
    cell.fitted_amount_width = Some(width);
    Some(cell)
}

/// 新しいコード説明表では原本の字間から本文を組み、同じrunと上端をセルへ渡す。
pub(super) fn source_cell(
    parsed: &ParsedDocument,
    page_graphics: &[ParsedGraphicElement],
    texts: Vec<&ParsedTextElement>,
    row_top: f32,
) -> Option<(String, Cell)> {
    let start = texts.iter().position(|text| !text.text.trim().is_empty())?;
    let end = texts
        .iter()
        .rposition(|text| !text.text.trim().is_empty())?
        + 1;
    let texts = texts[start..end].to_vec();
    if texts.iter().any(|text| {
        pdf_font_size_to_half_points(text.font_size).is_none()
            || ![
                text.bounds.x0,
                text.bounds.x1,
                text.bounds.y0,
                text.bounds.y1,
            ]
            .iter()
            .all(|value| value.is_finite())
            || text.bounds.x1 < text.bounds.x0
            || text.bounds.y1 < text.bounds.y0
    }) {
        return None;
    }
    let page = texts.first()?.page;
    let width = page_width_for_layout(parsed, page, &texts);
    let line = structured_text_line_from_segment(
        &TextRowSegment {
            texts,
            split_from_row: false,
        },
        page_graphics,
        width,
    )?;
    let before_twips = u32::try_from(pdf_points_to_twips((row_top - line.top_y).max(0.0))?).ok()?;
    let mut runs = line.runs;
    for run in &mut runs {
        run.style.font_embedded = run.style.font_name.as_deref().is_some_and(|name| {
            parsed
                .embedded_fonts
                .iter()
                .any(|font| font.font_name == name)
        });
    }
    Some((
        line.text,
        Cell {
            runs,
            before_twips,
            position: None,
            fitted_amount_width: None,
        },
    ))
}

/// 行内の原本上端までの空きを付けて照合済みセルを出力する。
pub(super) fn cell_paragraph(cell: &Cell) -> Option<Paragraph> {
    paragraph(
        &cell.runs,
        cell.before_twips,
        cell.position.as_ref(),
        cell.fitted_amount_width,
    )
}

/// 元セルと区切り空白まで一致する場合だけ、色・font・サイズを持つrunを返す。
fn runs(
    parsed: &ParsedDocument,
    page_graphics: &[ParsedGraphicElement],
    texts: &[&ParsedTextElement],
    expected: &str,
) -> Option<Vec<StructuredTextRun>> {
    if expected.is_empty() {
        return texts.is_empty().then(Vec::new);
    }
    let offsets = texts
        .iter()
        .copied()
        .zip(inline_baseline::offsets(texts))
        .filter_map(|(text, offset)| offset.map(|offset| (std::ptr::from_ref(text), offset)))
        .collect::<BTreeMap<_, _>>();
    let runs = native_table_text::legacy_runs(
        parsed,
        texts.iter().copied(),
        expected,
        page_graphics,
        &offsets,
    );
    (!runs.is_empty()).then_some(runs)
}

/// 位置を推測せず、照合済みのセル本文を原本の各書式と最大em高で出力する。
fn paragraph(
    runs: &[StructuredTextRun],
    before_twips: u32,
    position: Option<&Position>,
    fitted_amount_width: Option<usize>,
) -> Option<Paragraph> {
    if runs.is_empty() {
        return None;
    }
    let height = runs.iter().try_fold(0.0f32, |height, run| {
        pdf_font_size_to_half_points(run.style.font_size)?;
        Some(height.max(run.style.font_size))
    })?;
    let tab = match position {
        Some(Position::Left { tab, .. }) => *tab,
        _ => None,
    };
    let paragraph = if let Some(width) = fitted_amount_width {
        let (amount, before) = runs.split_last()?;
        let paragraph = match (tab, before) {
            (Some(tab), [sign]) => source_cell_tab_stops::add_tab(
                Paragraph::new().add_run(native_table_text::cell_run(sign)),
                tab,
                docx_rs::TabValueType::Right,
            ),
            (None, []) => Paragraph::new(),
            _ => return None,
        };
        paragraph.add_run(native_table_text::fitted_cell_run(amount, width))
    } else if let Some(tab) = tab {
        source_cell_tab_stops::paragraph(runs, &[None, Some(tab)])
    } else {
        runs.iter().fold(Paragraph::new(), |paragraph, run| {
            paragraph.add_run(docx_run_from_structured_run(run))
        })
    };
    let paragraph = match position {
        Some(Position::Left { indent, .. }) if *indent > 0 => {
            paragraph.indent(Some(*indent), None, None, None)
        }
        Some(Position::Right(indent)) => paragraph.align(AlignmentType::Right).indent(
            None,
            None,
            (*indent > 0).then_some(*indent),
            None,
        ),
        _ => paragraph,
    };
    Some(paragraph.line_spacing(native_line_pitch::spacing(height, before_twips, 0)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 外部assetを含まない原本断片二つを、文字列対応の拒否条件に使用する。
    fn parsed() -> ParsedDocument {
        ParsedDocument {
            source_diagonals: Vec::new(),
            quality: Default::default(),
            path: "owned-style-identity.pdf".into(),
            byte_len: 1,
            header: "%PDF-1.7".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: Vec::new(),
            graphics: Vec::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            text_elements: ["Alpha", "Beta"]
                .into_iter()
                .enumerate()
                .map(|(i, text)| ParsedTextElement {
                    horizontal_scale: None,
                    underline: None,
                    source_background: None,
                    fill_stroke_width: None,
                    page: 0,
                    text: text.into(),
                    font_size: 10.,
                    font_name: Some("Helvetica".into()),
                    font_weight: None,
                    fill_color: None,
                    baseline_y: Some(700.),
                    bounds: ParsedBounds {
                        x0: 10. + i as f32 * 30.,
                        y0: 700.,
                        x1: 30. + i as f32 * 30.,
                        y1: 710.,
                    },
                })
                .collect(),
            fills: Vec::new(),
        }
    }

    /// 文字の集合一致だけで別セル・別順序・異なる空白へ書式を割り当てない。
    #[test]
    fn source_run_mapping_requires_exact_cell_text_and_spaces() {
        let parsed = parsed();
        let texts = parsed.text_elements.iter().collect::<Vec<_>>();
        assert!(runs(&parsed, &[], &texts, "Alpha Beta").is_some());
        for expected in ["AlphaBeta", "Beta Alpha", "Alpha", "Alpha  Beta", ""] {
            assert!(
                runs(&parsed, &[], &texts, expected).is_none(),
                "{expected:?}"
            );
        }
        assert_eq!(runs(&parsed, &[], &[], ""), Some(Vec::new()));
        assert!(runs(&parsed, &[], &[], "Alpha").is_none());
    }

    /// 空・未確認のem高をWordの既定値に置き換えず、書式段落への変換を拒否する。
    #[test]
    fn empty_and_nonfinite_styles_do_not_get_a_default_paragraph() {
        assert!(paragraph(&[], 0, None, None).is_none());
        for size in [0., -1., f32::NAN, f32::INFINITY] {
            let run = StructuredTextRun {
                text: "Owned".into(),
                style: StructuredTextStyle {
                    font_size: size,
                    ..Default::default()
                },
            };
            assert!(paragraph(&[run], 0, None, None).is_none());
        }
        let run = StructuredTextRun {
            text: "Owned".into(),
            style: Default::default(),
        };
        assert!(paragraph(&[run], 0, None, None).is_some());
    }

    /// 同一座標に本文がある二ページでも、原本の下線を別ページのセルへ渡さない。
    #[test]
    fn inferred_cells_only_receive_underlines_on_their_own_page() {
        let mut parsed = parsed();
        let prototype = parsed.text_elements[0].clone();
        parsed.page_count = 2;
        parsed.text_elements.clear();
        parsed.graphics.push(ParsedGraphicElement {
            page: 1,
            dashed: false,
            bounds: ParsedBounds {
                x0: 20.,
                x1: 45.,
                y0: 698.,
                y1: 698.,
            },
            stroke_width: 0.5,
        });
        for page in 0..2 {
            for row in 0..3 {
                for column in 0..2 {
                    let mut text = prototype.clone();
                    text.page = page;
                    let x = 20. + column as f32 * 90.;
                    let y = 700. - row as f32 * 20.;
                    text.baseline_y = Some(y);
                    text.bounds = ParsedBounds {
                        x0: x,
                        x1: x + 25.,
                        y0: y,
                        y1: y + 10.,
                    };
                    text.text = format!("R{row}C{column}");
                    parsed.text_elements.push(text);
                }
            }
            let table = infer_positioned_table_from_text_grid_page(
                &native_table_text::TableTextSource::new(&parsed),
                page,
                true,
            )
            .unwrap();
            let cell = &table.source_cell_runs[0][0];
            assert_eq!(cell.runs[0].text, "R0C0");
            assert_eq!(cell.runs[0].style.underline.is_some(), page == 1);
            assert!(
                table.source_cell_runs[0][1].runs[0]
                    .style
                    .underline
                    .is_none()
            );
        }
    }
}
