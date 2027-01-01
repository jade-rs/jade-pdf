//! 変換プロセスの実行と、結果のZIP化。
use crate::{
    ApiError, AppState, Config,
    upload::{self, Format, Source},
};
use axum::{
    extract::{Multipart, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use std::{
    fs::File,
    io::{self, Seek, Write},
    path::{Path, PathBuf},
    process::Stdio,
};

/// 利用者へ返すCLIの行の始まり。外部OCRなどの出力は接続先を含みうるので、標準エラーへだけ書く。
const PUBLIC_MESSAGES: [&str; 2] = ["quality warning: ", "conversion failed: "];

/// 一つの入力と形式に対する結果。ZIP内の `report.json` にも書く。
#[derive(serde::Serialize)]
struct Outcome {
    /// ZIP内のファイル名。
    output: String,
    /// 変換に成功したか。
    converted: bool,
    /// 変換CLIが出した警告または失敗理由。
    messages: Vec<String>,
}

/// PDFを変換してZIPを返す。作業フォルダーは応答を作った時点で削除する。
pub(crate) async fn handle(
    State(state): State<AppState>,
    form: Multipart,
) -> Result<Response, ApiError> {
    // 作業フォルダーへ書く前に数を絞り、待つ要求がdiskを使い切らないようにする。
    let _request = state.requests.try_acquire().map_err(|_| ApiError::busy())?;
    let work = tempfile::tempdir().map_err(ApiError::internal)?;
    let (sources, formats) = upload::receive(form, work.path()).await?;
    let _permit = state.permits.acquire().await.map_err(ApiError::internal)?;
    let mut outcomes = Vec::new();
    let mut outputs = Vec::new();
    for source in &sources {
        for &format in &formats {
            let path = source.path.with_extension(format.extension());
            let outcome = run(&state.config, source, format, &path, work.path()).await?;
            if outcome.converted {
                outputs.push((outcome.output.clone(), path));
            }
            outcomes.push(outcome);
        }
    }
    let report = serde_json::to_vec_pretty(&outcomes).map_err(ApiError::internal)?;
    if outputs.is_empty() {
        let headers = [(header::CONTENT_TYPE, "application/json")];
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, headers, report).into_response());
    }
    let bytes = tokio::task::spawn_blocking(move || archive(&outputs, &report))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)?;
    let headers = [
        (header::CONTENT_TYPE, "application/zip"),
        (
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"converted.zip\"",
        ),
    ];
    Ok((headers, bytes).into_response())
}

/// CLIを起動する。接続が切れて処理が破棄されたら、変換も止める。
async fn run(
    config: &Config,
    source: &Source,
    format: Format,
    output: &Path,
    work: &Path,
) -> Result<Outcome, ApiError> {
    let result = tokio::process::Command::new(&config.converter)
        // 外部OCRなどの子プロセスへ、サーバーのパスワードを渡さない。
        .env_remove("PASSWORD")
        .arg(&source.path)
        .arg(output)
        .args(["--to", format.name(), "--timeout-ms"])
        .arg(config.timeout.as_millis().to_string())
        .args(&config.options)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(ApiError::internal)?;
    // CLIの文面に含まれる作業フォルダーの場所は、利用者へ見せない。
    let work = format!("{}{}", work.display(), std::path::MAIN_SEPARATOR);
    let (mut messages, mut hidden) = (Vec::new(), Vec::new());
    for line in String::from_utf8_lossy(&result.stderr).lines() {
        let public = PUBLIC_MESSAGES.iter().any(|kind| line.starts_with(kind));
        let list = if public { &mut messages } else { &mut hidden };
        list.push(line.replace(&work, ""));
    }
    if !hidden.is_empty() {
        eprintln!("converter: {}", hidden.join("\nconverter: "));
    }
    Ok(Outcome {
        output: format!("{}.{}", source.name, format.extension()),
        converted: result.status.success(),
        messages,
    })
}

/// 成功した出力と結果一覧を一つのZIPにする。
fn archive(outputs: &[(String, PathBuf)], report: &[u8]) -> io::Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(tempfile::tempfile()?);
    let options = zip::write::FileOptions::default().large_file(true);
    for (name, path) in outputs {
        zip.start_file(name, options)?;
        io::copy(&mut File::open(path)?, &mut zip)?;
    }
    // 入力名の拡張子は必ずdocxかjsonになるので、この名前はフォルダーで分ける。
    zip.start_file("conversion/report.json", options)?;
    zip.write_all(report)?;
    let mut file = zip.finish()?;
    file.rewind()?;
    let mut bytes = Vec::new();
    io::copy(&mut file, &mut bytes)?;
    Ok(bytes)
}
