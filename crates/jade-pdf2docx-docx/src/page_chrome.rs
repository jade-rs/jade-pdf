//! 反復見出しを文字列だけで統合せず、書式と各ページの出現位置を保持する。
use super::*;
use docx_rs::BuildXML;

/// 各原本ページから実際に移すheader/footerの一覧。
#[derive(Default)]
pub(super) struct Plan {
    /// ページ番号ごとの移動対象行。
    pages: BTreeMap<usize, RepeatedPageChrome>,
    /// 検出されないページ用の空の設定。
    empty: RepeatedPageChrome,
}

impl Plan {
    /// 移した後に、文字のある行がどのページにも残らないか判定する。
    pub(super) fn takes_all_text(&self, pages: &[StructuredTextPage]) -> bool {
        let has_text = |pages: &[StructuredTextPage]| {
            pages
                .iter()
                .any(|page| page.lines.iter().any(|line| !line.text.trim().is_empty()))
        };
        // 見出しへ移すのは各ページで数行だけなので、長いページがあれば複製せずに判定できる。
        pages.iter().all(|page| page.lines.len() <= 8)
            && has_text(pages)
            && !has_text(&remove(pages.to_vec(), self))
    }

    /// 指定ページだけの見出しを返す。
    pub(super) fn page(&self, page: usize) -> &RepeatedPageChrome {
        self.pages.get(&page).unwrap_or(&self.empty)
    }

    /// 全ページが同じWord見出しと端からの距離を共有できるか判定する。
    pub(super) fn is_uniform(&self) -> bool {
        if self
            .pages
            .values()
            .any(|chrome| chrome.tabbed_footer.is_some())
        {
            return false;
        }
        let mut keys = self.pages.values().map(|chrome| {
            (
                chrome.clear_header,
                chrome.clear_footer,
                chrome.source_footer_spacing,
                output_key(chrome),
            )
        });
        let first = keys.next();
        keys.all(|key| Some(key) == first)
    }
}

/// 反復する下段左側の行と一緒に、検証済みの二段フッターを構成する。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TabbedFooter {
    /// 同じ左端にある一段上の注記。
    notice: RepeatedPageChromeLine,
    /// 元の右側に置く各ページ固有の番号文字列。
    number: StructuredTextLine,
    /// 原本の行頭間隔。
    pitch: i32,
    /// 下段右側の原本の開始座標。
    number_x: i32,
}

impl TabbedFooter {
    /// 原本の二段と下段の横位置を、Wordで編集できる段落とタブへ変換する。
    pub(super) fn build(
        &self,
        prefix: &RepeatedPageChromeLine,
        layout: &SectionProperty,
    ) -> Footer {
        let top = paragraph_from_repeated_page_chrome_line(&self.notice, layout);
        let top = match native_line_pitch::spacing_twips(self.pitch, 0, 0) {
            Some(spacing) => top.line_spacing(spacing),
            None => top,
        };
        let bottom = paragraph_from_repeated_page_chrome_line(prefix, layout);
        let position = (self.number_x - layout.page_margin.left).max(0) as usize;
        let mut bottom =
            source_cell_tab_stops::add_tab(bottom, position, docx_rs::TabValueType::Left);
        bottom
            .children
            .extend(structured_line_runs(&self.number).children);
        let line_height = structured_line_max_font_size(&prefix.line)
            .max(structured_line_max_font_size(&self.number));
        let bottom = match native_line_pitch::spacing(line_height, 0, 0) {
            Some(spacing) => bottom.line_spacing(spacing),
            None => bottom,
        };
        Footer::new().add_paragraph(top).add_paragraph(bottom)
    }
}

