//! Group 4の2D行を予約済み画素配列へ復号し、行幅とEOFBを検査する。
use super::{Parameters, bits::InputBits};
use fax::{
    BitReader,
    maps::{self, Mode},
};

/// 参照行を出力画素から借用し、終端または宣言行数まで復号する。
pub(super) fn decode<const CHANNELS: usize>(
    samples: &mut Vec<u8>,
    data: &[u8],
    parameters: Parameters,
    budget: Option<&super::DecodeBudget>,
) -> Option<()> {
    super::row_decoder::decode::<CHANNELS>(
        samples,
        data,
        parameters,
        budget,
        append_row::<CHANNELS>,
        terminal,
    )
    .map(|_| ())
}

/// byte padding任意の24 bit EOFBを検査する。
fn terminal(bits: &mut InputBits<'_>, parameters: &Parameters) -> Option<()> {
    if parameters.byte_aligned && bits.exact(12) != Some(1) {
        bits.align()?;
    }
    for _ in 0..2 {
        if bits.exact(12)? != 1 {
            return None;
        }
        bits.consume(12).ok()?;
    }
    Some(())
}

/// 直前の参照行を借用し、追加のtransition配列なしで1行を追加する。
fn append_row<const CHANNELS: usize>(
    samples: &mut Vec<u8>,
    bits: &mut InputBits<'_>,
    parameters: &Parameters,
) -> Option<()> {
    let width = usize::from(parameters.columns);
    let row_bytes = width.checked_mul(CHANNELS)?;
    let start = samples.len();
    let end = start.checked_add(row_bytes)?;
    if end > samples.capacity() {
        return None;
    }
    samples.resize(end, 0);
    let (previous, current) = samples.split_at_mut(start);
    let reference = start
        .checked_sub(row_bytes)
        .map(|offset| &previous[offset..]);
    if CHANNELS == 1 && reference.is_some_and(mostly_solid_gray) {
        decode_row::<CHANNELS, true>(bits, reference, current, width, parameters.black_is_one)
    } else {
        decode_row::<CHANNELS, false>(bits, reference, current, width, parameters.black_is_one)
    }
}

/// Pass/Vertical/Horizontalの各modeを検査し、全幅を埋めた行だけを受け入れる。
fn decode_row<const CHANNELS: usize, const SKIP_SOLID_BLOCKS: bool>(
    bits: &mut InputBits<'_>,
    reference: Option<&[u8]>,
    current: &mut [u8],
    width: usize,
    inverted: bool,
) -> Option<()> {
    let mut position = 0usize;
    let mut black = false;
    let mut first = true;
    while position < width {
        match maps::mode::decode(bits)? {
            Mode::Pass => {
                let b1 = reference_boundary::<CHANNELS, SKIP_SOLID_BLOCKS>(
                    reference, position, first, black, width, inverted,
                );
                let b2 = reference_boundary::<CHANNELS, SKIP_SOLID_BLOCKS>(
                    reference, b1, false, !black, width, inverted,
                );
                if b2 <= position {
                    return None;
                }
                fill::<CHANNELS>(current, position, b2, black, inverted);
                position = b2;
            }
            Mode::Vertical(delta) => {
                let b1 = reference_boundary::<CHANNELS, SKIP_SOLID_BLOCKS>(
                    reference, position, first, black, width, inverted,
                );
                let a1 =
                    usize::try_from(i32::try_from(b1).ok()?.checked_add(i32::from(delta))?).ok()?;
                if a1 < position || a1 > width {
                    return None;
                }
                fill::<CHANNELS>(current, position, a1, black, inverted);
                position = a1;
                black = !black;
            }
            Mode::Horizontal => {
                let first_run = run(bits, black, width - position)?;
                let a1 = position.checked_add(first_run)?;
                let second_run = run(bits, !black, width - a1)?;
                let a2 = a1.checked_add(second_run)?;
                if a2 <= position {
                    return None;
                }
                fill::<CHANNELS>(current, position, a1, black, inverted);
                fill::<CHANNELS>(current, a1, a2, !black, inverted);
                position = a2;
            }
            Mode::EOF | Mode::Extension => return None,
        }
        first = false;
    }
    Some(())
}

