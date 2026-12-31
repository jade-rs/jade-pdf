//! 官報の欧文書体（モリサワの MF 系）の字を、横倍率を付けた Times で組む。
//!
//! MFRoman は埋め込まれず、市販の環境に同名の書体も無い。名前のまま出すと既定のゴシックなどに
//! 置き換わる（官報 0898 の URL）。字形は Times に近く、送りだけが約 1.11 倍なので、横倍率でそろえる。
use super::StructuredTextRun;

/// Times の字を MFRoman の送りにそろえる横倍率（percent）。小文字の n は 0.558em、Times は 0.5em。
pub(super) const STRETCH: i32 = 111;
/// 欧文の字の送りの下限（em）。原本の幅がこれより狭い文字片は、別の組み方の字とみて置き換えない。
const MIN_ADVANCE_EMS: f32 = 0.3;

/// 書体の太字と斜体。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Face {
    /// 太字か。
    pub(super) bold: bool,
    /// 斜体か。
    pub(super) italic: bool,
}

/// 書体名 `name`（部分集合の接頭辞と CMap 名を除いて照合する）が官報の欧文書体なら、その書体。
fn face(name: &str) -> Option<Face> {
    let name = name.split_once('+').map_or(name, |(_, name)| name).trim();
    let name = name
        .strip_suffix("-Identity-H")
        .or_else(|| name.strip_suffix("-Identity-V"))
        .unwrap_or(name);
    let (bold, italic) = match name {
        "MFRoman" => (false, false),
        "MFRomanBold" => (true, false),
        "MFItalic" => (false, true),
        _ => return None,
    };
    Some(Face { bold, italic })
}

/// Times で組む欧文の run なら、その書体。英数字の無い run、埋め込んだ書体の run、縦中横の run、
/// 原本の幅が欧文の送りに合わない run は `None`。縦中横は 1 字分の幅に縮めて組むので、書体と横倍率を
/// 変えると字が切れる（官報 0775 の「(xviii)」）。
pub(super) fn substitute(run: &StructuredTextRun) -> Option<Face> {
    let style = &run.style;
    if style.font_embedded
        || crate::vertical_punctuation::has_tate_chu_yoko(&run.text)
        || !run.text.bytes().any(|byte| byte.is_ascii_alphanumeric())
    {
        return None;
    }
    let face = face(style.font_name.as_deref()?)?;
    let too_narrow = style.source_bounds.is_some_and(|bounds| {
        let horizontal = bounds.y1 - bounds.y0 <= 1.5 * style.font_size;
        let minimum = MIN_ADVANCE_EMS * style.font_size * run.text.chars().count() as f32;
        horizontal && bounds.x1 - bounds.x0 < minimum
    });
    (!too_narrow).then_some(face)
}

/// 横倍率を付けてよい run か。欄の間を空ける全角の空白を含む run に付けると、空白も広がって後ろの欄の字が
/// 行から溢れる（官報 0077 の「IKO　　…」）。
pub(super) fn stretches(run: &StructuredTextRun) -> bool {
    run.text.is_ascii()
}

#[cfg(test)]
mod tests {
    use super::*;
    use docx_rs::BuildXML;

    /// 書体名の部分集合の接頭辞と、後ろに付く CMap 名は除いて照合する。
    #[test]
    fn faces_are_matched_without_prefix_and_cmap() {
        for name in ["MFRoman", "ABCDEF+MFRoman", "MFRoman-Identity-H"] {
            assert!(face(name).is_some_and(|face| !face.bold && !face.italic));
        }
        assert!(face("MFRomanBold").unwrap().bold);
        assert!(face("MFItalic").unwrap().italic);
        assert!(face("MFRomanSans").is_none());
        assert!(face("MFMingRailwayNum").is_none());
    }

    /// 官報 0898 の URL は、原本の送りにそろえた Times で出す。
    #[test]
    fn a_gazette_roman_run_keeps_its_source_width() {
        let run = StructuredTextRun {
            text: "https://example.com/".into(),
            style: crate::StructuredTextStyle {
                font_name: Some("MFRoman".into()),
                font_size: 8.,
                ..Default::default()
            },
        };
        let xml = String::from_utf8(crate::docx_run_from_structured_run(&run).build()).unwrap();
        assert!(xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
        assert!(xml.contains(r#"<w:w w:val="111" />"#), "{xml}");
        let padded = StructuredTextRun {
            text: "IKO\u{3000}\u{3000}".into(),
            ..run.clone()
        };
        let xml = String::from_utf8(crate::docx_run_from_structured_run(&padded).build()).unwrap();
        assert!(xml.contains(r#"w:ascii="Times New Roman""#), "{xml}");
        assert!(!xml.contains("<w:w "), "{xml}");
        let upright = StructuredTextRun {
            text: crate::vertical_punctuation::mark_tate_chu_yoko("(xviii)"),
            ..run
        };
        assert!(substitute(&upright).is_none());
    }
}
