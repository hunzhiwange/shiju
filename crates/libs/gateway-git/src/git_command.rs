use std::path::Path;

use axum::Json;
use axum::Router;
use axum::routing::post;
use vw_api_git::{GitCommandRequest, GitCommandResponse};

use gateway_types::ApiError;
use shell_command::git_tokio_command;
use vw_api_transport::GIT_TIMEOUT_SECS;

pub(crate) fn router<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new().route("/git/command", post(git_command_v1))
}

async fn git_command_v1(
    Json(body): Json<GitCommandRequest>,
) -> Result<Json<GitCommandResponse>, ApiError> {
    validate_git_command_request(&body)?;

    run_git_command(&body).await.map(Json)
}

fn validate_git_command_request(request: &GitCommandRequest) -> Result<(), ApiError> {
    if request.directory.trim().is_empty() {
        return Err(ApiError::bad_request("git directory is required"));
    }
    if !Path::new(&request.directory).is_dir() {
        return Err(ApiError::bad_request("git directory does not exist"));
    }
    if request.args.is_empty() {
        return Err(ApiError::bad_request("git args are required"));
    }
    if request.args.iter().any(|arg| arg.contains('\0')) {
        return Err(ApiError::bad_request("git args contain invalid null byte"));
    }
    if request.directory.contains('\0') {
        return Err(ApiError::bad_request("git directory contains invalid null byte"));
    }
    if matches!(request.timeout_secs, Some(0)) {
        return Err(ApiError::bad_request("git timeout must be positive"));
    }
    Ok(())
}

async fn run_git_command(request: &GitCommandRequest) -> Result<GitCommandResponse, ApiError> {
    let seconds = request.timeout_secs.unwrap_or(GIT_TIMEOUT_SECS).min(GIT_TIMEOUT_SECS);
    let mut command = git_tokio_command();
    command
        .current_dir(&request.directory)
        .args(&request.args)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(std::time::Duration::from_secs(seconds), command.output())
        .await
        .map_err(|_| ApiError {
            status: axum::http::StatusCode::REQUEST_TIMEOUT,
            message: format!("Git command timed out after {seconds} seconds"),
        })?
        .map_err(|err| ApiError::bad_request(err.to_string()))?;

    Ok(GitCommandResponse {
        success: output.status.success(),
        code: output.status.code(),
        stdout: normalize_git_output_bytes(&output.stdout),
        stderr: normalize_git_output_bytes(&output.stderr),
    })
}

fn normalize_git_output_bytes(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
#[path = "git_command_tests.rs"]
mod git_command_tests;
