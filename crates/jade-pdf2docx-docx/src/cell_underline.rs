//! 表のセル本文に引く下線。字に添えた下線・傍線の線の本数（一重・二重）を、セルの単位か
//! 本文の片の単位で持つ。
use super::*;

/// セル本文の下線。
#[derive(Debug, Clone, PartialEq)]
pub(super) enum CellUnderline {
    /// 本文全体に同じ線を引く（原本の字をセルの単位でしか対応させていない表）。
    Whole(TextUnderline),
    /// 本文を区切った片ごとの線。片をつなげた字の並びがセル本文と一致するときだけ使う。
    Pieces(Vec<(String, Option<TextUnderline>)>),
}

impl CellUnderline {
    /// 字ごとの線から片を作る。線のある字が無ければ None。
    pub(super) fn from_chars(chars: &[(char, Option<TextUnderline>)]) -> Option<Self> {
        if chars.iter().all(|(_, line)| line.is_none()) {
            return None;
        }
        let mut pieces: Vec<(String, Option<TextUnderline>)> = Vec::new();
        for &(ch, line) in chars {
            match pieces.last_mut() {
                Some((text, last)) if *last == line => text.push(ch),
                _ => pieces.push((ch.to_string(), line)),
            }
        }
        Some(Self::Pieces(pieces))
    }

    /// セルの単位の線 `line` を加える。線が重なれば本数の多いほうにし、片の線はセル全体の線にする。
    pub(super) fn widen(current: Option<Self>, line: Option<TextUnderline>) -> Option<Self> {
        let Some(line) = line else {
            return current;
        };
        Some(Self::Whole(
            current
                .as_ref()
                .and_then(Self::line)
                .map_or(line, |current| current.max(line)),
        ))
    }

    /// セル全体を代表する線（片ごとの線では最も本数の多い線）。
    pub(super) fn line(&self) -> Option<TextUnderline> {
        match self {
            Self::Whole(line) => Some(*line),
            Self::Pieces(pieces) => pieces.iter().filter_map(|(_, line)| *line).max(),
        }
    }

