use super::external_directory;
use tool_types::{Tool, ToolResult};
use agent_files::ripgrep;
use agent_security::SecurityPolicy;
use async_trait::async_trait;
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAX_RESULTS: usize = 1000;

#[derive(Debug, Clone, Deserialize)]
struct Args {
    pattern: String,
    path: Option<String>,
}

pub struct GlobSearchTool<H> {
    host: std::marker::PhantomData<H>,
    security: Arc<SecurityPolicy>,
}

impl<H: super::FileToolHost> GlobSearchTool<H> {
    pub fn new(security: Arc<SecurityPolicy>) -> Self {
        Self { security, host: std::marker::PhantomData }
    }

    fn schema() -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "pattern": {
                    "type": "string",
                    "description": "Glob pattern for matching files, such as '**/*.rs' or 'src/**/mod.rs'"
                },
                "path": {
                    "type": "string",
                    "description": "Optional directory from which to start the search. Defaults to the workspace root."
                }
            },
            "required": ["pattern"]
        })
    }

    async fn resolve_search_path(&self, path: Option<&str>) -> anyhow::Result<PathBuf> {
        let Some(raw) = path.map(str::trim).filter(|value| !value.is_empty()) else {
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
impl<H: super::FileToolHost> Tool for GlobSearchTool<H> {
    fn name(&self) -> &str {
        "glob_search"
    }

    fn description(&self) -> &str {
        "Search the workspace for files matching a glob pattern.\
         Returns a sorted list of matching paths relative to the workspace root.\
         Examples: '**/*.rs' (all Rust files) and 'src/**/mod.rs' (all mod.rs files under src)."
    }

    fn parameters_schema(&self) -> serde_json::Value {
        Self::schema()
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let args: Args = serde_json::from_value(args)
            .map_err(|e| anyhow::anyhow!("Missing or invalid parameters: {e}"))?;
        let pattern = args.pattern.trim();

        if pattern.is_empty() {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Missing pattern".to_string()),
            });
        }

        if pattern.starts_with('/') || pattern.starts_with('\\') {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Absolute paths are not allowed. Use a relative glob pattern.".into()),
            });
        }

        if pattern.contains("../") || pattern.contains("..\\") || pattern == ".." {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some("Path traversal ('..') is not allowed in glob patterns.".into()),
            });
        }

        if let Err(error) = glob::Pattern::new(pattern) {
            return Ok(ToolResult {
                success: false,
                output: String::new(),
                error: Some(format!("Invalid glob pattern: {error}")),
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

        let entries = match ripgrep::files(ripgrep::FilesInput {
            cwd: search_path.clone(),
            glob: Some(vec![pattern.to_string()]),
            hidden: Some(true),
            follow: Some(false),
            max_depth: None,
        }) {
            Ok(paths) => paths,
            Err(e) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(format!("Failed to glob files: {e}")),
                });
            }
        };

        let workspace_canon = match std::fs::canonicalize(&self.security.workspace_dir) {
            Ok(p) => p,
            Err(e) => {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(format!("Cannot resolve workspace directory: {e}")),
                });
            }
        };

        let mut results = Vec::new();
        let mut truncated = false;

        for entry in entries {
            let path = search_path.join(&entry);
            let resolved = match std::fs::canonicalize(&path) {
                Ok(p) => p,
                Err(_) => continue,
            };

            if !self.security.is_resolved_path_allowed(&resolved) {
                continue;
            }

            if resolved.is_dir() {
                continue;
            }

            if let Ok(rel) = resolved.strip_prefix(&workspace_canon) {
                let rel = rel.to_string_lossy().to_string().replace('\\', "/");
                let mtime_ms = resolved
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|duration| duration.as_millis() as i64)
                    .unwrap_or(0);
                results.push((rel, mtime_ms));
            }

            if results.len() >= MAX_RESULTS {
                truncated = true;
                break;
            }
        }

        results.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let output = if results.is_empty() {
            format!("No files matching pattern '{pattern}' found in workspace.")
        } else {
            use std::fmt::Write;
            let mut buf =
                results.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>().join("\n");

            if truncated {
                let _ = write!(
                    buf,
                    "\n\n[Results truncated: showing first {MAX_RESULTS} of more matches]"
                );
            }

            let _ = write!(buf, "\n\nTotal: {} files", results.len());
            buf
        };

        Ok(ToolResult { success: true, output, error: None })
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod host_migration_34_tests;
