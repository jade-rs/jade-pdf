//! 利用者が付けたファイル名から、ZIP内で安全かつ重ならない名前を作る。
use std::collections::HashSet;

/// パスと制御文字を除いた、拡張子なしの名前を返す。
pub(crate) fn stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = match base.rsplit_once('.') {
        Some((stem, extension)) if extension.eq_ignore_ascii_case("pdf") => stem,
        _ => base,
    };
    let clean: String = stem.chars().filter(|value| !value.is_control()).collect();
    match clean.trim() {
        "" | "." | ".." => "document".into(),
        clean => clean.into(),
    }
}

/// 大文字と小文字を区別しない環境でも重ならないように番号を付ける。
///
/// `a.extract`のJSONと`a`のextract形式は同じファイル名になるので、末尾の`.extract`も区別しない。
pub(crate) fn unique(stem: String, used: &mut HashSet<String>) -> String {
    let mut candidate = stem.clone();
    let mut number = 2;
    let key = |name: &str| name.to_lowercase().trim_end_matches(".extract").to_owned();
    while !used.insert(key(&candidate)) {
        candidate = format!("{stem} ({number})");
        number += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 上位フォルダーを指す名前や空の名前を、ZIPの項目名にしない。
    #[test]
    fn client_paths_are_reduced_to_a_file_stem() {
        for (name, expected) in [
            ("report.PDF", "report"),
            ("../../etc/契約書.pdf", "契約書"),
            ("C:\\work\\a.b.pdf", "a.b"),
            ("..", "document"),
            ("/", "document"),
            ("a\nb.pdf", "ab"),
        ] {
            assert_eq!(stem(name), expected);
        }
    }

    /// 付けた番号が別の入力と同じになっても重複しない。
    #[test]
    fn duplicate_names_receive_distinct_numbers() {
        let mut used = HashSet::new();
        let names = ["a", "a (2)", "A", "a"].map(|name| unique(name.into(), &mut used));
        assert_eq!(names, ["a", "a (2)", "A (3)", "a (4)"]);
        let name = unique("a.extract".into(), &mut used);
        assert_eq!(name, "a.extract (2)");
    }
}
