//! 表のセルの 1 段落の中で、原本の次の行から始まる run を見分ける。
//!
//! セルの段落は原本の複数の行をつなぐことがある（官報 0215 の「法人税、住民税及び／事業税」、
//! 1260 の「Non‑Current Liabilities／Deferred Credits (Deferr‑／ed Income…」）。つないだ
//! 段落を描画側の折り返しに任せると、行の終わりの余裕（`native_table_text::with_line_end_slack`）で
//! 原本の 1 行目より多くの字が 1 行目に入ってセルの端で切れたり、代わりの字体の広い字で原本より
//! 多くの行に折り返して行の高さの外へ隠れたりする。原本の行の変わり目で改行する。

use crate::StructuredTextRun;

/// `after` が `before` と高さで重ならず、`before` の右端より左から始まる（原本で次の行へ
/// 折り返している）とき真。原本の矩形を持たない run は判断できないので偽。
pub(crate) fn starts_source_line(before: &StructuredTextRun, after: &StructuredTextRun) -> bool {
    let (Some(before), Some(after)) = (before.style.source_rect, after.style.source_rect) else {
        return false;
    };
    let overlap = before.y1.min(after.y1) - before.y0.max(after.y0);
    overlap <= 0.0 && after.x0 < before.x1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StructuredTextStyle;
    use jade_pdf2docx_parser::ParsedBounds;

    /// 原本の矩形 `(x0, y0, x1, y1)` を持つ run を作る。
    fn run(text: &str, rect: Option<(f32, f32, f32, f32)>) -> StructuredTextRun {
        StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                source_rect: rect.map(|(x0, y0, x1, y1)| ParsedBounds { x0, y0, x1, y1 }),
                ..StructuredTextStyle::default()
            },
        }
    }

    /// 官報 0215：「法人税、住民税及び」の下の行の「事業税」は、原本で折り返した行。
    #[test]
    fn a_run_on_the_next_source_line_starts_a_line() {
        let first = run(
            "法人税、住民税及び",
            Some((442.83, 82.818, 498.4272, 88.518)),
        );
        let next = run("事業税 ", Some((442.734, 76.842, 460.7424, 82.344)));
        assert!(starts_source_line(&first, &next));
    }

    /// 同じ行で右へ続く run と、矩形の無い run は行の始まりとみない。
    #[test]
    fn runs_continuing_on_one_line_do_not_start_a_line() {
        let degrees = run("北緯35度", Some((100.0, 80.0, 140.0, 88.0)));
        let minutes = run("12分", Some((140.5, 80.2, 160.0, 88.0)));
        assert!(!starts_source_line(&degrees, &minutes));
        assert!(!starts_source_line(&run("事業", None), &run("税", None)));
    }
}
