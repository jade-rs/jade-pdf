//! PDF画像の下端原点とWord描画anchorの上端原点を分離する。
use super::{ParsedImageElement, ParsedPage, parsed_page_display_size_points, pdf_points_to_emu};
use docx_rs::{DrawingPosition, Pic, PicAlign, RelativeFromHType, RelativeFromVType};

/// 図を段落の行内ではなく、描画アンカーで配置するか。
pub(super) fn uses_floating_anchor(image: &ParsedImageElement) -> bool {
    image.floating || image.rotation_degrees != 0
}

/// 確認済み表示ページの高さから画像上端を求め、余白に依存しない位置を保存する。
/// 寸法不明・ページ回転が未解決の場合は従来の配置を保つ。
pub(super) fn picture(mut image: ParsedImageElement, page: Option<&ParsedPage>) -> Pic {
    if let Some(background) = page.and_then(|page| rotated_background(&mut image, page)) {
        return background;
    }
    let extent = upright_extent(&image);
    let bytes = std::mem::take(&mut image.png_bytes);
    let mut pic = if let Some((width, height)) = extent {
        // PNGの実解像度と表示pxを介さず、原本pointの寸法をDrawingMLへ渡す。
        Pic::new_with_dimensions(bytes, 1, 1).size(width, height)
    } else {
        Pic::new_with_dimensions(bytes, image.width_px, image.height_px)
    };
    if uses_floating_anchor(&image) {
        let top = page.and_then(|page| page_top(&image, page));
        pic = pic
            .floating()
            .offset_x(pdf_points_to_emu(image.bounds.x0).unwrap_or(0))
            .offset_y(pdf_points_to_emu(top.unwrap_or(image.bounds.y0)).unwrap_or(0))
            .overlapping();
        if top.is_some() {
            pic = pic
                .relative_from_h(RelativeFromHType::Page)
                .relative_from_v(RelativeFromVType::Page);
        }
        if image.rotation_degrees != 0 {
            pic = pic.rotate(image.rotation_degrees);
        }
    }
    pic
}

/// 検証済みの最初の画像が回転page全面を覆うとき、元画素のまま表示pageの中心へ置く。
fn rotated_background(image: &mut ParsedImageElement, page: &ParsedPage) -> Option<Pic> {
    let rotation = page.rotation.rem_euclid(360);
    if !image.first_page_paint
        || !image.floating
        || image.rotation_degrees != 0
        || !matches!(rotation, 90 | 180 | 270)
    {
        return None;
    }
    let (width, height) = parsed_page_display_size_points(page);
    let bounds = image.bounds;
    if bounds.x0 != 0.
        || bounds.y0 != 0.
        || bounds.x1 != width
        || bounds.y1 != height
        || !matches_display_pixels(page.width, image.width_px)
        || !matches_display_pixels(page.height, image.height_px)
    {
        return None;
    }
    // DrawingMLの回転中心と表示pageの中心を一致させる。
    let width_emu = axis_extent(0., page.width)?;
    let height_emu = axis_extent(0., page.height)?;
    let centered = DrawingPosition::Align(PicAlign::Center);
    Some(
        Pic::new_with_dimensions(std::mem::take(&mut image.png_bytes), 1, 1)
            .size(width_emu, height_emu)
            .floating()
            .overlapping()
            .relative_from_h(RelativeFromHType::Page)
            .relative_from_v(RelativeFromVType::Page)
            .position_h(centered.clone())
            .position_v(centered)
            .rotate(rotation as u16),
    )
}

/// 正立pageの旧経路と、相殺済み画像の検証可能な回転pageだけで表示上端を求める。
fn page_top(image: &ParsedImageElement, page: &ParsedPage) -> Option<f32> {
    if page.rotation.rem_euclid(360) == 0 {
        return (page.height.is_finite() && page.height > 0.)
            .then_some(page.height - image.bounds.y1)
            .filter(|top| top.is_finite());
    }
    if !matches!(page.rotation.rem_euclid(360), 90 | 180 | 270) || upright_extent(image).is_none() {
        return None;
    }
    let (width, height) = parsed_page_display_size_points(page);
    let b = image.bounds;
    let top = height - b.y1;
    (width.is_finite()
        && height.is_finite()
        && width > 0.
        && height > 0.
        && b.x0 >= 0.
        && b.y0 >= 0.
        && b.x1 <= width
        && b.y1 <= height
        && fits_signed_emu(b.x0)
        && fits_signed_emu(top))
    .then_some(top)
}

/// 原本page内の正立した完全矩形だけを、flowから独立したcanvas配置へ使う。
pub(super) fn verified_page_frame(image: &ParsedImageElement, page: &ParsedPage) -> bool {
    page.rotation.rem_euclid(360) == 0
        && page.width.is_finite()
        && page.height.is_finite()
        && page.width > 0.
        && page.height > 0.
        && upright_extent(image).is_some()
        && image.bounds.x0 >= 0.
        && image.bounds.y0 >= 0.
        && image.bounds.x1 > image.bounds.x0
        && image.bounds.y1 > image.bounds.y0
        && image.bounds.x1 <= page.width
        && image.bounds.y1 <= page.height
        && fits_signed_emu(image.bounds.x0)
        && fits_signed_emu(page.height - image.bounds.y1)
}

/// 正立した画像の有限な原本矩形だけを使い、回転前の辺が不明な画像は従来値へ戻す。
pub(super) fn upright_extent(image: &ParsedImageElement) -> Option<(u32, u32)> {
    if image.rotation_degrees % 360 != 0 || !bounds_match_display_estimate(image) {
        return None;
    }
    Some((
        axis_extent(image.bounds.x0, image.bounds.x1)?,
        axis_extent(image.bounds.y0, image.bounds.y1)?,
    ))
}

/// CropBoxで矩形だけが切り詰められた場合など、元の表示寸法と矛盾するboundsを使わない。
/// 表示pxとの整合はclipや描画位置の完全な正しさを保証しない。
fn bounds_match_display_estimate(image: &ParsedImageElement) -> bool {
    [
        (image.bounds.x0, image.bounds.x1, image.width_px),
        (image.bounds.y0, image.bounds.y1, image.height_px),
    ]
    .into_iter()
    .all(|(start, end, pixels)| matches_display_pixels((end - start).abs(), pixels))
}

/// 表示寸法をparserが使う96dpiの整数化と照合する。
fn matches_display_pixels(points: f32, pixels: u32) -> bool {
    points.is_finite() && points > 0. && (points * 96. / 72.).round().max(1.) == pixels as f32
}

/// 元の二端をdoubleで差し引き、正のEMU寸法を一回だけ丸める。
fn axis_extent(start: f32, end: f32) -> Option<u32> {
    let points = (f64::from(end) - f64::from(start)).abs();
    let emu = points * 12_700.;
    (points.is_finite() && points > 0. && emu <= f64::from(u32::MAX))
        .then(|| (emu.round() as u32).max(1))
}

/// 既存変換の飽和castを成功と誤認せず、位置を丸める前に符号付きEMU範囲を検査する。
fn fits_signed_emu(points: f32) -> bool {
    let emu = (f64::from(points) * 12_700.).round();
    emu.is_finite() && emu >= f64::from(i32::MIN) && emu <= f64::from(i32::MAX)
}
