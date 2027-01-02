//! 後から描かれた図形・画像・注釈に隠れて見えない文字を、本文として残さない。
//!
//! 重なりだけでは、乗算の蛍光ペンや切り抜きの下の見える文字まで消してしまう。
//! 候補の文字がある場合とない場合のページを描き比べ、画素が変わらない文字だけを取り除く。
use crate::{ParseError, ParsedBounds, ParsedTextElement, decode::DecodeBudget};
use pdfium_render::prelude::*;

/// 矩形の左・下・右・上（pt）。
type Rect = [f32; 4];

/// 描き比べる画像の、1ptあたりの画素数。
const SCALE: f32 = 2.0;
/// 描き比べる画像の画素数の上限。大きな用紙では縮小する。
const MAX_PIXELS: f32 = 16_000_000.0;
/// 文字を隠す図形とみなす辺の長さの下限（pt）。これより細い塗りは、文字に引いた取消線とみなす。
const MIN_COVER_PT: f32 = 3.0;
/// 画像がページの面積のこの割合以上を占めるなら、スキャンしたページとみなす。
const SCAN_RATIO: f32 = 0.5;
/// 画像に何も写っていないとみなす、画素の各色の最大と最小の差。圧縮の乱れを許す。
const BLANK_RANGE: u8 = 24;
/// 画像が下の文字を写しているとみなす、画像がある絵とない絵の明るさの相関の下限。
const PICTURED_CORRELATION: f64 = 0.8;
/// 同じ文字の矩形とみなす差（pt）。
const TOLERANCE_PT: f32 = 0.01;
/// Formの外での変換行列。
const IDENTITY: [f32; 6] = [1., 0., 0., 1., 0., 0.];

/// 一部の文字だけが隠れたobjectの、隠れた1文字。
struct Hidden {
    /// Unicodeの値。
    value: u32,
    /// ページ座標の字形の矩形。
    bounds: Rect,
}

/// ページから取り除いた文字の記録。
#[derive(Default)]
pub(crate) struct Removed {
    /// 一つでも取り除いたか。
    any: bool,
    /// objectごとは消せず、抽出のときに除く文字。
    partial: Vec<Hidden>,
    /// 文字を隠していた注釈の、ページ座標の範囲とRGB hexの色。注釈は本文の図形としては解析されない。
    annotations: Vec<(ParsedBounds, String)>,
}

impl Removed {
    /// 文字を隠していた注釈の範囲と色を取り出す。
    pub(crate) fn take_annotations(&mut self) -> Vec<(ParsedBounds, String)> {
        std::mem::take(&mut self.annotations)
    }

    /// 隠れた文字がページにあったか。
    pub(crate) fn any(&self) -> bool {
        self.any
    }

    /// 一部だけが隠れたobjectの文字を、ページの文字番号ごとの除外へ加える。
    pub(crate) fn exclude(
        &self,
        budget: &DecodeBudget,
        characters: &PdfPageTextChars<'_>,
        excluded: &mut Vec<bool>,
    ) -> Result<(), ParseError> {
        if self.partial.is_empty() {
            return Ok(());
        }
        if excluded.is_empty() {
            *excluded = crate::metadata_workspace::vector(budget, characters.len())?;
            excluded.resize(characters.len(), false);
        }
        for character in characters.iter() {
            budget.check()?;
            let Ok(bounds) = character.tight_bounds().map(|bounds| rect(&bounds)) else {
                continue;
            };
            let value = character.unicode_value();
            let first = self
                .partial
                .partition_point(|hidden| hidden.bounds[0] < bounds[0] - TOLERANCE_PT);
            if self.partial[first..]
                .iter()
                .take_while(|hidden| hidden.bounds[0] <= bounds[0] + TOLERANCE_PT)
                .any(|hidden| {
                    hidden.value == value
                        && (0..4).all(|i| (hidden.bounds[i] - bounds[i]).abs() <= TOLERANCE_PT)
                })
                && let Some(flag) = excluded.get_mut(character.index())
            {
                *flag = true;
            }
        }
        Ok(())
    }

