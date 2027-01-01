//! PDF画像の下端原点とWord描画anchorの上端原点を分離する。
use super::{
    ParsedDocument, ParsedImageElement, ParsedPage, normalized_bounds,
    parsed_page_display_size_points, pdf_points_to_emu, source_image_rows,
};
use docx_rs::{DrawingPosition, Pic, PicAlign, RelativeFromHType, RelativeFromVType};

/// docx-rsの符号なし変換を補正するforeground anchorの印。
const ROTATED_FORM_MARK: u32 = 190_518;

/// 図を段落の行内ではなく、描画アンカーで配置するか。
pub(super) fn uses_floating_anchor(image: &ParsedImageElement) -> bool {
    image.floating || image.rotation_degrees != 0
}

/// 背景と独立した様式画像を持つ横長ページで、本文とは別に画像を配置する。
pub(super) fn verified_rotated_form_page(source: &ParsedDocument, page: usize) -> bool {
    let Some(geometry) = source.pages.iter().find(|p| p.page_number == page) else {
        return false;
    };
    if !matches!(geometry.rotation.rem_euclid(360), 90 | 270)
        || source
            .quality
            .issues
            .contains(&jade_pdf2docx_parser::QualityIssue::PageResizedForWord { page })
    {
        return false;
    }
    let images = source
        .image_elements
        .iter()
        .filter(|image| image.page == page);
    let mut first_paints = images.clone().filter(|image| image.first_page_paint);
    if !first_paints
        .next()
        .is_some_and(|image| matches_rotated_background(image, geometry))
        || first_paints.next().is_some()
    {
        return false;
    }
    let mut pictures = Vec::new();
    for image in images.filter(|image| !image.first_page_paint) {
        if rotated_form_frame(image, geometry).is_none()
            || pictures
                .iter()
                .any(|&previous| source_image_rows::overlap(previous, image.bounds))
        {
            return false;
        }
        pictures.push(image.bounds);
    }
    // 片側の欄だけにある図は、その欄の画像として扱う既存の段組を保つ。
    let center = parsed_page_display_size_points(geometry).0 / 2.;
    pictures.iter().any(|b| b.x0 < center)
        && pictures.iter().any(|b| b.x1 > center)
        && !source.text_elements.iter().any(|text| {
            text.page == page
                && !text.text.trim().is_empty()
                && pictures.iter().any(|&picture| {
                    source_image_rows::overlap(picture, normalized_bounds(text.bounds))
                })
        })
}

/// 確認済み表示ページの高さから画像上端を求め、余白に依存しない位置を保存する。
/// 寸法不明・ページ回転が未解決の場合は従来の配置を保つ。
pub(super) fn picture(mut image: ParsedImageElement, page: Option<&ParsedPage>) -> Pic {
    if let Some(background) = page.and_then(|page| rotated_background(&mut image, page)) {
        return background;
    }
    if image.floating
        && let Some(((width, height), (left, top), rotation)) =
            page.and_then(|page| rotated_form_frame(&image, page))
    {
        return Pic::new_with_dimensions(image.png_bytes, 1, 1)
            .size(width, height)
            .floating()
            .overlapping()
            .relative_from_h(RelativeFromHType::Page)
            .relative_from_v(RelativeFromVType::Page)
            .offset_x(left)
            .offset_y(top)
            .relative_height(ROTATED_FORM_MARK)
            .rotate(rotation);
    }
    if let Some(((width, height), (left, top), rotation)) =
        page.and_then(|page| turned_frame(&image, page))
    {
        let picture = Pic::new_with_dimensions(std::mem::take(&mut image.png_bytes), 1, 1)
            .size(width, height)
            .floating()
            .overlapping()
            .relative_from_h(RelativeFromHType::Page)
            .relative_from_v(RelativeFromVType::Page)
            .offset_x(left)
            .offset_y(top)
            .rotate(rotation);
        // 回す前の矩形が用紙の外へ出るときは、梱包時に負の位置を戻す印を付ける。
        return if left < 0 || top < 0 {
            picture.relative_height(ROTATED_FORM_MARK)
        } else {
            picture
        };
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
    } else if let Some(rotation) = page.and_then(|page| inline_page_rotation(&image, page))
        && let (Some(width), Some(height)) = (
            axis_extent(image.bounds.y0, image.bounds.y1),
            axis_extent(image.bounds.x0, image.bounds.x1),
        )
    {
        // 回したページの行内の図は、画素が表示の向きに対して回ったまま入っているので、画素の
        // 向きの寸法で置き、ページの回転だけ回して正立させる。
        pic = pic.size(width, height).rotate(rotation);
    }
    pic
}

