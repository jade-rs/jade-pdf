//! 文字・書式・寸法のXML byte列を保ち、一意な先頭行のtrPrへだけ属性を挿入する。
use super::{Plan, key};
use crate::ConvertError;
use quick_xml::{Reader, events::Event};

/// 元XMLの一範囲を置換する、閉じた変更。
#[derive(Clone)]
struct Edit {
    /// 変更開始byte位置。
    start: usize,
    /// 変更終了byte位置。挿入ではstartと同じ。
    end: usize,
    /// tblHeaderを含む新しい範囲。
    bytes: Vec<u8>,
}

/// 一つの表の最初の直下行を、入れ子表とは分けて読む状態。
#[derive(Default)]
struct Frame {
    /// 直下の行数。
    rows: usize,
    /// 現在が最初の行の内部か。
    first: bool,
    /// 最初の行のセルが開いているか。
    cell: bool,
    /// 現在が可視文字のw:t内か。
    text: bool,
    /// セル順の全文字。
    cells: Vec<String>,
    /// 書式を保って挿入できるtrPrの変更。
    edit: Option<Edit>,
    /// trPrの個数。重複時は対応させない。
    properties: usize,
    /// この先頭行に既にtblHeaderがあるか。
    already: bool,
    /// 先頭行の入れ子表を平坦なセルへ読み替えない。
    nested: bool,
}

/// 一つの先頭行の照合値と、その一箇所だけの変更。
struct Candidate {
    /// Word XMLから取得したセル順の照合値。
    texts: Vec<String>,
    /// 曖昧・指定済みの行には変更を用意しない。
    edit: Option<Edit>,
}

/// 元XMLを公開前に全て検査するための梱包エラー。
fn error(value: impl std::fmt::Display) -> ConvertError {
    ConvertError::Pack(format!("source table headers: {value}"))
}