/// 位置が揃う反復二行と、下段右端の明示的な通し番号が全原本ページにあるか照合する。
fn tabbed_footers(
    parsed: &ParsedDocument,
    pages: &[StructuredTextPage],
    plan: &Plan,
) -> Option<Vec<(usize, RepeatedPageChromeLine, TabbedFooter)>> {
    if pages.len() < 3 || pages.len() != parsed.page_count {
        return None;
    }
    let mut output = Vec::new();
    let mut repeat = None;
    for (index, page) in pages.iter().enumerate() {
        let chrome = plan.page(page.page);
        let existing = chrome.footer.as_ref()?;
        let geometry = parsed.pages.iter().find(|p| p.page_number == page.page)?;
        let (width, height) = parsed_page_display_size_points(geometry);
        if geometry.rotation.rem_euclid(360) != 0 || parsed_page_size_twips(geometry).is_none() {
            return None;
        }
        let mut lines = page
            .lines
            .iter()
            .filter(|line| line.top_y <= height * 0.065);
        let (Some(notice), Some(prefix), Some(number)) = (lines.next(), lines.next(), lines.next())
        else {
            return None;
        };
        if lines.next().is_some()
            || !sequential_label(&number.text, index + 1, pages.len())
            || [notice, prefix, number].into_iter().any(|line| {
                let em = structured_line_max_font_size(line);
                ![line.top_y, line.left_x, line.right_x]
                    .into_iter()
                    .all(f32::is_finite)
                    || em <= 0.
                    || line.top_y <= em
                    || line.left_x < 0.
                    || line.right_x <= line.left_x
                    || line.right_x > width
            })
            || notice.alignment != ParagraphAlignment::Left
            || prefix.alignment != ParagraphAlignment::Left
            || number.alignment != ParagraphAlignment::Right
            || (notice.left_x - prefix.left_x).abs() > 1.0
            || (prefix.top_y - number.top_y).abs() > 0.5
            || (number.left_x - prefix.right_x) < width * 0.25
            || (existing.line != *notice && existing.line != *prefix)
            || !page.lines.iter().any(|line| {
                line.top_y > notice.top_y
                    && (0.0..=prefix.left_x).contains(&line.left_x)
                    && chrome
                        .header
                        .as_ref()
                        .is_none_or(|header| header.line != *line)
            })
        {
            return None;
        }
        let em = structured_line_max_font_size(notice).max(structured_line_max_font_size(prefix));
        let pitch = notice.top_y - prefix.top_y;
        if !(em * 0.8..=em * 2.).contains(&pitch) {
            return None;
        }
        let pitch = pdf_points_to_indent_twips(pitch)?;
        let number_x = pdf_points_to_indent_twips(number.left_x)?;
        let notice = occurrence(parsed, page.page, notice, false)?;
        let prefix = occurrence(parsed, page.page, prefix, false)?;
        let key = (output_line(&notice), output_line(&prefix));
        if let Some((first_notice, first_prefix)) = &repeat
            && (!same_footer_evidence(first_notice, &key.0)
                || !same_footer_evidence(first_prefix, &key.1))
        {
            return None;
        }
        repeat.get_or_insert(key);
        output.push((
            page.page,
            prefix,
            TabbedFooter {
                notice,
                number: number.clone(),
                pitch,
                number_x,
            },
        ));
    }
    Some(output)
}

/// PDFium のページごとの読み取り差は許容し、各行の原本上の位置と書式はそのまま使う。
fn same_footer_evidence(first: &OutputLine, second: &OutputLine) -> bool {
    let near = |a: Option<i32>, b: Option<i32>| a.zip(b).is_some_and(|(a, b)| a.abs_diff(b) <= 20);
    first.style == second.style
        && first.width == second.width
        && first.edge.abs_diff(second.edge) <= 60
        && near(first.left, second.left)
        && near(first.right, second.right)
}

/// 「page n of m」の値が原本の出現順・総ページ数に一致するかを照合する。
fn sequential_label(text: &str, index: usize, count: usize) -> bool {
    let mut words = text.split_ascii_whitespace();
    let (Some(page), Some(number), Some(of), Some(total)) =
        (words.next(), words.next(), words.next(), words.next())
    else {
        return false;
    };
    page.eq_ignore_ascii_case("page")
        && of.eq_ignore_ascii_case("of")
        && [number, total]
            .into_iter()
            .all(|word| word.bytes().all(|byte| byte.is_ascii_digit()))
        && number.parse::<usize>() == Ok(index)
        && total.parse::<usize>() == Ok(count)
        && words.next().is_none()
}

