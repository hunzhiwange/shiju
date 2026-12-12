use super::*;
use super::{CaptureRectangle, CaptureRequest};
use agent_security::{AutonomyLevel, SecurityPolicy};
use base64::Engine;
use serde_json::json;
use std::path::Path;

#[cfg(unix)]
fn symlink_file(src: &Path, dst: &Path) {
    std::os::unix::fs::symlink(src, dst).expect("symlink should be created");
}

#[cfg(windows)]
fn symlink_file(src: &Path, dst: &Path) {
    std::os::windows::fs::symlink_file(src, dst).expect("symlink should be created");
}

fn test_security() -> Arc<SecurityPolicy> {
    Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Full,
        workspace_dir: std::env::temp_dir(),
        ..SecurityPolicy::default()
    })
}

fn tiny_png_bytes() -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aU+0AAAAASUVORK5CYII=",
        )
        .expect("decode tiny PNG")
}

#[test]
fn screenshot_tool_name() {
    let tool = ScreenshotTool::new(test_security());
    assert_eq!(tool.name(), "screenshot");
}

#[test]
fn screenshot_tool_description() {
    let tool = ScreenshotTool::new(test_security());
    assert!(!tool.description().is_empty());
    assert!(tool.description().contains("screenshot"));
}

#[test]
fn screenshot_tool_schema() {
    let tool = ScreenshotTool::new(test_security());
    let schema = tool.parameters_schema();
    assert!(schema["properties"]["filename"].is_object());
    assert!(schema["properties"]["region"].is_object());
    assert!(schema["properties"]["display"].is_object());
    assert!(schema["properties"]["x"].is_object());
    assert!(schema["properties"]["y"].is_object());
    assert!(schema["properties"]["width"].is_object());
    assert!(schema["properties"]["height"].is_object());
}

#[tokio::test]
async fn screenshot_rejects_invalid_capture_geometry() {
    let tool = ScreenshotTool::new(test_security());

    for args in [
        json!({"display": 0}),
        json!({"display": -1}),
        json!({"x": -1, "y": 0, "width": 10, "height": 10}),
        json!({"x": 0, "y": -1, "width": 10, "height": 10}),
        json!({"x": 0, "y": 0, "width": 0, "height": 10}),
        json!({"x": 0, "y": 0, "width": 10, "height": 0}),
        json!({"x": 0, "y": 0, "width": 10}),
        json!({"display": 1, "x": 0, "y": 0, "width": 10, "height": 10}),
        json!({"region": "selection", "display": 1}),
        json!({"region": "window", "x": 0, "y": 0, "width": 10, "height": 10}),
        json!({"region": "unsupported"}),
    ] {
        let result = tool.execute(args).await.expect("invalid geometry must return a tool result");

        assert!(!result.success);
        assert!(result.output.is_empty());
        assert!(result.error.is_some());
    }
}

#[test]
fn screenshot_command_includes_supported_capture_target() {
    let output_path = "/tmp/target.png";

    #[cfg(target_os = "macos")]
    {
        assert_eq!(
            ScreenshotTool::screenshot_commands(output_path, &CaptureRequest::Display(2)),
            vec![vec![
                "screencapture".to_string(),
                "-x".to_string(),
                "-D".to_string(),
                "2".to_string(),
                output_path.to_string(),
            ]]
        );
        assert_eq!(
            ScreenshotTool::screenshot_commands(
                output_path,
                &CaptureRequest::Rectangle(CaptureRectangle { x: 1, y: 2, width: 3, height: 4 }),
            ),
            vec![vec![
                "screencapture".to_string(),
                "-x".to_string(),
                "-R".to_string(),
                "1,2,3,4".to_string(),
                output_path.to_string(),
            ]]
        );
    }

    #[cfg(target_os = "linux")]
    {
        assert!(
            ScreenshotTool::screenshot_commands(output_path, &CaptureRequest::Display(2))
                .is_empty()
        );
        assert!(
            ScreenshotTool::screenshot_commands(
                output_path,
                &CaptureRequest::Rectangle(CaptureRectangle { x: 1, y: 2, width: 3, height: 4 }),
            )
            .is_empty()
        );
    }
}

#[test]
fn screenshot_tool_spec() {
    let tool = ScreenshotTool::new(test_security());
    let spec = tool.spec();
    assert_eq!(spec.name, "screenshot");
    assert!(spec.parameters.is_object());
}

#[test]
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn screenshot_command_exists() {
    let commands =
        ScreenshotTool::screenshot_commands("/tmp/test.png", &CaptureRequest::FullScreen);
    assert!(!commands.is_empty());
    assert!(commands.iter().all(|cmd| !cmd.is_empty()));
}