/// 同色区間が多いGray参照行を選び、色の変化が多い行は従来の探索を使う。
fn mostly_solid_gray(reference: &[u8]) -> bool {
    let (blocks, _) = reference.as_chunks::<16>();
    blocks.len() >= 5
        && blocks
            .iter()
            .filter(|block| **block != [block[0]; 16])
            .nth(blocks.len() / 4)
            .is_none()
}

/// 参照行でa0の右にあり、現在色と反対の色へ変わる最初の境界を返す。
fn reference_boundary<const CHANNELS: usize, const SKIP_SOLID_BLOCKS: bool>(
    reference: Option<&[u8]>,
    a0: usize,
    first: bool,
    black: bool,
    width: usize,
    inverted: bool,
) -> usize {
    let Some(reference) = reference else {
        return width;
    };
    let start = if first { a0 } else { a0.saturating_add(1) };
    // 近い境界は従来どおり探し、長いGray区間だけ16画素ずつ飛ばす。
    let end = if SKIP_SOLID_BLOCKS && width.saturating_sub(start) >= 72 {
        start + 8
    } else {
        width
    };
    for position in start..end {
        let after = (reference[position * CHANNELS] == 0) != inverted;
        if after == black {
            continue;
        }
        let before = position > 0 && (reference[(position - 1) * CHANNELS] == 0) != inverted;
        if before != after {
            return position;
        }
    }
    if end == width {
        return width;
    }

    let target = if black == inverted { 0 } else { 255 };
    let mut position = end;
    if reference[position - 1] == target {
        // 探し始める前から続いている対象色は新しい境界ではない。
        let Some(offset) = first_other_gray(&reference[position..], target) else {
            return width;
        };
        position += offset;
    }
    first_other_gray(&reference[position..], 255 - target).map_or(width, |offset| position + offset)
}

/// 一色だけの16画素をまとめて読み飛ばし、異なる最初の画素を返す。
fn first_other_gray(bytes: &[u8], gray: u8) -> Option<usize> {
    let (blocks, tail) = bytes.as_chunks::<16>();
    let color = [gray; 16];
    for (index, block) in blocks.iter().enumerate() {
        if *block != color {
            return block
                .iter()
                .position(|&byte| byte != gray)
                .map(|offset| index * 16 + offset);
        }
    }
    tail.iter()
        .position(|&byte| byte != gray)
        .map(|offset| blocks.len() * 16 + offset)
}

/// makeupと終端符号を合算し、残り幅を越えるrunを拒否する。
fn run(bits: &mut InputBits<'_>, black: bool, remaining: usize) -> Option<usize> {
    let mut length = 0usize;
    loop {
        let next = if black {
            maps::black::decode(bits)
        } else {
            maps::white::decode(bits)
        }?;
        length = length.checked_add(usize::from(next))?;
        if length > remaining {
            return None;
        }
        if next < 64 {
            return Some(length);
        }
    }
}

/// 検査済みの行区間へ指定色を保存する。
fn fill<const CHANNELS: usize>(
    row: &mut [u8],
    start: usize,
    end: usize,
    black: bool,
    inverted: bool,
) {
    row[start * CHANNELS..end * CHANNELS].fill(if black != inverted { 0 } else { 255 });
}

#[cfg(test)]
mod tests {
    use super::*;
    use fax::{BitWriter, Color, VecWriter};
    use proptest::prelude::*;

