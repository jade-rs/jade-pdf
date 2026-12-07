//! 間に段落の無い二つの表を、Wordとの互換のために別の表として保つ。
//!
//! WordとLibreOfficeは、段落を挟まずに続く二つの`w:tbl`を一つの表につなぐ。つないだ表の列は
//! 後の表の幅と字下げにも合わせて組み直され、前の表のセルが原本より狭くなる（官報 0305 の
//! 二段の本文のセルで、すべての行が二行に折り返す）。

/// 表の間に置く、高さの無い空の段落。
const SEPARATOR: &[u8] = br#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="1" w:lineRule="exact" /><w:rPr><w:sz w:val="2" /><w:szCs w:val="2" /></w:rPr></w:pPr></w:p>"#;
const ADJACENT: &[u8] = b"</w:tbl><w:tbl>";
const TABLE_END: usize = b"</w:tbl>".len();

/// `</w:tbl><w:tbl>` の間に空の段落を挟む。
pub(super) fn separate(document: &mut Vec<u8>) {
    let positions = document
        .windows(ADJACENT.len())
        .enumerate()
        .filter(|(_, bytes)| *bytes == ADJACENT)
        .map(|(index, _)| index + TABLE_END)
        .collect::<Vec<_>>();
    if positions.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(document.len() + positions.len() * SEPARATOR.len());
    let mut start = 0;
    for position in positions {
        out.extend_from_slice(&document[start..position]);
        out.extend_from_slice(SEPARATOR);
        start = position;
    }
    out.extend_from_slice(&document[start..]);
    *document = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_tables_get_an_empty_paragraph_between_them() {
        let mut document =
            b"<w:body><w:tbl>A</w:tbl><w:tbl>B</w:tbl><w:tbl>C</w:tbl><w:p /></w:body>".to_vec();
        separate(&mut document);
        let text = String::from_utf8(document).unwrap();
        let separator = std::str::from_utf8(SEPARATOR).unwrap();
        assert_eq!(
            text,
            format!(
                "<w:body><w:tbl>A</w:tbl>{separator}<w:tbl>B</w:tbl>{separator}<w:tbl>C</w:tbl><w:p /></w:body>"
            )
        );
    }

    #[test]
    fn tables_already_separated_by_a_paragraph_are_unchanged() {
        let original = b"<w:tbl>A</w:tbl><w:p /><w:tbl>B</w:tbl>".to_vec();
        let mut document = original.clone();
        separate(&mut document);
        assert_eq!(document, original);
    }
}