    /// 隠れた文字に触れる文字列だけを、見える文字から組み直した文字列に置き換える。
    ///
    /// 見える文字に過不足があれば`None`を返す。
    pub(crate) fn replace_touched(
        &self,
        budget: &DecodeBudget,
        whole: Vec<ParsedTextElement>,
        visible: &[ParsedTextElement],
    ) -> Result<Option<Vec<ParsedTextElement>>, ParseError> {
        let area = |bounds: ParsedBounds| [bounds.x0, bounds.y0, bounds.x1, bounds.y1];
        // 見える文字列ごとの、置き場所になる元の文字列。矩形の縁の句読点などは、前の文字に続ける。
        let mut owners = crate::metadata_workspace::vector(budget, visible.len())?;
        let mut previous = 0;
        for piece in visible {
            budget.check()?;
            let point = center(area(piece.bounds));
            previous = whole
                .iter()
                .position(|element| holds(area(element.bounds), point))
                .unwrap_or(previous);
            owners.push(previous);
        }
        let mut result = crate::metadata_workspace::vector(budget, whole.len())?;
        for (index, element) in whole.into_iter().enumerate() {
            budget.check()?;
            let bounds = area(element.bounds);
            let touched = self
                .partial
                .iter()
                .any(|hidden| intersection(hidden.bounds, bounds).is_some());
            if !touched {
                crate::metadata_workspace::push(budget, &mut result, element)?;
                continue;
            }
            for (piece, owner) in visible.iter().zip(&owners) {
                if *owner == index {
                    crate::metadata_workspace::push(budget, &mut result, piece.clone())?;
                }
            }
        }
        Ok((letters(&result) == letters(visible)).then_some(result))
    }
}

/// 後から描かれた不透明な塗りに中身が隠れうる文字object。
struct Candidate {
    /// 文字objectだけを数えた、描画順の番号。
    order: usize,
    /// ページ座標の外接矩形。
    bounds: Rect,
}

/// ページの文字objectと塗りの重なり。
#[derive(Default)]
struct Layers {
    /// 描画順の、文字objectの外接矩形。
    texts: Vec<Rect>,
    /// 塗りの外接矩形と、それより先に描かれた文字objectの数。
    covers: Vec<(Rect, usize)>,
    /// 画像の外接矩形と、それより先に描かれた文字objectの数。
    images: Vec<(Rect, usize)>,
    /// スキャンした可能性のあるページの画像の、`images`と同じ記録。
    scans: Vec<(Rect, usize)>,
}

impl Layers {
    /// 後から描かれたものに少しでも重なる文字objectを、描画順に選ぶ。
    fn candidates(
        &self,
        budget: &DecodeBudget,
        annotations: &[Rect],
    ) -> Result<Vec<Candidate>, ParseError> {
        // 注釈は、ページの全ての文字より後に描かれる。
        let last = annotations.iter().map(|bounds| (*bounds, self.texts.len()));
        let mut covers: Vec<_> = self
            .covers
            .iter()
            .chain(&self.images)
            .chain(&self.scans)
            .copied()
            .chain(last)
            .collect();
        covers.sort_by(|left, right| left.0[1].total_cmp(&right.0[1]));
        let tallest = covers
            .iter()
            .map(|(cover, _)| cover[3] - cover[1])
            .fold(0.0, f32::max);
        let mut found = Vec::new();
        for (order, &bounds) in self.texts.iter().enumerate() {
            budget.check()?;
            let first = covers.partition_point(|(cover, _)| cover[1] < bounds[1] - tallest);
            if covers[first..]
                .iter()
                .take_while(|(cover, _)| cover[1] < bounds[3])
                .any(|(cover, before)| order < *before && intersection(*cover, bounds).is_some())
            {
                crate::metadata_workspace::push(budget, &mut found, Candidate { order, bounds })?;
            }
        }
        Ok(found)
    }

    /// スキャンしたページらしければ、文字より後に描かれた画像を`scans`へ移す。
    ///
    /// スキャンしたページでは、画像の下の文字が、見えている内容の認識結果でありうる。
    fn split_scans(&mut self, [width, height]: [f32; 2]) {
        let area: f32 = self
            .images
            .iter()
            .filter_map(|(image, _)| intersection(*image, [0.0, 0.0, width, height]))
            .map(|image| (image[2] - image[0]) * (image[3] - image[1]))
            .sum();
        if area >= SCAN_RATIO * width * height {
            self.scans.append(&mut self.images);
        }
    }
}

