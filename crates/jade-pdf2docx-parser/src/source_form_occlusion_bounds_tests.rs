//! Formのclip外接矩形が、参照・別名・退避行列・丸めで実際より小さくならない契約。
use super::*;
use proptest::prelude::*;

/// 単一の有効Formをメモリ上で解決し、描画本文の意味を検証したとは扱わない。
fn bounds(body: &str, resources: &str, parent: [f32; 6]) -> Option<ParsedBounds> {
    let budget = DecodeBudget::default();
    let objects = [(1, (0, body.as_bytes()))].into_iter().collect();
    let mut resolver = ResourceResolver::new(&objects, &budget);
    resolve(
        &budget,
        &mut resolver,
        Some(resources.as_bytes()),
        b"Fm",
        parent,
    )
}

/// 二段の変換後に大きな平行移動が相殺されても、Formの左端を外接矩形から除かない。
#[test]
fn cancellation_does_not_shrink_the_actual_form_clip() {
    let parent = [
        f32::from_bits(1.0f32.to_bits() + 1),
        0.,
        0.,
        1.,
        -100_000_000.,
        0.,
    ];
    let result = bounds(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 1 1] /Matrix [1 0 0 1 100000000 0] >>",
        "<< /XObject << /Fm 1 0 R >> >>",
        parent,
    )
    .unwrap();
    let exact_left = f64::from(parent[0]) * 100_000_000. - 100_000_000.;
    let exact_right = f64::from(parent[0]) * 100_000_001. - 100_000_000.;
    assert!(f64::from(result.x0) <= exact_left);
    assert!(f64::from(result.x1) >= exact_right);
}

/// 座標の積和自体をf32で丸めるrendererでも、相殺後の左端8ptをclip外へ落とさない。
#[test]
fn pointwise_f32_rounding_is_not_excluded_by_the_f64_hull() {
    let result = bounds(
        "<< /Subtype /Form /BBox [100000000 0 100000008 10] /Matrix [1.0000001 0 0 1 -100000000 0] >>",
        "<< /XObject << /Fm 1 0 R >> >>",
        [1., 0., 0., 1., 0., 0.],
    )
    .unwrap();
    assert!(result.x0 <= 8.0, "{result:?}");
    assert!(result.x1 >= 16.0, "{result:?}");
}

/// f64では相殺できても、f32の途中の積がoverflowするFormを有限のclipと証明しない。
#[test]
fn intermediate_f32_overflow_does_not_claim_known_form_bounds() {
    assert!(
        bounds(
            "<< /Subtype /Form /BBox [100000000000000000000 100000000000000000000 100000010000000000000 100000010000000000000] /Matrix [200000000000000000000 0 -200000000000000000000 1 0 0] >>",
            "<< /XObject << /Fm 1 0 R >> >>",
            [1., 0., 0., 1., 0., 0.]
        )
        .is_none()
    );
}

/// rendererの非融合f32積和を、f64で計算する実装とは別の参照経路で求める。
fn point32(point: [f32; 2], matrix: [f32; 6]) -> [f32; 2] {
    [
        matrix[0] * point[0] + matrix[2] * point[1] + matrix[4],
        matrix[1] * point[0] + matrix[3] * point[1] + matrix[5],
    ]
}

/// 積和を融合する場合も、同じ原本の座標を囲う保守的な範囲に含める。
fn fused_point32(point: [f32; 2], matrix: [f32; 6]) -> [f32; 2] {
    [
        matrix[0].mul_add(point[0], matrix[2].mul_add(point[1], matrix[4])),
        matrix[1].mul_add(point[0], matrix[3].mul_add(point[1], matrix[5])),
    ]
}

/// 必須属性・唯一性・型・数値を確認できないFormを、小さな領域と推測しない。
#[test]
fn unverified_or_ambiguous_form_geometry_keeps_unknown_occlusion() {
    for body in [
        "<< /Subtype /Form >>",
        "<< /Subtype /Image /BBox [0 0 1 1] >>",
        "<< /Type /Font /Subtype /Form /BBox [0 0 1 1] >>",
        "<< /Subtype /Form /Subtype /Form /BBox [0 0 1 1] >>",
        "<< /Subtype /Form /BBox [0 0 1 1] /B#42ox [2 2 3 3] >>",
        "<< /Subtype /Form /BBox null >>",
        "<< /Subtype /Form /BBox [0 0 1] >>",
        "<< /Subtype /Form /BBox [0 0 1 1 2] >>",
        "<< /Subtype /Form /BBox [0 0 /bad 1] >>",
        "<< /Subtype /Form /BBox [0 0 1e99 1] >>",
        "<< /Subtype /Form /BBox [0 0 1 1] /Matrix [1 0 0 1 0] >>",
        "<< /Subtype /Form /BBox [0 0 1 1] /Matrix [1 0 0 1 0 0 0] >>",
        "<< /Subtype /Form /BBox [0 0 1 1] /FormType 2 >>",
    ] {
        assert!(
            bounds(
                body,
                "<< /XObject << /Fm 1 0 R >> >>",
                [1., 0., 0., 1., 0., 0.]
            )
            .is_none(),
            "{body}"
        );
    }
}

