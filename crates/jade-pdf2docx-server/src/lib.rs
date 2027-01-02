//! アップロードされたPDFを変換CLIへ渡し、結果をZIPで返すHTTP API。
//!
//! 変換は毎回別プロセスで行い、解析の失敗や時間超過をサーバーへ波及させない。
mod auth;
mod convert;
mod names;
pub mod tls;
mod upload;

use axum::{
    Json, Router,
    extract::DefaultBodyLimit,
    http::StatusCode,
    middleware,
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::Semaphore;

/// 同時変換数に対する、受信中と順番待ちを含む要求の数の上限の比。
const REQUESTS_PER_CONVERSION: usize = 4;

/// サーバーの動作設定。
#[derive(Debug, Clone)]
pub struct Config {
    /// 変換に使う `jade-pdf2docx` 実行ファイル。
    pub converter: PathBuf,
    /// 全ての変換に付ける、CLIの追加オプション。
    pub options: Vec<String>,
    /// 1要求の本文の最大byte数。
    pub max_upload_bytes: usize,
    /// 同時に実行する変換要求の数。
    pub max_concurrent: usize,
    /// 1ファイル・1形式あたりの制限時間。
    pub timeout: Duration,
    /// 変換と画面の利用に求めるパスワード。`None`なら誰でも使える。
    pub password: Option<String>,
}

/// 全ての要求が共有する状態。
#[derive(Clone)]
struct AppState {
    /// 起動時の設定。
    config: Arc<Config>,
    /// 受信から応答まで、作業フォルダーを持つ要求の数を制限する許可証。
    requests: Arc<Semaphore>,
    /// 同時変換数を制限する許可証。
    permits: Arc<Semaphore>,
}

/// 設定に従うAPIの経路を組み立てる。
pub fn router(config: Config) -> Router {
    let limit = config.max_upload_bytes;
    let state = AppState {
        requests: Arc::new(Semaphore::new(
            config
                .max_concurrent
                .saturating_mul(REQUESTS_PER_CONVERSION),
        )),
        permits: Arc::new(Semaphore::new(config.max_concurrent)),
        config: Arc::new(config),
    };
    Router::new()
        .route("/", get(|| async { Html(include_str!("index.html")) }))
        .route("/version", get(|| async { env!("CARGO_PKG_VERSION") }))
        .route("/convert", post(convert::handle))
        .layer(DefaultBodyLimit::max(limit))
        // 認証は本文の受信より先に行う。稼働の確認だけは、監視から認証なしで呼べるようにする。
        .layer(middleware::from_fn_with_state(state.clone(), auth::check))
        .route("/health", get(|| async { "ok" }))
        .with_state(state)
}

/// 利用者へ返す失敗。
#[derive(Debug)]
struct ApiError {
    /// HTTP状態。
    status: StatusCode,
    /// 利用者が原因を判断できる説明。
    message: String,
}

impl ApiError {
    /// 要求の内容が誤っている失敗。
    fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
        }
    }

    /// 順番待ちの上限を超えた失敗。
    fn busy() -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            message: "too many requests in progress; retry later".into(),
        }
    }

    /// サーバー側の失敗。内部のパスを含みうる詳細は、応答ではなく標準エラーへ書く。
    fn internal(error: impl std::fmt::Display) -> Self {
        eprintln!("request failed: {error}");
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: "internal server error".into(),
        }
    }
}

impl IntoResponse for ApiError {
    /// 説明を `{"error": ...}` として返す。
    fn into_response(self) -> Response {
        let body = Json(serde_json::json!({ "error": self.message }));
        (self.status, body).into_response()
    }
}
