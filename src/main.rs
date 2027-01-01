//! 通常の PDF → DOCX 変換コマンド。
mod cli;
#[cfg(test)]
mod cli_tests;
mod commit_space;
#[cfg(test)]
mod commit_space_tests;
mod input_snapshot;
#[cfg(test)]
mod input_snapshot_tests;
mod interrupt;
#[cfg(test)]
mod memory_cleanup_tests;
mod memory_group;
#[cfg(test)]
mod memory_group_tests;
#[cfg(all(test, target_os = "linux"))]
mod memory_parent_death_tests;
#[cfg(test)]
mod memory_supervisor_tests;
mod ocr;
mod ocr_command;
mod ocr_response;
mod page_input;
mod process_group;
mod publication_receipt;
mod supervisor;
#[cfg(test)]
mod supervisor_tests;
mod worker;
#[cfg(test)]
mod worker_tests;
mod workspace;
mod workspace_cleanup;
#[cfg(unix)]
mod workspace_identity;
#[cfg(all(test, unix))]
mod workspace_identity_tests;
mod workspace_removal;
mod workspace_reservation;
#[cfg(test)]
mod workspace_startup_tests;
#[cfg(test)]
mod workspace_tests;

use cli::JsonFormat;
use jade_pdf2docx_docx::{
    MinimumPdfToDocxRequest, ParseCancellation, ParseLimits, ParseOptions,
    convert_document_json_to_docx, convert_extract_json_to_docx,
    convert_minimum_pdf_to_docx_with_options, export_pdf_to_document_json,
    export_pdf_to_extract_json,
};
use std::{env, ffi::OsString, process::ExitCode};

/// 使用法と監督の起動から保存完了までの待機期限を表示する。
const USAGE: &str = "usage: jade-pdf2docx <input.pdf> <output.docx> [--from pdf|json|extract] [--to docx|json|extract] [--strict] [--allow-copy-restricted] [--limit-scale <1..64>] [--debug-output] [--input-sha256 <64-lowercase-hex> [--publication-receipt <token:SHA-256>]] [--timeout-ms <milliseconds>] [--max-memory-mib <MiB> --memory-cgroup-parent <absolute-path>] [--ocr-command <program> [--ocr-dpi <1..600>] | --ocr --ocr-model <model.onnx> --ocr-charset <charset.yaml> [--ocr-dpi <1..600>] [--ocr-direction horizontal|vertical] [--ocr-paper-shading]]\n       jade-pdf2docx --cleanup-workspace <absolute-workspace-path>\n       jade-pdf2docx --cleanup-memory-cgroup <absolute-cgroup-path>\n\nConvert PDF body content to DOCX.\n  --input-sha256  Verify a bounded private PDF snapshot before conversion.\n  --publication-receipt  Bind published DOCX to a durable request (token:SHA-256).\n  --to json       Save the parsed document as JSON instead of DOCX.\n  --from json     Build DOCX from JSON saved with --to json.\n  --to extract    Save lines, tables and images as JSON with Adobe PDF Extract field names.\n  --from extract  Build DOCX from that JSON.\n  --strict        Reject detected quality loss before writing output.\n  --allow-copy-restricted  Convert encrypted PDFs that open without a password but deny copying; use only when you are entitled to extract the content (default: reject).\n  --limit-scale   Multiply the page, input, image and memory-budget limits for large trusted PDFs (default: 1).\n  --debug-output  Include conversion metadata for debugging.\n  --timeout-ms    Budget for supervisor startup, conversion and commit (default: 300000 ms).\n  --max-memory-mib  Linux cgroup v2 conversion group limit (requires delegated parent).\n  --memory-cgroup-parent  Absolute directory with memory controller delegated and enabled.\n  --ocr-command   Run your own recognizer for image content. It receives a page PNG path and prints {\"lines\":[{\"text\":\"...\",\"bounds\":[x0,y0,x1,y1]}]}.\n  --ocr           Recognize image content requiring review (requires ocr-onnx and pdftoppm).\n  --ocr-model     Local PARSeq ONNX model (required with --ocr).\n  --ocr-charset   Matching charset YAML (required with --ocr).\n  --ocr-dpi       Raster resolution, 1..600 (default: 150).\n  --ocr-direction  Explicit text direction (default: horizontal); vertical columns read right to left.\n  --ocr-paper-shading  Enable paper shadow normalization (default: disabled).\n  --cleanup-workspace  Remove a verified inactive workspace at the exact path.\n  --cleanup-memory-cgroup  Remove one registered, inactive and empty Linux memory cgroup.\n  --help          Show this help.\n  --version       Show version.";

