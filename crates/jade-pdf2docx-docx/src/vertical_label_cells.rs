//! 細いセルに縦に組んだ見出し（[`vertical_labels`]）を、原本の位置に縦に組む。
//!
//! 1 列を、1 字だけ入る幅の段落に入れ、1 字ごとに折り返して縦に並べる。字の下がりは固定の行送り
//! で決める。縦書きのセル（`tbRlV`）は使わない。LibreOffice は縦書きの固定の高さの行で字を
//! 0.14em 左へ寄せて行の端で切り、2 列が接する見出しでは、切れない行の高さを取る幅が無い。
//!
//! 2 列に折り返した見出し（「資産」と「の部」）は左の列から読む。見出しの欄の格子の列を見出しの
//! 列の境目で二つに分け、1 列ずつ入れる。セルの中の子表に入れると、LibreOffice は縦の結合の最初の
//! 行の高さで子表を切る。
use super::*;

/// 1 字ごとに折り返す段落の幅（字の大きさに対する比）。1 より大きく 2 より小さい。
const WRAP_EMS: f32 = 1.5;
/// 固定の高さの行の、上端からベースラインまで（行の高さに対する比）。
const LINE_ASCENT: f32 = 0.8;
/// 和文の字の箱の、上端からベースラインまで（字の大きさに対する比）。
const GLYPH_ASCENT_EMS: f32 = 0.88;
/// 同じ欄の見出しどうしで許す、見出しの列の境目のずれ（pt）。
const BOUNDARY_TOLERANCE_PT: f32 = 1.;
/// 分ける見出しの欄の上限。分けるたびに表の全体を作り直すので、これより多い表は分けない（官報の
/// 貸借対照表では、資産と負債の 2 欄まで）。
const MAX_LABEL_COLUMNS: usize = 8;

#[cfg(test)]
thread_local! {
    /// 2 列の見出しを探すときに見たセルの数。
    static CELL_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// 縦に組んだ見出しの 1 列。
struct Column<'a> {
    /// 列の字。
    run: &'a StructuredTextRun,
    /// 列の字の範囲。
    bounds: ParsedBounds,
}

/// セルの字がどれも縦に組んだ見出しの列なら、左の列から返す。
fn columns(cell: &Cell) -> Option<Vec<Column<'_>>> {
    let mut columns = cell
        .lines
        .iter()
        .flat_map(|line| &line.runs)
        .map(|run| {
            let bounds = normalized_bounds(run.style.source_rect?);
            vertical_labels::is_column(&run.text, run.style.font_size, bounds)
                .then_some(Column { run, bounds })
        })
        .collect::<Option<Vec<_>>>()?;
    let inside = columns.iter().all(|column| {
        let b = column.bounds;
        b.x0 >= cell.left && b.x1 <= cell.right && b.y0 >= cell.bottom && b.y1 <= cell.top
    });
    let tall = columns
        .iter()
        .any(|column| column.run.text.trim().chars().count() > 1);
    columns.sort_by(|a, b| a.bounds.x0.total_cmp(&b.bounds.x0));
    (inside && tall).then_some(columns)
}

/// セルの字が 1 列の縦に組んだ見出しなら、1 字ずつ縦に並べたセルを返す。
pub(crate) fn cell(cell: &Cell) -> Option<TableCell> {
    let columns = columns(cell)?;
    let [Column { run, bounds }] = columns.as_slice() else {
        return None;
    };
    let size = run.style.font_size;
    let mut run = (*run).clone();
    run.text = run.text.trim().to_string();
    let count = run.text.chars().count() as f32;
    // 文字片の範囲は字面の範囲で、字の箱より少し短い。詰めずに、範囲の中央にそろえる。
    let gap = ((bounds.y1 - bounds.y0 - count * size) / (count - 1.)).max(0.);
    let pitch = size + gap;
    let length = count * size + (count - 1.) * gap;
    let glyph_top = cell.top - f32::midpoint(bounds.y0, bounds.y1) - length / 2.;
    let before = glyph_top - (LINE_ASCENT * pitch - GLYPH_ASCENT_EMS * size);
    let left = f32::midpoint(bounds.x0, bounds.x1) - size / 2. - cell.left;
    let right = cell.right - cell.left - left - WRAP_EMS * size;
    let paragraph = Paragraph::new()
        .add_run(cell_run(&run))
        .indent(
            pdf_points_to_indent_twips(left.max(0.)),
            None,
            pdf_points_to_indent_twips(right.max(0.)),
            None,
        )
        .line_spacing(native_line_pitch::spacing(
            pitch,
            u32::try_from(pdf_points_to_twips(before.max(0.))?).ok()?,
            0,
        )?);
    let mut output = TableCell::new()
        .vertical_align(VAlignType::Top)
        .add_paragraph(paragraph);
    output.property = output
        .property
        .margin_top(0, WidthType::Dxa)
        .margin_right(0, WidthType::Dxa)
        .margin_bottom(0, WidthType::Dxa)
        .margin_left(0, WidthType::Dxa);
    Some(output)
}

