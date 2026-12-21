//! 最小の高さ（`atLeast`）の行で、表の上のセル余白を各セルの最初の段落の前の空きへ移す。
//!
//! LibreOffice は `atLeast` の行の高さに、セルの上の余白（と上の罫線の太さ）を足して組む
//! （`tblCellMar` の上 60 twips で 352 twips の行が 17.6pt でなく 21pt）。`exact` の行には足さない。
//! Word の行の高さは余白を含むので、原本の高さの行が LibreOffice でだけ約 3pt ずつ高くなり、
//! 下の表が順に下がる（官報 0688 の新旧対照表の見出しの行と備考の行）。
//! 余白を 0 にして同じ量を段落の前の空きにすると、上・中央・下のどの縦位置でも字の位置は
//! Word で変わらず、LibreOffice の行は原本の高さになる。行のどのセルにも余白が残ると
//! LibreOffice は行を高くしたままなので、すべてのセルが段落で始まる行だけを変える（自分の上の余白が
//! 0 のセルは高くしないので、そのままにして数えない）。
use crate::ConvertError;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use std::ops::Range;

/// セルの上の余白を 0 にする `w:tcMar` の子。
const ZERO_TOP: &str = r#"<w:top w:w="0" w:type="dxa" />"#;

/// 文書の XML の、表の上のセル余白のある `atLeast` の行を書き換える。
/// ルビの行を `atLeast` にした後（`ruby::apply_to_document_xml`）に呼ぶ。書式の子要素は先頭に
/// 足し、並びを最後に `word_property_order` で整える。
pub(super) fn apply(document: &mut Vec<u8>) -> Result<(), ConvertError> {
    if memchr::memmem::find(document, br#"w:hRule="atLeast""#).is_none() {
        return Ok(());
    }
    let mut edits = Scan::default().run(document)?;
    if edits.is_empty() {
        return Ok(());
    }
    edits.sort_by_key(|edit| edit.range.start);
    let mut out = Vec::with_capacity(document.len() + edits.len() * 64);
    let mut copied = 0;
    for edit in edits {
        out.extend_from_slice(&document[copied..edit.range.start]);
        out.extend_from_slice(&edit.bytes);
        copied = edit.range.end;
    }
    out.extend_from_slice(&document[copied..]);
    *document = out;
    crate::word_property_order::rewrite(document)
}

/// XML の一か所の書き換え（`range` を `bytes` に置き換える。挿入は空の範囲）。
struct Edit {
    /// 置き換える元の範囲。
    range: Range<usize>,
    /// 置き換えた後の XML。
    bytes: Vec<u8>,
}

/// 開いている行。
struct Row {
    /// 行の表の上のセル余白（twips）。
    top: u32,
    /// 高さの規則が `atLeast` か。
    at_least: bool,
    /// すべてのセルの余白を段落へ移せるか。
    movable: bool,
    /// 移せるときに当てる書き換え。
    edits: Vec<Edit>,
}

/// セルの書式（`w:tcPr`）を読んだ段階。
enum CellProperties {
    /// まだ現れていない。
    Pending,
    /// 開いている。`inner` は開始タグの直後、`margins` は `w:tcMar` を見たか。
    Open { inner: usize, margins: bool },
    /// 読み終えた（または補った）。
    Done,
}

/// セルの最初の中身を読んだ段階。
enum FirstContent {
    /// まだ現れていない。
    Pending,
    /// 最初の段落の中。`depth` は段落の要素の深さ、`inner` は開始タグの直後。
    Paragraph {
        depth: usize,
        inner: usize,
        properties: ParagraphProperties,
    },
    /// 読み終えた。
    Done,
}

/// 最初の段落の書式（`w:pPr`）を読んだ段階。
enum ParagraphProperties {
    /// まだ現れていない。
    Pending,
    /// 開いている。`inner` は開始タグの直後、`spacing` は `w:spacing` を見たか。
    Open { inner: usize, spacing: bool },
    /// 読み終えた（または補った）。
    Done,
}

/// 開いているセル。
struct Cell {
    /// `w:tc` の要素の深さ。
    depth: usize,
    /// `w:tc` の開始タグの直後。
    inner: usize,
    /// セルの書式の段階。
    properties: CellProperties,
    /// 最初の中身の段階。
    first: FirstContent,
    /// 自分の上の余白が 0 か（LibreOffice でも行を高くしないので、書き換えない）。
    own_zero_top: bool,
    /// セルの書き換え。セルを閉じるときに行へ渡す。
    edits: Vec<Edit>,
}