/// 塗りに隠れて見えない文字をページから取り除き、一部だけが隠れたobjectの文字を返す。
pub(crate) fn remove(
    budget: &DecodeBudget,
    path: &std::path::Path,
    page: &PdfPage<'_>,
) -> Result<Removed, ParseError> {
    let mut layers = Layers::default();
    collect(budget, page.objects(), IDENTITY, 0, &mut layers)?;
    layers.split_scans([page.width().value, page.height().value]);
    let annotations = annotations(budget, page)?;
    let candidates = layers.candidates(budget, &annotations)?;
    if candidates.is_empty() {
        return Ok(Removed::default());
    }
    // 付箋などの印の下の文字を消さないよう、塗りと画像は注釈を描かずに確かめる。
    let covers: Vec<_> = layers.covers.iter().map(|(cover, _)| *cover).collect();
    let images: Vec<_> = layers.images.iter().map(|(image, _)| *image).collect();
    let scans: Vec<_> = layers.scans.iter().map(|(scan, _)| *scan).collect();
    let mut tests = Vec::new();
    for (covers, images, scans, annotated) in [
        (
            covers.as_slice(),
            images.as_slice(),
            scans.as_slice(),
            false,
        ),
        (annotations.as_slice(), &[], &[], true),
    ] {
        if !(covers.is_empty() && images.is_empty() && scans.is_empty())
            && let Some(mut changes) = Changes::render(budget, path, page, &candidates, annotated)?
        {
            if !images.is_empty() {
                changes.render_without_images(budget, path, page)?;
            }
            tests.push((covers, images, scans, changes));
        }
    }
    // 文字の中心を含む範囲のうち、条件を満たすものがあるか。下の文字を写した画像は、文字を隠していない。
    let hides = |bounds: Rect, test: &dyn Fn(Rect, &Changes) -> bool| {
        let point = center(bounds);
        tests.iter().any(|(covers, images, _, changes)| {
            covers
                .iter()
                .any(|cover| holds(*cover, point) && test(*cover, changes))
                || images.iter().any(|image| {
                    holds(*image, point)
                        && test(*image, changes)
                        && !changes.is_pictured(page, bounds, *image)
                })
        })
    };
    // 全体が一つの塗りに収まるobjectは、文字へ分けずに消す。
    let (whole, partial): (Vec<_>, Vec<_>) = candidates.into_iter().partition(|candidate| {
        hides(candidate.bounds, &|cover, changes| {
            contains(cover, candidate.bounds) && !changes.any(page, candidate.bounds)
        }) || tests.iter().any(|(_, _, scans, changes)| {
            // 何も写っていない場所の文字は、画像の認識結果ではない。
            scans.iter().any(|scan| contains(*scan, candidate.bounds))
                && !changes.any(page, candidate.bounds)
                && changes.is_blank(page, candidate.bounds)
        })
    });
    let mut result = Removed {
        any: !whole.is_empty(),
        ..Default::default()
    };
    let mut removed: Vec<_> = whole.iter().map(|text| center(text.bounds)).collect();
    for_each_text(budget, page.objects(), &mut |order, object| {
        if listed(&whole, order)
            && let Some(text) = object.as_text_object_mut()
        {
            text.set_text("").map_err(|error| failure(path, error))?;
        }
        Ok(())
    })?;
    let scanned = covers.is_empty() && images.is_empty() && annotations.is_empty();
    if !(scanned || partial.is_empty()) {
        set_visible(budget, path, page, |order| listed(&partial, order))?;
        let text = page.text().map_err(|error| failure(path, error))?;
        let characters = crate::pdfium_text::characters(budget, &text)?;
        for character in characters.iter() {
            budget.check()?;
            let value = character.unicode_value();
            let Ok(bounds) = character.tight_bounds().map(|bounds| rect(&bounds)) else {
                continue;
            };
            if char::from_u32(value).is_some_and(char::is_whitespace) {
                continue;
            }
            if hides(bounds, &|cover, changes| {
                intersection(cover, bounds).is_some_and(|covered| !changes.any(page, covered))
            }) {
                crate::metadata_workspace::push(budget, &mut removed, center(bounds))?;
                crate::metadata_workspace::push(
                    budget,
                    &mut result.partial,
                    Hidden { value, bounds },
                )?;
            }
        }
        drop(characters);
        drop(text);
        set_visible(budget, path, page, |_| true)?;
    }
    for &bounds in &annotations {
        if removed.iter().any(|point| holds(bounds, *point))
            && let Some((_, _, _, changes)) = tests.last()
            && let Some(color) = changes.color(page, center(bounds))
        {
            let [x0, y0, x1, y1] = bounds;
            result
                .annotations
                .push((ParsedBounds { x0, y0, x1, y1 }, color));
        }
    }
    result
        .partial
        .sort_by(|left, right| left.bounds[0].total_cmp(&right.bounds[0]));
    result.any |= !result.partial.is_empty();
    Ok(result)
}

