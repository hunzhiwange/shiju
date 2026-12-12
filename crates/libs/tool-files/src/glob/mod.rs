use super::external_directory;
use tool_types::{Tool, ToolResult};
use agent_files::ripgrep;
use agent_security::SecurityPolicy;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAX_RESULTS: usize = 100;

#[derive(Debug, Clone, Deserialize)]
struct Args {
    pattern: String,
    #[serde(alias = "cwd", alias = "root")]
    path: Option<String>,
}

pub struct GlobTool<H> {
    host: std::marker::PhantomData<H>,
    security: Arc<SecurityPolicy>,
}

impl<H: crate::FileToolHost> GlobTool<H> {
    pub fn new(security: Arc<SecurityPolicy>) -> Self {
        Self { host: std::marker::PhantomData, security }
    }

    fn schema() -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Glob pattern used to match files"
                },
                "path": {
                    "type": "string",
                    "description": "Directory to search. Omit this field to use the current working directory; do not pass \"undefined\" or \"null\". When provided, it must be a valid directory path."
                },
                "cwd": {
                    "type": "string",
                    "description": "Compatibility alias for path."
                },
                "root": {
                    "type": "string",
                    "description": "Compatibility alias for path."
                }
            },
            "required": ["pattern"]
        })
    }

    async fn resolve_search_path(&self, path: Option<&str>) -> anyhow::Result<PathBuf> {
        let Some(raw) = path.map(str::trim).filter(|v| !v.is_empty()) else {
            return Ok(self.security.workspace_dir.clone());
        };

        if !Path::new(raw).is_absolute() && !self.security.is_path_allowed(raw) {
            anyhow::bail!("Path not allowed by security policy: {raw}");
        }

        let requested = if Path::new(raw).is_absolute() {
            PathBuf::from(raw)
        } else {
            self.security.workspace_dir.join(raw)
        };

        if !requested.exists() {
            anyhow::bail!("Search path does not exist: {}", requested.display());
        }

        let resolved = std::fs::canonicalize(&requested)
            .map_err(|e| anyhow::anyhow!("Failed to resolve search path: {e}"))?;

        if !resolved.is_dir() {
            anyhow::bail!("Search path is not a directory: {}", resolved.display());
        }

        let resolved_string = resolved.to_string_lossy().to_string();
        external_directory::assert_external_directory::<H>(
            &self.security,
            Some(&resolved_string),
            Some(external_directory::Options {
                bypass: false,
                kind: external_directory::Kind::Directory,
            }),
        )
        .await
        .map_err(anyhow::Error::msg)?;

        Ok(resolved)
    }
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl<H: crate::FileToolHost> Tool for GlobTool<H> {
    fn name(&self) -> &str {
        "glob"
    }

    fn description(&self) -> &str {
        include_str!("glob.txt")
    }

    fn parameters_schema(&self) -> serde_json::Value {
        Self::schema()
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let args: Args = serde_json::from_value(args)
            .map_err(|e| anyhow::anyhow!("Missing or invalid parameters: {e}"))?;

        if args.pattern.trim().is_empty() {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Missing pattern".to_string()),
            });
        }

        let search_path = match self.resolve_search_path(args.path.as_deref()).await {
            Ok(path) => path,
            Err(e) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(e.to_string()),
                });
            }
        };

        let mut files: Vec<(String, i64)> = Vec::new();
        let mut truncated = false;

        let matches = match ripgrep::files(ripgrep::FilesInput {
            cwd: search_path.clone(),
            glob: Some(vec![args.pattern.clone()]),
            hidden: Some(true),
            follow: Some(false),
            max_depth: None,
        }) {
            Ok(entries) => entries,
            Err(e) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(format!("Failed to glob files: {e}")),
                });
            }
        };

        for rel in matches {
            if files.len() >= MAX_RESULTS {
                truncated = true;
                break;
            }

            let full = search_path.join(&rel);
            let full_str = full.to_string_lossy().to_string().replace('\\', "/");

            let mtime_ms = full
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);

            files.push((full_str, mtime_ms));
        }

        files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        if files.is_empty() {
            return Ok(ToolResult {
                success: true, output: "未找到文件".to_string(), error: None
            });
        }

        let mut out: Vec<String> = files.into_iter().map(|(path, _)| path).collect();

        if truncated {
            out.push(String::new());
            out.push("（结果已截断。请考虑使用更具体的 path 或 pattern。）".to_string());
        }

        Ok(ToolResult { success: true, output: out.join("\n"), error: None })
    }
}
