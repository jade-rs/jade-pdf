//! 原本が詰めた約物の位置に合わせた字間の試験。
use super::*;

/// 明朝 8pt の文字片。
fn text(body: &str, x0: f32, width: f32) -> ParsedTextElement {
    ParsedTextElement {
        horizontal_scale: None,
        underline: None,
        source_background: None,
        fill_stroke_width: None,
        page: 0,
        text: body.into(),
        font_name: Some("DFHSMinchoRPro6N-W3".into()),
        font_size: 8.,
        font_weight: None,
        fill_color: None,
        baseline_y: None,
        bounds: ParsedBounds {
            x0,
            y0: 300.,
            x1: x0 + width,
            y1: 308.,
        },
    }
}

/// `advances`（em）の送りで並ぶ字の原点。空白の字には原点を作らない。
fn glyphs(body: &str, x0: f32, advances: &[f32]) -> Vec<(u32, ParsedBounds)> {
    let mut x = x0;
    let mut advances = advances.iter();
    let mut boxes = Vec::new();
    for (index, ch) in body.chars().enumerate() {
        if ch == ' ' {
            continue;
        }
        boxes.push((
            index as u32,
            ParsedBounds {
                x0: x,
                y0: 300.,
                x1: x,
                y1: 300.,
            },
        ));
        x += advances.next().unwrap() * 8.;
    }
    boxes
}

/// 本文の行として組んだ字と、LibreOffice がその字間で組む各字の左端（最初の字を 0 とする）。
/// 負の字間は 1/6 em までで、run の最後の字には付かない。
fn set_line(
    row: &[ParsedTextElement],
    source: &SourceCharacterSpacing,
) -> (String, Vec<f32>, Vec<Option<i32>>) {
    let segment = TextRowSegment {
        texts: row.iter().collect(),
        split_from_row: false,
    };
    let line =
        structured_text_line_with_guides(&segment, &[], &[], 600., None, source, None).unwrap();
    let mut x = 0.;
    let (mut starts, mut spacings) = (Vec::new(), Vec::new());
    // 書式の同じ隣の run は、LibreOffice では一つに組まれる。
    let mut runs = Vec::<(String, Option<i32>)>::new();
    for run in line
        .runs
        .iter()
        .flat_map(|run| half_em_digits::split_pieces(run).unwrap_or_else(|| vec![run.clone()]))
    {
        let spacing = run.style.source_spacing.or(run.style.half_em_digit_spacing);
        match runs.last_mut() {
            Some((text, last)) if *last == spacing => text.push_str(&run.text),
            _ => runs.push((run.text, spacing)),
        }
    }
    for (text, spacing) in runs {
        spacings.push(spacing);
        let own = spacing.unwrap_or(0) as f32 / 20.;
        let count = text.chars().count();
        for (index, ch) in text.chars().enumerate() {
            starts.push(x);
            x += half_em_digits::hiragino_advance(ch).unwrap().0 * 8.;
            if own > 0. || index + 1 < count {
                x += own.max(-8. / 6.);
            }
        }
    }
    starts.push(x);
    (line.text, starts, spacings)
}

/// 原本の各字の左端 `source` からの、最も大きいずれ。
fn worst(set: &[f32], source: &[f32]) -> f32 {
    set.iter()
        .zip(source)
        .map(|(a, b)| (a - b).abs())
        .fold(0., f32::max)
}

/// 官報 1094 の行は、行頭の「。」と「）」の後ろだけを半角に詰める。詰めた 8pt を 44 字に均すと
/// 3 字目が 7.4pt ずれるので、行頭に寄せて詰め、残りの字は全角で送る。
#[test]
fn marks_squeezed_at_the_line_start_are_tightened_there() {
    let rest = "とし、規則第三十条の三十三の十一第一項の規定に基づき厚生労働大臣が定める方法は、次";
    let row = [
        text("る。", 75.2, 16.),
        text("）", 87.2, 8.),
        text(rest, 91.2, 328.),
    ];
    let (_, set, spacings) = set_line(&row, &SourceCharacterSpacing::default());
    let exact = [0., 8., 12.]
        .into_iter()
        .chain((0..=41).map(|index| 16. + index as f32 * 8.))
        .collect::<Vec<_>>();
    assert_eq!(set.len(), exact.len());
    assert!(
        worst(&set, &exact) < 4.1,
        "{spacings:?} {}",
        worst(&set, &exact)
    );
    assert!((set.last().unwrap() - exact.last().unwrap()).abs() < 2.);
    assert!(spacings.len() <= 5, "{spacings:?}");
}