    /// セル本文 `text` を線ごとの片に分ける。片が本文と一致しなければ線を引かない。
    pub(super) fn pieces(
        underline: Option<&Self>,
        text: &str,
    ) -> Vec<(String, Option<TextUnderline>)> {
        match underline {
            Some(Self::Whole(line)) if !text.trim().is_empty() => {
                vec![(text.to_string(), Some(*line))]
            }
            Some(Self::Pieces(pieces))
                if pieces
                    .iter()
                    .map(|(piece, _)| piece.as_str())
                    .collect::<String>()
                    == text =>
            {
                pieces.clone()
            }
            _ => vec![(text.to_string(), None)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    /// 片の本文がセル本文と食い違えば（入れ子の表の字を除いたなど）、どの片にも線を引かない。
    #[test]
    fn pieces_that_no_longer_match_the_cell_text_draw_no_line() {
        let underline =
            CellUnderline::from_chars(&[('旧', Some(TextUnderline::Single)), ('字', None)]);
        assert_eq!(
            CellUnderline::pieces(underline.as_ref(), "旧字"),
            vec![
                ("旧".to_string(), Some(TextUnderline::Single)),
                ("字".to_string(), None),
            ]
        );
        assert_eq!(
            CellUnderline::pieces(underline.as_ref(), "旧"),
            vec![("旧".to_string(), None)]
        );
    }

    /// 原本の字と照合しないセル（セルの単位の下線）でも、二重の下線は二重のまま出る。
    #[test]
    fn double_cell_underline_stays_double() {
        let table = PositionedTable {
            page: 0,
            bounds: ParsedBounds {
                x0: 100.,
                y0: 500.,
                x1: 300.,
                y1: 530.,
            },
            stroke_width: 0.5,
            font_name: None,
            font_embedded: false,
            embedded_face: None,
            font_size: Some(10.),
            column_widths_twips: vec![2000; 3],
            source_rule_grid: None,
            row_heights_twips: vec![600.],
            legacy_source_grid_row_heights: None,
            source_row_heights_twips: None,
            table: OcrTable::new(vec![vec!["改正後".into(), "改正前".into(), "附則".into()]]),
            cell_underlines: vec![vec![
                Some(TextUnderline::Double),
                None,
                Some(TextUnderline::Single),
            ]],
            cell_alignments: Vec::new(),
            plain_source_grid: false,
            row_heights_are_minimums: false,
            docx_table: None,
            native_cells: Vec::new(),
            source_cell_runs: Vec::new(),
            nested_tables: Vec::new(),
            tier_cut_edges: [None; 2],
            vertical_notice: None,
        };
        let xml = String::from_utf8(
            docx_table_from_structured_table(&table, 100., TablePlacement::Inline).build(),
        )
        .unwrap();
        let line_of = |body: &str| {
            let before = &xml[..xml.find(body).unwrap()];
            let run = &before[before.rfind("<w:r>").unwrap()..];
            run.split("<w:u w:val=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .map(str::to_string)
        };
        assert_eq!(line_of("改正後").as_deref(), Some("double"));
        assert_eq!(line_of("改正前"), None);
        assert_eq!(line_of("附則").as_deref(), Some("single"));
    }

    /// ページ全体の罫線で補うセルの下線は、字のある行（上から数え、行の高さの比で分けた行）の
    /// セルに付く（等分した行を上下逆に数えると、下線の無い別の行のセルに線が付いた。官報 1087）。
    #[test]
    fn supplemented_underlines_land_in_the_row_of_their_text() {
        let text = |body: &str, center_y: f32, underline| ParsedTextElement {
            underline,
            horizontal_scale: None,
            source_background: None,
            fill_stroke_width: None,
            font_weight: None,
            baseline_y: None,
            page: 0,
            bounds: ParsedBounds {
                x0: 110.,
                y0: center_y - 4.,
                x1: 118.,
                y1: center_y + 4.,
            },
            font_size: 8.,
            font_name: None,
            fill_color: None,
            text: body.into(),
        };
        let parsed = ParsedDocument {
            quality: Default::default(),
            path: "rows.pdf".into(),
            byte_len: 0,
            header: "%PDF-1.7".into(),
            version: jade_pdf2docx_parser::PdfVersion { major: 1, minor: 7 },
            page_count: 1,
            pages: Vec::new(),
            graphics: Vec::new(),
            fills: Vec::new(),
            image_elements: Vec::new(),
            embedded_fonts: Vec::new(),
            text_preview: String::new(),
            // 行の高さは上から 10・20・30pt（境は y 550・530）。
            text_elements: vec![
                text("甲", 555., Some(TextUnderline::Single)),
                text("乙", 535., Some(TextUnderline::Double)),
                text("丙", 515., None),
            ],
            source_diagonals: Vec::new(),
        };
        let table = PositionedTable {
            page: 0,
            bounds: ParsedBounds {
                x0: 100.,
                y0: 500.,
                x1: 200.,
                y1: 560.,
            },
            stroke_width: 0.5,
            font_name: None,
            font_embedded: false,
            embedded_face: None,
            font_size: Some(8.),
            column_widths_twips: vec![2000],
            source_rule_grid: None,
            row_heights_twips: vec![200., 400., 600.],
            legacy_source_grid_row_heights: None,
            source_row_heights_twips: None,
            table: OcrTable::new(vec![
                vec!["甲".into()],
                vec!["乙".into()],
                vec!["丙".into()],
            ]),
            cell_underlines: Vec::new(),
            cell_alignments: Vec::new(),
            plain_source_grid: false,
            row_heights_are_minimums: false,
            docx_table: None,
            native_cells: Vec::new(),
            source_cell_runs: Vec::new(),
            nested_tables: Vec::new(),
            tier_cut_edges: [None; 2],
            vertical_notice: None,
        };
        let table = positioned_table_with_cell_underlines(
            &native_table_text::TableTextSource::new(&parsed),
            table,
            &[],
        );
        assert_eq!(
            table.cell_underlines,
            vec![
                vec![Some(TextUnderline::Single)],
                vec![Some(TextUnderline::Double)],
                vec![None],
            ]
        );
    }

    /// セル全体の線を重ねると本数の多いほうになり、空白だけの本文には線を引かない。
    #[test]
    fn whole_lines_keep_the_double_line() {
        let double = CellUnderline::widen(
            CellUnderline::widen(None, Some(TextUnderline::Double)),
            Some(TextUnderline::Single),
        );
        assert_eq!(double, Some(CellUnderline::Whole(TextUnderline::Double)));
        assert_eq!(
            CellUnderline::pieces(double.as_ref(), " "),
            vec![(" ".to_string(), None)]
        );
    }
}
