//! 罫線の作業配列・結果容量と字句走査の回帰を固定する。
use super::*;
use proptest::prelude::*;

/// 指定したmetadata容量で罫線を抽出する。
fn extract(limit: u64, source: &[u8]) -> (DecodeBudget, Vec<ParsedGraphicElement>) {
    let budget = DecodeBudget::new(&ParseLimits {
        max_total_metadata_workspace_bytes: limit,
        ..Default::default()
    });
    let result = graphics_with_budget(&budget, 0, source);
    (budget, result)
}

/// pathと結果の初回全slotをinclusiveに予約する。
#[test]
fn graphics_path_and_results_require_full_capacity() {
    let total = 4 * (size_of::<ParsedBounds>() + size_of::<ParsedGraphicElement>()) as u64;
    for limit in [total - 1, total] {
        let (budget, result) = extract(limit, b"0 0 m 20 0 l S");
        assert_eq!(result.len(), usize::from(limit == total));
        if limit == total {
            assert!(budget.check().is_ok());
        } else {
            assert!(
                matches!(budget.check(), Err(ParseError::ResourceLimit { actual, .. }) if actual == total)
            );
        }
    }
}

/// 塗り矩形の作業slotも結果とは別に予約する。
#[test]
fn graphics_rectangles_require_capacity() {
    let total = 4 * (size_of::<[f32; 4]>() + size_of::<ParsedGraphicElement>()) as u64;
    for limit in [total - 1, total] {
        let (budget, result) = extract(limit, b"0 0 20 1 re f");
        assert_eq!(result.len(), usize::from(limit == total));
        if limit == total {
            assert!(budget.check().is_ok());
        } else {
            assert!(
                matches!(budget.check(), Err(ParseError::ResourceLimit { actual, .. }) if actual == total)
            );
        }
    }
}

/// q保存は行列・線幅・色状態の全容量を確保前に数える。
#[test]
fn graphics_saved_state_requires_capacity() {
    let total = 4 * graphics_draws::SAVED_STATE_BYTES as u64;
    for limit in [total - 1, total] {
        let (budget, result) = extract(limit, b"q Q");
        assert!(result.is_empty());
        assert_eq!(budget.check().is_ok(), limit == total);
    }
}

/// 同じ入力の再抽出も累積し、停止後は結果を返さない。
#[test]
fn graphics_recreation_and_stopped_budget_discard_results() {
    let total = 4 * (size_of::<ParsedBounds>() + size_of::<ParsedGraphicElement>()) as u64;
    let (budget, first) = extract(total, b"0 0 m 20 0 l S");
    assert_eq!(first.len(), 1);
    assert!(graphics_with_budget(&budget, 0, b"0 0 m 20 0 l S").is_empty());
    assert!(budget.check().is_err());
    assert!(graphics_with_budget(&budget, 0, b"0 0 m 20 0 l S").is_empty());
}

/// コメント・文字列・配列・辞書の中の命令は描画しない。
#[test]
fn graphics_ignore_non_operator_contexts() {
    for source in [
        b"% 0 0 m 20 0 l S\n".as_slice(),
        b"( 0 0 m 20 0 l S ) Tj",
        b"[ 0 0 m 20 0 l S ] TJ",
        b"<< /X 0 0 m 20 0 l S >>",
    ] {
        assert!(graphics_with_budget(&DecodeBudget::default(), 0, source).is_empty());
    }
}

/// Qで復元する状態には線幅も含める。
#[test]
fn graphics_restore_stroke_width() {
    let (_, result) = extract(4096, b"2 w q 5 w Q 0 0 m 20 0 l S");
    assert_eq!(result[0].stroke_width, 2.0);
}

/// dash配列はq/Qで復元し、同じ位置の実線との結合時は実線を優先する。
#[test]
fn graphics_preserve_verified_dash_gaps_and_restore_state() {
    let (_, rules) = extract(
        4096,
        b"[2 2] 0 d 0 0 m 20 0 l S q [] 0 d 0 1 m 20 1 l S Q
          0 2 m 20 2 l S [3 0] 0 d 0 3 m 20 3 l S
          [3] 0 d 0 4 m 20 4 l S [1 -2] 0 d 0 5 m 20 5 l S",
    );
    assert_eq!(
        rules.iter().map(|line| line.dashed).collect::<Vec<_>>(),
        [true, false, true, false, true, false]
    );
    let (_, rules) = extract(4096, b"[2 2] 0 d 0 0 m 20 0 l S [] 0 d 5 0 m 10 0 l S");
    let merged = merge_axis_aligned_segments(rules);
    assert_eq!(merged.len(), 1);
    assert!(!merged[0].dashed);
}

