//! 縦長の横書きのページの柱（日付・「官報」・号数・ページ番号）を、原本の横位置のタブで組む。
//!
//! 柱の字片は一つの行にまとめられ、離れた字片の間も半角の空白 1 つになるので、題字・号数・ページ
//! 番号が日付のすぐ後ろへ詰まる（官報 0038・0455）。曜日のある柱の数字は、原本では全角に近い送りの
//! 太い字だが、代替フォントでは 0.588em なので、数字の後ろの字が 1 つの数字ごとに 5pt ほど左へずれる
//! （官報 0642 の曜日で 29pt）。空きの狭い字片も、ずれる所はタブで原本の位置に戻す。

use super::*;

/// 柱とみる、用紙の高さに対する下端の割合（この高さより上の行）。
pub(super) const HEAD_RATIO: f32 = 0.93;
/// タブで置く字片の、前の字片からの空きの下限（字の大きさとの比）。
const MIN_GAP_EM: f32 = 1.2;
/// 半角の字の送りの見積もり（字の大きさとの比。代替フォントの数字の 0.588 より広く取る）。
const HALF_WIDTH_EM: f32 = 0.6;
/// 曜日のある柱で、タブで戻すずれの下限（pt）。
const MAX_DRIFT_PT: f32 = 1.5;
/// 代替フォント（ヒラギノ明朝）の数字の送り（字の大きさとの比）。
const DIGIT_EM: f32 = 0.588;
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
    tabbed(line, origin, page_width)
}

/// 縦書きのページの、header に置く柱の行 `line` を、本文の左端 `origin`（pt）からのタブで組む。
/// 曜日の無い行は柱とみない。
pub(super) fn header_paragraph(
    line: &mut StructuredTextLine,
    origin: f32,
    page_width: f32,
) -> Option<Paragraph> {
    if !line.text.contains('曜') || line.runs.iter().any(|run| run.style.ruby.is_some()) {
        return None;
    }
    tabbed(line, origin, page_width)
}

