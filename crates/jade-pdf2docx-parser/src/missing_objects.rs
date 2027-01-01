//! 参照表に載っていないobjectを元ファイルから補い、どこにもなければnullで定義する。
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

/// 番号と世代。
type Id = (u32, u16);

/// 書き直したPDFで参照先のない番号を、増分更新として末尾に加える。
/// 補う必要がないか、参照表の形を確認できなければ入力をそのまま返す。
pub(super) fn complete(original: &[u8], saved: Vec<u8>) -> Vec<u8> {
    let defined = definitions(&saved);
    let mut pending = references(&saved)
        .into_iter()
        .filter(|id| !defined.contains_key(id))
        .collect::<Vec<_>>();
    if pending.is_empty() {
        return saved;
    }
    let Some((root, previous)) = trailer(&saved) else {
        return saved;
    };
    // 暗号化された本文は、この段階では平文として写せない。
    let source = if contains(original, b"/Encrypt") {
        BTreeMap::new()
    } else {
        definitions(original)
    };
    // 本文は次の定義の手前までにする。`endobj`のない定義が続いても、同じ範囲を重ねて写さない。
    let mut starts: Vec<_> = source.values().copied().collect();
    starts.sort_unstable();
    let mut added = BTreeMap::new();
    while let Some(id) = pending.pop() {
        if added.contains_key(&id) {
            continue;
        }
        let body = source
            .get(&id)
            .and_then(|start| {
                let next = starts.get(starts.partition_point(|other| other <= start));
                body(&original[*start..next.copied().unwrap_or(original.len())])
            })
            .unwrap_or(b"null");
        pending.extend(
            references(body)
                .into_iter()
                .filter(|id| !defined.contains_key(id)),
        );
        added.insert(id, body);
    }
    let mut output = saved;
    let highest = highest_number(&defined);
    append(&mut output, &added, highest, root, previous);
    output
}

/// 定義も参照もされていない最小の番号を返す。
pub(super) fn next_number(bytes: &[u8]) -> Option<u32> {
    let referenced = references(bytes).last().map_or(0, |(number, _)| *number);
    highest_number(&definitions(bytes))
        .max(referenced)
        .checked_add(1)
}

/// objectを増分更新として末尾に加え、同じ番号の定義を置き換える。
pub(super) fn update(mut bytes: Vec<u8>, objects: &BTreeMap<u32, Vec<u8>>) -> Option<Vec<u8>> {
    let (root, previous) = trailer(&bytes)?;
    let highest = highest_number(&definitions(&bytes));
    let objects = objects
        .iter()
        .map(|(number, body)| ((*number, 0), body.as_slice()))
        .collect();
    append(&mut bytes, &objects, highest, root, previous);
    Some(bytes)
}

/// 定義済みの最大番号。
fn highest_number(defined: &BTreeMap<Id, usize>) -> u32 {
    defined.keys().last().map_or(0, |(number, _)| *number)
}

/// object本文・参照表・trailerを、元の末尾に続けて書く。
fn append(
    output: &mut Vec<u8>,
    added: &BTreeMap<Id, &[u8]>,
    highest: u32,
    (root, root_generation): Id,
    previous: u64,
) {
    let highest = added
        .keys()
        .last()
        .map_or(0, |(number, _)| *number)
        .max(highest);
    let size = u64::from(highest) + 1;
    let mut table = String::from("xref\n0 1\n0000000000 65535 f \n");
    output.push(b'\n');
    for ((number, generation), body) in added {
        table.push_str(&format!(
            "{number} 1\n{:010} {generation:05} n \n",
            output.len()
        ));
        output.extend_from_slice(format!("{number} {generation} obj\n").as_bytes());
        output.extend_from_slice(body);
        output.extend_from_slice(b"\nendobj\n");
    }
    let start = output.len();
    // Vecへの書き込みは失敗しない。
    let _ = write!(
        output,
        "{table}trailer\n<< /Size {size} /Root {root} {root_generation} R /Prev {previous} >>\nstartxref\n{start}\n%%EOF\n"
    );
}