#[test]
fn screenshot_filename_sanitizes_dot_segments() {
    let fallback = "fallback.png";
    assert_eq!(ScreenshotTool::sanitize_output_filename("../outside.png", fallback), "outside.png");
    assert_eq!(ScreenshotTool::sanitize_output_filename("..", fallback), fallback);
    assert_eq!(ScreenshotTool::sanitize_output_filename(".", fallback), fallback);
}

#[test]
fn screenshot_filename_trims_basename_and_falls_back_for_invalid_values() {
    let fallback = "fallback.png";

    assert_eq!(
        ScreenshotTool::sanitize_output_filename("nested/  capture.png  ", fallback),
        "capture.png"
    );
    assert_eq!(ScreenshotTool::sanitize_output_filename("   ", fallback), fallback);
    assert_eq!(ScreenshotTool::sanitize_output_filename("bad\0name.png", fallback), fallback);
    assert_eq!(ScreenshotTool::sanitize_output_filename("/", fallback), fallback);
}

#[tokio::test]
async fn screenshot_rejects_shell_injection_filename() {
    let tool = ScreenshotTool::new(test_security());
    let result = tool.execute(json!({"filename": "test'injection.png"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap().contains("unsafe for shell execution"));
}

#[tokio::test]
async fn screenshot_rejects_other_shell_control_characters() {
    let tool = ScreenshotTool::new(test_security());

    for filename in [
        "bad\"name.png",
        "bad`name.png",
        "bad$name.png",
        "bad;name.png",
        "bad|name.png",
        "bad&name.png",
        "bad\nname.png",
        "bad(name.png",
        "bad)name.png",
    ] {
        let result = tool
            .execute(json!({"filename": filename}))
            .await
            .expect("unsafe filename should return a tool result");

        assert!(!result.success, "{filename:?} must be rejected");
        assert_eq!(
            result.error.as_deref(),
            Some("Filename contains characters unsafe for shell execution"),
            "{filename:?} must report the shell safety error"
        );
    }
}

#[test]
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn screenshot_command_contains_output_path() {
    let commands =
        ScreenshotTool::screenshot_commands("/tmp/my_screenshot.png", &CaptureRequest::FullScreen);
    assert!(!commands.is_empty());
    let joined = commands[0].join(" ");
    assert!(joined.contains("/tmp/my_screenshot.png"), "Command should contain the output path");
}

#[test]
fn screenshot_commands_match_platform_contract() {
    let output_path = "/tmp/contract.png";
    let commands = ScreenshotTool::screenshot_commands(output_path, &CaptureRequest::FullScreen);

    #[cfg(target_os = "macos")]
    assert_eq!(
        commands,
        vec![vec!["screencapture".to_string(), "-x".to_string(), output_path.to_string()]]
    );

    #[cfg(target_os = "linux")]
    assert_eq!(
        commands,
        vec![
            vec!["gnome-screenshot".to_string(), "-f".to_string(), output_path.to_string(),],
            vec!["scrot".to_string(), output_path.to_string()],
            vec![
                "import".to_string(),
                "-window".to_string(),
                "root".to_string(),
                output_path.to_string(),
            ],
        ]
    );

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    assert!(commands.is_empty());
}

#[tokio::test]
async fn screenshot_blocks_symlink_output_target() {
    let temp = tempfile::tempdir().expect("tempdir");
    let workspace = temp.path().join("workspace");
    tokio::fs::create_dir_all(&workspace).await.expect("workspace should exist");

    let outside = temp.path().join("outside.png");
    tokio::fs::write(&outside, b"secret").await.expect("outside fixture should be written");

    symlink_file(&outside, &workspace.join("screen.png"));

    let tool = ScreenshotTool::new(Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Full,
        workspace_dir: workspace,
        ..SecurityPolicy::default()
    }));

    let result = tool.resolve_output_path_for_write("screen.png").await;
    assert!(result.is_err(), "symlink output target must be rejected");
}

#[tokio::test]
async fn screenshot_output_path_creates_workspace_for_new_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let workspace = temp.path().join("workspace");
    let tool = ScreenshotTool::new(Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Full,
        workspace_dir: workspace.clone(),
        ..SecurityPolicy::default()
    }));

    let output_path = tool
        .resolve_output_path_for_write("new.png")
        .await
        .expect("new output path should resolve");
    let canonical_workspace =
        tokio::fs::canonicalize(&workspace).await.expect("workspace should be created");

    assert_eq!(output_path, canonical_workspace.join("new.png"));
    assert!(!output_path.exists());
}

