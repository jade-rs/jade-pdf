//! stroke用ExtGStateを所属ページで解決し、未対応の合成・mask・効果を引き継がない。
use crate::{decode::DecodeBudget, metadata, resource_resolver::ResourceResolver};

/// 完全かつ一意なgs辞書の、stroke alpha差分だけを返す。
pub(in crate::parser) fn resolve<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    name: &[u8],
) -> Option<Option<f64>> {
    resolve_state(budget, resolver, resources, name, false, false)
}

/// 原本縦罫線の検証では、既定のBG2/UCR2と有限なSMも効果を推測せず解決する。
pub(in crate::parser) fn resolve_with_defaults<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    name: &[u8],
) -> Option<Option<f64>> {
    resolve_state(budget, resolver, resources, name, true, false)
}

/// 細い塗り矩形では、stroke用CAを流用せずfill用caだけを独立に解決する。
pub(in crate::parser) fn resolve_fill_with_defaults<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    name: &[u8],
) -> Option<Option<f64>> {
    resolve_state(budget, resolver, resources, name, true, true)
}

/// 既存罫線の受理範囲を保ち、呼出し元が許可した既定値だけを追加する。
fn resolve_state<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    name: &[u8],
    defaults: bool,
    fill: bool,
) -> Option<Option<f64>> {
    let (states, _) = resolver.resolve(metadata::value(resources?, b"ExtGState")?)?;
    let state = resolver.graphics_state(budget, resources?, states, name)?;
    let keys = [
        "Type", "CA", "ca", "BM", "SMask", "AIS", "OP", "op", "OPM", "SA", "TK", "BG2", "UCR2",
        "SM",
    ];
    let mut seen = 0_u16;
    let mut opacity = None;
    for (key, value) in metadata::entries(state)? {
        if budget.is_stopped() {
            return None;
        }
        let index = keys
            .iter()
            .position(|name| crate::metadata_names::resource_name_order(key, name).is_eq())
            .or_else(|| crate::syntax::name_is(key, b"LW").then_some(keys.len()))
            .or_else(|| crate::syntax::name_is(key, b"LC").then_some(keys.len() + 1))?;
        if seen & (1 << index) != 0 {
            return None;
        }
        seen |= 1 << index;
        let (value, _) = resolver.resolve(value)?;
        let valid = match index {
            index if index == keys.len() => line_width(value).is_some(),
            index if index == keys.len() + 1 => line_cap(value).is_some(),
            0 => metadata::is_name(value, b"ExtGState"),
            1 => {
                let value = crate::parser::image_draws::resources::alpha(
                    crate::parser::image_draws::resources::keyword(value)?,
                )?;
                if !fill {
                    opacity = Some(value);
                }
                true
            }
            2 => {
                let value = crate::parser::image_draws::resources::alpha(
                    crate::parser::image_draws::resources::keyword(value)?,
                )?;
                if fill {
                    opacity = Some(value);
                }
                true
            }
            3 => metadata::is_name(value, b"Normal"),
            4 => metadata::is_name(value, b"None"),
            5 | 6 | 7 | 9 | 10 => matches!(
                crate::parser::image_draws::resources::keyword(value)?,
                b"true" | b"false"
            ),
            8 => matches!(
                crate::parser::image_draws::resources::keyword(value)?,
                b"0" | b"1"
            ),
            11 | 12 if defaults => metadata::is_name(value, b"Default"),
            13 if defaults => crate::parser::image_draws::resources::keyword(value)
                .and_then(crate::page_attributes::number_value)
                .is_some_and(|v| v.is_finite() && (0.0..=1.0).contains(&v)),
            _ => false,
        };
        if !valid {
            return None;
        }
    }
    Some(opacity)
}

/// Device色が既定置換されていないことを確認し、未知の色変換から黒を推測しない。
pub(in crate::parser) fn native_device<'a>(
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    components: Option<usize>,
) -> bool {
    let name = match components {
        Some(1) => "DefaultGray",
        Some(3) => "DefaultRGB",
        Some(4) => "DefaultCMYK",
        _ => return false,
    };
    let Some(raw) = resources.and_then(|r| metadata::value(r, b"ColorSpace")) else {
        return true;
    };
    let Some((spaces, _)) = resolver.resolve(raw) else {
        return false;
    };
    if !metadata::dictionary_entries_complete(spaces) {
        return false;
    }
    metadata::entries(spaces).is_some_and(|mut entries| {
        !entries.any(|(key, _)| crate::metadata_names::resource_name_order(key, name).is_eq())
    })
}

/// 互換入力でも最寄りの非null Resourcesを親から解決し、循環と世代違いを拒否する。
pub(in crate::parser) fn inherited<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    mut node: &'a [u8],
) -> Option<Option<&'a [u8]>> {
    let mut visited = crate::metadata_workspace::Set::default();
    loop {
        if budget.is_stopped() {
            return None;
        }
        if let Some(raw) = metadata::value(node, b"Resources") {
            let (resources, _) = resolver.resolve(raw)?;
            if !crate::page_attributes::is_null(resources) {
                return metadata::dictionary_entries_complete(resources).then_some(Some(resources));
            }
        }
        let Some(parent) = metadata::value(node, b"Parent") else {
            return Some(None);
        };
        if crate::page_attributes::is_null(parent) {
            return Some(None);
        }
        let reference = metadata::reference_with_generation(parent)?;
        if !visited.try_insert(budget, reference)? {
            return None;
        }
        let (next, _) = resolver.resolve(parent)?;
        if !metadata::dictionary_entries_complete(next) {
            return None;
        }
        node = next;
    }
}

/// PDFの線幅は非負で、0は出力装置の最小幅を表す。
fn line_width(value: &[u8]) -> Option<f32> {
    crate::page_attributes::number_value(value).filter(|width| *width >= 0.)
}

/// 線端形状はPDFの整数指定0（butt）、1（round）、2（square）のいずれかに限る。
fn line_cap(value: &[u8]) -> Option<u8> {
    let word = crate::parser::image_draws::resources::keyword(value)?;
    match std::str::from_utf8(word).ok()?.parse::<i8>().ok()? {
        cap @ 0..=2 => Some(cap as u8),
        _ => None,
    }
}

/// 不透明度の確認で解決した辞書から明示線幅を取得する。
pub(in crate::parser) fn resolved_width<'a>(
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    name: &[u8],
) -> Option<f32> {
    let state = resolver.cached_graphics_state(resources?, name)?;
    let (value, _) = resolver.resolve(metadata::value(state, b"LW")?)?;
    line_width(value)
}

/// 不透明度の確認で解決した辞書から対角線の幅と線端を一度に取得する。
pub(in crate::parser) fn resolved_diagonal_style<'a>(
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    name: &[u8],
) -> Option<(Option<f32>, Option<u8>)> {
    let state = resolver.cached_graphics_state(resources?, name)?;
    let mut width = None;
    let mut cap = None;
    for (key, value) in metadata::entries(state)? {
        if crate::syntax::name_is(key, b"LW") {
            width = line_width(resolver.resolve(value)?.0);
        } else if crate::syntax::name_is(key, b"LC") {
            cap = line_cap(resolver.resolve(value)?.0);
        }
    }
    Some((width, cap))
}
