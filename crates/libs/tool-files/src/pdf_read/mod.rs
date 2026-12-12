use tool_types::{Tool, ToolCallResult, ToolExtraMessage, ToolResult};
use agent_security::SecurityPolicy;
use async_trait::async_trait;
use serde_json::json;
use std::sync::Arc;

mod render;

const MAX_PDF_BYTES: u64 = 50 * 1024 * 1024;

const DEFAULT_MAX_CHARS: usize = 50_000;

const MAX_OUTPUT_CHARS: usize = 200_000;

pub struct PdfReadTool {
    security: Arc<SecurityPolicy>,
}

impl PdfReadTool {
    pub fn new(security: Arc<SecurityPolicy>) -> Self {
        Self { security }
    }

    fn call_result(result: ToolResult) -> ToolCallResult {
        let mut result = ToolCallResult::from_legacy_result(result);
        if result.is_success()
            && let Some(output) = result.model_result.as_str()
            && let Some((summary, marker)) = output.split_once("\n[IMAGE:data:image/png;base64,")
            && let Some(encoded) = marker.strip_suffix(']')
        {
            let image_message = format!("{summary}\n[IMAGE:data:image/png;base64,{encoded}]");
            result.model_result = json!(summary);
            result.extra_messages.push(ToolExtraMessage::meta_user_text(image_message));
        }
        result
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for PdfReadTool {
    fn name(&self) -> &str {
        "pdf_read"
    }

    fn description(&self) -> &str {
        "Read a PDF as text (default), or render one page as a PNG image with mode='image' and a 1-based page number. \
         Use image mode for scanned PDFs, invoices, charts, or when text extraction is empty. \
         Image mode returns an inline image for visual inspection; repeat for other pages. \
         Rendering uses macOS sips or an installed Poppler pdftoppm. \
         If Poppler is missing and rendering is needed, use the command tool to download a trusted Poppler distribution \
         matching the current OS and architecture into a workspace-local tool cache, verify its published checksum when available, \
         and reuse it for later requests. Invoke the downloaded pdftoppm by its absolute path through the command tool, \
         then read the generated PNG with file_read. Stay within existing network, command, and filesystem permissions; \
         report download or rendering failures clearly. Text extraction requires 'rag-pdf'."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "PDF file path. Relative paths are resolved from the workspace; external paths require a policy allowlist entry."
                },
                "mode": {
                    "type": "string",
                    "enum": ["text", "image"],
                    "description": "text extracts text; image renders one page as PNG for visual inspection. Default: text."
                },
                "page": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "1-based page to render in image mode. Default: 1."
                },
                "max_chars": {
                    "type": "integer",
                    "description": "Maximum number of characters to return (default: 50000; maximum: 200000)",
                    "minimum": 1,
                    "maximum": 200_000
                }
            },
            "required": ["path"]
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let path = args
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'path' parameter"))?;

        let mode = match args.get("mode") {
            None => "text",
            Some(value) => match value.as_str() {
                Some(mode @ ("text" | "image")) => mode,
                _ => anyhow::bail!("'mode' must be 'text' or 'image'"),
            },
        };
        let page = match args.get("page") {
            None => 1,
            Some(value) => value
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| anyhow::anyhow!("'page' must be a positive 1-based integer"))?,
        };

        let max_chars = args
            .get("max_chars")
            .and_then(|v| v.as_u64())
            .map(|n| usize::try_from(n).unwrap_or(MAX_OUTPUT_CHARS).min(MAX_OUTPUT_CHARS))
            .unwrap_or(DEFAULT_MAX_CHARS);

        if !self.security.is_path_allowed(path) {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some(format!("Path not allowed by security policy: {path}")),
            });
        }

        let full_path = self.security.workspace_dir.join(path);

        let resolved_path = match tokio::fs::canonicalize(&full_path).await {
            Ok(p) => p,
            Err(e) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(format!("Failed to resolve file path: {e}")),
                });
            }
        };

        if !self.security.is_resolved_path_allowed(&resolved_path) {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some(self.security.resolved_path_violation_message(&resolved_path)),
            });
        }

        tracing::debug!("Reading PDF: {}", resolved_path.display());

        match tokio::fs::metadata(&resolved_path).await {
            Ok(meta) => {
                if meta.len() > MAX_PDF_BYTES {
                    return Ok(ToolResult {
                        success: false,
                        output: String::new(),
                        error: Some(format!(
                            "PDF too large: {} bytes (limit: {MAX_PDF_BYTES} bytes)",
                            meta.len()
                        )),
                    });
                }
            }
            Err(e) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(format!("Failed to read file metadata: {e}")),
                });
            }
        }

        let bytes = match tokio::fs::read(&resolved_path).await {
            Ok(b) => b,
            Err(e) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(format!("Failed to read PDF file: {e}")),
                });
            }
        };

        if mode == "image" {
            return Ok(match render::render_page(bytes, page).await {
                Ok(output) => ToolResult { success: true, output, error: None },
                Err(error) => ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(format!("PDF rendering failed: {error:#}")),
                },
            });
        }

        #[cfg(feature = "rag-pdf")]
        {
            let text = match tokio::task::spawn_blocking(move || {
                pdf_extract::extract_text_from_mem(&bytes)
            })
            .await
            {
                Ok(Ok(t)) => t,
                Ok(Err(e)) => {
                    return Ok(ToolResult {
                        success: false,
                        output: String::new(),
                        error: Some(format!("PDF extraction failed: {e}")),
                    });
                }
                Err(e) => {
                    return Ok(ToolResult {
                        success: false,
                        output: String::new(),
                        error: Some(format!("PDF extraction task panicked: {e}")),
                    });
                }
            };

            if text.trim().is_empty() {
                return Ok(ToolResult {
                    success: true,
                    output: "PDF has no extractable text. Use pdf_read mode='image', page=1."
                        .into(),
                    error: None,
                });
            }

            let output = if text.chars().count() > max_chars {
                let mut truncated: String = text.chars().take(max_chars).collect();
                use std::fmt::Write as _;
                let _ = write!(truncated, "\n\n... [truncated at {max_chars} chars]");
                truncated
            } else {
                text
            };

            return Ok(ToolResult { success: true, output, error: None });
        }

        #[cfg(not(feature = "rag-pdf"))]
        {
            let _ = bytes;
            let _ = max_chars;
            Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some(
                    "PDF extraction is not enabled. \
                     Rebuild with: cargo build --features rag-pdf"
                        .into(),
                ),
            })
        }
    }

    async fn call(&self, input: serde_json::Value) -> anyhow::Result<ToolCallResult> {
        Ok(Self::call_result(self.execute(input).await?))
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