/// 文書を一度読み、移せる行の書き換えを集める。
#[derive(Default)]
struct Scan {
    /// 開いている要素の名前（外から順）。
    names: Vec<Vec<u8>>,
    /// 開いている表の上のセル余白（twips）。
    tables: Vec<u32>,
    /// 開いている行（入れ子の表の行を含む）。
    rows: Vec<Row>,
    /// 開いているセル。
    cells: Vec<Cell>,
    /// 移せた行の書き換え。
    edits: Vec<Edit>,
}

impl Scan {
    /// 文書のすべての事象を読み、書き換えを返す。
    fn run(mut self, document: &[u8]) -> Result<Vec<Edit>, ConvertError> {
        let mut reader = Reader::from_reader(document);
        loop {
            let start = reader.buffer_position() as usize;
            let event = reader.read_event().map_err(error)?;
            let span = start..reader.buffer_position() as usize;
            match event {
                Event::Start(tag) => {
                    self.element(&tag, span, false)?;
                    self.names.push(tag.name().as_ref().to_vec());
                }
                Event::Empty(tag) => self.element(&tag, span, true)?,
                Event::End(tag) => {
                    if self.names.pop().as_deref() != Some(tag.name().as_ref()) {
                        return Err(error("unbalanced document XML"));
                    }
                    self.close(tag.name().as_ref());
                }
                Event::Eof => break,
                _ => {}
            }
        }
        Ok(self.edits)
    }

