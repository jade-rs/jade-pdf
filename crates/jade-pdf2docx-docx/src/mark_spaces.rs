//! 約物に接する半角空白を段落から除く。
//!
//! 原本が約物を半角に詰めて前の字に重ねて組んだ所（「。」の後の「）」、「）」の後の「（」）では、
//! PDF の文字抽出が文字片を分け、間に半角空白を生成する（官報 0516 の「含む。 ） （製造加工設」）。
//! 和文の約物は字の枠の中に空きを持つので、約物どうしの間の半角空白は組版上の意味を持たない。
//! 残すと約物の連なりが切れて詰められず、空白の幅の分も行が長くなってセルの中で折り返す。
//! 約物と本文の字の間の空白は、原本が半 em 空けた所のことがある（官報 0745）ので残す。
//! 全角空白（U+3000）は原本の空きなので残す。

/// 段落 XML の `w:t` の中から、約物どうしに挟まれた半角空白（終わりの約物の後か始め括弧の前）を
/// 除く。約物と本文の字の間の空白は原本の空きのことがあるので残す。除く空白が無ければ None。ルビを持つ段落は扱わない。
pub(super) fn without_spaces_at_marks(paragraph: &str) -> Option<String> {
    if paragraph.contains("<w:ruby>") {
        return None;
    }
    // 段落の字（`w:t` の中身の位置と字）。実体参照は和文でない 1 字とみなす。
    let mut chars = Vec::new();
    let mut from = 0;
    while let Some(offset) = super::find_element(&paragraph[from..], "w:t") {
        let start = from + offset;
        // 改行やタブを挟む字は隣り合っていないので、間に和文でない字を置いて分ける。
        let between = &paragraph[from..start];
        if between.contains("<w:br") || between.contains("<w:tab") {
            chars.push((start, 'x'));
        }
        let close = start + paragraph[start..].find('>')?;
        if paragraph.as_bytes()[close - 1] == b'/' {
            from = close + 1;
            continue;
        }
        let body = close + 1;
        let end = body + paragraph[body..].find("</w:t>")?;
        let mut index = body;
        while index < end {
            let ch = paragraph[index..].chars().next()?;
            if ch == '&' {
                chars.push((index, 'x'));
                index += paragraph[index..end].find(';').map_or(1, |semi| semi + 1);
            } else {
                chars.push((index, ch));
                index += ch.len_utf8();
            }
        }
        from = end;
    }
    let mut removed = Vec::new();
    let mut position = 0;
    while position < chars.len() {
        if chars[position].1 != ' ' {
            position += 1;
            continue;
        }
        let run_end = chars[position..]
            .iter()
            .position(|(_, ch)| *ch != ' ')
            .map_or(chars.len(), |offset| position + offset);
        let before = position.checked_sub(1).map(|index| chars[index].1);
        let after = chars.get(run_end).map(|(_, ch)| *ch);
        if let (Some(before), Some(after)) = (before, after)
            && is_mark(before)
            && is_mark(after)
            && (super::is_closing(before) || super::is_opening(after))
        {
            removed.extend(chars[position..run_end].iter().map(|(index, _)| *index));
        }
        position = run_end;
    }
    if removed.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(paragraph.len());
    let mut copied = 0;
    for index in removed {
        out.push_str(&paragraph[copied..index]);
        copied = index + 1;
    }
    out.push_str(&paragraph[copied..]);
    Some(out)
}

/// 始め括弧・終わり括弧・句読点。
fn is_mark(ch: char) -> bool {
    super::is_opening(ch) || super::is_closing(ch)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 文字列を 1 字ずつ別の run にした段落。
    fn paragraph(texts: &[&str]) -> String {
        let runs = texts
            .iter()
            .map(|text| {
                format!(
                    r#"<w:r><w:rPr><w:sz w:val="16" /></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#
                )
            })
            .collect::<String>();
        format!("<w:p><w:pPr /><w:rPr />{runs}</w:p>")
    }

    /// 官報 0516 の表の行は、重ねて組んだ「。）（」の間に生成された空白を run をまたいで除く。
    #[test]
    fn generated_spaces_between_squeezed_marks_are_removed() {
        let source = paragraph(&["野菜作農業", "（きのこ類の栽培を含む。 ", "） （製造加工設"]);
        let expected = paragraph(&["野菜作農業", "（きのこ類の栽培を含む。", "）（製造加工設"]);
        assert_eq!(without_spaces_at_marks(&source), Some(expected));
        let source = paragraph(&["以下同じ。 ", "） ", "をもって生"]);
        let expected = paragraph(&["以下同じ。", "） ", "をもって生"]);
        assert_eq!(without_spaces_at_marks(&source), Some(expected));
    }

    /// 約物に接しない空白、欧文に接する空白、全角空白とルビの段落は変えない。
    #[test]
    fn other_spaces_are_kept() {
        for texts in [
            &["第一条 被用者"][..],
            &["（Solanum melongena L.）"],
            &["含む。）", " Taiwan"],
            &["第一条", "\u{3000}（略）"],
            &["含む。 ", "&amp;）"],
        ] {
            assert_eq!(
                without_spaces_at_marks(&paragraph(texts)),
                None,
                "{texts:?}"
            );
        }
        let ruby = format!(
            "<w:p><w:r><w:ruby></w:ruby></w:r>{}</w:p>",
            paragraph(&["。 ）"])
        );
        assert_eq!(without_spaces_at_marks(&ruby), None);
    }

    /// 約物と本文の字の間の空白は、原本の空きのことがあるので残す（官報 0745 の
    /// 「（17－０－２） 株式会社タクイ」は半 em 空いている）。
    #[test]
    fn spaces_between_a_mark_and_a_letter_are_kept() {
        for texts in [&["（17－０－２） ", "株式会社"][..], &["合計 ", "（注）"]] {
            assert_eq!(
                without_spaces_at_marks(&paragraph(texts)),
                None,
                "{texts:?}"
            );
        }
    }

    /// 改行やタブを挟んだ空白は、約物に続く空白ではないので変えない。
    #[test]
    fn spaces_across_a_break_or_a_tab_are_kept() {
        for between in ["<w:r><w:br /></w:r>", "<w:r><w:tab /></w:r>"] {
            let source = format!(
                "<w:p>{}{between}{}</w:p>",
                paragraph(&["含む。"]),
                paragraph(&[" （注）"])
            );
            assert_eq!(without_spaces_at_marks(&source), None, "{between}");
        }
    }
}