    /// 独立した色の変化一覧と、長い参照行の探索結果を両極性で比較する。
    #[test]
    fn wide_reference_boundaries_match_transitions() {
        for width in [63, 64, 71, 72, 73, 193] {
            for stride in [1, 7, 8, 9, 16, 17, width] {
                for initial_black in [false, true] {
                    let colors: Vec<_> = (0..width)
                        .map(|index| (index / stride % 2 == 1) != initial_black)
                        .collect();
                    let transitions: Vec<_> = colors
                        .iter()
                        .enumerate()
                        .filter(|&(index, &black)| black != (index > 0 && colors[index - 1]))
                        .map(|(index, &black)| (index, black))
                        .collect();
                    for inverted in [false, true] {
                        let gray: Vec<_> = colors
                            .iter()
                            .map(|&black| if black != inverted { 0 } else { 255 })
                            .collect();
                        for a0 in 0..=width {
                            for (first, black) in
                                [(true, false), (true, true), (false, false), (false, true)]
                            {
                                let expected = transitions
                                    .iter()
                                    .find(|&&(index, color)| {
                                        index >= a0 + usize::from(!first) && color != black
                                    })
                                    .map_or(width, |&(index, _)| index);
                                assert_eq!(
                                    reference_boundary::<1, true>(
                                        Some(&gray),
                                        a0,
                                        first,
                                        black,
                                        width,
                                        inverted
                                    ),
                                    expected
                                );
                                assert_eq!(
                                    reference_boundary::<1, false>(
                                        Some(&gray),
                                        a0,
                                        first,
                                        black,
                                        width,
                                        inverted
                                    ),
                                    expected
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// 独立した符号列と画素モデルを全行・両極性で比較する。
    fn assert_model(width: u16, rows: &[Vec<bool>], inverted: bool) {
        let data = if width == u16::MAX {
            horizontal_rows(rows)
        } else {
            let mut encoder = fax::encoder::Encoder::new(VecWriter::new());
            for row in rows {
                encoder
                    .encode_line(
                        row.iter()
                            .map(|&black| if black { Color::Black } else { Color::White }),
                        width,
                    )
                    .unwrap();
            }
            encoder.finish().unwrap().finish()
        };
        let expected_gray: Vec<u8> = rows
            .iter()
            .flatten()
            .map(|&black| if black != inverted { 0 } else { 255 })
            .collect();
        let expected_rgb: Vec<_> = expected_gray.iter().flat_map(|&gray| [gray; 3]).collect();
        let parameters = || Parameters {
            columns: width,
            rows: rows.len() as u32,
            black_is_one: inverted,
            end_of_line: false,
            byte_aligned: false,
            end_of_block: true,
            damaged_rows: 0,
        };
        let mut rgb = Vec::with_capacity(expected_rgb.len());
        let mut gray = Vec::with_capacity(expected_gray.len());
        assert_eq!(decode::<3>(&mut rgb, &data, parameters(), None), Some(()));
        assert_eq!(decode::<1>(&mut gray, &data, parameters(), None), Some(()));
        assert_eq!(rgb, expected_rgb);
        assert_eq!(gray, expected_gray);
    }

    /// i16境界でoverflowする依存encoderを避け、最大幅fixtureをHorizontalだけで作る。
    fn horizontal_rows(rows: &[Vec<bool>]) -> Vec<u8> {
        let mut writer = VecWriter::new();
        for row in rows {
            let mut position = 0;
            while position < row.len() {
                writer
                    .write(maps::mode::encode(Mode::Horizontal).unwrap())
                    .unwrap();
                for black in [false, true] {
                    let length = row[position..]
                        .iter()
                        .take_while(|&&value| value == black)
                        .count();
                    position += length;
                    write_run(&mut writer, black, length);
                }
            }
        }
        writer.write(maps::EOL).unwrap();
        writer.write(maps::EOL).unwrap();
        writer.finish()
    }

    /// 2560画素以下のmakeupと終端符号を連結して長いrunを作る。
    fn write_run(writer: &mut VecWriter, black: bool, mut length: usize) {
        let encode = if black {
            maps::black::encode
        } else {
            maps::white::encode
        };
        while length >= 64 {
            let makeup = (length / 64 * 64).min(2560);
            writer.write(encode(makeup as u16).unwrap()).unwrap();
            length -= makeup;
        }
        writer.write(encode(length as u16).unwrap()).unwrap();
    }

    /// 最小幅、makeup境界、標準fax幅、u16最大幅を同じ画素モデルで固定する。
    #[test]
    fn reference_rows_cover_width_and_makeup_boundaries() {
        for width in [1u16, 3, 63, 64, 1728, u16::MAX] {
            let rows: Vec<Vec<bool>> = (0..7)
                .map(|kind| {
                    (0..width)
                        .map(|pixel| match kind {
                            0 => false,
                            1 => true,
                            2 => pixel >= width / 2,
                            3 => pixel > width / 2,
                            4 => pixel % 2 == 0,
                            5 => pixel % 4 == 1,
                            _ => false,
                        })
                        .collect()
                })
                .collect();
            for inverted in [false, true] {
                assert_model(width, &rows, inverted);
            }
        }
    }

    /// i16境界をまたぐ参照境界とVerticalの全deltaを独立した符号列で固定する。
    #[test]
    fn vertical_modes_cross_signed_boundary_without_overflow() {
        let width = u16::MAX;
        let mut writer = VecWriter::new();
        writer
            .write(maps::mode::encode(Mode::Horizontal).unwrap())
            .unwrap();
        write_run(&mut writer, false, 32768);
        write_run(&mut writer, true, usize::from(width) - 32768);
        let mut boundary = 32768usize;
        let mut boundaries = vec![boundary];
        for delta in -3i8..=3 {
            writer
                .write(maps::mode::encode(Mode::Vertical(delta)).unwrap())
                .unwrap();
            writer
                .write(maps::mode::encode(Mode::Vertical(0)).unwrap())
                .unwrap();
            boundary = (boundary as i32 + i32::from(delta)) as usize;
            boundaries.push(boundary);
        }
        writer.write(maps::EOL).unwrap();
        writer.write(maps::EOL).unwrap();
        let data = writer.finish();
        for inverted in [false, true] {
            let expected: Vec<u8> = boundaries
                .iter()
                .flat_map(|&edge| {
                    (0..usize::from(width)).flat_map(move |position| {
                        [if (position >= edge) != inverted {
                            0
                        } else {
                            255
                        }; 3]
                    })
                })
                .collect();
            let mut rgb = Vec::with_capacity(expected.len());
            assert_eq!(
                decode::<3>(
                    &mut rgb,
                    &data,
                    Parameters {
                        columns: width,
                        rows: boundaries.len() as u32,
                        black_is_one: inverted,
                        end_of_line: false,
                        byte_aligned: false,
                        end_of_block: true,
                        damaged_rows: 0,
                    },
                    None,
                ),
                Some(())
            );
            assert_eq!(rgb, expected);
        }
    }

    /// 負の画素位置と既に復号した位置への巻戻りを拒否する。
    #[test]
    fn vertical_modes_reject_negative_or_backward_positions() {
        for (width, edge, prefix) in [(3, 0, false), (16, 8, true)] {
            let reference: Vec<u8> = (0..width)
                .flat_map(|position| [if position >= edge { 0 } else { 255 }; 3])
                .collect();
            let mut writer = VecWriter::new();
            if prefix {
                writer
                    .write(maps::mode::encode(Mode::Horizontal).unwrap())
                    .unwrap();
                write_run(&mut writer, false, 5);
                write_run(&mut writer, true, 2);
            }
            writer
                .write(maps::mode::encode(Mode::Vertical(-3)).unwrap())
                .unwrap();
            let data = writer.finish();
            let mut bits = InputBits::new(&data).unwrap();
            let mut current = vec![0; width * 3];
            assert_eq!(
                decode_row::<3, false>(&mut bits, Some(&reference), &mut current, width, false),
                None
            );
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]
        /// 広い行と長いrunを含む参照行列から、Pass/Vertical/Horizontalを照合する。
        #[test]
        fn varied_reference_rows_match_pixel_model(width in 1u16..=4096, models in prop::collection::vec(prop::collection::vec((any::<bool>(), 1usize..=512), 1..=16), 1..=8), inverted in any::<bool>()) {
            let rows: Vec<Vec<bool>> = models.iter().map(|runs| {
                let pattern: Vec<bool> = runs.iter().flat_map(|&(black, length)| std::iter::repeat_n(black, length)).collect();
                pattern.into_iter().cycle().take(usize::from(width)).collect()
            }).collect();
            assert_model(width, &rows, inverted);
        }
    }
}