/// 最後のtrailerのRootと、参照表の位置を読む。
pub(super) fn trailer(bytes: &[u8]) -> Option<(Id, u64)> {
    let tail = &bytes[rfind(bytes, b"trailer")?..];
    let root = find(tail, b"/Root")? + b"/Root".len();
    let mut root = words(&tail[root..]).map(|(_, word)| word);
    let id = (integer(root.next()?)?, integer(root.next()?)?);
    if root.next()? != b"R" {
        return None;
    }
    let position = rfind(bytes, b"startxref")? + b"startxref".len();
    let (_, previous) = words(&bytes[position..]).next()?;
    Some((id, integer(previous)?))
}

/// `番号 世代 obj` の直後の位置を集める。同じ番号は、増分更新の規則どおり後の定義を使う。
fn definitions(bytes: &[u8]) -> BTreeMap<Id, usize> {
    let mut found = BTreeMap::new();
    visit(bytes, |id, word, end| {
        if word.starts_with(b"obj") {
            found.insert(id, end - word.len() + b"obj".len());
        }
    });
    found
}

/// `番号 世代 R` を集める。
fn references(bytes: &[u8]) -> BTreeSet<Id> {
    let mut found = BTreeSet::new();
    visit(bytes, |id, word, _| {
        if word == b"R" {
            found.insert(id);
        }
    });
    found
}

/// stream本文を除いて、二つの整数に続く語を順に渡す。
fn visit(bytes: &[u8], mut found: impl FnMut(Id, &[u8], usize)) {
    let mut previous: [Option<&[u8]>; 2] = [None; 2];
    let mut cursor = 0;
    while let Some((start, word)) = words(&bytes[cursor..]).next() {
        let end = cursor + start + word.len();
        if word == b"stream" {
            let Some(length) = find(&bytes[end..], b"endstream") else {
                return;
            };
            cursor = end + length + b"endstream".len();
            previous = [None; 2];
            continue;
        }
        if let [Some(number), Some(generation)] = previous
            && let (Some(number), Some(generation)) = (integer(number), integer(generation))
        {
            found((number, generation), word, end);
        }
        previous = [previous[1], Some(word)];
        cursor = end;
    }
}

/// 定義の直後から、対応する `endobj` までの本文を返す。
fn body(bytes: &[u8]) -> Option<&[u8]> {
    let end = find(bytes, b"endobj")?;
    let end = match find(&bytes[..end], b"stream") {
        Some(stream) => {
            let close = stream + find(&bytes[stream..], b"endstream")?;
            close + find(&bytes[close..], b"endobj")?
        }
        None => end,
    };
    let body = bytes[..end].trim_ascii();
    (!body.is_empty()).then_some(body)
}

/// 空白とPDFの区切り文字で分けた、空でない語と開始位置。
fn words(bytes: &[u8]) -> impl Iterator<Item = (usize, &[u8])> {
    let mut cursor = 0;
    std::iter::from_fn(move || {
        cursor += bytes[cursor..].iter().position(|byte| !separates(*byte))?;
        let start = cursor;
        cursor = bytes[start..]
            .iter()
            .position(|byte| separates(*byte))
            .map_or(bytes.len(), |length| start + length);
        Some((start, &bytes[start..cursor]))
    })
}

/// 語を終わらせるbyteか判定する。
fn separates(byte: u8) -> bool {
    byte.is_ascii_whitespace() || b"\0[]<>()/".contains(&byte)
}

/// 符号のない十進整数だけを読む。
fn integer<T: std::str::FromStr>(word: &[u8]) -> Option<T> {
    word.iter()
        .all(u8::is_ascii_digit)
        .then(|| std::str::from_utf8(word).ok()?.parse().ok())
        .flatten()
}

/// 最初の一致位置。
fn find(bytes: &[u8], pattern: &[u8]) -> Option<usize> {
    memchr::memmem::find(bytes, pattern)
}

/// 最後の一致位置。
fn rfind(bytes: &[u8], pattern: &[u8]) -> Option<usize> {
    memchr::memmem::rfind(bytes, pattern)
}

/// 部分列を含むか判定する。
fn contains(bytes: &[u8], pattern: &[u8]) -> bool {
    find(bytes, pattern).is_some()
}

#[cfg(test)]
#[path = "missing_objects_tests.rs"]
mod tests;