/// Pdfium の文字片の範囲は字面の範囲で、始め括弧で始まる文字片は半 em 内側から始まる。字の
/// 原点で測れば詰めていないと分かる行（官報 0418）は詰めない。
#[test]
fn a_line_whose_opening_bracket_starts_inside_its_box_is_not_tightened() {
    let body = "（昭和三十六年政令第十一号）第五十八条";
    let count = body.chars().count();
    let element = text(body, 104., count as f32 * 8. - 5.);
    let source = SourceCharacterSpacing::from_glyph_origins([(
        &element,
        glyphs(body, 100., &vec![1.; count]),
    )]);
    let (_, _, spacings) = set_line(std::slice::from_ref(&element), &source);
    assert_eq!(spacings, [None]);
}

/// 文字抽出が詰めた約物の後に作った半角空白は、原本に空きが無いので除く（官報 0084 の公告）。
#[test]
fn a_space_generated_at_a_squeezed_mark_is_removed() {
    let bodies = ["大字南中野六八一番地二", "（一〇二） ", "） に対して"];
    let row = [
        text(bodies[0], 100., 87.),
        text(bodies[1], 192., 33.),
        text(bodies[2], 220., 35.),
    ];
    let source = SourceCharacterSpacing::from_glyph_origins([
        (&row[0], glyphs(bodies[0], 100., &[1.; 11])),
        (&row[1], glyphs(bodies[1], 188., &[1., 1., 1., 1., 0.5])),
        (&row[2], glyphs(bodies[2], 224., &[0.5, 1., 1., 1., 1.])),
    ]);
    // 「）」224pt、「に」228pt。
    let (line, set, spacings) = set_line(&row, &source);
    assert_eq!(line, "大字南中野六八一番地二（一〇二））に対して");
    let exact = (0..16)
        .map(|index| index as f32 * 8.)
        .chain([124.])
        .chain((0..=4).map(|index| 128. + index as f32 * 8.))
        .collect::<Vec<_>>();
    assert_eq!(set.len(), exact.len());
    assert!(
        worst(&set, &exact) < 4.1,
        "{spacings:?} {}",
        worst(&set, &exact)
    );
}

/// 原本が約物の後を半 em 空けた所の空白は残す（官報 0745）。
#[test]
fn a_space_the_source_drew_is_kept() {
    let element = text("甲。 乙丙丁戊", 100., 52.);
    let source = SourceCharacterSpacing::from_glyph_origins([(
        &element,
        glyphs("甲。 乙丙丁戊", 100., &[1., 1.5, 1., 1., 1., 1.]),
    )]);
    let (line, ..) = set_line(std::slice::from_ref(&element), &source);
    assert_eq!(line, "甲。 乙丙丁戊");
}

/// 文字片の中で詰めた約物は、詰めた長さが約物の連なりの数に合えばその後ろを詰めたとみる。
#[test]
fn marks_squeezed_inside_a_fragment_are_found_from_its_length() {
    let body = "という。）の規定の適用を受けるものとし、その振替機関は日本銀行と";
    let chars = body
        .chars()
        .map(|ch| SourceChar {
            ch,
            fragment: 0,
            start: None,
        })
        .collect::<Vec<_>>();
    assert_eq!(squeezed_marks(&chars, 0, chars.len(), 1.02), [3, 4]);
    assert_eq!(squeezed_marks(&chars, 0, chars.len(), 1.5), [3, 4, 19]);
    assert!(squeezed_marks(&chars, 0, chars.len(), 0.7).is_empty());
    // 行の中の読点一つと行末の読点のどちらを詰めたかは、長さだけでは決まらない。
    let chars = "後、なお財産がある場合は、"
        .chars()
        .map(|ch| SourceChar {
            ch,
            fragment: 0,
            start: None,
        })
        .collect::<Vec<_>>();
    assert!(squeezed_marks(&chars, 0, chars.len(), 0.5).is_empty());
}