/// 潜在的なdashの形式だけを探し、文書の移動先では罫線用Resourceを確保しない。
#[test]
fn graphics_distinguishes_dash_metadata_from_destination_arrays() {
    for input in [
        b"<< /D[[2 2] 0] >>".as_slice(),
        b"<< /#44 6 0 R >>",
        b"<< /D % /in a comment\n [6 0 R 7 0 R] >>",
        b"<< /D[ % /another comment\n [3] 2] >>",
        b"<< /LW .5 >>",
        b"<< /L#57 6 0 R >>",
        b"<< /#4c#57% width\n0 >>",
    ] {
        assert!(graphics_draws::may_define_stroke(input), "{input:?}");
    }
    for input in [
        b"/DeviceGray /Decode [[0 1] 2]".as_slice(),
        b"<< /S /GoTo /D [67 0 R /FitH 27] >>",
        b"<< /D (name) >>",
        b"<< /LWidth 0 >>",
        b"<< /LW /Name >>",
        b"<< /LW -2 >>",
    ] {
        assert!(!graphics_draws::may_define_stroke(input), "{input:?}");
    }
}

/// 交互に指定される2つのResourceを、現在の描画状態とは独立に一度ずつ解決する。
#[test]
fn graphics_resolves_alternating_stroke_resources_once_each() {
    let mut lookups = Vec::new();
    graphics_draws::append_filtered(
        &DecodeBudget::default(),
        0,
        b"/A gs q /B gs Q /A gs /B gs /A gs",
        &mut Vec::new(),
        &mut Default::default(),
        |_| false,
        || true,
        |page, name| {
            assert_eq!(page, 0);
            lookups.push(name.to_vec());
            None
        },
        graphics_draws::PageFrame::Upright(None),
    )
    .unwrap();
    assert_eq!(lookups, [b"A", b"B"]);
}

/// 区間端がi32上限へ丸められても隣接判定はoverflowしない。
#[test]
fn graphics_merge_handles_extreme_endpoints() {
    let line = ParsedGraphicElement {
        dashed: false,
        page: 0,
        bounds: ParsedBounds {
            x0: 0.0,
            y0: 0.0,
            x1: i32::MAX as f32,
            y1: 0.0,
        },
        stroke_width: 1.0,
    };
    assert_eq!(
        merge_axis_aligned_segments(vec![line.clone(), line]).len(),
        1
    );
}

/// 正負のゼロは同じ軸であり、別の線幅が間にあっても連続する各幅の区間を分断しない。
#[test]
fn zero_axis_signs_do_not_fragment_width_groups() {
    let lines = [
        (-0.0, 1., 0., 3.),
        (-0.0, 2., 0., 3.),
        (0.0, 1., 3., 4.),
        (0.0, 2., 3., 4.),
    ]
    .into_iter()
    .map(|(y, width, start, end)| ParsedGraphicElement {
        dashed: false,
        page: 0,
        bounds: ParsedBounds {
            x0: start,
            x1: end,
            y0: y,
            y1: y,
        },
        stroke_width: width,
    })
    .collect();
    let merged = merge_axis_aligned_segments(lines);
    assert_eq!(merged.len(), 2);
    assert!(
        merged
            .iter()
            .all(|line| line.bounds.x0 == 0. && line.bounds.x1 == 4.)
    );
    assert_eq!(
        merged
            .iter()
            .map(|line| line.stroke_width)
            .collect::<Vec<_>>(),
        vec![1., 2.]
    );
}

/// 小さいPDFのq保存増幅を公開APIでも資源超過として返す。
#[test]
fn public_graphics_state_amplification_is_limited() {
    let source = format!("0 0 m 20 0 l S {}", "q ".repeat(8192));
    let pdf = content_bytes_tests::fixture(source.as_bytes(), b"", false);
    assert!(pdf.len() < 32 * 1024);
    let limits = ParseLimits {
        max_total_metadata_workspace_bytes: 64 * 1024,
        ..Default::default()
    };
    assert!(matches!(
        parse_pdf_bytes_with_limits("graphics.pdf", &pdf, &limits),
        Err(ParseError::ResourceLimit {
            resource: "metadata workspace bytes",
            ..
        })
    ));
    let budget = DecodeBudget::new(&limits);
    assert!(extract_graphics_from_pdf_bytes(&budget, &pdf).is_empty());
    assert!(budget.check().is_err());
}