/// 候補の文字の有無で変わる画素。
struct Changes {
    /// 画素ごとの、色が変わったか。
    pixels: Vec<bool>,
    /// 候補の文字がある場合のページの、RGBAの画素。
    page: Vec<u8>,
    /// 文字より後に描いた画像を除いたページの、`page`と同じ形の画素。画像がなければ空。
    bare: Vec<u8>,
    /// 画像の幅と高さ。
    size: [i32; 2],
    /// ページ座標を画素へ移す描画設定。
    config: PdfRenderConfig,
}

impl Changes {
    /// 候補の文字がある場合とない場合のページを描き比べる。描けないページは`None`にする。
    fn render(
        budget: &DecodeBudget,
        path: &std::path::Path,
        page: &PdfPage<'_>,
        candidates: &[Candidate],
        annotated: bool,
    ) -> Result<Option<Self>, ParseError> {
        let (width, height) = (page.width().value, page.height().value);
        let scale = SCALE.min((MAX_PIXELS / (width * height)).sqrt());
        let size = [width, height].map(|side| (side * scale).round().max(1.0) as i32);
        if !(scale.is_finite() && scale > 0.0) {
            return Ok(None);
        }
        let config = PdfRenderConfig::new()
            .set_target_size(size[0], size[1])
            .set_format(PdfBitmapFormat::BGRA)
            .set_clear_color(PdfColor::WHITE)
            .render_form_data(false)
            .render_annotations(annotated);
        let draw = || {
            page.render_with_config(&config)
                .map(|bitmap| bitmap.as_rgba_bytes())
        };
        let Ok(before) = draw() else {
            return Ok(None);
        };
        set_visible(budget, path, page, |order| !listed(candidates, order))?;
        let after = draw();
        set_visible(budget, path, page, |_| true)?;
        let Ok(after) = after else {
            return Ok(None);
        };
        let count = size[0] as usize * size[1] as usize;
        if before.len() != count * 4 || after.len() != before.len() {
            return Ok(None);
        }
        let pixels = before
            .chunks_exact(4)
            .zip(after.chunks_exact(4))
            .map(|(before, after)| before != after)
            .collect();
        Ok(Some(Self {
            pixels,
            page: before,
            bare: Vec::new(),
            size,
            config,
        }))
    }

    /// 文字より後に描いた画像を除いたページを描く。描けなければ、画像は文字を写していないとみなす。
    fn render_without_images(
        &mut self,
        budget: &DecodeBudget,
        path: &std::path::Path,
        page: &PdfPage<'_>,
    ) -> Result<(), ParseError> {
        set_images_visible(budget, path, page.objects(), 0, &mut false, false)?;
        let bare = page
            .render_with_config(&self.config)
            .map(|bitmap| bitmap.as_rgba_bytes());
        set_images_visible(budget, path, page.objects(), 0, &mut false, true)?;
        if let Ok(bare) = bare
            && bare.len() == self.page.len()
        {
            self.bare = bare;
        }
        Ok(())
    }

