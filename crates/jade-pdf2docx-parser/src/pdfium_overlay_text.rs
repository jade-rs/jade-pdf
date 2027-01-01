//! 本文に重なる大きな字を、本文と分けて読み取る。
//!
//! Pdfiumは重なる同じ字を二重描きとみなして片方を捨てる。透かしの下に同じ字の本文があると、
//! 透かしか本文の字が欠けるため、互いに見えない状態で別々に抽出する。
use crate::{ParseError, ParsedTextElement, decode::DecodeBudget};
use pdfium_render::prelude::*;
use std::{collections::BTreeSet, path::Path};

/// 重なりを調べる、本文に対する字の大きさの下限。
const MIN_SIZE_RATIO: f32 = 1.8;
/// 1ページで調べる大きな字のobjectの上限。
const MAX_LARGE_OBJECTS: usize = 200;

/// Formの外での変換行列。
const IDENTITY: [f32; 6] = [1., 0., 0., 1., 0., 0.];

/// ページの文字objectの大きさと外接矩形。
struct Item {
    /// ページ座標での字の大きさ。
    size: f32,
    /// 左・下・右・上の順の外接矩形。
    bounds: [f32; 4],
}

/// 二つ以上の小さな字に重なる大きな字の番号を、objectの訪問順で返す。
pub(crate) fn find<'a>(
    budget: &DecodeBudget,
    objects: &'a impl PdfPageObjectsCommon<'a>,
) -> Result<BTreeSet<usize>, ParseError> {
    let mut items = Vec::new();
    visit(
        budget,
        objects,
        IDENTITY,
        0,
        &mut |object, matrix| match object.as_text_object() {
            Some(text) => crate::metadata_workspace::push(budget, &mut items, item(text, matrix)),
            None => Ok(()),
        },
    )?;
    let mut sizes: Vec<_> = items
        .iter()
        .map(|item| item.size)
        .filter(|size| *size > 0.0)
        .collect();
    sizes.sort_by(f32::total_cmp);
    let Some(body) = sizes.get(sizes.len() / 2) else {
        return Ok(BTreeSet::new());
    };
    let large: Vec<_> = (0..items.len())
        .filter(|&index| items[index].size >= body * MIN_SIZE_RATIO)
        .collect();
    let mut found = BTreeSet::new();
    if large.len() > MAX_LARGE_OBJECTS {
        return Ok(found);
    }
    for index in large {
        budget.check()?;
        let item = &items[index];
        let covered = items
            .iter()
            .filter(|other| other.size > 0.0 && other.size * MIN_SIZE_RATIO <= item.size)
            .filter(|other| covers(item.bounds, other.bounds))
            .take(2)
            .count();
        if covered == 2 {
            found.insert(index);
        }
    }
    Ok(found)
}

/// 指定した大きな字だけを読み取り、続く抽出では本文だけが見えるようにする。
pub(crate) fn separate(
    budget: &DecodeBudget,
    path: &Path,
    page_number: usize,
    page: &PdfPage<'_>,
    tags: &crate::pdfium_font_tags::Tagged,
    indices: &BTreeSet<usize>,
) -> Result<(String, Vec<ParsedTextElement>), ParseError> {
    show(budget, path, page.objects(), indices, true)?;
    let result = {
        let text = page.text().map_err(|error| pdfium_error(path, error))?;
        let characters = crate::pdfium_text::characters(budget, &text)?;
        crate::pdfium_visible_text::extract(budget, path, page_number, &characters, tags, &[])?
    };
    show(budget, path, page.objects(), indices, false)?;
    Ok(result)
}

/// 指定した番号の文字objectだけか、それ以外の文字objectだけを有効にする。
fn show<'a>(
    budget: &DecodeBudget,
    path: &Path,
    objects: &'a impl PdfPageObjectsCommon<'a>,
    indices: &BTreeSet<usize>,
    listed: bool,
) -> Result<(), ParseError> {
    let mut index = 0;
    visit(budget, objects, IDENTITY, 0, &mut |object, _| {
        let current = index;
        index += 1;
        if indices.contains(&current) == listed {
            object.set_active()
        } else {
            object.set_inactive()
        }
        .map_err(|error| pdfium_error(path, error))
    })
}

/// SDKの失敗を、入力の場所を添えたエラーにする。
fn pdfium_error(path: &Path, error: PdfiumError) -> ParseError {
    ParseError::Pdfium {
        path: path.to_path_buf(),
        message: error.to_string(),
    }
}

/// 文字objectのページ座標での大きさと範囲を求める。得られない値は対象外の0にする。
fn item(text: &PdfPageTextObject<'_>, matrix: [f32; 6]) -> Item {
    let scale = text
        .matrix()
        .map(|own| {
            let (c, d) = (own.c(), own.d());
            (c * matrix[0] + d * matrix[2]).hypot(c * matrix[1] + d * matrix[3])
        })
        .unwrap_or(0.0);
    let size = text.unscaled_font_size().value * scale;
    let bounds = text.bounds().map(|bounds| {
        let rect = bounds.to_rect();
        let mut result = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for x in [rect.left().value, rect.right().value] {
            for y in [rect.bottom().value, rect.top().value] {
                let point = [
                    x * matrix[0] + y * matrix[2] + matrix[4],
                    x * matrix[1] + y * matrix[3] + matrix[5],
                ];
                for axis in 0..2 {
                    result[axis] = result[axis].min(point[axis]);
                    result[axis + 2] = result[axis + 2].max(point[axis]);
                }
            }
        }
        result
    });
    match bounds {
        Ok(bounds) if size.is_finite() && bounds.iter().all(|value| value.is_finite()) => {
            Item { size, bounds }
        }
        _ => Item {
            size: 0.0,
            bounds: [0.0; 4],
        },
    }
}

/// 小さな字の高さの半分以上が、大きな字の範囲に入り込むか。
fn covers(large: [f32; 4], small: [f32; 4]) -> bool {
    let overlap = |axis: usize| large[axis + 2].min(small[axis + 2]) - large[axis].max(small[axis]);
    overlap(0) > 1.0 && overlap(1) > 0.5 * (small[3] - small[1])
}

/// Formの中も含め、文字objectを描画順に訪問する。
fn visit<'a>(
    budget: &DecodeBudget,
    objects: &'a impl PdfPageObjectsCommon<'a>,
    matrix: [f32; 6],
    depth: usize,
    callback: &mut impl FnMut(&mut PdfPageObject<'_>, [f32; 6]) -> Result<(), ParseError>,
) -> Result<(), ParseError> {
    let _ = budget.check_form_depth(depth);
    budget.check()?;
    for mut object in objects.iter() {
        budget.check()?;
        if object.as_text_object().is_some() {
            callback(&mut object, matrix)?;
        } else if let Some(form) = object.as_x_object_form_object()
            && let Some(matrix) = crate::pdfium_clip::form_matrix(&object, matrix)
        {
            visit(budget, form, matrix, depth + 1, callback)?;
        }
    }
    Ok(())
}
