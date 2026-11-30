//! Wordで選択できる派生font名と完全な指紋の対応を、文書内だけで保持する。
use crate::{decode::DecodeBudget, metadata_map::Map};

const PREFIX: &[u8] = b"JadeT1-";
const KEY_BYTES: usize = 15;
const NAME_BYTES: usize = PREFIX.len() + KEY_BYTES * 8 / 5;
const MAX_ATTEMPTS: u8 = 4;

/// 短い名前が別の完全指紋を指さないようにする、予算付きの文書内索引。
#[derive(Default)]
pub(crate) struct Aliases {
    /// 派生fontが現れた時だけ確保する、短いキーとSHA-256全体の対応。
    entries: Option<Map<[u8; KEY_BYTES], [u8; 32]>>,
}

impl Aliases {
    /// 確保済みの同じ指紋は同じ名前へ戻し、衝突には別の候補を有限回試す。
    pub(crate) fn name(&mut self, budget: &DecodeBudget, digest: [u8; 32]) -> Option<String> {
        if budget.is_stopped() {
            return None;
        }
        let entries = self.entries.get_or_insert_with(Map::default);
        for attempt in 0..MAX_ATTEMPTS {
            let key = candidate(digest, attempt);
            match entries.get(&key) {
                Some(existing) if *existing == digest => return encode(budget, key),
                Some(_) => continue,
                None => {
                    let name = encode(budget, key)?;
                    entries.insert(budget, key, digest)?;
                    return Some(name);
                }
            }
        }
        None
    }
}

/// 通常は元指紋の先頭から作り、衝突時には別の名前空間で全指紋を使って候補を作る。
fn candidate(digest: [u8; 32], attempt: u8) -> [u8; KEY_BYTES] {
    let bytes = if attempt == 0 {
        digest
    } else {
        let mut hash = hmac_sha256::Hash::new();
        hash.update(b"jade-pdf Type1 Word alias\0v1\0");
        hash.update(digest);
        hash.update([attempt]);
        hash.finalize()
    };
    std::array::from_fn(|i| bytes[i])
}

/// CFF、OpenType、DOCXが共有できる31文字のASCII名を作る。
fn encode(budget: &DecodeBudget, key: [u8; KEY_BYTES]) -> Option<String> {
    let mut name = budget.font_vector(NAME_BYTES)?;
    name.extend_from_slice(PREFIX);
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let (mut accumulator, mut bits) = (0u32, 0);
    for byte in key {
        accumulator = (accumulator << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            name.push(alphabet[((accumulator >> bits) & 31) as usize]);
        }
    }
    String::from_utf8(name).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 先頭120bitが一致する異なるfontも、元名と代替名を安定して区別できる。
    #[test]
    fn prefix_collision_keeps_distinct_faces() {
        let first = [42; 32];
        let mut second = first;
        second[31] ^= 1;
        assert_eq!(candidate(first, 0), candidate(second, 0));
        let budget = DecodeBudget::default();
        let mut aliases = Aliases::default();
        let a = aliases.name(&budget, first).unwrap();
        let b = aliases.name(&budget, second).unwrap();
        assert_eq!(a.len(), 31);
        assert_eq!(b.len(), 31);
        assert_ne!(a, b);
        assert_eq!(aliases.name(&budget, first).unwrap(), a);
        assert_eq!(aliases.name(&budget, second).unwrap(), b);
    }

    /// 全候補が別の指紋に使用されている場合は、既存の対応を上書きせずに中断する。
    #[test]
    fn exhausted_candidates_preserve_all_reservations() {
        let digest = [42; 32];
        let occupied = [9; 32];
        let budget = DecodeBudget::default();
        let mut entries = Map::default();
        for attempt in 0..MAX_ATTEMPTS {
            entries
                .insert(&budget, candidate(digest, attempt), occupied)
                .unwrap();
        }
        let mut aliases = Aliases {
            entries: Some(entries),
        };
        assert!(aliases.name(&budget, digest).is_none());
        for attempt in 0..MAX_ATTEMPTS {
            assert_eq!(
                aliases
                    .entries
                    .as_ref()
                    .unwrap()
                    .get(&candidate(digest, attempt)),
                Some(&occupied)
            );
        }
    }
}