/// 2 列に折り返した見出しの欄を二つの格子の列に分けた、表のモデルと表を返す。分ける欄が無ければ
/// `None`。
pub(crate) fn split_columns(
    model: &DocxTableModel,
    table: &PositionedTable,
) -> Option<(DocxTableModel, PositionedTable)> {
    if !table.nested_tables.is_empty()
        || !table.source_cell_runs.is_empty()
        || table.native_cells.len() != model.rows.len()
    {
        return None;
    }
    let mut split = None;
    // 右の列から分けると、左の列の番号は変わらない。
    for column in label_columns(model, table)?.into_iter().rev() {
        let (model, table) = split
            .as_ref()
            .map_or((model, table), |(model, table)| (model, table));
        if let Some(next) = split_column(model, table, column) {
            split = Some(next);
        }
    }
    split
}

/// 2 列の見出しがある格子の列。[`MAX_LABEL_COLUMNS`] より多い表は `None`。
fn label_columns(model: &DocxTableModel, table: &PositionedTable) -> Option<BTreeSet<usize>> {
    let mut found = BTreeSet::new();
    for (row, native) in model.rows.iter().zip(&table.native_cells) {
        let mut at = 0;
        for (cell, native) in row.iter().zip(native) {
            #[cfg(test)]
            CELL_VISITS.with(|visits| visits.set(visits.get() + 1));
            let two = |cell: &Cell| columns(cell).is_some_and(|columns| columns.len() == 2);
            if cell.grid_span <= 1 && native.as_ref().is_some_and(two) {
                found.insert(at);
                if found.len() > MAX_LABEL_COLUMNS {
                    return None;
                }
            }
            at += cell.grid_span.max(1);
        }
    }
    Some(found)
}

/// 格子の列 `column` から始まるセルの、行の中の番号。
fn starting_at(row: &[DocxTableCellModel], column: usize) -> Option<usize> {
    let mut at = 0;
    row.iter().position(|cell| {
        let starts = at == column;
        at += cell.grid_span.max(1);
        starts
    })
}