#[tokio::test]
async fn screenshot_output_path_accepts_existing_regular_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let workspace = temp.path().join("workspace");
    tokio::fs::create_dir_all(&workspace).await.expect("workspace should be created");
    tokio::fs::write(workspace.join("existing.png"), b"fixture")
        .await
        .expect("fixture should be written");
    let tool = ScreenshotTool::new(Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Full,
        workspace_dir: workspace,
        ..SecurityPolicy::default()
    }));

    let output_path = tool
        .resolve_output_path_for_write("existing.png")
        .await
        .expect("regular file output should resolve");

    assert!(output_path.is_file());
}

#[tokio::test]
async fn screenshot_output_path_rejects_existing_directory() {
    let temp = tempfile::tempdir().expect("tempdir");
    let workspace = temp.path().join("workspace");
    tokio::fs::create_dir_all(workspace.join("directory.png"))
        .await
        .expect("directory fixture should be created");
    let tool = ScreenshotTool::new(Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Full,
        workspace_dir: workspace,
        ..SecurityPolicy::default()
    }));

    let error = tool
        .resolve_output_path_for_write("directory.png")
        .await
        .expect_err("directory output must be rejected");

    assert!(error.to_string().contains("is not a regular file"));
}

#[tokio::test]
async fn screenshot_output_path_reports_workspace_creation_failure() {
    let temp = tempfile::tempdir().expect("tempdir");
    let workspace_file = temp.path().join("workspace-file");
    tokio::fs::write(&workspace_file, b"not a directory")
        .await
        .expect("workspace fixture should be written");
    let tool = ScreenshotTool::new(Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Full,
        workspace_dir: workspace_file,
        ..SecurityPolicy::default()
    }));

    assert!(
        tool.resolve_output_path_for_write("screen.png").await.is_err(),
        "a regular file cannot serve as the screenshot workspace"
    );
}

#[tokio::test]
async fn screenshot_execute_blocks_read_only_before_creating_workspace() {
    let temp = tempfile::tempdir().expect("tempdir");
    let workspace = temp.path().join("not-created");
    let tool = ScreenshotTool::new(Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::ReadOnly,
        workspace_dir: workspace.clone(),
        ..SecurityPolicy::default()
    }));

    let result = tool.execute(json!({"filename": "blocked.png"})).await.unwrap();

    assert!(!result.success);
    assert!(result.output.is_empty());
    assert_eq!(result.error.as_deref(), Some("Action blocked: autonomy is read-only"));
    assert!(!workspace.exists(), "permission denial must happen before filesystem changes");
}

#[tokio::test]
async fn screenshot_read_and_encode_returns_exact_binary_data_uri() {
    let temp = tempfile::tempdir().expect("tempdir");
    let output_path = temp.path().join("screen.png");
    tokio::fs::write(&output_path, [0_u8, 255_u8]).await.expect("fixture should be written");

    let result = ScreenshotTool::read_and_encode(&output_path)
        .await
        .expect("read_and_encode should succeed");

    assert!(result.success);
    assert_eq!(result.error, None);
    assert_eq!(
        result.output,
        format!(
            "Screenshot saved to: {}\nSize: 2 bytes\nBase64 length: 4\ndata:image/png;base64,AP8=",
            output_path.display()
        )
    );
}

#[tokio::test]
async fn screenshot_read_and_encode_supports_empty_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let output_path = temp.path().join("empty.PNG");
    tokio::fs::write(&output_path, b"").await.expect("fixture should be written");

    let result = ScreenshotTool::read_and_encode(&output_path)
        .await
        .expect("empty screenshot should still be encoded");

    assert!(result.success);
    assert_eq!(result.error, None);
    assert!(result.output.contains("Size: 0 bytes\nBase64 length: 0"));
    assert!(result.output.ends_with("data:image/png;base64,"));
}

#[tokio::test]
#[cfg(unix)]
async fn screenshot_rejects_backslash_in_output_filename() {
    let tool = ScreenshotTool::new(test_security());

    let result = tool
        .execute(json!({"filename": "bad\\name.png"}))
        .await
        .expect("unsafe filename should return a tool result");

    assert!(!result.success);
    assert_eq!(
        result.error.as_deref(),
        Some("Filename contains characters unsafe for shell execution")
    );
}

