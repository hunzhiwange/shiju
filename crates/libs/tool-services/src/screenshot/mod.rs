use tool_types::{Tool, ToolCallResult, ToolRenderHint, ToolResult};
use agent_security::SecurityPolicy;
use shell_command::tokio_command;
use async_trait::async_trait;
use serde_json::Value;
use serde_json::json;
use std::fmt::Write;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const SCREENSHOT_TIMEOUT_SECS: u64 = 15;

const MAX_RAW_BYTES: u64 = 5 * 1024 * 1024;

const MAX_BASE64_BYTES: usize = 7 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
enum CaptureRequest {
    FullScreen,
    Display(u32),
    Rectangle(CaptureRectangle),
    Selection,
    Window,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CaptureRectangle {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

impl CaptureRequest {
    fn from_args(args: &serde_json::Value) -> anyhow::Result<Self> {
        let object = args
            .as_object()
            .ok_or_else(|| anyhow::anyhow!("Screenshot arguments must be an object"))?;
        let region = object
            .get("region")
            .map(|value| value.as_str().ok_or_else(|| anyhow::anyhow!("region must be a string")))
            .transpose()?;
        let display = object.get("display").map(parse_u32).transpose()?;
        let rectangle_fields = ["x", "y", "width", "height"];
        let has_rectangle = rectangle_fields.iter().any(|field| object.contains_key(*field));

        if display.is_some() && (region.is_some() || has_rectangle) {
            anyhow::bail!("display cannot be combined with region or rectangle coordinates");
        }
        if region.is_some() && has_rectangle {
            anyhow::bail!("region cannot be combined with rectangle coordinates");
        }

        if let Some(display) = display {
            if display == 0 {
                anyhow::bail!("display must be a positive integer");
            }
            return Ok(Self::Display(display));
        }

        if has_rectangle {
            let x = parse_required_u32(object, "x")?;
            let y = parse_required_u32(object, "y")?;
            let width = parse_required_u32(object, "width")?;
            let height = parse_required_u32(object, "height")?;
            if width == 0 || height == 0 {
                anyhow::bail!("rectangle width and height must be positive integers");
            }
            return Ok(Self::Rectangle(CaptureRectangle { x, y, width, height }));
        }

        match region {
            None => Ok(Self::FullScreen),
            Some("selection") => Ok(Self::Selection),
            Some("window") => Ok(Self::Window),
            Some(_) => anyhow::bail!("region must be either 'selection' or 'window'"),
        }
    }

    fn requires_directed_capture(&self) -> bool {
        matches!(self, Self::Display(_) | Self::Rectangle(_))
    }
}

fn parse_required_u32(
    object: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> anyhow::Result<u32> {
    object
        .get(field)
        .ok_or_else(|| anyhow::anyhow!("rectangle requires {field}"))
        .and_then(parse_u32)
}

fn parse_u32(value: &serde_json::Value) -> anyhow::Result<u32> {
    let number = value
        .as_u64()
        .ok_or_else(|| anyhow::anyhow!("capture coordinates must be non-negative integers"))?;
    u32::try_from(number).map_err(|_| anyhow::anyhow!("capture coordinates exceed supported range"))
}

pub struct ScreenshotTool {
    security: Arc<SecurityPolicy>,
}

impl ScreenshotTool {
    pub fn new(security: Arc<SecurityPolicy>) -> Self {
        Self { security }
    }

    fn sanitize_output_filename(filename: &str, fallback: &str) -> String {
        let Some(basename) = Path::new(filename).file_name().and_then(|name| name.to_str()) else {
            return fallback.to_string();
        };

        let trimmed = basename.trim();

        if trimmed.is_empty() || trimmed == "." || trimmed == ".." || trimmed.contains('\0') {
            return fallback.to_string();
        }

        trimmed.to_string()
    }

    async fn resolve_output_path_for_write(&self, filename: &str) -> anyhow::Result<PathBuf> {
        tokio::fs::create_dir_all(&self.security.workspace_dir).await?;

        let workspace_root = tokio::fs::canonicalize(&self.security.workspace_dir)
            .await
            .unwrap_or_else(|_| self.security.workspace_dir.clone());

        let output_path = workspace_root.join(filename);

        let parent = output_path
            .parent()
            .ok_or_else(|| anyhow::anyhow!("Invalid screenshot output path"))?;
        let resolved_parent = tokio::fs::canonicalize(parent).await?;
        if !self.security.is_resolved_path_allowed(&resolved_parent) {
            anyhow::bail!("{}", self.security.resolved_path_violation_message(&resolved_parent));
        }

        match tokio::fs::symlink_metadata(&output_path).await {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    anyhow::bail!(
                        "Refusing to write screenshot through symlink: {}",
                        output_path.display()
                    );
                }
                if !meta.is_file() {
                    anyhow::bail!(
                        "Screenshot output path is not a regular file: {}",
                        output_path.display()
                    );
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }

        Ok(output_path)
    }

    fn screenshot_commands(output_path: &str, request: &CaptureRequest) -> Vec<Vec<String>> {
        if cfg!(target_os = "macos") {
            let mut command = vec!["screencapture".into(), "-x".into()];
            match request {
                CaptureRequest::FullScreen => {}
                CaptureRequest::Display(display) => {
                    command.extend(["-D".into(), display.to_string()]);
                }
                CaptureRequest::Rectangle(rectangle) => {
                    command.extend([
                        "-R".into(),
                        format!(
                            "{},{},{},{}",
                            rectangle.x, rectangle.y, rectangle.width, rectangle.height
                        ),
                    ]);
                }
                CaptureRequest::Selection => command.push("-s".into()),
                CaptureRequest::Window => command.push("-w".into()),
            }
            command.push(output_path.into());
            vec![command]
        } else if cfg!(target_os = "linux") {
            if request.requires_directed_capture()
                || matches!(request, CaptureRequest::Selection | CaptureRequest::Window)
            {
                return Vec::new();
            }
            vec![
                vec!["gnome-screenshot".into(), "-f".into(), output_path.into()],
                vec!["scrot".into(), output_path.into()],
                vec!["import".into(), "-window".into(), "root".into(), output_path.into()],
            ]
        } else {
            Vec::new()
        }
    }

    async fn capture(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let request = match CaptureRequest::from_args(&args) {
            Ok(request) => request,
            Err(error) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(format!("Invalid screenshot capture request: {error}")),
                });
            }
        };

        let timestamp = chrono::Utc::now().format("%Y%m%d_%H%M%S");

        let filename = args
            .get("filename")
            .and_then(|v| v.as_str())
            .map_or_else(|| format!("screenshot_{timestamp}.png"), String::from);

        let fallback_name = format!("screenshot_{timestamp}.png");

        let safe_name = Self::sanitize_output_filename(&filename, &fallback_name);

        const SHELL_UNSAFE: &[char] =
            &['\'', '"', '`', '$', '\\', ';', '|', '&', '\n', '\0', '(', ')'];

        if safe_name.contains(SHELL_UNSAFE) {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Filename contains characters unsafe for shell execution".into()),
            });
        }

        let output_path = match self.resolve_output_path_for_write(&safe_name).await {
            Ok(path) => path,
            Err(e) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(format!("Invalid screenshot output path: {e}")),
                });
            }
        };
        let output_str = output_path.to_string_lossy().to_string();

        #[cfg(target_os = "linux")]
        if request.requires_directed_capture()
            || matches!(request, CaptureRequest::Selection | CaptureRequest::Window)
        {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Screenshot display, rectangle, and interactive capture are not supported on Linux".into()),
            });
        }

        let commands = Self::screenshot_commands(&output_str, &request);
        if commands.is_empty() {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Screenshot not supported on this platform".into()),
            });
        }

        let mut saw_spawnable_command = false;
        let mut last_failure: Option<String> = None;

        for mut cmd_args in commands {
            if cmd_args.is_empty() {
                continue;
            }
            let program = cmd_args.remove(0);

            let result = tokio::time::timeout(
                Duration::from_secs(SCREENSHOT_TIMEOUT_SECS),
                tokio_command(&program).args(&cmd_args).output(),
            )
            .await;

            match result {
                Ok(Ok(output)) => {
                    saw_spawnable_command = true;
                    if output.status.success() {
                        return Self::read_and_encode(&output_path).await;
                    }
                    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                    if stderr.is_empty() {
                        last_failure =
                            Some(format!("{} exited with status {}", program, output.status));
                    } else {
                        last_failure = Some(stderr);
                    }
                }
                Ok(Err(e)) if e.kind() == ErrorKind::NotFound => {
                }
                Ok(Err(e)) => {
                    saw_spawnable_command = true;
                    last_failure = Some(format!("Failed to execute screenshot command: {e}"));
                }
                Err(_) => {
                    saw_spawnable_command = true;
                    last_failure =
                        Some(format!("Screenshot timed out after {SCREENSHOT_TIMEOUT_SECS}s"));
                }
            }
        }

        if !saw_spawnable_command {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some(
                    "No screenshot tool found. Install gnome-screenshot, scrot, or ImageMagick."
                        .into(),
                ),
            });
        }

        Ok(ToolResult {
            success: false,
            output: String::new(),
            error: Some(
                last_failure
                    .unwrap_or_else(|| "Screenshot command failed for unknown reasons".into()),
            ),
        })
    }

    #[allow(clippy::incompatible_msrv)]
    async fn read_and_encode(output_path: &std::path::Path) -> anyhow::Result<ToolResult> {
        if let Ok(meta) = tokio::fs::metadata(output_path).await
            && meta.len() > MAX_RAW_BYTES {
                return Ok(ToolResult {
                    success: true,
                    output: format!(
                        "Screenshot saved to: {}\nSize: {} bytes (too large to base64-encode inline)",
                        output_path.display(),
                        meta.len(),
                    ),
                    error: None,
                });
            }

        match tokio::fs::read(output_path).await {
            Ok(bytes) => {
                use base64::Engine;
                let size = bytes.len();

                let mut encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);

                let truncated = if encoded.len() > MAX_BASE64_BYTES {
                    encoded.truncate(agent_util::floor_utf8_char_boundary(
                        &encoded,
                        MAX_BASE64_BYTES,
                    ));
                    true
                } else {
                    false
                };

                let mut output_msg = format!(
                    "Screenshot saved to: {}\nSize: {size} bytes\nBase64 length: {}",
                    output_path.display(),
                    encoded.len(),
                );

                if truncated {
                    output_msg.push_str(" (truncated)");
                }

                let mime = match output_path.extension().and_then(|e| e.to_str()) {
                    Some("jpg" | "jpeg") => "image/jpeg",
                    Some("bmp") => "image/bmp",
                    Some("gif") => "image/gif",
                    Some("webp") => "image/webp",
                    _ => "image/png",
                };

                let _ = write!(output_msg, "\ndata:{mime};base64,{encoded}");

                Ok(ToolResult { success: true, output: output_msg, error: None })
            }
            Err(e) => Ok(ToolResult {
                success: false,
                output: format!("Screenshot saved to: {}", output_path.display()),
                error: Some(format!("Failed to read screenshot file: {e}")),
            }),
        }
    }

    fn call_result_from_capture(&self, capture: ToolResult) -> ToolCallResult {
        let mut result = ToolCallResult::from_legacy_result(capture);
        let output = result.data["output"].as_str().unwrap_or_default();
        let path = output
            .strip_prefix("Screenshot saved to: ")
            .and_then(|value| value.lines().next())
            .map(str::to_string);
        let size_bytes = output.lines().find_map(|line| {
            line.strip_prefix("Size: ")?.split_whitespace().next()?.parse::<u64>().ok()
        });

        let image_marker =
            output.lines().find_map(|line| line.strip_prefix("data:")).and_then(|data| {
                let (mime_type, base64) = data.split_once(";base64,")?;
                (!mime_type.is_empty() && !base64.is_empty())
                    .then(|| (mime_type.to_string(), format!("data:{data}")))
            });
        let mime_type = image_marker
            .as_ref()
            .map(|(mime_type, _)| mime_type.clone())
            .or_else(|| path.as_deref().map(Self::mime_type_from_path));
        let dimensions = path.as_deref().and_then(|path| image::image_dimensions(path).ok());

        result.data = json!({
            "success": result.is_success(),
            "path": path,
            "size_bytes": size_bytes,
            "mime_type": mime_type,
            "width": dimensions.map(|(width, _)| width),
            "height": dimensions.map(|(_, height)| height),
            "error": result.data["error"].clone(),
        });

        let summary = if result.is_success() {
            match (path.as_deref(), size_bytes, mime_type.as_deref(), dimensions) {
                (Some(path), Some(size), Some(mime), Some((width, height))) => {
                    format!("Screenshot captured: {path} ({size} bytes, {mime}, {width}x{height})")
                }
                (Some(path), Some(size), Some(mime), None) => {
                    format!("Screenshot captured: {path} ({size} bytes, {mime})")
                }
                _ => "Screenshot captured".to_string(),
            }
        } else {
            result.error_text().unwrap_or_else(|| "Screenshot capture failed".to_string())
        };

        result.model_result = Value::String(match image_marker {
            Some((_, marker)) if result.is_success() => format!("{summary}\n[IMAGE:{marker}]"),
            _ => summary,
        });
        result.render_hint = Some(ToolRenderHint {
            title: Some("Screenshot".to_string()),
            kind: Some("screenshot".to_string()),
            summary: Some(if result.is_success() {
                "Screenshot captured".to_string()
            } else {
                "Screenshot capture failed".to_string()
            }),
            metadata: result.data.clone(),
        });
        result
    }

    fn mime_type_from_path(path: &str) -> String {
        match Path::new(path).extension().and_then(|extension| extension.to_str()) {
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("bmp") => "image/bmp",
            Some("gif") => "image/gif",
            Some("webp") => "image/webp",
            _ => "image/png",
        }
        .to_string()
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for ScreenshotTool {
    fn name(&self) -> &str {
        "screenshot"
    }

    fn description(&self) -> &str {
        "Capture a screenshot of the current screen and return the file path plus Base64 PNG data."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "filename": {
                    "type": "string",
                    "description": "Optional file name (default: screenshot_<timestamp>.png). Saved in the workspace."
                },
                "region": {
                    "type": "string",
                    "enum": ["selection", "window"],
                    "description": "Optional interactive mode on macOS. Cannot be combined with display or rectangle arguments; unsupported on Linux."
                },
                "display": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "Display number on macOS. Cannot be combined with region or rectangle arguments; unsupported on Linux."
                },
                "x": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "X coordinate of the rectangle's top-left corner; must be provided with y, width, and height."
                },
                "y": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "Y coordinate of the rectangle's top-left corner; must be provided with x, width, and height."
                },
                "width": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "Rectangle width; must be provided with x, y, and height."
                },
                "height": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "Rectangle height; must be provided with x, y, and width."
                }
            }
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        if !self.security.can_act() {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Action blocked: autonomy is read-only".into()),
            });
        }
        self.capture(args).await
    }

    async fn call(&self, input: serde_json::Value) -> anyhow::Result<ToolCallResult> {
        Ok(self.call_result_from_capture(self.execute(input).await?))
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