/// 格子の列 `column` に 2 列の見出しがあれば、その列を見出しの列の境目で分ける。見出しごとに境目が
/// 違う欄は分けない。
fn split_column(
    model: &DocxTableModel,
    table: &PositionedTable,
    column: usize,
) -> Option<(DocxTableModel, PositionedTable)> {
    // 行ごとの、見出しの左右の列だけを持つセル。
    let mut labels = BTreeMap::<usize, [Cell; 2]>::new();
    let mut boundary = None;
    for (index, row) in model.rows.iter().enumerate() {
        let Some(at) = starting_at(row, column).filter(|&at| row[at].grid_span <= 1) else {
            continue;
        };
        let Some(cell) = table
            .native_cells
            .get(index)
            .and_then(|cells| cells.get(at)?.as_ref())
        else {
            continue;
        };
        let Some(columns) = columns(cell) else {
            continue;
        };
        let [left, right] = columns.as_slice() else {
            continue;
        };
        let own = f32::midpoint(left.bounds.x1, right.bounds.x0);
        if (*boundary.get_or_insert(own) - own).abs() > BOUNDARY_TOLERANCE_PT {
            return None;
        }
        // 左右の列は同じ高さに組む。字面の範囲の差は字の形による。
        let (y0, y1) = (
            left.bounds.y0.min(right.bounds.y0),
            left.bounds.y1.max(right.bounds.y1),
        );
        let level = |column: &Column<'_>| {
            let size = column.run.style.font_size;
            let b = column.bounds;
            if (b.y0 - y0).max(y1 - b.y1) < size / 2. {
                ParsedBounds { y0, y1, ..b }
            } else {
                b
            }
        };
        let half = |column: &Column<'_>, x0: f32, x1: f32| {
            let mut run = column.run.clone();
            run.style.source_rect = Some(level(column));
            let mut half = cell.clone();
            half.left = x0;
            half.right = x1;
            half.lines.truncate(1);
            for line in &mut half.lines {
                line.text.clone_from(&run.text);
                line.runs = vec![run.clone()];
            }
            half.single_line_runs = Vec::new();
            half.fallback_runs = Vec::new();
            half
        };
        labels.insert(
            index,
            [half(left, cell.left, own), half(right, own, cell.right)],
        );
    }
    let (_, [left, _]) = labels.first_key_value()?;
    let width = *table.column_widths_twips.get(column)?;
    let left_width = pdf_points_to_twips(boundary? - left.left)?;
    let widths = [
        left_width,
        width.checked_sub(left_width).filter(|&w| w > 0)?,
    ];

    let (mut model, mut table) = (model.clone(), table.clone());
    table.column_widths_twips.splice(column..=column, widths);
    let mut merged = false;
    for (index, (row, native)) in model
        .rows
        .iter_mut()
        .zip(&mut table.native_cells)
        .enumerate()
    {
        let label = labels.remove(&index);
        let at = starting_at(row, column);
        let continues = merged
            && at.is_some_and(|at| {
                row[at].vertical_merge == Some(DocxVerticalMerge::Continue)
                    && row[at].grid_span <= 1
            });
        let Some(at) = at.filter(|&at| at < native.len() && (label.is_some() || continues)) else {
            merged = false;
            // 分けた列を含むセルは、二つの列にまたがる。
            let mut end = 0;
            if let Some(cell) = row.iter_mut().find(|cell| {
                end += cell.grid_span.max(1);
                end > column
            }) {
                cell.grid_span = cell.grid_span.max(1) + 1;
            }
            continue;
        };
        merged = row[at].vertical_merge.is_some();
        let mut halves = [row[at].clone(), row[at].clone()];
        for (half, width) in halves.iter_mut().zip(widths) {
            half.width_twips = Some(width);
        }
        if let Some(borders) = &mut halves[0].borders {
            borders.right = false;
        }
        if let Some(borders) = &mut halves[1].borders {
            borders.left = false;
        }
        let natives = match label {
            Some(cells) => {
                for (half, cell) in halves.iter_mut().zip(&cells) {
                    half.text = cell.lines.iter().map(|line| line.text.as_str()).collect();
                }
                cells.map(Some)
            }
            None => [native[at].clone(), None],
        };
        row.splice(at..=at, halves);
        native.splice(at..=at, natives);
    }
    Some((model, table))
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    /// 字の大きさ 8pt の文字片。
    fn run(text: &str, x0: f32, y0: f32, x1: f32, y1: f32) -> StructuredTextRun {
        StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_size: 8.,
                source_rect: Some(ParsedBounds { x0, y0, x1, y1 }),
                ..StructuredTextStyle::default()
            },
        }
    }

    /// 字の大きさ 8pt の原本の文字片。
    fn element(text: &str, x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedTextElement {
        ParsedTextElement {
            horizontal_scale: None,
            underline: None,
            source_background: None,
            fill_stroke_width: None,
            page: 0,
            text: text.into(),
            font_name: None,
            font_size: 8.,
            font_weight: None,
            fill_color: None,
            baseline_y: None,
            bounds: ParsedBounds { x0, y0, x1, y1 },
        }
    }

    /// 罫線。
    fn rule(x0: f32, y0: f32, x1: f32, y1: f32) -> ParsedGraphicElement {
        ParsedGraphicElement {
            page: 0,
            bounds: ParsedBounds { x0, y0, x1, y1 },
            stroke_width: 0.5,
            dashed: false,
        }
    }

    /// 1 ページの文書。
    fn document(
        text_elements: Vec<ParsedTextElement>,
        graphics: Vec<ParsedGraphicElement>,
    ) -> ParsedDocument {
        ParsedDocument {
            quality: Default::default(),
            path: "sheet.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: vec![jade_pdf2docx_parser::ParsedPage {
                page_number: 0,
                width: 595.,
                height: 842.,
                rotation: 0,
            }],
            graphics,
            fills: Vec::new(),
            text_elements,
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            source_diagonals: Vec::new(),
        }
    }

    /// 左右 100〜125pt・上下 600〜700pt のセルに、文字片 `runs` を置く。
    fn label(runs: Vec<StructuredTextRun>) -> Cell {
        Cell {
            background: None,
            left: 100.,
            right: 125.,
            top: 700.,
            bottom: 600.,
            lines: vec![StructuredTextLine {
                top_y: 700.,
                left_x: 100.,
                right_x: 125.,
                alignment: ParagraphAlignment::Left,
                text: runs.iter().map(|run| run.text.as_str()).collect(),
                runs,
                tab_baseline: None,
                algorithm_marker_baseline: None,
                split_from_row: false,
            }],
            single_line_runs: Vec::new(),
            fallback_runs: Vec::new(),
            logical_row_right_anchor: None,
            source_tabs: None,
            fitted_source_width: None,
            closes_at_tier_edge: false,
            on_vertical_page: false,
        }
    }

    /// セルの XML。
    fn xml(cell: TableCell) -> String {
        String::from_utf8(cell.build()).expect("XML は UTF-8")
    }

    /// 官報 0216 の「負債及び純資産の部」：1 列の見出しは、1 字だけ入る幅で折り返し、原本の上端・
    /// 左端・字の送りで縦に並べる。9 字を 88pt に置くと送りは 10pt。
    #[test]
    fn a_label_in_one_column_wraps_after_every_letter_at_the_source_position() {
        let source = label(vec![run("負債及び純資産の部", 109., 606., 117., 694.)]);
        let xml = xml(cell(&source).expect("縦の見出し"));
        // 25pt のセルの左から 9pt、残りの幅は 1.5 字（12pt）。
        assert!(xml.contains(r#"w:left="180" w:right="80""#), "{xml}");
        // 字の箱の上端 6pt から、行の中の字の箱の上端 0.8 × 10 − 0.88 × 8 を引く。
        assert!(
            xml.contains(r#"w:before="101" w:after="0" w:line="200" w:lineRule="exact""#),
            "{xml}"
        );
        assert!(xml.contains(">負債及び純資産の部<"), "{xml}");
    }

    /// 官報 0216 の「資産の部」：2 列に折り返した見出しの欄は、列の境目で二つの格子の列に分け、左の
    /// 列から順に入れる。見出しでないセルは二つの列にまたがる。
    #[test]
    fn a_label_in_two_columns_keeps_the_reading_order_from_the_left() {
        let rules = [100., 125., 200.];
        let rows = [700., 680., 640., 620.];
        let texts = vec![
            element("資産", 104., 645., 112., 660.),
            element("の部", 112., 645., 120., 660.),
            element("流動資産", 130., 666., 162., 674.),
            element("固定資産", 130., 646., 162., 654.),
            element("科目", 130., 686., 146., 694.),
            element("合計", 130., 626., 146., 634.),
        ];
        let mut graphics = rules
            .iter()
            .map(|&x| rule(x, 620., x, 700.))
            .collect::<Vec<_>>();
        graphics.extend(rows.iter().map(|&y| rule(100., y, 200., y)));
        graphics.push(rule(125., 660., 200., 660.));
        let parsed = document(texts, graphics);
        let tables = infer_positioned_tables_from_pdf_graphics(&parsed);
        assert_eq!(tables.len(), 1);
        let xml = String::from_utf8(
            docx_table_from_structured_table(&tables[0], 100., TablePlacement::Nested).build(),
        )
        .expect("XML は UTF-8");
        assert_eq!(xml.matches("<w:gridCol ").count(), 3, "{xml}");
        assert_eq!(
            xml.matches(r#"<w:gridSpan w:val="2" />"#).count(),
            2,
            "{xml}"
        );
        let at = |text: &str| xml.find(text).expect("見出しの列");
        assert!(at(">資産<") < at(">の部<"), "{xml}");
    }

    /// 横に組んだ見出しと、1 字だけのセルは組み直さない。
    #[test]
    fn a_label_set_horizontally_in_the_source_is_left_alone() {
        for runs in [
            vec![run("資産の", 100., 650., 124., 658.)],
            vec![
                run("資", 104., 650., 112., 658.),
                run("産", 112., 650., 120., 658.),
            ],
            vec![run("計", 109., 650., 117., 658.)],
        ] {
            assert!(cell(&label(runs)).is_none());
        }
    }

    /// 見出しの無い幅の広い表では、行のセルを一度だけたどる。
    #[test]
    fn a_wide_table_without_labels_is_scanned_once() {
        let graphics = (0..=200)
            .map(|x| rule(100. + 20. * x as f32, 620., 100. + 20. * x as f32, 700.))
            .chain([620., 660., 700.].map(|y| rule(100., y, 4100., y)))
            .collect();
        let texts = (0..200)
            .map(|x| {
                element(
                    "12",
                    104. + 20. * x as f32,
                    640.,
                    112. + 20. * x as f32,
                    648.,
                )
            })
            .collect();
        let mut parsed = document(texts, graphics);
        parsed.pages[0].width = 4200.;
        let tables = infer_positioned_tables_from_pdf_graphics(&parsed);
        assert_eq!(tables.len(), 1);
        CELL_VISITS.with(|visits| visits.set(0));
        docx_table_from_structured_table(&tables[0], 100., TablePlacement::Nested);
        let visits = CELL_VISITS.with(std::cell::Cell::get);
        assert_eq!(visits, 400);
    }
}