#[tokio::test]
async fn screenshot_read_and_encode_selects_mime_type_from_extension() {
    let temp = tempfile::tempdir().expect("tempdir");

    for (extension, mime) in [
        ("jpg", "image/jpeg"),
        ("jpeg", "image/jpeg"),
        ("bmp", "image/bmp"),
        ("gif", "image/gif"),
        ("webp", "image/webp"),
        ("unknown", "image/png"),
    ] {
        let output_path = temp.path().join(format!("screen.{extension}"));
        tokio::fs::write(&output_path, b"x").await.expect("fixture should be written");

        let result = ScreenshotTool::read_and_encode(&output_path)
            .await
            .expect("read_and_encode should succeed");

        assert!(
            result.output.contains(&format!("data:{mime};base64,eA==")),
            "extension {extension} should use {mime}"
        );
    }
}

#[tokio::test]
async fn screenshot_read_and_encode_reports_missing_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let output_path = temp.path().join("missing.png");

    let result = ScreenshotTool::read_and_encode(&output_path)
        .await
        .expect("read failure should return a tool result");

    assert!(!result.success);
    assert_eq!(result.output, format!("Screenshot saved to: {}", output_path.display()));
    assert!(matches!(
        result.error.as_deref(),
        Some(error) if error.contains("Failed to read screenshot file")
    ));
}

#[tokio::test]
async fn screenshot_read_and_encode_skips_inline_data_above_raw_limit() {
    let temp = tempfile::tempdir().expect("tempdir");
    let output_path = temp.path().join("large.png");
    let file = tokio::fs::File::create(&output_path).await.expect("fixture should be created");
    file.set_len(super::MAX_RAW_BYTES + 1).await.expect("fixture size should be set");

    let result = ScreenshotTool::read_and_encode(&output_path)
        .await
        .expect("oversized screenshot should return a tool result");

    assert!(result.success);
    assert_eq!(result.error, None);
    assert_eq!(
        result.output,
        format!(
            "Screenshot saved to: {}\nSize: {} bytes (too large to base64-encode inline)",
            output_path.display(),
            super::MAX_RAW_BYTES + 1
        )
    );
    assert!(!result.output.contains("data:image/"));
}

#[tokio::test]
async fn screenshot_read_and_encode_keeps_medium_image_inline() {
    let temp = tempfile::tempdir().expect("tempdir");
    let output_path = temp.path().join("screen.png");
    let bytes = vec![0_u8; 2 * 1024 * 1024];
    tokio::fs::write(&output_path, bytes).await.expect("fixture should be written");

    let result = ScreenshotTool::read_and_encode(&output_path)
        .await
        .expect("read_and_encode should succeed");

    assert!(result.success);
    assert!(result.output.contains(&format!("Screenshot saved to: {}", output_path.display())));
    assert!(result.output.contains("Base64 length:"));
    assert!(result.output.contains("data:image/png;base64,"));
    assert!(!result.output.contains("too large to base64-encode inline"));
    assert!(!result.output.contains("truncated"));
}

#[tokio::test]
async fn screenshot_call_exposes_inline_image_marker() {
    let temp = tempfile::tempdir().expect("tempdir");
    let tool = ScreenshotTool::new(test_security());
    let small_path = temp.path().join("pixel.png");
    tokio::fs::write(&small_path, tiny_png_bytes()).await.expect("fixture should be written");

    let small = tool.call_result_from_capture(
        ScreenshotTool::read_and_encode(&small_path).await.expect("small screenshot should encode"),
    );
    let model = small.model_result.as_str().expect("model result should be text");
    assert!(model.starts_with("Screenshot captured:"));
    assert_eq!(model.matches("[IMAGE:").count(), 1);
    assert!(model.contains("[IMAGE:data:image/png;base64,"));
    assert_eq!(small.data["path"], json!(small_path.to_string_lossy()));
    assert_eq!(small.data["mime_type"], json!("image/png"));
    assert_eq!(small.data["width"], json!(1));
    assert_eq!(small.data["height"], json!(1));
    assert!(!small.data.to_string().contains("base64"));

    let large_path = temp.path().join("large.png");
    let large_file = tokio::fs::File::create(&large_path).await.expect("fixture should be created");
    large_file.set_len(super::MAX_RAW_BYTES + 1).await.expect("fixture size should be set");
    let large = tool.call_result_from_capture(
        ScreenshotTool::read_and_encode(&large_path)
            .await
            .expect("large screenshot should report path"),
    );
    assert!(!large.model_text().contains("[IMAGE:"));
    assert!(large.model_text().contains("Screenshot captured:"));

    let missing = tool.call_result_from_capture(
        ScreenshotTool::read_and_encode(&temp.path().join("missing.png"))
            .await
            .expect("missing screenshot should produce a tool result"),
    );
    assert!(!missing.is_success());
    assert!(!missing.model_text().contains("[IMAGE:"));
    assert!(missing.model_text().contains("Failed to read screenshot file"));
}
