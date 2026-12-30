//! 原本の位置に置いた枠の行（`w:framePr`）の中のルビに、字の行の位置を変えずに場所を空ける。
//!
//! ルビのある行の高さを最小の高さ（`atLeast`）にすると、読みの分だけ行が下へ伸びる。表のセルや
//! 本文の流れでは続く行も下がるが、枠の行は上端の位置が決まっているので、親文字の行だけが下がり、
//! 次の行の枠の字と重なって読めない（官報 0318・0800・0840・0982）。枠の行は固定の高さ
//! （`exact`）のまま上へ広げる。固定の高さの行の字の位置は行の高さの [`BASELINE_PERCENT`] に
//! 決まるので、枠の上端を同じ割合だけ上げれば、親文字は原本の位置に残る。

/// 固定の高さの行で、行の上端から字の基線までの割合（%）。
const BASELINE_PERCENT: u32 = 80;
/// 読みのために足す高さの、元の行の高さに対する割合（%）。読みの基線は親文字の約 1.6 字上、
/// 読みの字の高さは親文字の半分。
const READING_PERCENT: u32 = 150;

/// 要素 `xml` の最初の `tag` の属性 `name` の、値の範囲と値。
fn number(xml: &str, tag: &str, name: &str) -> Option<(std::ops::Range<usize>, u32)> {
    let start = xml.find(tag)?;
    let end = start + xml[start..].find('>')?;
    let key = format!(" {name}=\"");
    let from = start + xml[start..end].find(&key)? + key.len();
    let to = from + xml[from..end].find('"')?;
    Some((from..to, xml[from..to].parse().ok()?))
}

/// ルビを含む枠の行の段落なら、固定の高さのまま読みの分だけ上へ広げた段落を返す。
pub(crate) fn expand_upward(paragraph: &str) -> Option<String> {
    if !paragraph.contains("<w:ruby>")
        || !paragraph.contains(r#"w:vAnchor="page""#)
        || !paragraph.contains(r#"w:lineRule="exact""#)
    {
        return None;
    }
    let (_, line) = number(paragraph, "<w:spacing w:before", "w:line")?;
    let (_, top) = number(paragraph, "<w:framePr", "w:y")?;
    // 紙の上端より上へは広げない。
    let extra = (line * READING_PERCENT / 100).min(top * 100 / BASELINE_PERCENT);
    let mut out = paragraph.to_string();
    for (tag, name, value) in [
        ("<w:spacing w:before", "w:line", line + extra),
        ("<w:framePr", "w:y", top - extra * BASELINE_PERCENT / 100),
    ] {
        let (range, _) = number(&out, tag, name)?;
        out.replace_range(range, &value.to_string());
    }
    if let Some((range, height)) = number(&out, "<w:framePr", "w:h") {
        out.replace_range(range, &(height + extra).to_string());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 枠の行は、固定の高さのまま上へ広がり、字の基線（上端から行の高さの 8 割）は動かない
    /// （官報 0840 の「排泄物」の行）。
    #[test]
    fn a_framed_ruby_line_grows_upward_around_its_baseline() {
        let paragraph = concat!(
            r#"<w:p w14:paraId="3"><w:pPr><w:framePr w:wrap="none" w:hRule="exact" "#,
            r#"w:hAnchor="page" w:vAnchor="page" w:x="2145" w:y="1309" w:w="6720" w:h="160" />"#,
            r#"<w:spacing w:before="0" w:after="0" w:line="160" w:lineRule="exact" /></w:pPr>"#,
            r#"<w:r><w:rPr><w:spacing w:val="-19" /></w:rPr><w:ruby></w:ruby></w:r></w:p>"#,
        );
        let mut document = paragraph.as_bytes().to_vec();
        crate::ruby::loosen_ruby_lines(&mut document);
        let out = String::from_utf8(document).unwrap();
        assert!(out.contains(r#"w:line="400" w:lineRule="exact""#), "{out}");
        assert!(out.contains(r#"w:y="1117" w:w="6720" w:h="400""#), "{out}");
        assert_eq!(1309 + 160 * 8 / 10, 1117 + 400 * 8 / 10);
        // 枠でない段落は、行の高さを読みの分だけ下へ伸ばす。
        let flowing = paragraph.replace(r#" w:vAnchor="page""#, "");
        let mut document = flowing.into_bytes();
        crate::ruby::loosen_ruby_lines(&mut document);
        let out = String::from_utf8(document).unwrap();
        assert!(
            out.contains(r#"w:line="160" w:lineRule="atLeast""#),
            "{out}"
        );
    }
}