/// 原本の異なるrun分割を正規化した、実際のWord書式と文字列の列。
fn profile(line: &StructuredTextLine) -> (String, Vec<(Vec<u8>, String)>) {
    let mut runs: Vec<(Vec<u8>, String)> = Vec::new();
    for run in &line.runs {
        let properties = docx_run_from_structured_run(run).run_property.build();
        if let Some(last) = runs.last_mut().filter(|last| last.0 == properties) {
            last.1.push_str(&run.text);
        } else {
            runs.push((properties, run.text.clone()));
        }
    }
    (format!("{:?}", line.alignment), runs)
}

/// 自動生成される段落IDを含めず、書式とページ絶対位置を比較する。
#[derive(PartialEq, Eq)]
struct OutputLine {
    /// 実際に出力するrunの書式・文字列と段落の整列。
    style: (String, Vec<(Vec<u8>, String)>),
    /// 原本ページ端からの縦距離。
    edge: i32,
    /// 原本の左端をWordと同じ単位へ丸めた値。
    left: Option<i32>,
    /// 原本の右端をWordと同じ単位へ丸めた値。
    right: Option<i32>,
    /// sectionと同じ表示ページ幅。
    width: Option<u32>,
}

/// 書式と位置が同じ出現だけを、共有可能な見出しとして扱う。
fn output_key(chrome: &RepeatedPageChrome) -> Vec<Option<OutputLine>> {
    [&chrome.header, &chrome.footer]
        .into_iter()
        .map(|line| line.as_ref().map(output_line))
        .collect()
}

/// 生成される段落IDを除き、同じ原本位置と書式で出力されるかを比較する。
fn output_line(line: &RepeatedPageChromeLine) -> OutputLine {
    OutputLine {
        style: profile(&line.line),
        edge: line.edge_distance_twips,
        left: pdf_points_to_indent_twips(line.line.left_x),
        right: pdf_points_to_indent_twips(line.line.right_x),
        width: line.page_width_twips,
    }
}

/// 原本の一出現について、文字・書式と各ページ端からの距離を共通の方法で保持する。
fn occurrence(
    parsed: &ParsedDocument,
    page: usize,
    line: &StructuredTextLine,
    header: bool,
) -> Option<RepeatedPageChromeLine> {
    let parsed_page = parsed.pages.iter().find(|p| p.page_number == page)?;
    let (width, height) = parsed_page_display_size_points(parsed_page);
    let distance = if header {
        height - line.top_y
    } else {
        line.top_y - structured_line_max_font_size(line)
    };
    Some(RepeatedPageChromeLine {
        line: line.clone(),
        edge_distance_twips: pdf_points_to_floor_twips(distance.max(0.))?,
        right_indent_twips: pdf_points_to_indent_twips((width - line.right_x).max(0.))?,
        page_width_twips: parsed_page_size_twips(parsed_page).map(|size| size.0),
    })
}

/// 縦書きのページの柱を、原本の向きの横組みの header の行にする（Word・LibreOffice は
/// 縦書きの section でも header を横に組む）。
fn vertical_running_head(parsed: &ParsedDocument, page: usize) -> Option<RepeatedPageChromeLine> {
    let parsed_page = parsed
        .pages
        .iter()
        .find(|p| p.page_number == page)
        .filter(|p| vertical_pages::is_vertical(p))?;
    let texts = vertical_pages::running_head(parsed, page);
    if texts.is_empty() {
        return None;
    }
    let (width, height) = vertical_pages::display_size(parsed_page);
    let segment = TextRowSegment {
        texts,
        split_from_row: false,
    };
    let line = structured_text_line_from_segment(&segment, &[], width)?;
    Some(RepeatedPageChromeLine {
        edge_distance_twips: pdf_points_to_floor_twips((height - line.top_y).max(0.))?,
        right_indent_twips: pdf_points_to_indent_twips((width - line.right_x).max(0.))?,
        page_width_twips: pdf_points_to_indent_twips(width).and_then(|w| u32::try_from(w).ok()),
        line,
    })
}

