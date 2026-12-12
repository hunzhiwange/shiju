
mod obsolete_apply_patch_impl {

    use crate::app::agent::patch;
    use crate::app::agent::security::SecurityPolicy;
    use crate::app::agent::tools::context::{
        current_read_state_for_path, current_tool_use_context,
    };
    use crate::app::agent::tools::traits::{Tool, ToolResult};
    use anyhow::anyhow;
    use async_trait::async_trait;
    use serde::Deserialize;
    use serde_json::{Value, json};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    pub struct ApplyPatchTool {
        security: Arc<SecurityPolicy>,
    }

    #[derive(Debug, Deserialize)]
    struct Args {
        #[serde(rename = "patchText", alias = "patch")]
        patch_text: String,
    }

    #[derive(Debug, Clone)]
    enum ChangeKind {
        Add,

        Update,

        Delete,

        Move,
    }

    #[derive(Debug, Clone)]
    struct FileChange {
        file_path: PathBuf,

        move_path: Option<PathBuf>,

        kind: ChangeKind,

        old_content: String,

        new_content: String,

        additions: usize,

        deletions: usize,
    }

    impl ApplyPatchTool {
        pub fn new(security: Arc<SecurityPolicy>) -> Self {
            Self { security }
        }

        fn schema() -> serde_json::Value {
            json!({
                "type": "object",
                "properties": {
                    "patchText": {
                        "type": "string",
                        "description": "Patch text in apply_patch envelope format."
                    }
                },
                "required": ["patchText"]
            })
        }

        fn resolve_path(&self, path: &str) -> PathBuf {
            let p = PathBuf::from(path);
            if p.is_absolute() {
                return p;
            }
            self.security.workspace_dir.join(p)
        }

        fn normalize_slashes(path: &Path) -> String {
            path.to_string_lossy().replace('\\', "/")
        }

        fn output_path(&self, full: &Path) -> String {
            if let Ok(rel) = full.strip_prefix(&self.security.workspace_dir) {
                return Self::normalize_slashes(rel);
            }
            Self::normalize_slashes(full)
        }

        fn nearest_existing_ancestor(path: &Path) -> Option<PathBuf> {
            let mut current = Some(path);
            while let Some(p) = current {
                if p.exists() {
                    return Some(p.to_path_buf());
                }
                current = p.parent();
            }
            None
        }

        async fn ensure_target_parent_allowed(&self, path: &Path) -> anyhow::Result<()> {
            let parent = path.parent().ok_or_else(|| anyhow!("Invalid path: missing parent"))?;
            let anchor = Self::nearest_existing_ancestor(parent)
                .ok_or_else(|| anyhow!("Invalid path: cannot resolve parent"))?;
            let resolved = tokio::fs::canonicalize(&anchor)
                .await
                .map_err(|e| anyhow!("Failed to resolve path {}: {e}", anchor.display()))?;
            if !self.security.is_resolved_path_allowed(&resolved) {
                return Err(anyhow!(self.security.resolved_path_violation_message(&resolved)));
            }
            Ok(())
        }

        async fn ensure_existing_file_allowed(&self, path: &Path) -> anyhow::Result<PathBuf> {
            let meta = tokio::fs::symlink_metadata(path)
                .await
                .map_err(|e| anyhow!("Failed to read file metadata {}: {e}", path.display()))?;
            if meta.file_type().is_symlink() {
                return Err(anyhow!("Refusing to operate through symlink: {}", path.display()));
            }
            if !meta.is_file() {
                return Err(anyhow!("Target is not a regular file: {}", path.display()));
            }
            let resolved = tokio::fs::canonicalize(path)
                .await
                .map_err(|e| anyhow!("Failed to resolve file path {}: {e}", path.display()))?;
            if !self.security.is_resolved_path_allowed(&resolved) {
                return Err(anyhow!(self.security.resolved_path_violation_message(&resolved)));
            }
            Ok(resolved)
        }

        async fn ensure_target_not_symlink(&self, path: &Path) -> anyhow::Result<()> {
            if let Ok(meta) = tokio::fs::symlink_metadata(path).await {
                if meta.file_type().is_symlink() {
                    return Err(anyhow!("Refusing to write through symlink: {}", path.display()));
                }
            }
            Ok(())
        }

