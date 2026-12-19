//! 画像に対応するExtGStateを、所属ページのResourceから解決する。
use crate::{
    decode::DecodeBudget,
    form_clip::Clip,
    metadata,
    metadata_names::resource_name_order,
    resource_resolver::ResourceResolver,
    syntax::{Lexer, Token},
};

/// 継承Resource・間接辞書・世代を検査し、借用したgs名をページ単位で照合する。
pub(crate) fn visit(
    budget: &DecodeBudget,
    source: &[u8],
    contents: &[(usize, Vec<u8>)],
    draw: impl FnMut(usize, &[u8], [f32; 6], super::ImagePaint, Option<&Clip>) -> Option<()>,
) -> Option<()> {
    // gsを含まない本文はResourceを参照しない。誤検出は余分な解決だけで画素を変えない。
    if !contents
        .iter()
        .any(|(_, content)| content.windows(2).any(|word| word == b"gs"))
    {
        return super::visit_clipped(budget, contents, draw);
    }
    let objects = crate::object_index::build(budget, source)?;
    let mut resolver = ResourceResolver::new(&objects, budget);
    let resources = match budget.page_resources(source) {
        Some(resources) => resources,
        None => {
            let pages = budget.page_dictionaries(source);
            let mut resources = budget.metadata_vector(pages.len())?;
            for page in pages {
                let dictionary = metadata::dictionary_iter(page).next();
                resources.push(dictionary.and_then(|dictionary| {
                    resolver
                        .resolve(metadata::value(dictionary, b"Resources").unwrap_or(dictionary))
                        .map(|(resources, _)| resources)
                }));
            }
            resources
        }
    };
    super::visit_resolved(
        budget,
        contents,
        |page, name| {
            let resources = resources.get(page).copied().flatten();
            resolve_state(budget, &mut resolver, resources, name)
        },
        draw,
    )
}

/// ページで一意に解決できるExtGState辞書を、そのobjectから借用する。
pub(crate) fn state_dictionary<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    name: &[u8],
) -> Option<&'a [u8]> {
    let (states, _) = resolver.resolve(metadata::value(resources?, b"ExtGState")?)?;
    resolver.graphics_state(budget, resources?, states, name)
}

/// ページ内の名前だけを照合し、未解決・欠落・停止をno-opと見なさない。
pub(crate) fn resolve_state<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    name: &[u8],
) -> Option<super::paint::Parameters> {
    let state = state_dictionary(budget, resolver, resources, name)?;
    let (parameters, check_device_spaces) = parameters(budget, resolver, state)?;
    if check_device_spaces && !unmodified_device_spaces(budget, resolver, resources?)? {
        return None;
    }
    Some(parameters)
}

/// Device色の既定置換・重複Resourceを未確認へ戻し、通常設定から色変換を推測しない。
pub(crate) fn unmodified_device_spaces<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: &'a [u8],
) -> Option<bool> {
    if !metadata::dictionary_entries_complete(resources) {
        return None;
    }
    let mut spaces = None;
    let mut states = false;
    for (key, value) in metadata::entries(resources)? {
        if budget.is_stopped() {
            return None;
        }
        if resource_name_order(key, "ColorSpace").is_eq() && spaces.replace(value).is_some() {
            return None;
        }
        if resource_name_order(key, "ExtGState").is_eq() {
            if states {
                return None;
            }
            states = true;
        }
    }
    let Some(raw) = spaces else {
        return Some(true);
    };
    let (spaces, _) = resolver.resolve(raw)?;
    if !metadata::dictionary_entries_complete(spaces) {
        return None;
    }
    for (key, _) in metadata::entries(spaces)? {
        if budget.is_stopped() {
            return None;
        }
        if ["DefaultGray", "DefaultRGB", "DefaultCMYK"]
            .iter()
            .any(|name| resource_name_order(key, name).is_eq())
        {
            return Some(false);
        }
    }
    Some(true)
}