/// 全表の先頭行を読み、本文文字に似たタグや入れ子表を照合へ混ぜない。
fn candidates(document: &[u8]) -> Result<Vec<Candidate>, ConvertError> {
    let mut reader = Reader::from_reader(document);
    let mut frames: Vec<Frame> = Vec::new();
    let mut output = Vec::new();
    loop {
        let start = usize::try_from(reader.buffer_position()).map_err(error)?;
        let event = reader.read_event().map_err(error)?;
        let end = usize::try_from(reader.buffer_position()).map_err(error)?;
        match event {
            Event::Start(tag) if tag.name().as_ref() == b"w:tbl" => {
                if let Some(parent) = frames.last_mut() {
                    parent.nested |= parent.first;
                }
                frames.push(Frame::default());
            }
            Event::End(tag) if tag.name().as_ref() == b"w:tbl" => {
                let frame = frames.pop().ok_or_else(|| error("unmatched table"))?;
                let edit = (!frame.already && !frame.nested && frame.properties == 1)
                    .then_some(frame.edit)
                    .flatten();
                output.push(Candidate {
                    texts: frame.cells.iter().map(|text| key(text)).collect(),
                    edit,
                });
            }
            Event::Start(tag) => {
                let Some(frame) = frames.last_mut() else {
                    continue;
                };
                match tag.name().as_ref() {
                    b"w:tr" => {
                        frame.rows += 1;
                        frame.first = frame.rows == 1;
                    }
                    b"w:tc" if frame.first => {
                        frame.cells.push(String::new());
                        frame.cell = true;
                    }
                    b"w:t" if frame.first && frame.cell => frame.text = true,
                    b"w:trPr" if frame.first => frame.properties += 1,
                    b"w:tblHeader" if frame.first => frame.already = true,
                    _ => {}
                }
            }
            Event::Empty(tag) => {
                let Some(frame) = frames.last_mut() else {
                    continue;
                };
                match tag.name().as_ref() {
                    b"w:trPr" if frame.first => {
                        frame.properties += 1;
                        let raw = &document[start..end];
                        let slash = raw
                            .iter()
                            .rposition(|b| *b == b'/')
                            .ok_or_else(|| error("invalid empty row properties"))?;
                        let mut bytes = raw[..slash].to_vec();
                        bytes.extend_from_slice(b"><w:tblHeader /></w:trPr>");
                        frame.edit = Some(Edit { start, end, bytes });
                    }
                    b"w:tblHeader" if frame.first => frame.already = true,
                    b"w:tc" if frame.first => frame.cells.push(String::new()),
                    b"w:tr" => {
                        frame.rows += 1;
                        frame.first = false;
                    }
                    _ => {}
                }
            }
            Event::End(tag) => {
                let Some(frame) = frames.last_mut() else {
                    continue;
                };
                match tag.name().as_ref() {
                    b"w:trPr" if frame.first => {
                        frame.edit = Some(Edit {
                            start,
                            end: start,
                            bytes: b"<w:tblHeader />".to_vec(),
                        })
                    }
                    b"w:t" => frame.text = false,
                    b"w:tc" => frame.cell = false,
                    b"w:tr" => frame.first = false,
                    _ => {}
                }
            }
            Event::Text(text) => {
                if let Some(frame) = frames
                    .last_mut()
                    .filter(|frame| frame.first && frame.cell && frame.text)
                {
                    frame
                        .cells
                        .last_mut()
                        .ok_or_else(|| error("missing cell"))?
                        .push_str(&text.decode().map_err(error)?);
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(frame) = frames
                    .last_mut()
                    .filter(|frame| frame.first && frame.cell && frame.text)
                {
                    let text = frame
                        .cells
                        .last_mut()
                        .ok_or_else(|| error("missing cell"))?;
                    if let Some(ch) = reference.resolve_char_ref().map_err(error)? {
                        text.push(ch);
                    } else {
                        let name = reference.decode().map_err(error)?;
                        text.push_str(match name.as_ref() {
                            "amp" => "&",
                            "lt" => "<",
                            "gt" => ">",
                            "apos" => "'",
                            "quot" => "\"",
                            _ => return Err(error("unknown text entity")),
                        });
                    }
                }
            }
            Event::CData(text) => {
                if let Some(frame) = frames
                    .last_mut()
                    .filter(|frame| frame.first && frame.cell && frame.text)
                {
                    frame
                        .cells
                        .last_mut()
                        .ok_or_else(|| error("missing cell"))?
                        .push_str(std::str::from_utf8(&text).map_err(error)?);
                }
            }
            Event::Eof => {
                if !frames.is_empty() {
                    return Err(error("unterminated table"));
                }
                return Ok(output);
            }
            _ => {}
        }
    }
}

/// 同じ先頭行が他にもあれば挿入せず、変更が確定するまで元のbyte列を保つ。
pub(super) fn apply(document: &mut Vec<u8>, plans: &[Plan]) -> Result<(), ConvertError> {
    if plans.is_empty() {
        return Ok(());
    }
    let candidates = candidates(document)?;
    let mut edits = Vec::new();
    for plan in plans {
        let mut selected = candidates
            .iter()
            .filter(|candidate| candidate.texts == plan.texts);
        let Some(candidate) = selected.next() else {
            continue;
        };
        if selected.next().is_none()
            && let Some(edit) = &candidate.edit
        {
            edits.push(edit.clone());
        }
    }
    if edits.is_empty() {
        return Ok(());
    }
    edits.sort_unstable_by_key(|edit| edit.start);
    edits.dedup_by_key(|edit| edit.start);
    let mut output = Vec::with_capacity(document.len());
    let mut cursor = 0;
    for edit in edits {
        if edit.start < cursor || edit.end > document.len() {
            return Err(error("overlapping changes"));
        }
        output.extend_from_slice(&document[cursor..edit.start]);
        output.extend_from_slice(&edit.bytes);
        cursor = edit.end;
    }
    output.extend_from_slice(&document[cursor..]);
    *document = output;
    Ok(())
}
