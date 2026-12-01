//! CIDが指すTrueTypeの元table・字幅・輪郭境界を、変更せず検証する。
use super::super::{read_be_u16 as word, read_be_u32 as dword, sfnt_checksum, sfnt_table};

/// 有効な原本tableを借用した、gidと字幅の読み取り専用view。
pub(super) struct Font<'a> {
    /// glyfの元payload。
    glyf: &'a [u8],
    /// 全glyphの元offset配列。
    loca: &'a [u8],
    /// 元の水平advanceとbearing。
    hmtx: &'a [u8],
    /// 元glyph数。
    count: u16,
    /// 水平advanceを明示するglyph数。
    metrics: u16,
    /// 原本のunitsPerEm。
    units: u16,
    /// locaが32bit形式であるか。
    long: bool,
    /// 重複字形や複合輪郭を含む検査量の上限。
    work_limit: usize,
}

impl<'a> Font<'a> {
    /// tableごとのchecksumと境界を検証し、Unicodeを持たない静的TrueTypeだけを借用する。
    pub(super) fn read(bytes: &'a [u8]) -> Option<Self> {
        Self::read_mode(bytes, false)
    }

    /// 完成cmapを一切変更しない再利用では、元のlayout・bitmap補助tableも保持する。
    pub(super) fn read_existing(bytes: &'a [u8]) -> Option<Self> {
        // 修復しないprogramは、元のchecksumAdjustmentもstandaloneのままでなければならない。
        if sfnt_checksum(bytes) != 0xb1b0afba {
            return None;
        }
        Self::read_mode(bytes, true)
    }

    /// 修復するfontと、完成済みprogramを借用する場合の許容tableを分けて検査する。
    fn read_mode(bytes: &'a [u8], existing: bool) -> Option<Self> {
        if bytes.get(..4)? != [0, 1, 0, 0] || sfnt_table(bytes, b"cmap").is_some() != existing {
            return None;
        }
        let count = usize::from(word(bytes, 4)?);
        if !(1..=128).contains(&count) {
            return None;
        }
        let mut previous = None;
        for i in 0..count {
            let at = 12 + i * 16;
            let tag = bytes.get(at..at + 4)?;
            if previous.is_some_and(|previous| previous >= tag)
                || [
                    b"fvar", b"gvar", b"HVAR", b"MVAR", b"VVAR", b"avar", b"cvar", b"DSIG",
                    b"CFF ", b"CFF2", b"COLR", b"CPAL", b"CBDT", b"CBLC", b"sbix", b"SVG ",
                ]
                .iter()
                .any(|bad| tag == *bad)
                || !existing
                    && [
                        b"GSUB", b"GPOS", b"GDEF", b"kern", b"kerx", b"morx", b"mort", b"feat",
                        b"EBDT", b"EBLC",
                    ]
                    .iter()
                    .any(|bad| tag == *bad)
            {
                return None;
            }
            previous = Some(tag);
            let start = dword(bytes, at + 8)? as usize;
            let end = start.checked_add(dword(bytes, at + 12)? as usize)?;
            let table = bytes.get(start..end)?;
            // 修復経路ではpacked tableを再整列するが、変更しないprogramは元から整列が必要。
            if start < 12 + count * 16 || existing && start % 4 != 0 {
                return None;
            }
            let sum = if tag == b"head" {
                sfnt_checksum(table.get(..8)?).wrapping_add(sfnt_checksum(table.get(12..)?))
            } else {
                sfnt_checksum(table)
            };
            if sum != dword(bytes, at + 4)? {
                return None;
            }
            for prior in 0..i {
                let entry = 12 + prior * 16;
                let prior_start = dword(bytes, entry + 8)? as usize;
                let prior_end = prior_start.checked_add(dword(bytes, entry + 12)? as usize)?;
                if start < prior_end && prior_start < end {
                    return None;
                }
            }
        }
        // cmap修復経路だけは古い全体調整値を許し、再構築時にdirectoryとともに再計算する。
        // 完成programの無変更再利用は、read_existingで元の全体checksumも確認する。
        let head = sfnt_table(bytes, b"head")?;
        let maxp = sfnt_table(bytes, b"maxp")?;
        let hhea = sfnt_table(bytes, b"hhea")?;
        let count = word(maxp, 4)?;
        let metrics = word(hhea, 34)?;
        let units = word(head, 18)?;
        if dword(head, 0)? != 0x10000
            || dword(head, 12)? != 0x5f0f3cf5
            || dword(maxp, 0)? != 0x10000
            || maxp.len() < 32
            || dword(hhea, 0)? != 0x10000
            || count == 0
            || metrics == 0
            || metrics > count
            || !(16..=16384).contains(&units)
        {
            return None;
        }
        let font = Self {
            glyf: sfnt_table(bytes, b"glyf")?,
            loca: sfnt_table(bytes, b"loca")?,
            hmtx: sfnt_table(bytes, b"hmtx")?,
            count,
            metrics,
            units,
            long: match word(head, 50)? {
                0 => false,
                1 => true,
                _ => return None,
            },
            work_limit: bytes.len().saturating_mul(8).min(16_777_216),
        };
        font.hmtx
            .get(..usize::from(metrics) * 4 + usize::from(count - metrics) * 2)?;
        let mut previous = 0;
        for id in 0..=count {
            let offset = font.offset(id)?;
            if offset < previous || offset > font.glyf.len() {
                return None;
            }
            previous = offset;
        }
        Some(font)
    }

