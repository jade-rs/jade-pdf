//! SDKとsourceが同じ文字を示す場合の語間・variation sequenceの保持。
use super::*;
use proptest::prelude::*;

/// 文字内容以外のsource幾何・書体・weightを検査できる要素を作る。
fn element(text: &str, page: usize) -> ParsedTextElement {
    ParsedTextElement {
        horizontal_scale: None,
        underline: None,
        source_background: None,
        fill_stroke_width: None,
        text: text.into(),
        page,
        bounds: crate::ParsedBounds {
            x0: 20.,
            y0: 50.,
            x1: 90.,
            y1: 62.,
        },
        font_size: 12.,
        font_name: Some("OwnedFont".into()),
        font_weight: Some(700),
        fill_color: Some("123456".into()),
        baseline_y: Some(50.),
    }
}

/// 同一Unicodeのspan内でSDKが識別した数字間の語間は、source属性とともに残る。
#[test]
fn agreeing_unicode_keeps_native_numeric_word_boundaries() {
    let pure = vec![element("112", 0), element("720", 0)];
    let native = vec![element("1 12", 0), element("7 20", 0)];
    let mut expected = pure.clone();
    expected[0].text = "1 12".into();
    expected[1].text = "7 20".into();
    assert_eq!(
        reconcile(
            &DecodeBudget::default(),
            &pure,
            &native,
            &Default::default()
        ),
        Some(expected)
    );
}

/// 同じ文字集合でも原本位置の一致がなければ、原本の描画順を採用しない。
#[test]
fn reordered_spans_keep_source_only_with_matching_geometry() {
    let mut left = element("LEFT", 0);
    left.bounds.x1 = 65.;
    let mut right = element("RIGHT", 0);
    right.bounds.x0 = 115.;
    right.bounds.x1 = 150.;
    let source = [right.clone(), left.clone()];
    let native = [left, right];
    for shifted in [false, true] {
        let mut native = native.clone();
        if shifted {
            native[0].bounds.x0 += 15.;
            native[0].bounds.x1 += 15.;
        }
        let actual = reconcile(
            &DecodeBudget::default(),
            &source,
            &native,
            &Default::default(),
        )
        .unwrap();
        let texts = actual
            .iter()
            .map(|part| part.text.as_str())
            .collect::<Vec<_>>();
        if shifted {
            assert_eq!(texts.concat(), "LEFTRIGHT");
        } else {
            assert_eq!(actual, source);
        }
    }
}

/// baselineの無い（回したページの）原本の片をSDKが細かく別の順に読んでも、ページ全体で同じ
/// 文字なら原本の片の本文を保つ（読順の文字を片へ順に割り当てると、後ろの片の字がずれる）。
#[test]
fn baseline_less_spans_keep_their_text_when_the_sdk_reads_the_same_characters_in_another_order() {
    let at = |text, left, right, baseline| {
        let mut span = element(text, 0);
        span.bounds.x0 = left;
        span.bounds.x1 = right;
        span.baseline_y = baseline;
        span
    };
    let source = vec![
        at("2669298521", 365., 411., None),
        at("手形貸付", 78., 110., None),
    ];
    let native = vec![
        at("手形貸付", 78., 110., Some(50.)),
        at("2669", 365., 385., Some(50.)),
        at("298521", 385., 411., Some(50.)),
    ];
    let actual = reconcile(
        &DecodeBudget::default(),
        &source,
        &native,
        &Default::default(),
    );
    assert_eq!(actual.as_deref(), Some(source.as_slice()));
}

/// 一字ずつ描いた縦書きで、SDKが同じ高さに並ぶ隣の列の字を先に読んでも、字を入れ替えない。
#[test]
fn single_glyph_columns_keep_their_characters_when_the_sdk_reads_across() {
    let at = |text, left, bottom, baseline| {
        let mut span = element(text, 0);
        span.bounds = crate::ParsedBounds {
            x0: left,
            y0: bottom,
            x1: left + 12.,
            y1: bottom + 12.,
        };
        span.baseline_y = baseline;
        span
    };
    let source = vec![
        at("る", 236., 742., None),
        at("。", 236., 728., None),
        at("第", 201., 728., None),
    ];
    let native = vec![
        at("る", 236., 742., Some(742.)),
        at("第", 201., 728., Some(728.)),
        at("。", 236., 728., Some(728.)),
    ];
    let actual = reconcile(
        &DecodeBudget::default(),
        &source,
        &native,
        &Default::default(),
    );
    assert_eq!(actual.as_deref(), Some(source.as_slice()));
}