/// 回したページ（90・270 度）で、CTM に回転の無い行内の図を正立させる回転。
fn inline_page_rotation(image: &ParsedImageElement, page: &ParsedPage) -> Option<u16> {
    let rotation = page.rotation.rem_euclid(360);
    (matches!(rotation, 90 | 270)
        && !image.floating
        && !image.first_page_paint
        && image.rotation_degrees == 0
        // 表示の矩形と画素の縦横が入れ替わっているもの（画素が表示に対して 90 度回っている）。
        && !bounds_match_display_estimate(image)
        && matches_display_pixels(image.bounds.x1 - image.bounds.x0, image.height_px)
        && matches_display_pixels(image.bounds.y1 - image.bounds.y0, image.width_px))
    .then_some(rotation as u16)
}

/// 回っていないページの回した画像の、回す前の寸法・左上の位置・時計回りの角度を求める。
///
/// DrawingMLは、回す前の矩形をその中心で時計回りに回す。解析結果が持つのは回した後の外接矩形と
/// 反時計回りの角度なので、中心を合わせて回す前の辺を逆算する。45度付近では外接矩形から辺が
/// 決まらないため、画素の縦横比を使う。
fn turned_frame(
    image: &ParsedImageElement,
    page: &ParsedPage,
) -> Option<((u32, u32), (i32, i32), u16)> {
    let degrees = image.rotation_degrees % 360;
    if degrees == 0 || page.rotation.rem_euclid(360) != 0 {
        return None;
    }
    let bounds = normalized_bounds(image.bounds);
    let (outer_width, outer_height) = (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0);
    let angle = f32::from(degrees).to_radians();
    let (sine, cosine) = (angle.sin().abs(), angle.cos().abs());
    let determinant = cosine * cosine - sine * sine;
    let (width, height) = if determinant.abs() >= 0.2 {
        (
            (outer_width * cosine - outer_height * sine) / determinant,
            (outer_height * cosine - outer_width * sine) / determinant,
        )
    } else {
        let (columns, rows) = png_size(&image.png_bytes)?;
        let ratio = columns as f32 / rows as f32;
        let height = outer_width / (ratio * cosine + sine);
        (height * ratio, height)
    };
    let left = f32::midpoint(bounds.x0, bounds.x1) - width / 2.0;
    let top = page.height - f32::midpoint(bounds.y0, bounds.y1) - height / 2.0;
    if !(width > 0.0 && height > 0.0 && fits_signed_emu(left) && fits_signed_emu(top)) {
        return None;
    }
    Some((
        (axis_extent(0.0, width)?, axis_extent(0.0, height)?),
        (pdf_points_to_emu(left)?, pdf_points_to_emu(top)?),
        360 - degrees,
    ))
}

/// PNGの先頭にある画素の縦横を読む。
fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    let value = |start: usize| {
        let bytes = png.get(start..start + 4)?;
        Some(u32::from_be_bytes(bytes.try_into().ok()?)).filter(|value| *value > 0)
    };
    Some((value(16)?, value(20)?))
}