    /// glyph末尾も含め、原本locaのoffsetを境界検査する。
    fn offset(&self, id: u16) -> Option<usize> {
        if self.long {
            Some(dword(self.loca, usize::from(id) * 4)? as usize)
        } else {
            Some(usize::from(word(self.loca, usize::from(id) * 2)?) * 2)
        }
    }

    /// 省略された末尾advanceは、原本hmtxの最後の明示advanceを共有する。
    pub(super) fn advance(&self, id: u16) -> Option<f64> {
        (id < self.count).then_some(())?;
        Some(
            f64::from(word(self.hmtx, usize::from(id.min(self.metrics - 1)) * 4)?) * 1000.
                / f64::from(self.units),
        )
    }

    /// 元のlocaが空の輪郭を指す場合だけ、描画されないglyphとして扱う。
    pub(super) fn empty_glyph(&self, id: u16) -> bool {
        id < self.count
            && self
                .offset(id)
                .zip(self.offset(id + 1))
                .is_some_and(|(start, end)| start == end)
    }

    /// 必須字形の輪郭と複合参照を検査し、空glyphは空白文字だけへ対応させる。
    pub(super) fn glyph(&self, id: u16, unicode: u16, work: &mut usize) -> bool {
        let mut path = [0u16; 32];
        let empty = char::from_u32(u32::from(unicode)).is_some_and(char::is_whitespace);
        self.outline(id, &mut path, 0, work)
            .is_some_and(|points| points || empty)
    }

    /// 循環・深さ・総処理量を制限し、末端componentにpointがあるかも返す。
    fn outline(
        &self,
        id: u16,
        path: &mut [u16; 32],
        depth: usize,
        work: &mut usize,
    ) -> Option<bool> {
        *work = work.checked_add(1)?;
        if *work > self.work_limit
            || id >= self.count
            || depth == path.len()
            || path[..depth].contains(&id)
        {
            return None;
        }
        let data = self
            .glyf
            .get(self.offset(id)?..self.offset(id.checked_add(1)?)?)?;
        if data.is_empty() {
            return Some(false);
        }
        data.get(..10)?;
        let contours = word(data, 0)? as i16;
        if contours >= 0 {
            return self.simple(data, contours as usize, work);
        }
        if contours != -1 {
            return None;
        }
        path[depth] = id;
        let mut at = 10;
        let mut points = false;
        loop {
            let flags = word(data, at)?;
            let component = word(data, at + 2)?;
            points |= self.outline(component, path, depth + 1, work)?;
            at += 4 + if flags & 1 != 0 { 4 } else { 2 };
            at += if flags & 8 != 0 {
                2
            } else if flags & 64 != 0 {
                4
            } else if flags & 128 != 0 {
                8
            } else {
                0
            };
            data.get(..at)?;
            if flags & 32 == 0 {
                if flags & 256 != 0 {
                    data.get(..at.checked_add(2 + usize::from(word(data, at)?))?)?;
                }
                return Some(points);
            }
        }
    }

    /// simple glyfのpoint終端、命令、圧縮flagと座標配列の境界を検査する。
    fn simple(&self, data: &[u8], contours: usize, work: &mut usize) -> Option<bool> {
        let mut previous = None;
        for index in 0..contours {
            let end = word(data, 10 + index * 2)?;
            if previous.is_some_and(|previous| previous >= end) {
                return None;
            }
            previous = Some(end);
        }
        let points = previous.map_or(0, |end| usize::from(end) + 1);
        let instructions = 10 + contours * 2;
        let mut at = instructions.checked_add(2 + usize::from(word(data, instructions)?))?;
        data.get(..at)?;
        let mut seen = 0;
        let mut coordinates = 0usize;
        while seen < points {
            *work = work.checked_add(1)?;
            if *work > self.work_limit {
                return None;
            }
            let flag = *data.get(at)?;
            at += 1;
            let repeat = if flag & 8 != 0 {
                let n = usize::from(*data.get(at)?) + 1;
                at += 1;
                n
            } else {
                1
            };
            seen += repeat;
            if seen > points {
                return None;
            }
            let x = if flag & 2 != 0 {
                1
            } else if flag & 16 != 0 {
                0
            } else {
                2
            };
            let y = if flag & 4 != 0 {
                1
            } else if flag & 32 != 0 {
                0
            } else {
                2
            };
            coordinates = coordinates.checked_add(repeat * (x + y))?;
        }
        data.get(..at.checked_add(coordinates)?)?;
        Some(points != 0)
    }
}
