//! 変換CLIの代わりにshell scriptを使い、HTTP APIの契約を確認する。
#![cfg(unix)]
use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use jade_pdf2docx_server::{Config, router};
use std::{collections::BTreeMap, fs, io::Read, os::unix::fs::PermissionsExt, time::Duration};
use tower::ServiceExt;

/// 応答の状態と本文。
type Reply = (StatusCode, Vec<u8>);

/// 入力をそのまま出力へ写し、`bad` で始まる入力だけ失敗する変換役。
const CONVERTER: &str = r#"#!/bin/sh
if head -c 3 "$1" | grep -q bad; then echo "conversion failed: $1" >&2; exit 1; fi
echo "quality warning: sample" >&2
echo "curl: internal.example" >&2
{ printf '%s%s:' "$4" "$7"; cat "$1"; } > "$2"
"#;

/// multipartの一項目。ファイル名がなければ通常の値にする。
fn part(name: &str, file: Option<&str>, value: &str) -> String {
    let file = file.map_or(String::new(), |file| format!("; filename=\"{file}\""));
    format!("--b\r\nContent-Disposition: form-data; name=\"{name}\"{file}\r\n\r\n{value}\r\n")
}

/// 変換役を置いたサーバーへ一つの要求を送る。
async fn send(method: &str, path: &str, parts: &[String], max_upload_bytes: usize) -> Reply {
    let directory = tempfile::tempdir().unwrap();
    let converter = directory.path().join("converter");
    fs::write(&converter, CONVERTER).unwrap();
    fs::set_permissions(&converter, fs::Permissions::from_mode(0o700)).unwrap();
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "multipart/form-data; boundary=b")
        .body(Body::from(format!("{}--b--\r\n", parts.concat())))
        .unwrap();
    let response = router(Config {
        converter,
        options: vec!["+option".into()],
        max_upload_bytes,
        max_concurrent: 1,
        timeout: Duration::from_secs(5),
        password: None,
    })
    .oneshot(request)
    .await
    .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, body.to_vec())
}

/// ZIPの項目名と本文を読む。
fn entries(bytes: Vec<u8>) -> BTreeMap<String, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|index| {
            let mut file = zip.by_index(index).unwrap();
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            (file.name().to_string(), text)
        })
        .collect()
}

/// 稼働確認・版・画面を変換なしで返す。
#[tokio::test]
async fn status_routes_respond() {
    assert_eq!(send("GET", "/health", &[], 1000).await.1, b"ok");
    let version = send("GET", "/version", &[], 1000).await.1;
    assert_eq!(version, env!("CARGO_PKG_VERSION").as_bytes());
    let (status, page) = send("GET", "/", &[], 1000).await;
    assert_eq!(status, StatusCode::OK);
    assert!(String::from_utf8(page).unwrap().contains("<form"));
}

/// 複数ファイル・複数形式を変換し、失敗したものは結果一覧で知らせる。
#[tokio::test]
async fn files_are_converted_and_failures_are_reported() {
    let parts = [
        part("formats", None, "docx,json,extract"),
        part("file", Some("../a.pdf"), "one"),
        part("file", Some("a.pdf"), "two"),
        part("file", Some("c.pdf"), "bad"),
    ];
    let (status, body) = send("POST", "/convert", &parts, 10_000).await;
    assert_eq!(status, StatusCode::OK);
    let entries = entries(body);
    assert_eq!(entries["a.docx"], "docx+option:one");
    assert_eq!(entries["a.json"], "json+option:one");
    assert_eq!(entries["a.extract.json"], "extract+option:one");
    assert_eq!(entries["a (2).docx"], "docx+option:two");
    assert!(!entries.contains_key("c.docx"));
    let report = &entries["conversion/report.json"];
    assert!(report.contains("quality warning: sample"));
    assert!(!report.contains("internal.example"));
    assert!(report.contains("conversion failed: 2.pdf"), "{report}");
}

/// 一つも変換できなければ、理由を付けて422を返す。
#[tokio::test]
async fn total_failure_is_unprocessable() {
    let (status, body) = send(
        "POST",
        "/convert",
        &[part("file", Some("c.pdf"), "bad")],
        1000,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        String::from_utf8(body)
            .unwrap()
            .contains("conversion failed")
    );
}

/// 不正な形式・入力なし・未知の項目・上限超過を、変換前に拒否する。
#[tokio::test]
async fn invalid_requests_are_rejected() {
    let file = part("file", Some("a.pdf"), "one");
    for parts in [
        vec![],
        vec![file.clone(), part("formats", None, "exe")],
        vec![file.clone(), part("other", None, "x")],
    ] {
        let (status, _) = send("POST", "/convert", &parts, 1000).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let many = vec![file; 101];
    let (status, _) = send("POST", "/convert", &many, 100_000).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let large = part("file", Some("a.pdf"), &"x".repeat(2000));
    let (status, _) = send("POST", "/convert", &[large], 1000).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

/// パスワードを設定したサーバーは、稼働確認を除き、正しい認証のない要求を拒否する。
#[tokio::test]
async fn a_password_protects_everything_but_the_health_check() {
    let app = router(Config {
        converter: "unused".into(),
        options: Vec::new(),
        max_upload_bytes: 1000,
        max_concurrent: 1,
        timeout: Duration::from_secs(5),
        password: Some("p:w".into()),
    });
    let status = |path: &'static str, method: &'static str, credentials: Option<&'static str>| {
        let app = app.clone();
        async move {
            let mut request = Request::builder().method(method).uri(path);
            if let Some(credentials) = credentials {
                request = request.header(header::AUTHORIZATION, credentials);
            }
            let response = app.oneshot(request.body(Body::empty()).unwrap()).await;
            let response = response.unwrap();
            let asks = response.headers().contains_key(header::WWW_AUTHENTICATE);
            assert_eq!(asks, response.status() == StatusCode::UNAUTHORIZED);
            response.status()
        }
    };
    assert_eq!(status("/health", "GET", None).await, StatusCode::OK);
    for credentials in [
        None,
        Some("Bearer wrong"),
        Some("Bearer p:"),
        Some("Basic dXNlcjp3cm9uZw=="),
        Some("Basic ?"),
        Some("p:w"),
    ] {
        for (path, method) in [("/", "GET"), ("/version", "GET"), ("/convert", "POST")] {
            let status = status(path, method, credentials).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{path} {credentials:?}");
        }
    }
    // `dXNlcjpwOnc=`は`user:p:w`。
    for credentials in ["Bearer p:w", "bearer p:w", "Basic dXNlcjpwOnc="] {
        assert_eq!(status("/", "GET", Some(credentials)).await, StatusCode::OK);
    }
}