    /// 画像が、下にある文字をそのまま写しているか。
    ///
    /// 半透明の図を、背景ごと不透明な画像に焼き込んで重ねる作成ソフトがある。その画像の下の文字は、
    /// 画像の絵として見えている。
    fn is_pictured(
        &self,
        page: &PdfPage<'_>,
        [left, bottom, right, top]: Rect,
        image: Rect,
    ) -> bool {
        if self.bare.is_empty() {
            return false;
        }
        let margin = (top - bottom) / 2.0;
        let around = [left - margin, bottom - margin, right + margin, top + margin];
        // 画像の外の文字は、どちらの絵でも同じなので比べない。
        let Some(rows) = intersection(around, image).and_then(|around| self.rows(page, around, -1))
        else {
            return false;
        };
        let light = |pixel: &[u8]| {
            pixel[..3]
                .iter()
                .map(|channel| f64::from(*channel))
                .sum::<f64>()
        };
        let (mut count, mut sums, mut squares, mut product) = (0.0, [0.0; 2], [0.0; 2], 0.0);
        for (start, end) in rows {
            let range = start * 4..(end + 1) * 4;
            for (shown, bare) in self.page[range.clone()]
                .chunks_exact(4)
                .zip(self.bare[range].chunks_exact(4))
            {
                let values = [light(shown), light(bare)];
                count += 1.0;
                product += values[0] * values[1];
                for (index, value) in values.into_iter().enumerate() {
                    sums[index] += value;
                    squares[index] += value * value;
                }
            }
        }
        let spread = |index: usize| count * squares[index] - sums[index] * sums[index];
        let scale = (spread(0) * spread(1)).sqrt();
        scale > 0.0 && (count * product - sums[0] * sums[1]) / scale >= PICTURED_CORRELATION
    }

    /// ページ座標の点に見える色を、RGB hexで返す。
    fn color(&self, page: &PdfPage<'_>, [x, y]: [f32; 2]) -> Option<String> {
        let (x, y) = page
            .points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), &self.config)
            .ok()?;
        let column = usize::try_from(x).ok()?;
        let width = usize::try_from(self.size[0]).ok()?;
        let start = (usize::try_from(y).ok()? * width + column) * 4;
        let pixel = self.page.get(start..start + 3).filter(|_| column < width)?;
        Some(format!("{:02X}{:02X}{:02X}", pixel[0], pixel[1], pixel[2]))
    }

    /// ページ座標の範囲の内側で、一つでも画素が変わったか。位置が分からない範囲も変わったとみなす。
    fn any(&self, page: &PdfPage<'_>, bounds: Rect) -> bool {
        // 塗りの縁の画素には、外側の文字の色が混ざることがある。
        self.rows(page, bounds, -1).is_none_or(|mut rows| {
            rows.any(|(start, end)| self.pixels[start..=end].contains(&true))
        })
    }

    /// ページ座標の範囲と、その周りの字の高さの半分までが、ほぼ一色か。
    ///
    /// 認識結果の位置は原本の字から少しずれることがあるため、周りも調べる。
    fn is_blank(&self, page: &PdfPage<'_>, [left, bottom, right, top]: Rect) -> bool {
        let margin = (top - bottom) / 2.0;
        let around = [left - margin, bottom - margin, right + margin, top + margin];
        let (mut low, mut high) = ([u8::MAX; 3], [u8::MIN; 3]);
        let Some(rows) = self.rows(page, around, 0) else {
            return false;
        };
        for (start, end) in rows {
            for pixel in self.page[start * 4..(end + 1) * 4].chunks_exact(4) {
                for channel in 0..3 {
                    low[channel] = low[channel].min(pixel[channel]);
                    high[channel] = high[channel].max(pixel[channel]);
                }
            }
        }
        (0..3).all(|channel| high[channel].saturating_sub(low[channel]) <= BLANK_RANGE)
    }

    /// ページ座標の範囲を、各行の画素番号の最初と最後にする。幅のある範囲は`grow`画素だけ広げる。
    fn rows(
        &self,
        page: &PdfPage<'_>,
        [left, bottom, right, top]: Rect,
        grow: i32,
    ) -> Option<impl Iterator<Item = (usize, usize)> + use<>> {
        let pixel = |x: f32, y: f32| {
            page.points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), &self.config)
                .ok()
        };
        let (start, end) = (pixel(left, bottom)?, pixel(right, top)?);
        let side = |a: i32, b: i32, limit: i32| {
            let (low, high) = (a.min(b), a.max(b));
            let (low, high) = if high - low > 2 {
                (low - grow, high + grow)
            } else {
                (low, high)
            };
            low.clamp(0, limit - 1) as usize..=high.clamp(0, limit - 1) as usize
        };
        let columns = side(start.0, end.0, self.size[0]);
        let width = self.size[0] as usize;
        Some(
            side(start.1, end.1, self.size[1])
                .map(move |row| (row * width + columns.start(), row * width + columns.end())),
        )
    }
}