/// 検証済みの最初の画像が回転page全面を覆うとき、元画素のまま表示pageの中心へ置く。
fn rotated_background(image: &mut ParsedImageElement, page: &ParsedPage) -> Option<Pic> {
    if !image.floating || !matches_rotated_background(image, page) {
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
            .rotate(page.rotation.rem_euclid(360) as u16),
    )
}

/// 最初の描画の原寸と一致し、回転後のページを覆い尽くす背景かを確認する。
pub(super) fn matches_rotated_background(image: &ParsedImageElement, page: &ParsedPage) -> bool {
    let (width, height) = parsed_page_display_size_points(page);
    let bounds = image.bounds;
    image.first_page_paint
        && image.rotation_degrees == 0
        && matches!(page.rotation.rem_euclid(360), 90 | 180 | 270)
        && bounds.x0 == 0.
        && bounds.y0 == 0.
        && bounds.x1 == width
        && bounds.y1 == height
        && matches_display_pixels(page.width, image.width_px)
        && matches_display_pixels(page.height, image.height_px)
}

/// 画像の原寸が90度回転した矩形に限り、回転中心を用紙座標に合わせる。
pub(super) fn rotated_form_frame(
    image: &ParsedImageElement,
    page: &ParsedPage,
) -> Option<((u32, u32), (i32, i32), u16)> {
    let rotation = page.rotation.rem_euclid(360);
    let (page_width, page_height) = parsed_page_display_size_points(page);
    let b = image.bounds;
    let width = b.y1 - b.y0;
    let height = b.x1 - b.x0;
    if !matches!(rotation, 90 | 270)
        || image.first_page_paint
        || image.rotation_degrees != 0
        || b.x0 < 0.
        || b.y0 < 0.
        || b.x1 > page_width
        || b.y1 > page_height
        || !matches_display_pixels(width, image.width_px)
        || !matches_display_pixels(height, image.height_px)
        || bounds_match_display_estimate(image)
    {
        return None;
    }
    let x = f32::midpoint(b.x0, b.x1) - width / 2.;
    let y = page_height - f32::midpoint(b.y0, b.y1) - height / 2.;
    if !fits_signed_emu(x) || !fits_signed_emu(y) {
        return None;
    }
    Some((
        (axis_extent(b.y0, b.y1)?, axis_extent(b.x0, b.x1)?),
        (pdf_points_to_emu(x)?, pdf_points_to_emu(y)?),
        rotation as u16,
    ))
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

/// docx-rsが符号なしへ変換した位置を、印のある様式画像でだけ元の符号付き値へ戻す。
pub(super) fn restore_rotated_form_offsets(document: &mut Vec<u8>) {
    let Ok(xml) = std::str::from_utf8(document) else {
        return;
    };
    let marker = format!("relativeHeight=\"{ROTATED_FORM_MARK}\"");
    if !xml.contains(&marker) {
        return;
    }
    let mut out = String::with_capacity(xml.len());
    for (index, anchor) in xml.split("<wp:anchor ").enumerate() {
        if index != 0 {
            out.push_str("<wp:anchor ");
        }
        let Some((start, content)) = anchor.split_once('>') else {
            out.push_str(anchor);
            continue;
        };
        if index == 0 || !start.contains(&marker) {
            out.push_str(anchor);
            continue;
        }
        let Some((positions, remaining)) = content.split_once("<wp:extent ") else {
            out.push_str(anchor);
            continue;
        };
        out.push_str(
            &start
                .replace("behindDoc=\"0\"", "behindDoc=\"1\"")
                .replace("allowOverlap=\"0\"", "allowOverlap=\"1\""),
        );
        out.push('>');
        let mut positions = positions.split("<wp:posOffset>");
        out.push_str(positions.next().unwrap_or_default());
        for position in positions {
            out.push_str("<wp:posOffset>");
            if let Some((raw, after)) = position.split_once("</wp:posOffset>")
                && let Ok(value) = raw.parse::<u32>()
                && value > i32::MAX as u32
            {
                out.push_str(&(value as i32).to_string());
                out.push_str("</wp:posOffset>");
                out.push_str(after);
            } else {
                out.push_str(position);
            }
        }
        out.push_str("<wp:extent ");
        out.push_str(remaining);
    }
    *document = out.into_bytes();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ParsedBounds;

    /// 回したページの行内の図で、表示の矩形と画素の縦横が入れ替わっているもの（官報 0174 の
    /// 概念図）は、ページの回転だけ回して正立させる。縦横がそろう図や浮かせた図は回さない。
    #[test]
    fn inline_image_with_swapped_pixels_turns_with_the_page() {
        let page = ParsedPage {
            page_number: 0,
            width: 595.,
            height: 842.,
            rotation: 270,
        };
        let mut image = ParsedImageElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 428.96,
                y0: 186.,
                x1: 773.,
                y1: 420.277,
            },
            png_bytes: Vec::new(),
            width_px: 312,
            height_px: 459,
            floating: false,
            first_page_paint: false,
            rotation_degrees: 0,
        };
        assert_eq!(inline_page_rotation(&image, &page), Some(270));
        std::mem::swap(&mut image.width_px, &mut image.height_px);
        assert_eq!(inline_page_rotation(&image, &page), None);
        std::mem::swap(&mut image.width_px, &mut image.height_px);
        image.floating = true;
        assert_eq!(inline_page_rotation(&image, &page), None);
    }

    /// 表示用紙上にある横長の矩形から、原寸の縦長描画を中央で回す。
    #[test]
    fn rotated_form_uses_source_center_and_unrotated_extent() {
        let mut page = ParsedPage {
            page_number: 0,
            width: 600.,
            height: 840.,
            rotation: 270,
        };
        let mut image = ParsedImageElement {
            page: 0,
            bounds: ParsedBounds {
                x0: 45.,
                y0: 100.,
                x1: 405.,
                y1: 340.,
            },
            png_bytes: Vec::new(),
            width_px: 320,
            height_px: 480,
            floating: false,
            first_page_paint: false,
            rotation_degrees: 0,
        };
        for rotation in [90, 270] {
            page.rotation = rotation;
            assert_eq!(
                rotated_form_frame(&image, &page),
                Some((
                    (240 * 12_700, 360 * 12_700),
                    (105 * 12_700, 200 * 12_700),
                    rotation as u16
                ))
            );
        }
        // 既に用紙回転を相殺した画像や、端で切れた画像の回転は推定しない。
        std::mem::swap(&mut image.width_px, &mut image.height_px);
        assert_eq!(rotated_form_frame(&image, &page), None);
        std::mem::swap(&mut image.width_px, &mut image.height_px);
        image.bounds.x0 = -0.25;
        assert_eq!(rotated_form_frame(&image, &page), None);
    }

    /// docx-rsが符号を落とす場合も、回転中心がページ端にある様式画像を元の位置に置く。
    #[test]
    fn restores_signed_offsets_only_for_rotated_form_anchors() {
        let unsigned = "<wp:positionV relativeFrom=\"page\"><wp:posOffset>4293912688</wp:posOffset></wp:positionV>";
        let marked = format!(
            "<wp:anchor relativeHeight=\"{ROTATED_FORM_MARK}\">{unsigned}<wp:extent cx=\"1\" cy=\"1\" /></wp:anchor>"
        );
        let unmarked = marked.replace(&ROTATED_FORM_MARK.to_string(), "190500");
        let wrap = |a, b| format!("<w:document>{a}{b}</w:document>");
        let mut output = wrap(&unmarked, &marked).into_bytes();
        restore_rotated_form_offsets(&mut output);
        assert_eq!(
            output,
            wrap(&unmarked, &marked.replace("4293912688", "-1054608")).into_bytes()
        );
    }
}