/// PDF nameのescapeを認めつつ、同じ復号名を二回定義したResourceは採用しない。
#[test]
fn escaped_resource_names_require_one_effective_form_owner() {
    let body = "<< /Subtype /Form /BBox [0 0 10 10] >>";
    assert!(
        bounds(
            body,
            "<< /XObject << /F#6D 1 0 R >> >>",
            [1., 0., 0., 1., 0., 0.]
        )
        .is_some()
    );
    for resources in [
        "<< /XObject << /Fm 1 0 R /F#6d 1 0 R >> >>",
        "<< /XObject << /Fm 1 0 R >> /XObject << /Fm 1 0 R >> >>",
        "<< /XObject << /Fm 2 0 R >> >>",
        "<< /XObject << /Fm 1 1 R >> >>",
    ] {
        assert!(bounds(body, resources, [1., 0., 0., 1., 0., 0.]).is_none());
    }
}

/// 省略可能なnull Matrixと逆向きBBoxを、有限な同じclip領域として保持する。
#[test]
fn null_matrix_and_reversed_bbox_keep_their_actual_bounds() {
    let result = bounds(
        "<< /Subtype /Form /BBox [10 9 -2 -3] /Matrix null >>",
        "<< /XObject << /Fm 1 0 R >> >>",
        [1., 0., 0., 1., 0., 0.],
    )
    .unwrap();
    assert!(result.x0 <= -2. && result.y0 <= -3. && result.x1 >= 10. && result.y1 >= 9.);
}

/// 配列とその数値の間接参照は有効世代を使い、別世代へ置換して読まない。
#[test]
fn indirect_arrays_and_coordinates_use_the_effective_generation() {
    let budget = DecodeBudget::default();
    let objects = [
        (
            1,
            (
                0,
                b"<< /Subtype /Form /BBox 2 1 R /Matrix 3 0 R >>".as_slice(),
            ),
        ),
        (2, (1, b"[0 0 4 0 R 10]".as_slice())),
        (3, (0, b"[1 0 0 1 4 5]".as_slice())),
        (4, (0, b"10".as_slice())),
    ]
    .into_iter()
    .collect();
    let mut resolver = ResourceResolver::new(&objects, &budget);
    let result = resolve(
        &budget,
        &mut resolver,
        Some(b"<< /XObject << /Fm 1 0 R >> >>"),
        b"Fm",
        [1., 0., 0., 1., 0., 0.],
    )
    .unwrap();
    assert!(result.x0 <= 4. && result.y0 <= 5. && result.x1 >= 14. && result.y1 >= 15.);
}

/// 各辞書を上限まで一度ずつ読み、それを越える入力で部分的なclip証明を返さない。
#[test]
fn resource_and_form_dictionary_limits_decline_without_partial_bounds() {
    for count in [128, 129] {
        let mut resources = "<< /XObject << /Fm 1 0 R".to_owned();
        for i in 1..count {
            resources.push_str(&format!(" /Other{i} 1 0 R"));
        }
        resources.push_str(" >> >>");
        assert_eq!(
            bounds(
                "<< /Subtype /Form /BBox [0 0 1 1] >>",
                &resources,
                [1., 0., 0., 1., 0., 0.]
            )
            .is_some(),
            count == 128
        );
    }
    for count in [64, 65] {
        let mut body = "<< /Subtype /Form /BBox [0 0 1 1]".to_owned();
        for i in 2..count {
            body.push_str(&format!(" /Other{i} null"));
        }
        body.push_str(" >>");
        assert_eq!(
            bounds(
                &body,
                "<< /XObject << /Fm 1 0 R >> >>",
                [1., 0., 0., 1., 0., 0.]
            )
            .is_some(),
            count == 64
        );
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    /// 回転・反転・shear・大きな平行移動でも、f64と融合・非融合f32の全頂点を覆う。
    #[test]
    fn transformed_form_hull_encloses_all_two_stage_corners(
        a in -2f32..2., b in -2f32..2., c in -2f32..2., d in -2f32..2.,
        tx in -100_000_000f32..100_000_000., ty in -100_000_000f32..100_000_000.,
        x in -10f32..10., y in -10f32..10., w in 0.1f32..10., h in 0.1f32..10.
    ) {
        let parent=[a,b,c,d,-tx,-ty];let local=[1.,0.,0.,1.,tx,ty];
        let right=x+w;let top=y+h;
        let body=format!("<< /Subtype /Form /BBox [{x} {y} {right} {top}] /Matrix [1 0 0 1 {tx} {ty}] >>");
        let result=bounds(&body,"<< /XObject << /Fm 1 0 R >> >>",parent).unwrap();
        for p in [[x,y],[right,y],[right,top],[x,top]] {
            let local64=crate::content_clip::transform(p.map(f64::from),local);
            let actual=crate::content_clip::transform(local64,parent);
            prop_assert!(f64::from(result.x0)<=actual[0] && actual[0]<=f64::from(result.x1));
            prop_assert!(f64::from(result.y0)<=actual[1] && actual[1]<=f64::from(result.y1));
            let combined=crate::parser::concat_matrix(parent,local);
            for actual in [point32(point32(p,local),parent),fused_point32(fused_point32(p,local),parent),point32(p,combined),fused_point32(p,combined)] {
                prop_assert!(result.x0<=actual[0] && actual[0]<=result.x1);
                prop_assert!(result.y0<=actual[1] && actual[1]<=result.y1);
            }
        }
    }
}