/// 始め括弧の字面の余りだけ離れて見える文字片の間には、空白を足さない（官報 0084 の公告）。
#[test]
fn no_space_is_added_before_a_bracket_that_adjoins_in_the_source() {
    let mut row = [
        text("ＬＩＶＥ", 100., 31.),
        text("（住所埼玉県", 138.2, 41.),
    ];
    // 字の高さの 0.8 倍を超える空きを、語の間とみなす。
    row.iter_mut().for_each(|text| text.bounds.y1 = 304.);
    let line = |start: f32| {
        let source = SourceCharacterSpacing::from_glyph_origins([
            (&row[0], glyphs("ＬＩＶＥ", 100., &[1.; 4])),
            (&row[1], glyphs("（住所埼玉県", start, &[1.; 6])),
        ]);
        let row = row.iter().collect::<Vec<_>>();
        structured_text_runs_with_guides(&row, &[], &[], None, &source, None)
            .iter()
            .map(|run| run.text.as_str())
            .collect::<String>()
    };
    assert_eq!(line(132.), "ＬＩＶＥ（住所埼玉県");
    assert_eq!(line(136.), "ＬＩＶＥ （住所埼玉県");
}

/// 縦中横の一組（官報 0410 の「(る)」）のある行は、組の途中で run を分けない。
#[test]
fn a_line_with_a_combined_cell_is_not_split() {
    let cell = vertical_punctuation::mark_tate_chu_yoko("(る)");
    let row = [
        text("合を含む。", 100., 40.),
        text("）", 136., 8.),
        text(&cell, 140., 8.),
        text(
            "項第二号の規定により読み替えて適用する同法第八十七条第二項",
            148.,
            224.,
        ),
    ];
    let segment = TextRowSegment {
        texts: row.iter().collect(),
        split_from_row: false,
    };
    let source = SourceCharacterSpacing::default();
    let line =
        structured_text_line_with_guides(&segment, &[], &[], 600., None, &source, None).unwrap();
    assert!(
        line.runs
            .iter()
            .all(|run| run.style.spacing_pieces.is_empty())
    );
}

/// 字の原点の分からない行（縦書きのページは範囲を移して組む）では、始め括弧で始まる文字片の左端は
/// 字面の端なので、括弧の前を空けたとはみない。
#[test]
fn a_bracket_known_only_by_its_ink_does_not_widen_the_line() {
    let row = [
        text("（以下この条において", 104., 76.),
        text("「令和八年旧効力震災特例法」という。", 186., 137.),
        text("）", 320., 7.),
        text("第十条第三項及び第四項の規定とす", 324., 128.),
    ];
    let (_, _, spacings) = set_line(&row, &SourceCharacterSpacing::default());
    assert!(
        spacings.iter().flatten().all(|spacing| *spacing <= 0),
        "{spacings:?}"
    );
}

/// 始め括弧で始まる行の字下げは、字面ではなく字の箱の左端から測る。縦組みのフォントを回して描いた
/// 行（官報 0418）の原点はベースラインにある。
#[test]
fn a_line_starting_with_a_bracket_is_indented_from_its_box() {
    let body = "（昭和三十六年政令";
    // 字の箱は 100pt から始まる。
    let element = text(body, 105.9, 65.);
    let inset = |origin: f32| {
        let origins = glyphs(body, origin, &[1.; 9]);
        let source = SourceCharacterSpacing::from_glyph_origins([(&element, origins)]);
        leading_inset(&element, &source)
    };
    assert!((inset(100.) - 5.9).abs() < 0.1);
    assert!((inset(107.04) - 5.9).abs() < 0.1);
    assert_eq!(
        leading_inset(&element, &SourceCharacterSpacing::default()),
        0.
    );
}

/// 別の行の字の原点を拾った文字片（官報 1276）の原点は、字が重なるので使わず、範囲で測る。
#[test]
fn origins_that_do_not_advance_are_ignored() {
    let body = "（新設分割により";
    let element = text(body, 104., 60.);
    let extent = |advances: [f32; 8]| {
        let origins = glyphs(body, 100., &advances);
        let source = SourceCharacterSpacing::from_glyph_origins([(&element, origins)]);
        SourceLine::read(&[&element], 8., &source).extent()
    };
    assert_eq!(extent([1.; 8]), 64.);
    assert_eq!(extent([1., 1., 0., 1., 1., 1., 1., 1.]), 60.);
}