/// 通常合成の非stroke alphaとDevice色の検査要否を、一度の辞書走査で求める。
fn parameters<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    state: &'a [u8],
) -> Option<(super::paint::Parameters, bool)> {
    let keys = [
        "Type", "OPM", "AIS", "BM", "CA", "OP", "SA", "SMask", "ca", "op", "TK", "BG2", "UCR2",
        "SM", "FL", "LW", "LC", "LJ", "ML",
    ];
    let mut seen = 0u32;
    let mut opacity = None;
    let mut check_device_spaces = false;
    for (key, value) in metadata::entries(state)? {
        if budget.is_stopped() {
            return None;
        }
        let (value, _) = resolver.resolve(value)?;
        let index = keys
            .iter()
            .position(|name| resource_name_order(key, name).is_eq())?;
        if seen & (1 << index) != 0 {
            return None;
        }
        seen |= 1 << index;
        check_device_spaces |= index >= 11;
        let valid = match index {
            0 => metadata::is_name(value, b"ExtGState"),
            1 => matches!(
                std::str::from_utf8(keyword(value)?)
                    .ok()?
                    .parse::<i32>()
                    .ok()?,
                0 | 1
            ),
            2 | 5 | 9 => keyword(value)? == b"false",
            3 => metadata::is_name(value, b"Normal"),
            4 => alpha(keyword(value)?).is_some(),
            8 => {
                opacity = Some(alpha(keyword(value)?)?);
                true
            }
            // SAはpathのstroke調整であり、画像sampleやstencilの塗りを変更しない。
            6 => {
                let adjust = keyword(value)?;
                check_device_spaces |= adjust == b"false";
                matches!(adjust, b"true" | b"false")
            }
            7 => metadata::is_name(value, b"None"),
            // TKはtext object内のglyph重なりだけを制御し、画像へは影響しない。
            10 => matches!(keyword(value)?, b"true" | b"false"),
            // 開始時の既定関数だけを許可し、任意の黒生成・下色除去関数は推測しない。
            11 | 12 => metadata::is_name(value, b"Default"),
            // SMはsmooth shadingの許容誤差であり、画像のsampleには適用しない。
            13 => alpha(keyword(value)?).is_some(),
            // path専用の平坦度、線幅、端・接合形状、マイター制限は画像を直接変更しない。
            14 => (0.0..=100.0).contains(&crate::page_attributes::number_value(value)?),
            15 => crate::page_attributes::number_value(value)? >= 0.0,
            16 | 17 => matches!(
                std::str::from_utf8(keyword(value)?)
                    .ok()?
                    .parse::<i32>()
                    .ok()?,
                0..=2
            ),
            18 => crate::page_attributes::number_value(value)? >= 1.0,
            _ => false,
        };
        if !valid {
            return None;
        }
    }
    Some((super::paint::Parameters { opacity }, check_device_spaces))
}

/// 空白・コメント以外の余剰tokenを拒否し、単一keywordを借用する。
pub(crate) fn keyword(value: &[u8]) -> Option<&[u8]> {
    let mut lexer = Lexer {
        bytes: value,
        cursor: 0,
    };
    let Token::Word(word) = lexer.next()? else {
        return None;
    };
    lexer.next().is_none().then_some(word)
}

