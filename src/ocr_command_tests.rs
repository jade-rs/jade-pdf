//! 外部認識プログラムの起動と結果の検査を確認する。
use super::*;
use std::{fs, os::unix::fs::PermissionsExt};

/// 指定した本文のshell scriptを作って実行する。
fn execute(body: &str) -> Result<Vec<Line>, String> {
    let directory = tempfile::tempdir().unwrap();
    let program = directory.path().join("recognizer");
    fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    run(&program, Path::new("/pages/one page.png"))
}

/// 画像のパスを一引数で渡し、標準出力のJSONを読む。
#[test]
fn image_path_is_passed_and_json_is_read() {
    let lines = execute(r#"printf '{"lines":[{"text":"%s","bounds":[1,2.5,3,4]}]}' "$1""#).unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, "/pages/one page.png");
    assert_eq!(lines[0].bounds, [1., 2.5, 3., 4.]);
}

/// 失敗終了・不正JSON・存在しないプログラムを、文字のない画像と区別する。
#[test]
fn failures_are_not_treated_as_empty_pages() {
    for body in ["echo '{\"lines\":[]}'; exit 3", "echo text", "true"] {
        assert!(execute(body).is_err(), "{body}");
    }
    assert!(run(Path::new("/missing/recognizer"), Path::new("x")).is_err());
    assert!(execute("echo '{\"lines\":[]}'").unwrap().is_empty());
}

/// 領域外と空白の行を除き、はみ出した枠は領域へ切り詰める。
#[test]
fn lines_are_limited_to_the_requested_region() {
    let line = |text: &str, bounds| Line {
        text: text.into(),
        bounds,
    };
    let lines = [
        line("inside", [5., 12.4, 30., 18.2]),
        line("outside", [50., 50., 60., 60.]),
        line(" ", [12., 12., 14., 14.]),
        line("nan", [f64::NAN, 0., 1., 1.]),
    ];
    let result = within(&lines, [10, 10, 28, 20]);
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].text, "inside");
    assert_eq!(result[0].bounds, [10, 12, 28, 19]);
}

/// 長い文書でも1ページの上限だけで止め、倍率を画素と本文の上限に反映する。
#[test]
fn page_limits_cover_long_documents_and_follow_the_scale() {
    let limits = page_limits(300, 1, 1000);
    assert_eq!(limits.dpi, 300);
    assert_eq!(limits.max_total_pixels, limits.max_page_pixels * 1000);
    let scaled = page_limits(300, 4, 4000);
    assert_eq!(scaled.max_page_pixels, limits.max_page_pixels * 4);
    assert_eq!(scaled.text.max_lines, limits.text.max_lines * 4);
}
