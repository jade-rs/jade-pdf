//! 変換サーバーの起動。
use jade_pdf2docx_server::{Config, router, tls::TlsListener};
use std::{env, error::Error, path::PathBuf, time::Duration};

/// 環境変数の数値を読む。不正な値を既定値で隠さない。
fn number(key: &str, default: usize) -> Result<usize, String> {
    match env::var(key) {
        Ok(value) => value
            .parse()
            .ok()
            .filter(|value| *value > 0)
            .ok_or_else(|| format!("{key} must be a positive integer")),
        Err(env::VarError::NotPresent) => Ok(default),
        Err(error) => Err(format!("{key}: {error}")),
    }
}

/// 明示がなければ、サーバーと同じフォルダーにある変換CLIを使う。
fn converter() -> Result<PathBuf, Box<dyn Error>> {
    let path = match env::var_os("JADE_PDF2DOCX_BIN") {
        Some(path) => PathBuf::from(path),
        None => {
            env::current_exe()?.with_file_name(format!("jade-pdf2docx{}", env::consts::EXE_SUFFIX))
        }
    };
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "converter not found: {} (set JADE_PDF2DOCX_BIN)",
            path.display()
        )
        .into())
    }
}

/// 空白で区切った変換CLIの追加オプションを読む。
fn options() -> Result<Vec<String>, String> {
    match env::var("CONVERTER_OPTIONS") {
        Ok(value) => Ok(value.split_whitespace().map(str::to_owned).collect()),
        Err(env::VarError::NotPresent) => Ok(Vec::new()),
        Err(error) => Err(format!("CONVERTER_OPTIONS: {error}")),
    }
}

/// 接続に求めるパスワードを読む。設定の誤りで認証が外れないよう、空の値は拒否する。
fn password() -> Result<Option<String>, String> {
    match env::var("PASSWORD") {
        Ok(value) if value.is_empty() => Err("PASSWORD must not be empty".into()),
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(format!("PASSWORD: {error}")),
    }
}

/// 証明書と秘密鍵の場所を読む。片方だけの設定で暗号化が外れないよう、両方を求める。
fn certificate() -> Result<Option<(PathBuf, PathBuf)>, String> {
    match (env::var_os("TLS_CERT"), env::var_os("TLS_KEY")) {
        (Some(certificate), Some(key)) => Ok(Some((certificate.into(), key.into()))),
        (None, None) => Ok(None),
        _ => Err("set both TLS_CERT and TLS_KEY".into()),
    }
}

/// 端末の中断か、サービス管理からの終了の要求を待つ。
async fn stop_requested() {
    #[cfg(unix)]
    if let Ok(mut terminate) =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// 環境変数から設定を読み、停止要求まで接続を受け付ける。
#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let config = Config {
        converter: converter()?,
        options: options()?,
        max_upload_bytes: number("MAX_UPLOAD_BYTES", 200 * 1024 * 1024)?,
        max_concurrent: number("MAX_CONCURRENT_CONVERSIONS", 2)?,
        timeout: Duration::from_millis(number("CONVERSION_TIMEOUT_MS", 300_000)? as u64),
        password: password()?,
    };
    let address = env::var("LISTEN").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let certificate = certificate()?;
    let listener = tokio::net::TcpListener::bind(&address).await?;
    let local = listener.local_addr()?;
    if config.password.is_none() && !local.ip().is_loopback() {
        return Err(
            format!("set PASSWORD to accept connections from other hosts on {address}").into(),
        );
    }
    if let Some((certificate, key)) = certificate {
        let listener =
            TlsListener::new(listener, &certificate, &key).map_err(|error| error.to_string())?;
        println!("listening on https://{local}");
        axum::serve(listener, router(config))
            .with_graceful_shutdown(stop_requested())
            .await?;
    } else {
        if !local.ip().is_loopback() {
            eprintln!("warning: traffic is not encrypted; set TLS_CERT and TLS_KEY");
        }
        println!("listening on http://{local}");
        axum::serve(listener, router(config))
            .with_graceful_shutdown(stop_requested())
            .await?;
    }
    Ok(())
}