/// Formの中も含め、文字objectの範囲と、不透明な塗りの範囲を描画順に集める。
fn collect<'a>(
    budget: &DecodeBudget,
    objects: &'a impl PdfPageObjectsCommon<'a>,
    matrix: [f32; 6],
    depth: usize,
    layers: &mut Layers,
) -> Result<(), ParseError> {
    let _ = budget.check_form_depth(depth);
    budget.check()?;
    for object in objects.iter() {
        budget.check()?;
        if let Some(form) = object.as_x_object_form_object() {
            if let Some(matrix) = crate::pdfium_clip::form_matrix(&object, matrix) {
                collect(budget, form, matrix, depth + 1, layers)?;
            } else {
                // 番号を、全ての文字objectを数える側とそろえる。
                for_each_text(budget, form, &mut |_, _| {
                    crate::metadata_workspace::push(budget, &mut layers.texts, [0.0; 4])
                })?;
            }
            continue;
        }
        let bounds = object
            .bounds()
            .map(|bounds| transformed(rect(&bounds.to_rect()), matrix))
            .ok()
            .filter(|bounds| bounds.iter().all(|value| value.is_finite()));
        if object.as_text_object().is_some() {
            crate::metadata_workspace::push(budget, &mut layers.texts, bounds.unwrap_or_default())?;
        } else if let Some(bounds) = bounds.filter(|bounds| is_wide(*bounds)) {
            let before = layers.texts.len();
            if object.as_image_object().is_some() {
                // 文字より先に描いた背景は、文字を隠さない。
                if before > 0 {
                    crate::metadata_workspace::push(budget, &mut layers.images, (bounds, before))?;
                }
            } else if before > 0
                && object.as_path_object().is_some_and(|path| {
                    path.fill_mode()
                        .is_ok_and(|mode| mode != PdfPathFillMode::None)
                })
                && !object.has_transparency()
            {
                crate::metadata_workspace::push(budget, &mut layers.covers, (bounds, before))?;
            }
        }
    }
    Ok(())
}

/// 本文の上に図形や画像を描く注釈の範囲を集める。印を付けるだけの注釈と入力欄は除く。
fn annotations(budget: &DecodeBudget, page: &PdfPage<'_>) -> Result<Vec<Rect>, ParseError> {
    use PdfPageAnnotationType as Type;
    let mut found = Vec::new();
    for annotation in page.annotations().iter() {
        budget.check()?;
        if matches!(
            annotation.annotation_type(),
            Type::Square
                | Type::Circle
                | Type::Polygon
                | Type::Ink
                | Type::Stamp
                | Type::FreeText
                | Type::Redacted
        ) && let Ok(bounds) = annotation.bounds()
            && is_wide(rect(&bounds))
        {
            crate::metadata_workspace::push(budget, &mut found, rect(&bounds))?;
        }
    }
    Ok(found)
}

/// 文字を隠せる大きさの、有限の範囲か。
fn is_wide(bounds: Rect) -> bool {
    bounds.iter().all(|value| value.is_finite())
        && bounds[2] - bounds[0] >= MIN_COVER_PT
        && bounds[3] - bounds[1] >= MIN_COVER_PT
}

/// Formの中も含め、文字objectを描画順の番号とともに訪問する。
fn for_each_text<'a>(
    budget: &DecodeBudget,
    objects: &'a impl PdfPageObjectsCommon<'a>,
    callback: &mut impl FnMut(usize, &mut PdfPageObject<'_>) -> Result<(), ParseError>,
) -> Result<(), ParseError> {
    /// 番号を引き継いでFormの中へ進む。
    fn visit<'a>(
        budget: &DecodeBudget,
        objects: &'a impl PdfPageObjectsCommon<'a>,
        depth: usize,
        order: &mut usize,
        callback: &mut impl FnMut(usize, &mut PdfPageObject<'_>) -> Result<(), ParseError>,
    ) -> Result<(), ParseError> {
        let _ = budget.check_form_depth(depth);
        budget.check()?;
        for mut object in objects.iter() {
            budget.check()?;
            if object.as_text_object().is_some() {
                callback(*order, &mut object)?;
                *order += 1;
            } else if let Some(form) = object.as_x_object_form_object() {
                visit(budget, form, depth + 1, order, callback)?;
            }
        }
        Ok(())
    }
    visit(budget, objects, 0, &mut 0, callback)
}

