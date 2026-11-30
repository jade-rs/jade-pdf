//! Form内部の描画を推測せず、必須BBoxによるclipの外へ遮蔽範囲を広げない。
use crate::{
    ParsedBounds,
    decode::DecodeBudget,
    metadata,
    resource_resolver::ResourceResolver,
    syntax::{Lexer, Token},
};

/// 一意なFormと有限なBBox/Matrixだけを解決し、未知なら従来の全面遮蔽へ戻す。
pub(super) fn resolve<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    resources: Option<&'a [u8]>,
    name: &[u8],
    parent: [f32; 6],
) -> Option<ParsedBounds> {
    let objects = field(budget, resolver, resources?, b"XObject")??;
    if !metadata::dictionary_entries_complete(objects) {
        return None;
    }
    let mut selected = None;
    for (index, (key, value)) in metadata::entries(objects)?.enumerate() {
        if budget.is_stopped() || index >= 128 {
            return None;
        }
        if crate::metadata_names::same_resource_name(key, name) && selected.replace(value).is_some()
        {
            return None;
        }
    }
    let (body, Some(_)) = resolver.resolve(selected?)? else {
        return None;
    };
    let mut lexer = Lexer {
        bytes: body,
        cursor: 0,
    };
    if !matches!(lexer.next()?, Token::Open(true)) {
        return None;
    }
    let dictionary = metadata::dictionary_iter(body).next()?;
    if field(budget, resolver, dictionary, b"Type")?
        .is_some_and(|v| !metadata::is_name(v, b"XObject"))
        || !metadata::is_name(field(budget, resolver, dictionary, b"Subtype")??, b"Form")
    {
        return None;
    }
    if let Some(value) = field(budget, resolver, dictionary, b"FormType")? {
        let mut lexer = Lexer {
            bytes: value,
            cursor: 0,
        };
        let Token::Word(raw) = lexer.next()? else {
            return None;
        };
        if lexer.next().is_some() || std::str::from_utf8(raw).ok()?.parse::<i64>().ok()? != 1 {
            return None;
        }
    }
    let bbox_value = field(budget, resolver, dictionary, b"BBox")??;
    let bbox = numbers::<4>(budget, resolver, bbox_value)?;
    let local = match field(budget, resolver, dictionary, b"Matrix")? {
        Some(value) => numbers::<6>(budget, resolver, value)?,
        None => [1., 0., 0., 1., 0., 0.],
    };
    let matrix = crate::parser::concat_matrix(parent, local);
    if !matrix.iter().all(|v| v.is_finite()) {
        return None;
    }
    let original_corners = [
        [bbox[0], bbox[1]],
        [bbox[2], bbox[1]],
        [bbox[2], bbox[3]],
        [bbox[0], bbox[3]],
    ];
    // 既存IRのf32合成と二段のf64変換を共に覆い、平行移動の相殺で範囲を縮めない。
    let mut corners = [[0.; 2]; 8];
    for (index, p) in original_corners.into_iter().enumerate() {
        let p = p.map(f64::from);
        corners[index * 2] = crate::content_clip::transform(p, matrix);
        let local_point = crate::content_clip::transform(p, local);
        corners[index * 2 + 1] = crate::content_clip::transform(local_point, parent);
    }
    if corners
        .iter()
        .flatten()
        .any(|v| !v.is_finite() || v.abs() > f64::from(f32::MAX))
    {
        return None;
    }
    // f32への丸めでclip外接矩形を縮めず、端へ接するstrokeも保守的に遮蔽する。
    let low = |axis| {
        (corners
            .iter()
            .map(|p| p[axis])
            .fold(f64::INFINITY, f64::min) as f32)
            .next_down()
    };
    let high = |axis| {
        (corners
            .iter()
            .map(|p| p[axis])
            .fold(f64::NEG_INFINITY, f64::max) as f32)
            .next_up()
    };
    let bounds = ParsedBounds {
        x0: low(0),
        y0: low(1),
        x1: high(0),
        y1: high(1),
    };
    [bounds.x0, bounds.y0, bounds.x1, bounds.y1]
        .iter()
        .all(|v| v.is_finite())
        .then_some(bounds)
}

/// 重複key・破損・過大な辞書では、既知値を選び直してFormの範囲を縮めない。
fn field<'a>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    dictionary: &'a [u8],
    key: &[u8],
) -> Option<Option<&'a [u8]>> {
    if budget.is_stopped() || !metadata::dictionary_entries_complete(dictionary) {
        return None;
    }
    let mut selected = None;
    for (index, (name, value)) in metadata::entries(dictionary)?.enumerate() {
        if budget.is_stopped() || index >= 64 {
            return None;
        }
        if crate::syntax::name_is(name, key) && selected.replace(value).is_some() {
            return None;
        }
    }
    match selected {
        None => Some(None),
        Some(value) => {
            let (value, _) = resolver.resolve(value)?;
            Some((value.trim_ascii() != b"null").then_some(value))
        }
    }
}

/// 配列と各数値の有効参照を解決し、個数・末尾・有限値を固定容量で確認する。
fn numbers<'a, const N: usize>(
    budget: &DecodeBudget,
    resolver: &mut ResourceResolver<'_, 'a>,
    value: &'a [u8],
) -> Option<[f32; N]> {
    let mut output = [0.; N];
    let mut count = 0;
    for value in metadata::array_entries(value, N)? {
        if budget.is_stopped() {
            return None;
        }
        let (value, _) = resolver.resolve(value?)?;
        let mut lexer = Lexer {
            bytes: value,
            cursor: 0,
        };
        let Token::Word(raw) = lexer.next()? else {
            return None;
        };
        let number = crate::page_attributes::number_value(raw)?;
        if lexer.next().is_some() || !number.is_finite() {
            return None;
        }
        *output.get_mut(count)? = number;
        count += 1;
    }
    (count == N).then_some(output)
}

#[cfg(test)]
#[path = "source_form_occlusion_bounds_tests.rs"]
mod tests;