/// 行 `line` の離れた字片と、曜日のある柱のずれる字片を、原本の横位置のタブで組む。
fn tabbed(line: &mut StructuredTextLine, origin: f32, page_width: f32) -> Option<Paragraph> {
    let bounds = line
        .runs
        .iter()
        .map(|run| run.style.source_rect.or(run.style.source_bounds))
        .collect::<Option<Vec<_>>>()?;
    let dated = line.text.contains('曜');
    let mut runs = line.runs.clone();
    let mut stops = vec![None; runs.len()];
    let mut cursor = bounds.first()?.x0;
    let mut has_distant_piece = false;
    for index in 0..runs.len() {
        let em = runs[index].style.font_size;
        if index > 0 {
            let previous = &runs[index - 1];
            let end = previous.text.trim_end().len();
            let reached = cursor - estimated_width(&previous.text[end..], previous.style.font_size);
            let distant =
                bounds[index].x0 - drawn_end(previous, &bounds[index - 1]) >= MIN_GAP_EM * em;
            if distant && reached + 1.0 > bounds[index].x0 {
                return None;
            }
            has_distant_piece |= distant;
            // 細い数字は、原本の太い数字の送りの中央に置く。
            let inset = digit_room(&runs[index], &bounds[index])
                .filter(|_| dated)
                .map_or(0., |room| room / 2.);
            if distant || (dated && bounds[index].x0 + inset - reached > MAX_DRIFT_PT) {
                runs[index - 1].text.truncate(end);
                stops[index] = Some(pdf_points_to_twips(bounds[index].x0 + inset - origin)?);
                cursor = bounds[index].x0;
                let run = &mut runs[index];
                run.text = run.text.trim_start().to_owned();
                run.style.synthetic_separator = false;
                run.style.separator_ems = 0;
            }
        }
        if dated
            && !runs[index].style.synthetic_separator
            && let Some(room) = digit_room(&runs[index], &bounds[index])
        {
            if runs[index].text.trim_end().len() > 1 {
                runs[index].style.source_spacing = pdf_points_to_indent_twips(room);
            }
            cursor = drawn_end(&runs[index], &bounds[index]);
        } else {
            cursor += estimated_width(&runs[index].text, em);
        }
    }
    if !has_distant_piece || cursor > page_width {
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

/// 字片 `run` の、末尾の全角の空白を除いた右端（pt）。縦書きのページの字片の範囲 `bounds` は、
/// 空白の分を含む（官報 1224）。
fn drawn_end(run: &StructuredTextRun, bounds: &ParsedBounds) -> f32 {
    let spaces = run.text.chars().rev().take_while(|ch| *ch == '\u{3000}');
    bounds.x1 - spaces.count() as f32 * run.style.font_size
}

/// 数字だけの字片 `run` の、原本の範囲 `bounds` での一字の送りから代替フォントの数字の送りを引いた
/// 余り（pt）。余りの無い字片と、原本の字間を持つ字片は `None`。
fn digit_room(run: &StructuredTextRun, bounds: &ParsedBounds) -> Option<f32> {
    let digits = run.text.trim();
    if digits.is_empty()
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
        || run.style.source_spacing.is_some()
    {
        return None;
    }
    let advance = (drawn_end(run, bounds) - bounds.x0) / digits.len() as f32;
    Some(advance - DIGIT_EM * run.style.font_size).filter(|room| *room > 0.)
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

    /// 数字を一つずつ別の字片にした、官報 1326 の柱の行。
    fn dated_head() -> StructuredTextLine {
        head(vec![
            run("令和 ", 87.5, 107.5, 10.0),
            run("8 ", 110.0, 120.0, 10.0),
            run("年 ", 122.5, 132.5, 10.0),
            run("16 ", 160.0, 180.0, 10.0),
            run("日　", 182.5, 192.5, 10.0),
            run("水", 202.5, 212.5, 10.0),
            run("曜", 212.5, 222.5, 10.0),
            run("日　　　　", 222.5, 232.5, 10.0),
            run("官", 267.5, 279.5, 12.0),
        ])
    }

    /// 段落のタブの位置（twips）。
    fn positions(paragraph: &Paragraph) -> Vec<usize> {
        paragraph
            .property
            .tabs
            .iter()
            .filter_map(|tab| tab.pos)
            .collect()
    }

    /// 曜日のある柱は、数字の後ろの字と 1 字空けた曜日も原本の位置に置き、続けて描いた字の間には
    /// タブを入れない。
    #[test]
    fn the_weekday_keeps_its_source_position_after_narrow_digits() {
        let mut line = dated_head();
        let paragraph = paragraph(&mut line, 0.0, (595.0, 842.0)).expect("柱の行");
        assert_eq!(positions(&paragraph), [2241, 2450, 3241, 3650, 4050, 5350]);
    }

    /// 縦書きのページの header の柱も、中央そろえをやめてタブで置く。曜日の無い行は変えない。
    #[test]
    fn the_head_of_a_vertical_page_is_placed_with_tabs_too() {
        let mut line = dated_head();
        // 字片の範囲は末尾の空白を含む。
        line.runs[7].style.source_rect.as_mut().unwrap().x1 = 267.5;
        let paragraph = header_paragraph(&mut line, 40.0, 595.0).expect("柱の行");
        assert_eq!(line.alignment, ParagraphAlignment::Left);
        assert_eq!(positions(&paragraph).last(), Some(&4550));
        let mut plain = head(vec![
            run("目", 100.0, 110.0, 10.0),
            run("次", 200.0, 210.0, 10.0),
        ]);
        assert!(header_paragraph(&mut plain, 40.0, 595.0).is_none());
    }

    /// 数字は原本の送りに広げ、一字の送りの中央に置く。末尾の全角の空白の分は広げず、次の字のタブを越えない（官報 0895）。
    #[test]
    fn digits_keep_the_source_pitch_without_their_trailing_spaces() {
        let mut line = head(vec![
            run("121　　", 37.5, 87.5, 10.0),
            run("令和", 87.5, 107.5, 10.0),
            run("金曜日", 202.5, 232.5, 10.0),
        ]);
        let xml = {
            use docx_rs::BuildXML;
            let paragraph = header_paragraph(&mut line, 0.0, 595.0).expect("柱の行");
            String::from_utf8(paragraph.build()).unwrap()
        };
        assert!(xml.contains(r#"<w:spacing w:val="82" />"#), "{xml}");
        assert!(xml.contains(r#"w:pos="1750""#), "{xml}");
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