/// Formの中も含め、最初の文字より後に描かれた画像を、描画の対象にするかどうかを変える。
fn set_images_visible<'a>(
    budget: &DecodeBudget,
    path: &std::path::Path,
    objects: &'a impl PdfPageObjectsCommon<'a>,
    depth: usize,
    text_seen: &mut bool,
    visible: bool,
) -> Result<(), ParseError> {
    let _ = budget.check_form_depth(depth);
    budget.check()?;
    for mut object in objects.iter() {
        budget.check()?;
        if object.as_text_object().is_some() {
            *text_seen = true;
        } else if let Some(form) = object.as_x_object_form_object() {
            set_images_visible(budget, path, form, depth + 1, text_seen, visible)?;
        } else if *text_seen && object.as_image_object().is_some() {
            if visible {
                object.set_active()
            } else {
                object.set_inactive()
            }
            .map_err(|error| failure(path, error))?;
        }
    }
    Ok(())
}

/// 条件に合う文字objectだけを、描画と抽出の対象にする。
fn set_visible(
    budget: &DecodeBudget,
    path: &std::path::Path,
    page: &PdfPage<'_>,
    visible: impl Fn(usize) -> bool,
) -> Result<(), ParseError> {
    for_each_text(budget, page.objects(), &mut |order, object| {
        if visible(order) {
            object.set_active()
        } else {
            object.set_inactive()
        }
        .map_err(|error| failure(path, error))
    })
}

/// 描画順に並んだ候補に、番号があるか。
fn listed(candidates: &[Candidate], order: usize) -> bool {
    candidates
        .binary_search_by_key(&order, |candidate| candidate.order)
        .is_ok()
}

/// SDKの矩形を、左・下・右・上の順の値にする。
fn rect(rect: &PdfRect) -> Rect {
    [
        rect.left().value,
        rect.bottom().value,
        rect.right().value,
        rect.top().value,
    ]
}

/// 矩形の四隅を変換し、外接する矩形を返す。
fn transformed(rect: Rect, matrix: [f32; 6]) -> Rect {
    let bounds = crate::parser::transform_rect_bounds(
        matrix,
        rect[0],
        rect[1],
        rect[2] - rect[0],
        rect[3] - rect[1],
    );
    [bounds.x0, bounds.y0, bounds.x1, bounds.y1]
}

/// 面積のある重なりを返す。
fn intersection(left: Rect, right: Rect) -> Option<Rect> {
    let result = [
        left[0].max(right[0]),
        left[1].max(right[1]),
        left[2].min(right[2]),
        left[3].min(right[3]),
    ];
    (result[0] < result[2] && result[1] < result[3]).then_some(result)
}

/// `inner`が、丸めの差を除いて`outer`に収まるか。
fn contains(outer: Rect, inner: Rect) -> bool {
    let slack = 0.1;
    outer[0] <= inner[0] + slack
        && outer[1] <= inner[1] + slack
        && outer[2] >= inner[2] - slack
        && outer[3] >= inner[3] - slack
}

/// 空白と制御文字を除く全ての文字を、順番によらず比べられるように並べる。
fn letters(elements: &[ParsedTextElement]) -> Vec<char> {
    let mut letters: Vec<_> = elements
        .iter()
        .flat_map(|element| element.text.chars())
        .filter(|ch| !ch.is_whitespace() && !ch.is_control())
        .collect();
    letters.sort_unstable();
    letters
}

/// 点が矩形の中にあるか。
fn holds(rect: Rect, [x, y]: [f32; 2]) -> bool {
    rect[0] <= x && x <= rect[2] && rect[1] <= y && y <= rect[3]
}

/// 矩形の中心を返す。
fn center(rect: Rect) -> [f32; 2] {
    [
        f32::midpoint(rect[0], rect[2]),
        f32::midpoint(rect[1], rect[3]),
    ]
}

/// SDKの失敗を、入力の場所を添えたエラーにする。
fn failure(path: &std::path::Path, error: PdfiumError) -> ParseError {
    ParseError::Pdfium {
        path: path.to_path_buf(),
        message: error.to_string(),
    }
}