/// PDF十進数を字句で0..=1と検証し、丸めで範囲外を受け入れない。
pub(crate) fn alpha(word: &[u8]) -> Option<f64> {
    let unsigned = word
        .strip_prefix(b"+")
        .or_else(|| word.strip_prefix(b"-"))
        .unwrap_or(word);
    let mut parts = unsigned.split(|byte| *byte == b'.');
    let integer = parts.next()?;
    let fraction = parts.next().unwrap_or(b"");
    if parts.next().is_some()
        || integer.is_empty() && fraction.is_empty()
        || !integer.iter().chain(fraction).all(u8::is_ascii_digit)
    {
        return None;
    }
    let zero = integer.iter().chain(fraction).all(|byte| *byte == b'0');
    if word.starts_with(b"-") && !zero {
        return None;
    }
    let leading_zeros = integer.iter().take_while(|byte| **byte == b'0').count();
    let integer = &integer[leading_zeros..];
    if !integer.is_empty() && (integer != b"1" || fraction.iter().any(|byte| *byte != b'0')) {
        return None;
    }
    std::str::from_utf8(word)
        .ok()?
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// gsがない本文では、使わないResource索引へ追加容量を予約しない。
    #[test]
    fn unused_state_resources_do_not_consume_metadata_budget() {
        let budget = DecodeBudget::new(&crate::ParseLimits {
            max_total_metadata_workspace_bytes: (4 * std::mem::size_of::<(
                usize,
                super::super::State<'_>,
            )>()) as u64,
            ..Default::default()
        });
        let contents = [(0, b"/Im Do".to_vec())];
        let source = b"%PDF-1.7\n1 0 obj << /Type /Page /Resources << >> >> endobj\n%%EOF";
        assert_eq!(
            visit(&budget, source, &contents, |_, _, _, color, _| {
                assert_eq!(color, super::super::ImagePaint::default());
                Some(())
            }),
            Some(())
        );
        budget.check().unwrap();
    }

    /// 同名gsでも別ページの辞書を共有せず、ページごとの塗り状態を保持する。
    #[test]
    fn same_state_name_is_resolved_on_its_page_only() {
        let source = b"%PDF-1.7\n1 0 obj << /Type /Page /Resources << /ExtGState << /S << /OPM 1 >> >> >> >> endobj\n2 0 obj << /Type /Page /Resources << /ExtGState << /S << /ca .5 >> >> >> >> endobj\n%%EOF";
        let contents = [
            (0, b"1 0 0 rg /S gs /Im Do".to_vec()),
            (1, b"0 1 0 rg /S gs /Im Do".to_vec()),
        ];
        let budget = DecodeBudget::default();
        let mut colors = Vec::new();
        visit(&budget, source, &contents, |page, _, _, color, _| {
            colors.push((page, color.color, color.opacity));
            Some(())
        })
        .unwrap();
        assert_eq!(
            colors,
            [
                (0, Some([255, 0, 0]), Some(1.0)),
                (1, Some([0, 255, 0]), Some(0.5))
            ]
        );
        budget.check().unwrap();
    }

    /// 線の調整・平滑度・線の属性だけのgsは画像の描き方を変えないので、不透明のまま扱う。
    #[test]
    fn stroke_only_state_keeps_images_opaque() {
        let source = b"%PDF-1.7\n1 0 obj << /Type /Page /Resources << /ExtGState << /S << /Type /ExtGState /SA false /SM 0.02 /FL 1 /LW 0.5 >> >> >> >> endobj\n%%EOF";
        let contents = [(0, b"/S gs /Im Do".to_vec())];
        let budget = DecodeBudget::default();
        let mut values = Vec::new();
        visit(&budget, source, &contents, |_, _, _, paint, _| {
            values.push(paint.opacity);
            Some(())
        })
        .unwrap();
        assert_eq!(values, [Some(1.0)]);
        budget.check().unwrap();
    }

    /// caとq保存stackをContents境界で保持し、別ページの既定値とは混同しない。
    #[test]
    fn opacity_and_saved_state_cross_contents_on_their_page_only() {
        let source = b"%PDF-1.7\n1 0 obj << /Type /Page /Resources << /ExtGState << /S << /ca .25 >> >> >> >> endobj\n2 0 obj << /Type /Page >> endobj\n%%EOF";
        let contents = [
            (0, b"q /S gs".to_vec()),
            (1, b"/Im Do".to_vec()),
            (0, b"/Im Do Q /Im Do".to_vec()),
        ];
        let budget = DecodeBudget::default();
        let mut values = Vec::new();
        visit(&budget, source, &contents, |page, _, _, paint, _| {
            values.push((page, paint.opacity));
            Some(())
        })
        .unwrap();
        assert_eq!(values, [(1, Some(1.0)), (0, Some(0.25)), (0, Some(1.0))]);
        budget.check().unwrap();
    }
}
