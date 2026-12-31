//! 原本の字間（Tc）を持つ文字片の前に足した空白を、別の run にする（本文の行の run を直列化するとき）。
//!
//! 行の文字片の間が空いていると、run の先頭に空白を足す（`synthetic_separator`）。足した空白に
//! 原本の字間が付くと空白が広がるので、そうした run は字間を捨てていた。官報の柱の「官　報」は
//! 字間を空けて描いた一つの文字片で、前の「…水曜日」との間に空白が要る。空白を別の run に
//! すれば、文字片の字間を保てる。全角の空きに当たる空白も、原本に無い下線を延ばさないよう分ける。
use super::StructuredTextRun;

/// 足した空白で始まり、原本の字間か、下線と全角の空きを持つ run を、空白だけの run と本文の run に分ける。
/// 分けない run は `None`。
pub(super) fn split(run: &StructuredTextRun) -> Option<(StructuredTextRun, StructuredTextRun)> {
    let style = &run.style;
    let widens = style.separator_ems > 0 && style.underline.is_some();
    let spaced = style.source_spacing.is_some() || style.spread_spacing.is_some();
    if !style.synthetic_separator || !spaced && !widens {
        return None;
    }
    let body = run.text.strip_prefix(' ').filter(|body| !body.is_empty())?;
    // 空白は字の大きさ・書体・色だけを受け継ぐ（下線や原本の位置は本文の run のもの）。
    let separator = StructuredTextRun {
        text: " ".into(),
        style: super::StructuredTextStyle {
            font_weight: run.style.font_weight,
            font_size: run.style.font_size,
            font_name: run.style.font_name.clone(),
            fill_color: run.style.fill_color.clone(),
            synthetic_separator: true,
            separator_ems: run.style.separator_ems,
            ..Default::default()
        },
    };
    let mut body_run = run.clone();
    body_run.text = body.to_string();
    body_run.style.synthetic_separator = false;
    Some((separator, body_run))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StructuredTextStyle;

    fn run(text: &str, spacing: Option<i32>, separator: bool) -> StructuredTextRun {
        StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_size: 12.0,
                underline: Some(jade_pdf2docx_parser::TextUnderline::Single),
                source_spacing: spacing,
                synthetic_separator: separator,
                ..Default::default()
            },
        }
    }

    /// 官報 0485 の柱の「官報」（字間 36pt）。
    #[test]
    fn spaced_run_keeps_its_spacing_after_a_separator() {
        let (separator, body) = split(&run(" 官報", Some(720), true)).unwrap();
        assert_eq!((separator.text.as_str(), body.text.as_str()), (" ", "官報"));
        assert_eq!(separator.style.source_spacing, None);
        assert!(separator.style.synthetic_separator);
        assert!(separator.style.underline.is_none());
        assert_eq!(separator.style.font_size, 12.0);
        assert_eq!(body.style.source_spacing, Some(720));
        assert!(!body.style.synthetic_separator);
        assert!(body.style.underline.is_some());
    }

    /// 傍線の付いた「第四条の四　法第三条の四」（官報 1279）の空きに、下線を延ばさない。
    #[test]
    fn a_full_width_gap_before_an_underlined_run_is_not_underlined() {
        let mut source = run(" 法", None, true);
        source.style.separator_ems = 1;
        let (separator, body) = split(&source).unwrap();
        assert!(separator.style.underline.is_none());
        assert_eq!(crate::fragment_gaps::run_text(&separator), "\u{3000}");
        assert_eq!(body.text, "法");
        assert!(body.style.underline.is_some());
    }

    /// 字間の無い run、空白を足していない run は分けない。
    #[test]
    fn other_runs_are_not_split() {
        assert!(split(&run(" 号", None, true)).is_none());
        assert!(split(&run("官報", Some(720), false)).is_none());
    }
}
