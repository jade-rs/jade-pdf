//! 画像の色変換・alpha合成・リサンプルを累積保存容量内で行う。
use super::DecodeBudget;

/// MSBから並ぶ1 bit GrayをGray8へ展開し、各行のpaddingを取り除く。
pub(super) fn packed_gray(
    budget: &DecodeBudget,
    bytes: &[u8],
    width: usize,
    height: usize,
) -> Option<Vec<u8>> {
    let stride = width.div_ceil(8);
    if stride == 0 || bytes.len() != stride.checked_mul(height)? {
        return None;
    }
    let mut pixels = budget.image_vector(width.checked_mul(height)?)?;
    for row in bytes.chunks_exact(stride) {
        for column in 0..width {
            if pixels.len() % 4096 == 0 && budget.is_stopped() {
                return None;
            }
            let bit = row[column / 8] & (0x80 >> (column % 8));
            pixels.push(if bit == 0 { 0 } else { 255 });
        }
    }
    (!budget.is_stopped()).then_some(pixels)
}

/// Gray8をRGB8へ展開し、出力全容量を確保前に予約する。
pub(super) fn gray(budget: &DecodeBudget, gray: &[u8]) -> Option<Vec<u8>> {
    let mut rgb = budget.image_vector(gray.len().checked_mul(3)?)?;
    for &value in gray {
        rgb.extend_from_slice(&[value; 3]);
    }
    Some(rgb)
}

/// Indexed画素をpaletteからRGB8へ展開する。
pub(super) fn indexed(budget: &DecodeBudget, indices: &[u8], palette: &[u8]) -> Option<Vec<u8>> {
    let mut rgb = budget.image_vector(indices.len().checked_mul(3)?)?;
    for &index in indices {
        let offset = usize::from(index) * 3;
        rgb.extend_from_slice(palette.get(offset..offset + 3)?);
    }
    Some(rgb)
}

/// RGB8と同じ画素数のalphaをRGBA8へ合成する。
pub(super) fn with_alpha(budget: &DecodeBudget, rgb: &[u8], alpha: &[u8]) -> Option<Vec<u8>> {
    if rgb.len() != alpha.len().checked_mul(3)? {
        return None;
    }
    let mut rgba = budget.image_vector(alpha.len().checked_mul(4)?)?;
    for (&[r, g, b], &alpha) in rgb.as_chunks::<3>().0.iter().zip(alpha) {
        rgba.extend_from_slice(&[r, g, b, alpha]);
    }
    Some(rgba)
}

/// Gray8と同じ画素数のalphaをRGBA8へ直接合成する。
pub(super) fn with_gray_alpha(budget: &DecodeBudget, gray: &[u8], alpha: &[u8]) -> Option<Vec<u8>> {
    if gray.len() != alpha.len() {
        return None;
    }
    let mut rgba = budget.image_vector(alpha.len().checked_mul(4)?)?;
    for (index, (&gray, &alpha)) in gray.iter().zip(alpha).enumerate() {
        if index % 4096 == 0 && budget.is_stopped() {
            return None;
        }
        rgba.extend_from_slice(&[gray, gray, gray, alpha]);
    }
    (!budget.is_stopped()).then_some(rgba)
}

/// Gray8を最近傍で指定寸法へリサンプルし、出力画素数と容量を制限する。
pub(super) fn resample_gray(
    budget: &DecodeBudget,
    gray: &[u8],
    src_width: u32,
    src_height: u32,
    dst_width: u32,
    dst_height: u32,
) -> Option<Vec<u8>> {
    if src_width == 0
        || src_height == 0
        || dst_width == 0
        || dst_height == 0
        || gray.len() < src_width.checked_mul(src_height)? as usize
    {
        return None;
    }
    budget.check_image_pixels(dst_width, dst_height)?;
    let len = dst_width.checked_mul(dst_height)? as usize;
    let mut resized = budget.image_vector(len)?;
    if src_width == dst_width && src_height == dst_height {
        resized.extend_from_slice(&gray[..len]);
        return Some(resized);
    }
    for y in 0..dst_height {
        let src_y = u64::from(y) * u64::from(src_height) / u64::from(dst_height);
        for x in 0..dst_width {
            let src_x = u64::from(x) * u64::from(src_width) / u64::from(dst_width);
            resized.push(*gray.get((src_y * u64::from(src_width) + src_x) as usize)?);
        }
    }
    Some(resized)
}