/// SDKが縦書きの段落の行を別の順に読んでも、同じ位置に同じ本文の行がある範囲は原本の行の
/// 本文を保つ（官報 0621 の座標）。読順の文字を行へ順に割り当てると、後ろの行の字が前の行へ
/// 回り、行の順が逆になる。
#[test]
fn vertical_lines_read_in_another_order_keep_their_source_text() {
    let line = |text, left, bottom, shift: f32| {
        let mut span = element(text, 0);
        span.bounds = crate::ParsedBounds {
            x0: left - shift,
            y0: bottom,
            x1: left + 8. - shift,
            y1: 413.,
        };
        span.font_size = 8.;
        span.baseline_y = None;
        span
    };
    let lines = |shift| {
        [
            line("下記の者に係る", 505.8, 53., shift),
            line("の翌日から六箇月", 493.8, 53., shift),
            line("申出書二通を", 481.7, 53., shift),
            line("保証金は返還", 469.6, 301., shift),
            line("令和八年", 457.5, 53., shift),
        ]
    };
    let source = lines(0.).to_vec();
    let [first, second, third, fourth, last] = lines(1.75);
    let native = vec![first, fourth, third, second, last];
    let actual = reconcile(
        &DecodeBudget::default(),
        &source,
        &native,
        &Default::default(),
    )
    .unwrap();
    let texts = actual
        .iter()
        .map(|part| part.text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        texts,
        [
            "下記の者に係る",
            "の翌日から六箇月",
            "申出書二通を",
            "保証金は返還",
            "令和八年"
        ]
    );
}

/// 原本とSDKが同じ位置を指す手順行では、異なる描画順やアクセントの幅を保つ。
#[test]
fn numbered_formula_row_keeps_source_span_ownership() {
    let at = |text, left, right, baseline| {
        let mut span = element(text, 0);
        span.bounds.x0 = left;
        span.bounds.x1 = right;
        span.baseline_y = Some(baseline);
        span
    };
    let prefix = at("15:", 30., 42., 50.);
    let next = at("16:", 30., 42., 36.);
    let accent = at("\u{0303}", 70., 70., 50.);
    let base = at("𝑐", 63., 68., 50.);
    let arrow = at("←", 72., 81., 50.);
    let marker = at("▷", 180., 190., 50.);
    let comment = at("note", 194., 215., 50.);
    let source = vec![
        prefix.clone(),
        accent.clone(),
        marker.clone(),
        comment.clone(),
        base.clone(),
        arrow.clone(),
        next.clone(),
        at("remainder", 50., 115., 36.),
    ];
    let mut sdk_accent = accent;
    sdk_accent.bounds.x0 = 65.;
    let mut native = vec![
        prefix,
        base,
        sdk_accent,
        arrow,
        marker,
        comment,
        next,
        at("remain", 50., 90., 36.),
        at("der", 90., 115., 36.),
    ];
    let actual = reconcile(
        &DecodeBudget::default(),
        &source,
        &native,
        &Default::default(),
    );
    assert_eq!(actual.as_deref(), Some(source.as_slice()));

    native[5].bounds.x0 += 15.;
    native[5].bounds.x1 += 15.;
    let mismatched = reconcile(
        &DecodeBudget::default(),
        &source,
        &native,
        &Default::default(),
    )
    .unwrap();
    assert_eq!(mismatched[1].text, "𝑐");
}

/// SDKがselectorを省いても、同順のbase文字に対応するsourceのIVSを落とさない。
#[test]
fn agreeing_base_unicode_keeps_source_variation_sequence() {
    let pure = vec![element("芒\u{e0100}種 0\u{fe00}", 0)];
    let native = vec![element("芒種 0", 0)];
    assert_eq!(
        reconcile(
            &DecodeBudget::default(),
            &pure,
            &native,
            &Default::default()
        ),
        Some(pure)
    );
}