/// 全ページが同じ本文か判定する。
///
/// 本文の行もすべて反復するので、反復を見出しの証拠にすると本文の先頭と末尾の行を移してしまう。
fn repeats_one_page(pages: &[StructuredTextPage]) -> bool {
    let texts = |page: &StructuredTextPage| {
        page.lines
            .iter()
            .map(|line| line.text.trim().to_string())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
    };
    let first = pages.first().map(texts).unwrap_or_default();
    first.len() > 8 && pages[1..].iter().all(|page| texts(page) == first)
}

/// 反復する行と原本が明示したFooterを、書式と出現位置を保って移す。
pub(super) fn extract(
    parsed: &ParsedDocument,
    pages: &[StructuredTextPage],
    source: &SourceCharacterSpacing,
) -> Plan {
    let mut plan = Plan {
        pages: pages
            .iter()
            .map(|page| (page.page, RepeatedPageChrome::default()))
            .collect(),
        empty: RepeatedPageChrome::default(),
    };
    for page in pages {
        if let Some(header) = vertical_running_head(parsed, page.page) {
            plan.pages
                .get_mut(&page.page)
                .expect("source page exists")
                .header = Some(header);
        }
    }
    if pages.len() < 2 || repeats_one_page(pages) {
        tagged_footers(parsed, pages, source, &mut plan);
        return plan;
    }
    // 比較対象の高さは行の探索ごとに引き直さず、同じ原本ページの全候補に再利用する。
    let pages_with_height = pages
        .iter()
        .filter_map(|page| page_height(parsed, page.page).map(|height| (page, height)))
        .collect::<Vec<_>>();
    for header in [true, false] {
        let boundary = |height, line: &StructuredTextLine| {
            if header {
                line.top_y >= height * 0.88
            } else {
                line.top_y <= height * 0.12
            }
        };
        let mut counts: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
        for &(page, height) in &pages_with_height {
            for line in &page.lines {
                if boundary(height, line) && !line.text.trim().is_empty() {
                    counts
                        .entry(line.text.trim().into())
                        .or_default()
                        .insert(page.page);
                }
            }
        }
        let Some(text) = counts
            .into_iter()
            .find_map(|(text, seen)| (seen.len() == pages.len()).then_some(text))
        else {
            continue;
        };
        let mut profiles = BTreeMap::new();
        for &(page, height) in &pages_with_height {
            for line in &page.lines {
                if boundary(height, line) && line.text.trim() == text {
                    profiles
                        .entry(profile(line))
                        .or_insert_with(BTreeSet::new)
                        .insert(page.page);
                }
            }
        }
        for &(page, height) in &pages_with_height {
            let Some(line) = page
                .lines
                .iter()
                .filter(|line| boundary(height, line) && line.text.trim() == text)
                .filter(|line| profiles[&profile(line)].len() >= 2)
                .max_by_key(|line| profiles[&profile(line)].len())
            else {
                continue;
            };
            let Some(chrome) = occurrence(parsed, page.page, line, header) else {
                continue;
            };
            let target = plan.pages.get_mut(&page.page).expect("source page exists");
            if header && target.header.is_some() {
                continue;
            }
            if header {
                target.header = Some(chrome);
            } else {
                target.footer = Some(chrome);
            }
        }
    }
    if let Some(selected) = tabbed_footers(parsed, pages, &plan) {
        for (page, prefix, tabbed) in selected {
            let target = plan.pages.get_mut(&page).expect("source page exists");
            target.footer = Some(prefix);
            target.tabbed_footer = Some(tabbed);
        }
    }
    // 既存の反復footerと競合させず、全出現を組み立てられた場合にだけ連番footerを採用する。
    if plan.pages.values().all(|chrome| chrome.footer.is_none()) {
        let mut selected = numbered_page_footers::select(parsed, pages);
        if selected.is_empty() {
            selected = bare_page_footers::select(parsed, pages);
        }
        let occurrences = selected
            .iter()
            .map(|(page, line)| occurrence(parsed, *page, line, false).map(|c| (*page, c)))
            .collect::<Option<Vec<_>>>();
        if let Some(occurrences) = occurrences {
            for (page, footer) in occurrences {
                plan.pages
                    .get_mut(&page)
                    .expect("source page exists")
                    .footer = Some(footer);
            }
        }
    }
    tagged_footers(parsed, pages, source, &mut plan);
    let has_tagged_footers = plan
        .pages
        .values()
        .any(|chrome| chrome.source_footer_spacing);
    let (mut seen_header, mut seen_footer) = (false, false);
    for page in pages {
        let chrome = plan.pages.get_mut(&page.page).expect("source page exists");
        chrome.clear_header = seen_header && chrome.header.is_none();
        chrome.clear_footer = seen_footer && chrome.footer.is_none();
        chrome.source_footer_spacing |= has_tagged_footers && chrome.clear_footer;
        seen_header |= chrome.header.is_some();
        // 明示Footerが途切れた最初のsectionで継承を解除すれば、次から空部品は不要。
        seen_footer = chrome.footer.is_some() || (seen_footer && !has_tagged_footers);
    }
    plan
}