/// worker内で変換し、品質診断を親に引き継ぐ。
fn convert_inline(request: &cli::Request) -> ExitCode {
    let workspace_path = env::var_os(workspace::ENV).map(std::path::PathBuf::from);
    let _workspace_lease = match workspace::worker_lease(workspace_path.as_deref()) {
        Ok(lease) => lease,
        Err(error) => {
            eprintln!("conversion failed: cannot acquire workspace lease: {error}");
            return ExitCode::from(1);
        }
    };
    let options = ParseOptions {
        strict: request.strict,
        allow_copy_restricted: request.allow_copy_restricted,
        limits: ParseLimits::default().scaled(request.limit_scale),
        ..Default::default()
    };
    if let Err(error) = jade_pdf2docx_docx::validate_distinct_paths(&request.input, &request.output)
    {
        eprintln!("conversion failed: {error}");
        return ExitCode::from(1);
    }
    let snapshot = match request
        .input_sha256
        .as_deref()
        .map(|digest| {
            input_snapshot::Snapshot::capture(
                &request.input,
                options.limits.max_input_bytes,
                digest,
            )
        })
        .transpose()
    {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("conversion failed: {error}");
            return ExitCode::from(1);
        }
    };
    let conversion = MinimumPdfToDocxRequest {
        input_pdf_path: snapshot.as_ref().map_or_else(
            || request.input.clone(),
            |snapshot| snapshot.path().to_path_buf(),
        ),
        output_docx_path: request.output.clone(),
        ocr_text_lines: None,
        ocr_table: None,
        clean_output: !request.debug,
    };
    let paths = (&conversion.input_pdf_path, &conversion.output_docx_path);
    let result = if let Some(command) = &request.ocr_command {
        ocr_command::convert(command, request, &conversion, &options)
    } else if request.ocr.is_some() {
        ocr::convert(request, &conversion, &options)
    } else if let Some(format) = request.to {
        match format {
            JsonFormat::Document => export_pdf_to_document_json(paths.0, paths.1, &options),
            JsonFormat::Extract => export_pdf_to_extract_json(paths.0, paths.1, &options),
        }
    } else if let Some(format) = request.from {
        match format {
            JsonFormat::Document => convert_document_json_to_docx(&conversion, &options),
            JsonFormat::Extract => convert_extract_json_to_docx(&conversion, &options),
        }
        .map(|report| report.quality)
    } else {
        convert_minimum_pdf_to_docx_with_options(&conversion, &options).map(|report| report.quality)
    };
    match result {
        Ok(quality) => {
            for issue in &quality.issues {
                eprintln!("quality warning: {issue}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("conversion failed: {error}");
            ExitCode::from(1)
        }
    }
}

/// 親の生存を監視し、一時領域を所有して変換workerを回収する。
fn convert_supervised(request: &cli::Request) -> ExitCode {
    let cancellation = ParseCancellation::new();
    let result = (|| -> Result<(), worker::WorkerError> {
        interrupt::install(&cancellation)?;
        // 一時領域を破棄してから、親死亡時に残る描画子孫と監督自身を停止する。
        let _parent_lease = supervisor::watch_parent(&cancellation)?;
        let _workspace = supervisor::start_workspace(&cancellation)?;
        let executable = env::current_exe()?;
        worker::run_conversion(&executable, request, &cancellation)
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(worker::WorkerError::Interrupted) => ExitCode::from(130),
        Err(error) => {
            eprintln!("conversion failed: {error}");
            ExitCode::from(1)
        }
    }
}

/// OS引数を検証し、workerの正常終了と出力公開を成功コードの条件にする。
fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    match cli::parse(&args) {
        Ok(cli::Action::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(cli::Action::Version) => {
            println!("jade-pdf2docx {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(cli::Action::CleanupWorkspace(path)) => match workspace_cleanup::cleanup(&path) {
            Ok(()) => {
                println!("removed workspace: {}", path.display());
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("workspace cleanup failed: {error}");
                ExitCode::from(1)
            }
        },
        Ok(cli::Action::CleanupMemoryGroup(path)) => match memory_group::cleanup(&path) {
            Ok(()) => {
                println!("removed memory cgroup: {}", path.display());
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("memory cgroup cleanup failed: {error}");
                ExitCode::from(1)
            }
        },
        Ok(cli::Action::Worker(request)) => convert_inline(&request),
        Ok(cli::Action::Supervisor(request)) => convert_supervised(&request),
        Ok(cli::Action::Convert(request)) => {
            let cancellation = ParseCancellation::new();
            let result = interrupt::install(&cancellation)
                .map_err(worker::WorkerError::from)
                .and_then(|()| env::current_exe().map_err(worker::WorkerError::from))
                .and_then(|executable| worker::run_isolated(&executable, &request, &cancellation));
            match result {
                Ok(()) => {
                    println!("output: {}", request.output.display());
                    ExitCode::SUCCESS
                }
                Err(worker::WorkerError::Interrupted) => {
                    eprintln!("conversion interrupted");
                    ExitCode::from(130)
                }
                Err(error) => {
                    eprintln!("conversion failed: {error}");
                    ExitCode::from(1)
                }
            }
        }
        Err(()) => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
