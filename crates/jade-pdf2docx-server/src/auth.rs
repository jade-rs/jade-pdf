//! 共有パスワードによる認証。
use crate::AppState;
use axum::{
    extract::{Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};

/// パスワードが設定されていれば、一致しない要求を本文の受信前に拒否する。
pub(crate) async fn check(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let allowed = state.config.password.as_ref().is_none_or(|password| {
        presented(request.headers()).is_some_and(|given| matches(&given, password.as_bytes()))
    });
    if allowed {
        next.run(request).await
    } else {
        // ブラウザーはこの応答を受けて、パスワードの入力欄を出す。
        let challenge = [(header::WWW_AUTHENTICATE, "Basic realm=\"jade-pdf2docx\"")];
        (
            StatusCode::UNAUTHORIZED,
            challenge,
            "authentication required",
        )
            .into_response()
    }
}

/// `Bearer`の値か、`Basic`のパスワードを取り出す。`Basic`の利用者名は問わない。
fn presented(headers: &HeaderMap) -> Option<Vec<u8>> {
    let value = headers.get(header::AUTHORIZATION)?.as_bytes();
    let space = value.iter().position(|byte| *byte == b' ')?;
    let (scheme, credentials) = (&value[..space], value[space + 1..].trim_ascii());
    if scheme.eq_ignore_ascii_case(b"bearer") {
        return Some(credentials.to_vec());
    }
    if !scheme.eq_ignore_ascii_case(b"basic") {
        return None;
    }
    let pair = STANDARD.decode(credentials).ok()?;
    let colon = pair.iter().position(|byte| *byte == b':')?;
    Some(pair[colon + 1..].to_vec())
}

/// 一致した長さを応答時間から推測されないよう、途中で打ち切らずに比べる。
fn matches(given: &[u8], expected: &[u8]) -> bool {
    given.len() == expected.len()
        && given
            .iter()
            .zip(expected)
            .fold(0, |difference, (left, right)| difference | (left ^ right))
            == 0
}