        fn unified_diff(filepath: &Path, old: &str, new: &str) -> (String, usize, usize) {
            let name = Self::normalize_slashes(filepath);
            let diff = similar::TextDiff::from_lines(old, new)
                .unified_diff()
                .header(&name, &name)
                .to_string();
            let mut additions = 0usize;
            let mut deletions = 0usize;
            for change in similar::TextDiff::from_lines(old, new).iter_all_changes() {
                match change.tag() {
                    similar::ChangeTag::Insert => additions += 1,
                    similar::ChangeTag::Delete => deletions += 1,
                    similar::ChangeTag::Equal => {}
                }
            }
            (diff.trim().to_string(), additions, deletions)
        }

        fn read_state_metadata(&self, change: &FileChange, target: &Path) -> Option<Value> {
            if current_tool_use_context().is_none() || matches!(change.kind, ChangeKind::Add) {
                return None;
            }

            let path = self.output_path(target);
            Some(match current_read_state_for_path(&change.file_path) {
                Some(entry) => {
                    let status = if entry.partial_view { "partial" } else { "full" };
                    let message = if entry.partial_view {
                        "File was last read via a partial view in the current tool context before apply_patch."
                    } else {
                        "File was read in the current tool context before apply_patch."
                    };
                    json!({
                        "status": status,
                        "path": path,
                        "message": message,
                        "bytesRead": entry.bytes_read,
                        "partialView": entry.partial_view,
                        "offset": entry.offset,
                        "limit": entry.limit,
                    })
                }
                None => json!({
                    "status": "unread",
                    "path": path,
                    "message": "No file_read state was recorded for this path in the current tool context before apply_patch."
                }),
            })
        }

