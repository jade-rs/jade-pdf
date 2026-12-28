//! 表のセル本文に引く下線。字に添えた下線・傍線の線の本数（一重・二重）をセルの単位で持つ。
use super::*;

/// セル本文の下線。
#[derive(Debug, Clone, PartialEq)]
pub(super) enum CellUnderline {
    /// 本文全体に同じ線を引く（原本の字をセルの単位でしか対応させていない表）。
    Whole(TextUnderline),
}

impl CellUnderline {
    /// セルの単位の線 `line` を加える。線が重なれば本数の多いほうにする。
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

    /// セル全体を代表する線。
    pub(super) fn line(&self) -> Option<TextUnderline> {
        match self {
            Self::Whole(line) => Some(*line),
        }
    }

    /// セル本文 `text` を線ごとの片に分ける。
    pub(super) fn pieces(
        underline: Option<&Self>,
        text: &str,
    ) -> Vec<(String, Option<TextUnderline>)> {
        match underline {
            Some(Self::Whole(line)) if !text.trim().is_empty() => {
                vec![(text.to_string(), Some(*line))]
            }
            _ => vec![(text.to_string(), None)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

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