/// Footer印の実際の表示矩形に一意に対応する行だけを、そのページの部品に移す。
fn tagged_footers(
    parsed: &ParsedDocument,
    pages: &[StructuredTextPage],
    source: &SourceCharacterSpacing,
    plan: &mut Plan,
) {
    for page in pages {
        let Some(bounds) = source.tagged_page_footer(page.page) else {
            continue;
        };
        let target = plan.pages.get_mut(&page.page).expect("source page exists");
        if target.footer.is_some() {
            continue;
        }
        let Some(geometry) = parsed.pages.iter().find(|p| p.page_number == page.page) else {
            continue;
        };
        let (width, height) = parsed_page_display_size_points(geometry);
        if geometry.rotation.rem_euclid(360) != 0
            || bounds.x0 < 0.0
            || bounds.x1 > width
            || bounds.y0 <= 0.0
            || bounds.y1 > height * 0.12
        {
            continue;
        }
        let mut matches = page.lines.iter().filter(|line| {
            let em = structured_line_max_font_size(line);
            let tolerance = (em * 0.35).clamp(1.0, 4.0);
            !line.text.trim().is_empty()
                && (line.left_x - bounds.x0).abs() <= tolerance
                && (line.right_x - bounds.x1).abs() <= tolerance
                && (line.top_y - bounds.y1).abs() <= tolerance
                && (line.top_y - em - bounds.y0).abs() <= tolerance
        });
        let Some(line) = matches.next() else {
            continue;
        };
        let clearance = line.top_y + structured_line_max_font_size(line) * 4.0;
        if matches.next().is_some()
            || page.lines.iter().any(|other| {
                !std::ptr::eq(line, other)
                    && !other.text.trim().is_empty()
                    && other.top_y - structured_line_max_font_size(other) < clearance
            })
        {
            continue;
        }
        target.footer = occurrence(parsed, page.page, line, false);
        target.source_footer_spacing = target.footer.is_some();
    }
}

/// 選んだ出現だけを本文から除き、同文の題名や他の本文行を残す。
pub(super) fn remove(mut pages: Vec<StructuredTextPage>, plan: &Plan) -> Vec<StructuredTextPage> {
    for page in &mut pages {
        let chrome = plan.page(page.page);
        page.lines.retain(|line| {
            ![&chrome.header, &chrome.footer]
                .into_iter()
                .any(|selected| {
                    selected
                        .as_ref()
                        .is_some_and(|selected| selected.line == *line)
                })
                && !chrome
                    .tabbed_footer
                    .as_ref()
                    .is_some_and(|tabbed| tabbed.notice.line == *line || tabbed.number == *line)
        });
    }
    pages
}