        fn append_read_state_block(output: &mut String, warnings: &[Value]) {
            if warnings.is_empty() {
                return;
            }
            output.push_str("\n\n<read_state>\n");
            output.push_str(&json!({ "files": warnings }).to_string());
            output.push_str("\n</read_state>");
        }
    }

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl Tool for ApplyPatchTool {
        fn name(&self) -> &str {
            "apply_patch"
        }

        fn description(&self) -> &str {
            include_str!("apply_patch.txt")
        }

        fn parameters_schema(&self) -> serde_json::Value {
            Self::schema()
        }

        async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
            let parsed_args: Args = serde_json::from_value(crate::plugins::patch_input(args))
                .map_err(|e| anyhow!("Missing or invalid 'patchText' parameter: {e}"))?;
            let patch_text = parsed_args.patch_text.trim();

            if patch_text.is_empty() {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some("Missing patchText".to_string()),
                });
            }

            let parsed = match patch::parse_patch(patch_text) {
                Ok(v) => v,
                Err(e) => {
                    return Ok(ToolResult {
                        success: false,
                        output: String::new(),
                        error: Some(format!("apply_patch validation failed: {e}")),
                    });
                }
            };

            if parsed.hunks.is_empty() {
                let normalized =
                    patch_text.replace("\r\n", "\n").replace('\r', "\n").trim().to_string();
                let empty_patch = normalized == "*** Begin Patch\n*** End Patch"
                    || normalized == "*** 开始补丁\n*** 结束补丁";
                let msg = if empty_patch {
                    "Patch rejected: empty patch"
                } else {
                    "apply_patch validation failed: no patch hunks found"
                };
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some(msg.to_string()),
                });
            }

            let mut changes = Vec::<FileChange>::new();
            let mut total_diff = String::new();

            for hunk in &parsed.hunks {
                match hunk {
                    patch::Hunk::Add { path, contents } => {
                        if !self.security.is_path_allowed(path) {
                            return Ok(ToolResult {
                                success: false,
                                output: String::new(),
                                error: Some(format!("Path not allowed by security policy: {path}")),
                            });
                        }

                        let file_path = self.resolve_path(path);
                        if let Err(e) = self.ensure_target_parent_allowed(&file_path).await {
                            return Ok(ToolResult {
                                success: false,
                                output: String::new(),
                                error: Some(e.to_string()),
                            });
                        }

                        let old_content = String::new();
                        let mut new_content = contents.to_string();
                        if !new_content.is_empty() && !new_content.ends_with('\n') {
                            new_content.push('\n');
                        }
                        let (diff, additions, deletions) =
                            Self::unified_diff(&file_path, &old_content, &new_content);
                        total_diff.push_str(&diff);
                        total_diff.push('\n');

                        changes.push(FileChange {
                            file_path,
                            move_path: None,
                            kind: ChangeKind::Add,
                            old_content,
                            new_content,
                            additions,
                            deletions,
                        });
                    }
                    patch::Hunk::Delete { path } => {
                        if !self.security.is_path_allowed(path) {
                            return Ok(ToolResult {
                                success: false,
                                output: String::new(),
                                error: Some(format!("Path not allowed by security policy: {path}")),
                            });
                        }

                        let file_path = self.resolve_path(path);
                        let resolved = match self.ensure_existing_file_allowed(&file_path).await {
                            Ok(p) => p,
                            Err(e) => {
                                return Ok(ToolResult {
                                    success: false,
                                    output: String::new(),
                                    error: Some(e.to_string()),
                                });
                            }
                        };

                        let old_content = match tokio::fs::read_to_string(&resolved).await {
                            Ok(c) => c,
                            Err(e) => {
                                return Ok(ToolResult {
                                    success: false,
                                    output: String::new(),
                                    error: Some(format!(
                                        "Failed to read file {}: {e}",
                                        resolved.display()
                                    )),
                                });
                            }
                        };
                        let new_content = String::new();
                        let (diff, additions, deletions) =
                            Self::unified_diff(&resolved, &old_content, &new_content);
                        total_diff.push_str(&diff);
                        total_diff.push('\n');

                        changes.push(FileChange {
                            file_path: resolved,
                            move_path: None,
                            kind: ChangeKind::Delete,
                            old_content,
                            new_content,
                            additions,
                            deletions,
                        });
                    }
                    patch::Hunk::Update { path, move_path, chunks } => {
                        if !self.security.is_path_allowed(path) {
                            return Ok(ToolResult {
                                success: false,
                                output: String::new(),
                                error: Some(format!("Path not allowed by security policy: {path}")),
                            });
                        }

                        let source_path = self.resolve_path(path);
                        let resolved_source =
                            match self.ensure_existing_file_allowed(&source_path).await {
                                Ok(p) => p,
                                Err(e) => {
                                    return Ok(ToolResult {
                                        success: false,
                                        output: String::new(),
                                        error: Some(e.to_string()),
                                    });
                                }
                            };

                        let old_content = match tokio::fs::read_to_string(&resolved_source).await {
                            Ok(c) => c,
                            Err(e) => {
                                return Ok(ToolResult {
                                    success: false,
                                    output: String::new(),
                                    error: Some(format!(
                                        "Failed to read file {}: {e}",
                                        resolved_source.display()
                                    )),
                                });
                            }
                        };

                        let update = match patch::derive_new_contents_from_chunks(
                            &resolved_source,
                            chunks,
                        ) {
                            Ok(v) => v,
                            Err(e) => {
                                return Ok(ToolResult {
                                    success: false,
                                    output: String::new(),
                                    error: Some(format!("apply_patch validation failed: {e}")),
                                });
                            }
                        };

                        let mut resolved_move_path = None;
                        if let Some(mp) = move_path.as_deref().filter(|s| !s.trim().is_empty()) {
                            if !self.security.is_path_allowed(mp) {
                                return Ok(ToolResult {
                                    success: false,
                                    output: String::new(),
                                    error: Some(format!(
                                        "Path not allowed by security policy: {mp}"
                                    )),
                                });
                            }

                            let target = self.resolve_path(mp);
                            if let Err(e) = self.ensure_target_parent_allowed(&target).await {
                                return Ok(ToolResult {
                                    success: false,
                                    output: String::new(),
                                    error: Some(e.to_string()),
                                });
                            }
                            resolved_move_path = Some(target);
                        }

                        let target_for_diff =
                            resolved_move_path.as_ref().unwrap_or(&resolved_source);
                        let (diff, additions, deletions) =
                            Self::unified_diff(target_for_diff, &old_content, &update.content);
                        total_diff.push_str(&diff);
                        total_diff.push('\n');

                        let change_kind = if resolved_move_path.is_some() {
                            ChangeKind::Move
                        } else {
                            ChangeKind::Update
                        };

                        changes.push(FileChange {
                            file_path: resolved_source,
                            move_path: resolved_move_path,
                            kind: change_kind,
                            old_content,
                            new_content: update.content,
                            additions,
                            deletions,
                        });
                    }
                }
            }

            if !self.security.can_act() {
                return Ok(ToolResult {
                    success: false,
                    output: String::new(),
                    error: Some("Action blocked: autonomy is read-only".into()),
                });
            }

            for change in &changes {
                match change.kind {
                    ChangeKind::Add => {
                        if let Some(parent) = change.file_path.parent() {
                            tokio::fs::create_dir_all(parent).await?;
                        }
                        if let Err(e) = self.ensure_target_not_symlink(&change.file_path).await {
                            return Ok(ToolResult {
                                success: false,
                                output: String::new(),
                                error: Some(e.to_string()),
                            });
                        }
                        tokio::fs::write(&change.file_path, &change.new_content).await?;
                    }
                    ChangeKind::Update => {
                        if let Err(e) = self.ensure_target_not_symlink(&change.file_path).await {
                            return Ok(ToolResult {
                                success: false,
                                output: String::new(),
                                error: Some(e.to_string()),
                            });
                        }
                        tokio::fs::write(&change.file_path, &change.new_content).await?;
                    }
                    ChangeKind::Move => {
                        let Some(target) = &change.move_path else {
                            return Ok(ToolResult {
                                success: false,
                                output: String::new(),
                                error: Some(
                                    "apply_patch validation failed: missing move path".into(),
                                ),
                            });
                        };
                        if let Some(parent) = target.parent() {
                            tokio::fs::create_dir_all(parent).await?;
                        }
                        if let Err(e) = self.ensure_target_not_symlink(target).await {
                            return Ok(ToolResult {
                                success: false,
                                output: String::new(),
                                error: Some(e.to_string()),
                            });
                        }
                        tokio::fs::write(target, &change.new_content).await?;
                        tokio::fs::remove_file(&change.file_path).await?;
                    }
                    ChangeKind::Delete => {
                        tokio::fs::remove_file(&change.file_path).await?;
                    }
                }
            }

            let summary_lines = changes
                .iter()
                .map(|change| match change.kind {
                    ChangeKind::Add => format!("A {}", self.output_path(&change.file_path)),
                    ChangeKind::Delete => format!("D {}", self.output_path(&change.file_path)),
                    ChangeKind::Update | ChangeKind::Move => {
                        let target = change.move_path.as_ref().unwrap_or(&change.file_path);
                        format!("M {}", self.output_path(target))
                    }
                })
                .collect::<Vec<_>>();

            let mut output =
                format!("Success. Updated the following files:\n{}", summary_lines.join("\n"));
            let diff = total_diff.trim();
            if !diff.is_empty() {
                output.push_str("\n\n<diff>\n");
                output.push_str(diff);
                output.push_str("\n</diff>");
            }

            let mut read_state_warnings = Vec::new();
            let files = changes
                .iter()
                .map(|change| {
                    let (kind, target) = match change.kind {
                        ChangeKind::Add => ("A", &change.file_path),
                        ChangeKind::Delete => ("D", &change.file_path),
                        ChangeKind::Update | ChangeKind::Move => {
                            ("M", change.move_path.as_ref().unwrap_or(&change.file_path))
                        }
                    };
                    let read_state = self.read_state_metadata(change, target);
                    if let Some(read_state) = read_state.as_ref()
                        && read_state
                            .get("status")
                            .and_then(Value::as_str)
                            .is_some_and(|status| status != "full")
                    {
                        read_state_warnings.push(read_state.clone());
                    }
                    let mut file = json!({
                        "kind": kind,
                        "path": self.output_path(target),
                        "absPath": Self::normalize_slashes(target),
                        "additions": change.additions,
                        "deletions": change.deletions,
                        "before": change.old_content,
                        "after": change.new_content,
                    });
                    if let Some(read_state) = read_state
                        && let Some(file_object) = file.as_object_mut()
                    {
                        file_object.insert("readState".to_string(), read_state);
                    }
                    file
                })
                .collect::<Vec<_>>();
            let changes_json = json!({ "files": files });
            Self::append_read_state_block(&mut output, &read_state_warnings);
            output.push_str("\n\n<changes>\n");
            output.push_str(&changes_json.to_string());
            output.push_str("\n</changes>");

            Ok(ToolResult { success: true, output, error: None })
        }
    }
}