    /// 要素の開始（`empty` は空要素）。`span` は開始タグの範囲。
    fn element(
        &mut self,
        tag: &BytesStart,
        span: Range<usize>,
        empty: bool,
    ) -> Result<(), ConvertError> {
        let depth = self.names.len();
        let grandparent = depth.checked_sub(2).map(|index| self.names[index].clone());
        let grandparent = grandparent.as_deref();
        if self.names.last().map(Vec::as_slice) == Some(b"w:tc")
            && self.in_cell(depth.wrapping_sub(1))
        {
            self.cell_child(tag.name().as_ref(), span.clone(), empty);
        }
        let parent = self.names.last().cloned();
        match (tag.name().as_ref(), parent.as_deref()) {
            (b"w:tbl", _) if !empty => self.tables.push(0),
            (b"w:top", Some(b"w:tblCellMar")) if grandparent == Some(b"w:tblPr") => {
                let dxa = attribute(tag, b"w:type")?.is_none_or(|kind| kind == "dxa");
                let width = attribute(tag, b"w:w")?.and_then(|width| width.parse().ok());
                if let Some(top) = self.tables.last_mut() {
                    *top = width.filter(|_| dxa).unwrap_or(0);
                }
            }
            (b"w:tr", _) if !empty => self.rows.push(Row {
                top: self.tables.last().copied().unwrap_or(0),
                at_least: false,
                movable: true,
                edits: Vec::new(),
            }),
            (b"w:trHeight", Some(b"w:trPr")) => {
                let at_least = attribute(tag, b"w:hRule")?.as_deref() == Some("atLeast");
                if let Some(row) = self.rows.last_mut() {
                    row.at_least = at_least;
                }
            }
            (b"w:tc", _) => {
                if empty {
                    self.unmovable();
                } else {
                    self.cells.push(Cell {
                        depth,
                        inner: span.end,
                        properties: CellProperties::Pending,
                        first: FirstContent::Pending,
                        own_zero_top: false,
                        edits: Vec::new(),
                    });
                }
            }
            // 縦書きのセルでは段落の前の空きが横の向きに働くので、上の余白の代わりにならない。
            (b"w:textDirection", Some(b"w:tcPr")) => self.unmovable(),
            (b"w:tcMar", Some(b"w:tcPr")) if self.in_cell(depth.wrapping_sub(2)) => {
                let inside = if empty {
                    format!("<w:tcMar>{ZERO_TOP}</w:tcMar>")
                } else {
                    ZERO_TOP.to_string()
                };
                let range = if empty { span } else { span.end..span.end };
                self.edit(range, inside);
                if let Some(Cell {
                    properties: CellProperties::Open { margins, .. },
                    ..
                }) = self.cells.last_mut()
                {
                    *margins = true;
                }
            }
            (b"w:top", Some(b"w:tcMar"))
                if grandparent == Some(b"w:tcPr") && self.in_cell(depth.wrapping_sub(3)) =>
            {
                let dxa = attribute(tag, b"w:type")?.is_none_or(|kind| kind == "dxa");
                let zero = attribute(tag, b"w:w")?.as_deref() == Some("0");
                match self.cells.last_mut() {
                    Some(cell) if dxa && zero => cell.own_zero_top = true,
                    _ => self.unmovable(),
                }
            }
            (name, Some(b"w:p")) if self.in_first_paragraph(depth.wrapping_sub(1)) => {
                self.paragraph_child(name, span, empty);
            }
            (b"w:spacing", Some(b"w:pPr")) if self.in_first_paragraph(depth.wrapping_sub(2)) => {
                self.spacing(tag, span, empty)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// 要素の終わり。
    fn close(&mut self, name: &[u8]) {
        let depth = self.names.len();
        match name {
            b"w:tbl" => {
                self.tables.pop();
            }
            b"w:tr" => {
                if let Some(row) = self.rows.pop()
                    && row.at_least
                    && row.movable
                    && row.top > 0
                {
                    self.edits.extend(row.edits);
                }
            }
            b"w:tc" if self.in_cell(depth) => {
                if let Some(cell) = self.cells.pop()
                    && !cell.own_zero_top
                    && let Some(row) = self.rows.last_mut()
                {
                    row.edits.extend(cell.edits);
                }
            }
            b"w:tcPr" if self.in_cell(depth.wrapping_sub(1)) => {
                if let Some(CellProperties::Open { inner, margins }) = self
                    .cells
                    .last_mut()
                    .map(|cell| std::mem::replace(&mut cell.properties, CellProperties::Done))
                    && !margins
                {
                    self.edit(inner..inner, format!("<w:tcMar>{ZERO_TOP}</w:tcMar>"));
                }
            }
            b"w:pPr" if self.in_first_paragraph(depth.wrapping_sub(1)) => {
                if let Some(FirstContent::Paragraph { properties, .. }) =
                    self.cells.last_mut().map(|cell| &mut cell.first)
                    && let ParagraphProperties::Open { inner, spacing } =
                        std::mem::replace(properties, ParagraphProperties::Done)
                    && !spacing
                {
                    let spacing = self.spacing_element();
                    self.edit(inner..inner, spacing);
                }
            }
            b"w:p" if self.in_first_paragraph(depth) => {
                if let Some(FirstContent::Paragraph {
                    inner,
                    properties: ParagraphProperties::Pending,
                    ..
                }) = self
                    .cells
                    .last_mut()
                    .map(|cell| std::mem::replace(&mut cell.first, FirstContent::Done))
                {
                    let properties = format!("<w:pPr>{}</w:pPr>", self.spacing_element());
                    self.edit(inner..inner, properties);
                }
                if let Some(cell) = self.cells.last_mut() {
                    cell.first = FirstContent::Done;
                }
            }
            _ => {}
        }
    }

    /// セルの直接の子。書式なら余白を、最初の中身なら段落かどうかを見る。
    fn cell_child(&mut self, name: &[u8], span: Range<usize>, empty: bool) {
        let Some(cell) = self.cells.last_mut() else {
            return;
        };
        if name == b"w:tcPr" && matches!(cell.properties, CellProperties::Pending) {
            if empty {
                cell.properties = CellProperties::Done;
                self.edit(
                    span,
                    format!("<w:tcPr><w:tcMar>{ZERO_TOP}</w:tcMar></w:tcPr>"),
                );
            } else {
                cell.properties = CellProperties::Open {
                    inner: span.end,
                    margins: false,
                };
            }
            return;
        }
        if !matches!(cell.first, FirstContent::Pending) {
            return;
        }
        if cell.own_zero_top {
            cell.first = FirstContent::Done;
            return;
        }
        let inner = cell.inner;
        let missing_properties = matches!(cell.properties, CellProperties::Pending);
        cell.properties = CellProperties::Done;
        cell.first = match (name, empty) {
            (b"w:p", false) => FirstContent::Paragraph {
                depth: self.names.len(),
                inner: span.end,
                properties: ParagraphProperties::Pending,
            },
            _ => FirstContent::Done,
        };
        if missing_properties {
            self.edit(
                inner..inner,
                format!("<w:tcPr><w:tcMar>{ZERO_TOP}</w:tcMar></w:tcPr>"),
            );
        }
        match (name, empty) {
            (b"w:p", false) => {}
            (b"w:p", true) => {
                let paragraph = format!("<w:p><w:pPr>{}</w:pPr></w:p>", self.spacing_element());
                self.edit(span, paragraph);
            }
            _ => self.unmovable(),
        }
    }

    /// 最初の段落の直接の子。最初の子が書式でなければ書式を補う。
    fn paragraph_child(&mut self, name: &[u8], span: Range<usize>, empty: bool) {
        let Some(FirstContent::Paragraph {
            inner, properties, ..
        }) = self.cells.last_mut().map(|cell| &mut cell.first)
        else {
            return;
        };
        if !matches!(properties, ParagraphProperties::Pending) {
            return;
        }
        let inner = *inner;
        match (name, empty) {
            (b"w:pPr", false) => {
                *properties = ParagraphProperties::Open {
                    inner: span.end,
                    spacing: false,
                };
            }
            (b"w:pPr", true) => {
                *properties = ParagraphProperties::Done;
                let replaced = format!("<w:pPr>{}</w:pPr>", self.spacing_element());
                self.edit(span, replaced);
            }
            _ => {
                *properties = ParagraphProperties::Done;
                let added = format!("<w:pPr>{}</w:pPr>", self.spacing_element());
                self.edit(inner..inner, added);
            }
        }
    }

    /// 最初の段落の `w:spacing` の前の空きに余白を足した開始タグへ置き換える。
    /// 行数での指定（`w:beforeLines`）と自動の前の空き（`w:beforeAutospacing`）は Word で
    /// `w:before` に優先するので、行を変えない。
    fn spacing(
        &mut self,
        tag: &BytesStart,
        span: Range<usize>,
        empty: bool,
    ) -> Result<(), ConvertError> {
        if let Some(FirstContent::Paragraph {
            properties: ParagraphProperties::Open { spacing, .. },
            ..
        }) = self.cells.last_mut().map(|cell| &mut cell.first)
        {
            *spacing = true;
        }
        let top = self.rows.last().map_or(0, |row| row.top);
        let mut before = None;
        let mut attributes = String::new();
        for attribute in tag.attributes() {
            let attribute = attribute.map_err(error)?;
            let key = std::str::from_utf8(attribute.key.as_ref()).map_err(error)?;
            let raw = std::str::from_utf8(&attribute.value).map_err(error)?;
            let value = match key {
                "w:beforeLines" | "w:beforeAutospacing" => {
                    self.unmovable();
                    return Ok(());
                }
                "w:before" => match raw.parse::<u32>() {
                    Ok(value) => {
                        before = Some(value);
                        (value + top).to_string()
                    }
                    Err(_) => {
                        self.unmovable();
                        return Ok(());
                    }
                },
                _ => raw.to_string(),
            };
            attributes.push_str(&format!(r#" {key}="{value}""#));
        }
        if before.is_none() {
            attributes.push_str(&format!(r#" w:before="{top}""#));
        }
        let close = if empty { " />" } else { ">" };
        self.edit(span, format!("<w:spacing{attributes}{close}"));
        Ok(())
    }

    /// 行の表の余白を前の空きにした `w:spacing`。
    fn spacing_element(&self) -> String {
        let top = self.rows.last().map_or(0, |row| row.top);
        format!(r#"<w:spacing w:before="{top}" />"#)
    }

    /// 深さ `depth` の要素が、いちばん内側の開いているセルか。
    fn in_cell(&self, depth: usize) -> bool {
        self.cells.last().is_some_and(|cell| cell.depth == depth)
    }

    /// 深さ `depth` の要素が、いちばん内側のセルの最初の段落か。
    fn in_first_paragraph(&self, depth: usize) -> bool {
        matches!(
            self.cells.last().map(|cell| &cell.first),
            Some(FirstContent::Paragraph { depth: paragraph, .. }) if *paragraph == depth
        )
    }

    /// いちばん内側のセルの書き換えに加える。
    fn edit(&mut self, range: Range<usize>, bytes: String) {
        if let Some(cell) = self.cells.last_mut() {
            cell.edits.push(Edit {
                range,
                bytes: bytes.into_bytes(),
            });
        }
    }

    /// いちばん内側の行を変えないことにする。
    fn unmovable(&mut self) {
        if let Some(row) = self.rows.last_mut() {
            row.movable = false;
        }
    }
}

/// 属性の値（エスケープしたままの文字列）。
fn attribute(tag: &BytesStart, key: &[u8]) -> Result<Option<String>, ConvertError> {
    let Some(attribute) = tag.try_get_attribute(key).map_err(error)? else {
        return Ok(None);
    };
    Ok(Some(
        std::str::from_utf8(&attribute.value)
            .map_err(error)?
            .to_string(),
    ))
}

/// XML を読めなかったときの梱包エラー。
fn error(message: impl std::fmt::Display) -> ConvertError {
    ConvertError::Pack(format!("at-least row margins: {message}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 表の上のセル余白と、行の高さの規則を持つ表の XML を作る。
    fn table(top: u32, rule: &str, cells: &[&str]) -> String {
        format!(
            r#"<w:tbl><w:tblPr><w:tblCellMar><w:top w:w="{top}" w:type="dxa" /><w:left w:w="0" w:type="dxa" /></w:tblCellMar></w:tblPr><w:tblGrid /><w:tr><w:trPr><w:cantSplit /><w:trHeight w:val="352" w:hRule="{rule}" /></w:trPr>{}</w:tr></w:tbl>"#,
            cells.concat()
        )
    }

    /// 書き換えた文書の XML。
    fn applied(document: &str) -> String {
        let mut bytes = document.as_bytes().to_vec();
        apply(&mut bytes).unwrap();
        String::from_utf8(bytes).unwrap()
    }

    /// 上の余白を持たない、前の空き 20 の段落で始まるセル。
    const CELL: &str = r#"<w:tc><w:tcPr><w:tcW w:w="100" w:type="dxa" /><w:tcMar><w:left w:w="0" w:type="dxa" /></w:tcMar><w:vAlign w:val="center" /></w:tcPr><w:p w14:paraId="1"><w:pPr><w:keepNext /><w:spacing w:before="20" w:after="0" w:line="160" w:lineRule="exact" /></w:pPr><w:r><w:t>改</w:t></w:r></w:p><w:p><w:pPr><w:spacing w:before="0" /></w:pPr></w:p></w:tc>"#;
    /// [`CELL`] の上の余白を 0 にし、表の上の余白 60 を段落の前の空きへ足したセル。
    const MOVED: &str = r#"<w:tc><w:tcPr><w:tcW w:w="100" w:type="dxa" /><w:tcMar><w:top w:w="0" w:type="dxa" /><w:left w:w="0" w:type="dxa" /></w:tcMar><w:vAlign w:val="center" /></w:tcPr><w:p w14:paraId="1"><w:pPr><w:keepNext /><w:spacing w:before="80" w:after="0" w:line="160" w:lineRule="exact" /></w:pPr><w:r><w:t>改</w:t></w:r></w:p><w:p><w:pPr><w:spacing w:before="0" /></w:pPr></w:p></w:tc>"#;

    /// 余白を 0 にし、最初の段落の前の空きに足す。後の段落はそのまま。
    #[test]
    fn an_at_least_row_moves_the_top_margin_into_the_first_paragraph() {
        assert_eq!(
            applied(&table(60, "atLeast", &[CELL, CELL])),
            table(60, "atLeast", &[MOVED, MOVED])
        );
    }

    /// 余白・前の空き・段落の書式が無いセルには補い、スキーマの順に並べる。
    #[test]
    fn missing_properties_are_added() {
        let bare = r#"<w:tc><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#;
        let empty = r#"<w:tc><w:tcPr><w:tcW w:w="1" /></w:tcPr><w:p><w:pPr><w:jc w:val="left" /></w:pPr></w:p></w:tc>"#;
        let blank = r#"<w:tc><w:tcPr /><w:p /></w:tc>"#;
        assert_eq!(
            applied(&table(60, "atLeast", &[bare, empty, blank])),
            table(
                60,
                "atLeast",
                &[
                    r#"<w:tc><w:tcPr><w:tcMar><w:top w:w="0" w:type="dxa" /></w:tcMar></w:tcPr><w:p><w:pPr><w:spacing w:before="60" /></w:pPr><w:r><w:t>A</w:t></w:r></w:p></w:tc>"#,
                    r#"<w:tc><w:tcPr><w:tcW w:w="1" /><w:tcMar><w:top w:w="0" w:type="dxa" /></w:tcMar></w:tcPr><w:p><w:pPr><w:spacing w:before="60" /><w:jc w:val="left" /></w:pPr></w:p></w:tc>"#,
                    r#"<w:tc><w:tcPr><w:tcMar><w:top w:w="0" w:type="dxa" /></w:tcMar></w:tcPr><w:p><w:pPr><w:spacing w:before="60" /></w:pPr></w:p></w:tc>"#,
                ]
            )
        );
    }

    /// `exact` の行と、余白の無い表は変えない（LibreOffice も原本の高さで組む）。
    #[test]
    fn exact_rows_and_tables_without_a_top_margin_are_unchanged() {
        for document in [table(60, "exact", &[CELL]), table(0, "atLeast", &[CELL])] {
            assert_eq!(applied(&document), document);
        }
    }

    /// 子表で始まるセルがあると、そのセルの余白は段落へ移せず、残った余白で LibreOffice の
    /// 行は高いままなので、行全体を変えない。子表の行は子表の余白で別に判断する。
    #[test]
    fn a_row_with_a_cell_starting_with_a_table_is_unchanged() {
        let child = table(60, "atLeast", &[CELL]);
        let nested = format!(r#"<w:tc><w:tcPr />{child}<w:p /></w:tc>"#);
        let document = table(60, "atLeast", &[CELL, &nested]);
        let expected_child = table(60, "atLeast", &[MOVED]);
        let expected_nested = format!(r#"<w:tc><w:tcPr />{expected_child}<w:p /></w:tc>"#);
        assert_eq!(
            applied(&document),
            table(60, "atLeast", &[CELL, &expected_nested])
        );
    }

    /// 自分の上の余白が 0 のセルは LibreOffice でも行を高くしないので、そのままにして
    /// ほかのセルだけ移す。
    #[test]
    fn cells_with_their_own_zero_top_margin_stay_as_they_are() {
        let own = r#"<w:tc><w:tcPr><w:tcMar><w:top w:w="0" w:type="dxa" /><w:left w:w="0" w:type="dxa" /></w:tcMar></w:tcPr><w:p><w:pPr><w:spacing w:before="90" /></w:pPr></w:p></w:tc>"#;
        let nested = format!(
            r#"<w:tc><w:tcPr><w:tcMar><w:top w:w="0" w:type="dxa" /></w:tcMar></w:tcPr>{}<w:p /></w:tc>"#,
            table(0, "exact", &[CELL])
        );
        assert_eq!(
            applied(&table(60, "atLeast", &[CELL, own, &nested])),
            table(60, "atLeast", &[MOVED, own, &nested])
        );
    }

    /// 0 でない自分の上の余白を持つセルや、行数で指定した前の空きは、移す量が決まらないので
    /// 変えない。
    #[test]
    fn own_top_margins_and_line_based_spacing_are_left_alone() {
        let own = r#"<w:tc><w:tcPr><w:tcMar><w:top w:w="10" w:type="dxa" /></w:tcMar></w:tcPr><w:p /></w:tc>"#;
        let lines = r#"<w:tc><w:p><w:pPr><w:spacing w:beforeLines="50" /></w:pPr></w:p></w:tc>"#;
        for cell in [own, lines] {
            let document = table(60, "atLeast", &[CELL, cell]);
            assert_eq!(applied(&document), document);
        }
    }

    /// 縦書きのセルでは段落の前の空きが横の向きに働き、上の余白の代わりにならないので、
    /// 縦書きのセルを持つ行は変えない。自動の前の空き（`w:beforeAutospacing`）も `w:before` に優先する。
    #[test]
    fn rows_with_vertical_cells_or_automatic_spacing_are_left_alone() {
        let vertical = r#"<w:tc><w:tcPr><w:textDirection w:val="tbRl" /></w:tcPr><w:p /></w:tc>"#;
        let automatic =
            r#"<w:tc><w:p><w:pPr><w:spacing w:beforeAutospacing="1" /></w:pPr></w:p></w:tc>"#;
        for cell in [vertical, automatic] {
            let document = table(60, "atLeast", &[CELL, cell]);
            assert_eq!(applied(&document), document);
        }
    }

    /// 書き換えは何度掛けても同じ（2 回目はどのセルも自分の上の余白が 0）。
    #[test]
    fn applying_twice_changes_nothing_more() {
        let once = applied(&table(60, "atLeast", &[CELL, CELL]));
        assert_eq!(applied(&once), once);
    }
}