/// 明示空白・CJK tracking・生成fontのcode所有権には新しいSDK空白を足さない。
#[test]
fn explicit_spaces_cjk_tracking_and_generated_glyphs_remain_authoritative() {
    for (source, sdk, generated, expected_text) in [
        ("1 12", "112", false, "1 12"),
        ("1 12", "1 12", false, "1 12"),
        ("日本", "日 本", false, "日本"),
        ("112", "1 12", true, "112"),
        ("ABC", "1 12", false, "112"),
    ] {
        let mut pure = vec![element(source, 0)];
        if generated {
            pure[0].font_name = Some("JadeT1-verified".into());
        }
        let mut expected = pure.clone();
        expected[0].text = expected_text.into();
        assert_eq!(
            reconcile(
                &DecodeBudget::default(),
                &pure,
                &[element(sdk, 0)],
                &Default::default()
            ),
            Some(expected)
        );
    }
}

/// selectorを根拠に別文字や異なるページを対応付けず、生成fontへbaseだけを流さない。
#[test]
fn variation_sequence_never_hides_base_order_or_glyph_owner_mismatch() {
    for (source, sdk, generated) in [
        ("芒\u{e0100}種", "種芒", false),
        ("\u{e0100}芒種", "芒種", false),
        ("芒\u{e0100}\u{e0101}種", "芒種", false),
        ("芒\u{e0100}種", "芒種", true),
    ] {
        let mut pure = vec![element(source, 0)];
        if generated {
            pure[0].font_name = Some("JadeT1-verified".into());
        }
        let budget = DecodeBudget::default();
        assert!(reconcile(&budget, &pure, &[element(sdk, 0)], &Default::default()).is_none());
        assert!(budget.check().is_ok());
    }
}

/// 改行・tab・別spanの先頭を、同一span内の通常語間に読み替えない。
#[test]
fn line_boundaries_and_span_origins_do_not_gain_leading_spaces() {
    for sdk in ["1\n12", "1\n 12", "1\t12"] {
        let pure = vec![element("112", 0)];
        assert_eq!(
            reconcile(
                &DecodeBudget::default(),
                &pure,
                &[element(sdk, 0)],
                &Default::default()
            ),
            Some(pure)
        );
    }
    let pure = vec![element("1", 0), element("12", 0)];
    assert_eq!(
        reconcile(
            &DecodeBudget::default(),
            &pure,
            &[element("1 12", 0)],
            &Default::default()
        ),
        Some(pure)
    );
}

/// 同じspanに語間とIVSが共存しても、selectorはnative側の文字位置を進めない。
#[test]
fn word_boundaries_and_variation_sequences_share_the_same_alignment() {
    let pure = vec![element("112芒\u{e0100}種720", 0)];
    let native = vec![element("1 12芒種7 20", 0)];
    let mut expected = pure.clone();
    expected[0].text = "1 12芒\u{e0100}種7 20".into();
    assert_eq!(
        reconcile(
            &DecodeBudget::default(),
            &pure,
            &native,
            &Default::default()
        ),
        Some(expected)
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// sourceの数字順・style・幾何を変えず、SDKで確認したspan内の全語間を一度だけ保持する。
    #[test]
    fn same_digits_retain_native_word_boundaries(words in prop::collection::vec("[1-9][0-9]{0,3}", 2..12)) {
        let source = words.concat(); let sdk = words.join(" "); let pure = vec![element(&source, 0)]; let native = vec![element(&sdk, 0)]; let mut expected = pure.clone(); expected[0].text = sdk;
        prop_assert_eq!(reconcile(&DecodeBudget::default(), &pure, &native, &Default::default()), Some(expected));
    }
}

/// 語ごとに分かれたspanの間にも、SDKが識別した語間を保つ。離れたspanと別の行には足さない。
#[test]
fn adjacent_spans_keep_the_native_word_boundary() {
    let span = |text: &str, x0: f32, x1: f32, y0: f32| {
        let mut span = element(text, 0);
        span.bounds = crate::ParsedBounds {
            x0,
            y0,
            x1,
            y1: y0 + 12.,
        };
        span
    };
    let pure = [
        span("2024", 20., 50., 50.),
        span("Open", 53., 80., 50.),
        span("Far", 120., 140., 50.),
        span("Next", 20., 45., 30.),
    ];
    let native = [element("2024 Open Far Next", 0)];
    let actual = reconcile(
        &DecodeBudget::default(),
        &pure,
        &native,
        &Default::default(),
    )
    .unwrap();
    let texts: Vec<_> = actual.iter().map(|part| part.text.as_str()).collect();
    assert_eq!(texts, ["2024 ", "Open", "Far", "Next"]);
}
