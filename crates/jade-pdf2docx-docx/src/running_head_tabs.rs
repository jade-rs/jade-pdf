//! 縦長の横書きのページの柱（日付・「官報」・号数・ページ番号）を、原本の横位置のタブで組む。
//!
//! 柱の字片は一つの行にまとめられ、離れた字片の間も半角の空白 1 つになるので、題字・号数・ページ
//! 番号が日付のすぐ後ろへ詰まる（官報 0038・0455）。

use super::*;

/// 柱とみる、用紙の高さに対する下端の割合（この高さより上の行）。
const HEAD_RATIO: f32 = 0.93;
/// タブで置く字片の、前の字片からの空きの下限（字の大きさとの比）。
const MIN_GAP_EM: f32 = 1.2;
/// 半角の字の送りの見積もり（字の大きさとの比。代替フォントの数字の 0.588 より広く取る）。
const HALF_WIDTH_EM: f32 = 0.6;
/// 半角の空白の送りの見積もり（字の大きさとの比。代替フォントで 0.333）。
const SPACE_EM: f32 = 0.35;

/// 柱の行 `line` の離れた字片を、本文の左端 `origin`（pt）からの左そろえのタブで組む。
///
/// 組めた行は左そろえにする（ページ番号が左端にある柱は、中央の行と推定されている。官報 0445）。
/// 柱でない行、字片の位置の分からない行、離れた字片の無い行、前の字がタブの位置を越えそうな行は
/// `None`。
pub(super) fn paragraph(
    line: &mut StructuredTextLine,
    origin: f32,
    (page_width, page_height): (f32, f32),
) -> Option<Paragraph> {
    if page_width > page_height {
        return None;
    }
    let bounds = line
        .runs
        .iter()
        .map(|run| run.style.source_rect.or(run.style.source_bounds))
        .collect::<Option<Vec<_>>>()?;
    if bounds.iter().any(|b| b.y0 < HEAD_RATIO * page_height)
        || line.runs.iter().any(|run| run.style.ruby.is_some())
    {
        return None;
    }
    let mut runs = line.runs.clone();
    let mut stops = vec![None; runs.len()];
    let mut cursor = bounds.first()?.x0;
    for index in 0..runs.len() {
        let em = runs[index].style.font_size;
        if index > 0 && bounds[index].x0 - bounds[index - 1].x1 >= MIN_GAP_EM * em {
            let previous = &mut runs[index - 1];
            let end = previous.text.trim_end().len();
            cursor -= estimated_width(&previous.text[end..], previous.style.font_size);
            previous.text.truncate(end);
            if cursor + 1.0 > bounds[index].x0 {
                return None;
            }
            stops[index] = Some(pdf_points_to_twips(bounds[index].x0 - origin)?);
            cursor = bounds[index].x0;
            runs[index].text = runs[index].text.trim_start().to_owned();
            runs[index].style.synthetic_separator = false;
            runs[index].style.separator_ems = 0;
        }
        cursor += estimated_width(&runs[index].text, em);
    }
    if stops.iter().all(Option::is_none) || cursor > page_width {
        return None;
    }
    line.alignment = ParagraphAlignment::Left;
    Some(
        runs.iter()
            .zip(stops)
            .fold(Paragraph::new(), |paragraph, (run, stop)| {
                let paragraph = match stop {
                    Some(position) => source_cell_tab_stops::add_tab(
                        paragraph,
                        position,
                        docx_rs::TabValueType::Left,
                    ),
                    None => paragraph,
                };
                paragraph.add_run(docx_run_from_structured_run(run))
            }),
    )
}

/// 大きさ `size` の `text` を組む幅の見積もり（pt）。
fn estimated_width(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|ch| match ch {
            ' ' => SPACE_EM,
            _ if ch.is_ascii() => HALF_WIDTH_EM,
            _ => 1.0,
        })
        .sum::<f32>()
        * size
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 柱の字片。
    fn run(text: &str, x0: f32, x1: f32, size: f32) -> StructuredTextRun {
        StructuredTextRun {
            text: text.into(),
            style: StructuredTextStyle {
                font_size: size,
                source_rect: Some(ParsedBounds {
                    x0,
                    y0: 789.0,
                    x1,
                    y1: 799.0,
                }),
                ..Default::default()
            },
        }
    }

    /// 官報 0038 の柱の行。
    fn head(runs: Vec<StructuredTextRun>) -> StructuredTextLine {
        StructuredTextLine {
            top_y: 799.0,
            left_x: 88.0,
            right_x: 557.0,
            alignment: ParagraphAlignment::Center,
            text: runs.iter().map(|run| run.text.as_str()).collect(),
            runs,
            tab_baseline: None,
            algorithm_marker_baseline: None,
            split_from_row: false,
        }
    }

    /// 離れた字片は原本の横位置のタブで置き、近い字片はタブを入れずに続ける。
    #[test]
    fn distant_pieces_of_the_running_head_keep_their_source_positions() {
        let mut line = head(vec![
            run("令和 ", 87.9, 106.7, 10.0),
            run("8 ", 110.0, 120.0, 10.0),
            run("年 ", 122.5, 132.5, 10.0),
            run("官", 264.0, 276.0, 12.0),
            run("　　　報 ", 312.0, 324.0, 12.0),
            run("(号外第 ", 392.5, 427.5, 10.0),
            run("240", 527.0, 556.0, 10.0),
        ]);
        let paragraph = paragraph(&mut line, 38.0, (595.0, 842.0)).expect("柱の行");
        let positions = paragraph
            .property
            .tabs
            .iter()
            .filter_map(|tab| tab.pos)
            .collect::<Vec<_>>();
        assert_eq!(line.alignment, ParagraphAlignment::Left);
        assert_eq!(positions, [4520, 5480, 7090, 9780]);
        // 題字は一段落のまま、本文の行（柱より下）は対象にしない。
        let mut body = line.clone();
        for run in &mut body.runs {
            run.style.source_rect.as_mut().unwrap().y0 = 700.0;
        }
        assert!(super::paragraph(&mut body, 38.0, (595.0, 842.0)).is_none());
    }

    /// 前の字がタブの位置を越えそうな行は、次の既定のタブへ飛ぶので組まない。
    #[test]
    fn a_piece_that_would_overrun_the_tab_keeps_the_plain_line() {
        let mut line = head(vec![
            run("とても長い前の字片の文字列", 88.0, 110.0, 10.0),
            run("官", 125.0, 137.0, 12.0),
        ]);
        assert!(paragraph(&mut line, 38.0, (595.0, 842.0)).is_none());
    }
}