/// PDF空白・巨大な数値operand列・binary文字列は一時配列を作らない。
#[test]
fn graphics_operands_and_binary_strings_are_borrowed() {
    let mut source = b"(\xff\x80) ".to_vec();
    source.extend_from_slice("1 ".repeat(8192).as_bytes());
    source.extend_from_slice(b"0\0 0\0 m 20\0 0\0 l S");
    let total = 4 * (size_of::<ParsedBounds>() + size_of::<ParsedGraphicElement>()) as u64;
    let (budget, result) = extract(total, &source);
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].bounds.x0, 0.0);
    assert!(budget.check().is_ok());
}

/// 未対応inline画像のbinary命令を罫線として公開しない。
#[test]
fn graphics_stop_at_inline_image_data() {
    let (_, result) = extract(4096, b"BI /W 1 /H 1 ID 0 0 m 20 0 l S EI");
    assert!(result.is_empty());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 結果配列の倍増全容量を累積し、後続不足で先行結果も破棄する。
    #[test]
    fn graphics_growth_capacity_model(count in 1usize..25) {
        let source = "0 0 m 20 0 l S ".repeat(count);
        let mut slots = 4usize;
        let mut capacity = 4usize;
        while capacity < count { capacity *= 2; slots += capacity; }
        let total = (4 * size_of::<ParsedBounds>() + slots * size_of::<ParsedGraphicElement>()) as u64;
        for limit in [total - 1, total] {
            let (budget, result) = extract(limit, source.as_bytes());
            prop_assert_eq!(result.len(), if limit == total { count } else { 0 });
            prop_assert_eq!(budget.check().is_ok(), limit == total);
        }
    }

    /// pathとq保存の倍増後全容量を、解放後の再作成も含めて数える。
    #[test]
    fn graphics_workspace_growth_capacity_model(count in 1usize..25, saved in any::<bool>()) {
        let source = if saved { "q ".repeat(count) }
            else { format!("0 0 m {} n", "20 0 l ".repeat(count)) };
        let mut slots = 4usize;
        let mut capacity = 4usize;
        while capacity < count { capacity *= 2; slots += capacity; }
        let total = (slots * if saved { graphics_draws::SAVED_STATE_BYTES } else { size_of::<ParsedBounds>() }) as u64;
        for limit in [total - 1, total] {
            let (budget, result) = extract(limit, source.as_bytes());
            prop_assert!(result.is_empty());
            prop_assert_eq!(budget.check().is_ok(), limit == total);
            if limit == total {
                prop_assert!(graphics_with_budget(&budget, 0, source.as_bytes()).is_empty());
                prop_assert!(budget.check().is_err());
            }
        }
    }

    /// 物理的な各線幅の連続被覆を保ち、入力順と再実行で同じ最小区間列を返す。
    #[test]
    fn graphics_merge_preserves_physical_coverage_and_widths(intervals in prop::collection::vec((0i32..32, 1i32..8, 1u8..5), 1..40)) {
        let lines: Vec<_> = intervals.iter().map(|&(start, length, width)| ParsedGraphicElement {
            dashed: false,
            page: 2,
            bounds: ParsedBounds { x0: start as f32, y0: 3.0, x1: (start + length) as f32, y1: 3.0 },
            stroke_width: f32::from(width),
        }).collect();
        let mut reversed = lines.clone(); reversed.reverse();
        let merged = merge_axis_aligned_segments(lines);
        prop_assert_eq!(&merged, &merge_axis_aligned_segments(reversed));
        prop_assert_eq!(&merged, &merge_axis_aligned_segments(merged.clone()));
        for &(start, length, width) in &intervals {
            prop_assert!(merged.iter().any(|line| line.bounds.x0 <= start as f32
                && line.bounds.x1 >= (start + length) as f32 && line.stroke_width == f32::from(width)));
        }
        for width in 1u8..5 {
            let parts: Vec<_> = merged.iter().filter(|line| line.stroke_width == f32::from(width)).collect();
            for pair in parts.windows(2) { prop_assert!(pair[0].bounds.x1 < pair[1].bounds.x0); }
            for cell in 0i32..40 {
                // 整数端点間の全単位区間を比較し、1ptの空隙や別の太さで補わない。
                let expected=intervals.iter().any(|&(start,length,w)| w==width && start<=cell && start+length>=cell+1);
                let actual=parts.iter().any(|line| line.bounds.x0<=cell as f32 && line.bounds.x1>=(cell+1)as f32);
                prop_assert_eq!(actual,expected,"physical unit interval and exact source width must agree");
            }
        }
    }
}
