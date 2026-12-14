use super::*;
use tool_types::Tool;
use serde_json::json;
use std::sync::Arc;

#[allow(dead_code)]
mod tests {
    use super::*;

    use agent_security::{AutonomyLevel, SecurityPolicy};
    use tool_context::read_state::FileSnapshot;
    use super::super::ToolUseContext;
    use super::super::scope_tool_use_context;
    use vw_api_tools::ToolResultContentDto;

    fn test_security(workspace: std::path::PathBuf) -> Arc<SecurityPolicy> {
        Arc::new(SecurityPolicy {
            autonomy: AutonomyLevel::Supervised,
            workspace_dir: workspace,
            ..SecurityPolicy::default()
        })
    }

    fn test_security_with(
        workspace: std::path::PathBuf,
        autonomy: AutonomyLevel,
    ) -> Arc<SecurityPolicy> {
        Arc::new(SecurityPolicy {
            autonomy,
            workspace_dir: workspace,
            ..SecurityPolicy::default()
        })
    }

    fn seed_read_state(
        context: &Arc<ToolUseContext>,
        workspace: &std::path::Path,
        path: &str,
        content: &str,
    ) {
        let read_state = context.read_state_handle();
        read_state.lock().unwrap_or_else(|error| error.into_inner()).note_read(
            Some(workspace),
            path,
            content.len(),
            false,
            None,
            None,
            Some(FileSnapshot::from_text(content)),
        );
    }

    #[test]
    fn file_write_name() {
        let tool = FileWriteTool::new(test_security(std::env::temp_dir()));
        assert_eq!(tool.name(), "file_write");
    }

    #[test]
    fn file_write_schema_has_path_and_content() {
        let tool = FileWriteTool::new(test_security(std::env::temp_dir()));
        let schema = tool.parameters_schema();
        assert!(schema["properties"]["filePath"].is_object());
        assert!(schema["properties"]["path"].is_object());
        assert!(schema["properties"]["content"].is_object());
        let required = schema["required"].as_array().unwrap();
        assert!(required.contains(&json!("path")));
        assert!(required.contains(&json!("content")));
    }

    #[test]
    fn file_write_description_is_available() {
        let tool = FileWriteTool::new(test_security(std::env::temp_dir()));
        let description = tool.description();
        assert!(description.contains("complete content"));
        assert!(description.contains("create a new file"));
    }

    #[tokio::test]
    async fn file_write_creates_file() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let context = Arc::new(ToolUseContext::new(
            "file-write-create",
            Some(dir.to_string_lossy().to_string()),
        ));

        let result = scope_tool_use_context(
            context.clone(),
            tool.call(json!({"filePath": "out.txt", "content": "written!"})),
        )
        .await
        .unwrap();

        assert!(result.is_success(), "error: {:?}", result.error_text());
        assert_eq!(result.data["kind"], json!("create"));
        assert_eq!(
            result.render_hint.as_ref().and_then(|hint| hint.kind.as_deref()),
            Some("file_write")
        );
        assert!(matches!(
            result.content_blocks.first(),
            Some(ToolResultContentDto::StructuredPatch { hunks }) if !hunks.is_empty()
        ));

        let content = tokio::fs::read_to_string(dir.join("out.txt")).await.unwrap();
        assert_eq!(content, "written!");

        let mut snapshot = context.read_state_snapshot();
        let entry = snapshot.get(Some(dir.as_path()), "out.txt").expect("read state missing");
        assert_eq!(entry.snapshot, Some(FileSnapshot::from_text("written!")));

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_blocks_overwrite_without_prior_read() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_requires_read");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::write(dir.join("out.txt"), "old").await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let context = Arc::new(ToolUseContext::new(
            "file-write-requires-read",
            Some(dir.to_string_lossy().to_string()),
        ));

        let result = scope_tool_use_context(
            context,
            tool.call(json!({"filePath": "out.txt", "content": "new"})),
        )
        .await
        .unwrap();

        assert!(!result.is_success());
        assert!(
            result
                .error_text()
                .unwrap_or_default()
                .contains("prior file_read in the current tool context")
        );

        let content = tokio::fs::read_to_string(dir.join("out.txt")).await.unwrap();
        assert_eq!(content, "old");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_creates_parent_dirs() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_nested");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let result =
            tool.execute(json!({"filePath": "a/b/c/deep.txt", "content": "deep"})).await.unwrap();
        assert!(result.success);

        let content = tokio::fs::read_to_string(dir.join("a/b/c/deep.txt")).await.unwrap();
        assert_eq!(content, "deep");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_overwrites_existing() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_overwrite");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::write(dir.join("exist.txt"), "old").await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let context = Arc::new(ToolUseContext::new(
            "file-write-overwrite",
            Some(dir.to_string_lossy().to_string()),
        ));
        seed_read_state(&context, dir.as_path(), "exist.txt", "old");

        let result = scope_tool_use_context(
            context.clone(),
            tool.call(json!({"filePath": "exist.txt", "content": "new"})),
        )
        .await
        .unwrap();

        assert!(result.is_success(), "error: {:?}", result.error_text());
        assert_eq!(result.data["kind"], json!("update"));
        assert!(matches!(
            result.content_blocks.first(),
            Some(ToolResultContentDto::StructuredPatch { hunks }) if !hunks.is_empty()
        ));

        let content = tokio::fs::read_to_string(dir.join("exist.txt")).await.unwrap();
        assert_eq!(content, "new");

        let mut snapshot = context.read_state_snapshot();
        let entry = snapshot.get(Some(dir.as_path()), "exist.txt").expect("read state missing");
        assert_eq!(entry.snapshot, Some(FileSnapshot::from_text("new")));

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_reports_unchanged_existing_content() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_unchanged");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::write(dir.join("same.txt"), "same").await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let context = Arc::new(ToolUseContext::new(
            "file-write-unchanged",
            Some(dir.to_string_lossy().to_string()),
        ));
        seed_read_state(&context, dir.as_path(), "same.txt", "same");

        let result = scope_tool_use_context(
            context,
            tool.call(json!({"filePath": "same.txt", "content": "same"})),
        )
        .await
        .unwrap();

        assert!(result.is_success(), "error: {:?}", result.error_text());
        assert_eq!(result.data["kind"], json!("update"));
        assert_eq!(result.render_hint.as_ref().unwrap().metadata["changed"], json!(false));
        assert!(matches!(
            result.content_blocks.first(),
            Some(ToolResultContentDto::StructuredPatch { hunks }) if hunks.is_empty()
        ));
        assert_eq!(tokio::fs::read_to_string(dir.join("same.txt")).await.unwrap(), "same");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_blocks_stale_overwrite() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_stale_overwrite");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();
        tokio::fs::write(dir.join("exist.txt"), "old").await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let context = Arc::new(ToolUseContext::new(
            "file-write-stale-overwrite",
            Some(dir.to_string_lossy().to_string()),
        ));
        seed_read_state(&context, dir.as_path(), "exist.txt", "old");
        tokio::fs::write(dir.join("exist.txt"), "newer").await.unwrap();

        let result = scope_tool_use_context(
            context,
            tool.call(json!({"filePath": "exist.txt", "content": "final"})),
        )
        .await
        .unwrap();

        assert!(!result.is_success());
        assert!(
            result.error_text().unwrap_or_default().contains("changed since the last file_read")
        );
        let content = tokio::fs::read_to_string(dir.join("exist.txt")).await.unwrap();
        assert_eq!(content, "newer");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_blocks_path_traversal() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_traversal");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let result =
            tool.execute(json!({"filePath": "../../etc/evil", "content": "bad"})).await.unwrap();
        assert!(!result.success);
        assert!(result.error.as_ref().unwrap().contains("not allowed"));

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_blocks_absolute_path() {
        let tool = FileWriteTool::new(test_security(std::env::temp_dir()));
        let result =
            tool.execute(json!({"filePath": "/etc/evil", "content": "bad"})).await.unwrap();
        assert!(!result.success);
        assert!(result.error.as_ref().unwrap().contains("not allowed"));
    }

    #[tokio::test]
    async fn file_write_accepts_workspace_absolute_path() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_workspace_absolute");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();
        let target = dir.join("absolute.txt");

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let result =
            tool.execute(json!({"filePath": target, "content": "absolute"})).await.unwrap();

        assert!(result.success, "error: {:?}", result.error);
        assert_eq!(tokio::fs::read_to_string(dir.join("absolute.txt")).await.unwrap(), "absolute");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_rejects_directory_target() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_directory_target");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(dir.join("nested")).await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let result = tool
            .execute(json!({"filePath": "nested", "content": "not a directory"}))
            .await
            .unwrap();

        assert!(!result.success);
        assert!(result.error.as_deref().unwrap_or_default().contains("Path is a directory"));

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_missing_path_param() {
        let tool = FileWriteTool::new(test_security(std::env::temp_dir()));
        let result = tool.execute(json!({"content": "data"})).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn file_write_rejects_blank_path_value() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_blank_path");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let result = tool.execute(json!({"filePath": "   ", "content": "data"})).await.unwrap();

        assert!(!result.success);
        assert_eq!(result.error.as_deref(), Some("Missing filePath"));
        assert!(tokio::fs::read_dir(&dir).await.unwrap().next_entry().await.unwrap().is_none());

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_missing_content_param() {
        let tool = FileWriteTool::new(test_security(std::env::temp_dir()));
        let result = tool.execute(json!({"path": "file.txt"})).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn file_write_empty_content() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_empty");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let result = tool.execute(json!({"filePath": "empty.txt", "content": ""})).await.unwrap();
        assert!(result.success);
        let content = tokio::fs::read_to_string(dir.join("empty.txt")).await.unwrap();
        assert_eq!(content, "");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn file_write_blocks_symlink_escape() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join("vibewindow_test_file_write_symlink_escape");
        let workspace = root.join("workspace");
        let outside = root.join("outside");

        let _ = tokio::fs::remove_dir_all(&root).await;
        tokio::fs::create_dir_all(&workspace).await.unwrap();
        tokio::fs::create_dir_all(&outside).await.unwrap();

        symlink(&outside, workspace.join("escape_dir")).unwrap();

        let tool = FileWriteTool::new(test_security(workspace.clone()));
        let result = tool
            .execute(json!({"filePath": "escape_dir/hijack.txt", "content": "bad"}))
            .await
            .unwrap();

        assert!(!result.success);
        assert!(result.error.as_deref().unwrap_or("").contains("escapes workspace"));
        assert!(!outside.join("hijack.txt").exists());

        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    #[tokio::test]
    async fn file_write_blocks_readonly_mode() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_readonly");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let tool = FileWriteTool::new(test_security_with(dir.clone(), AutonomyLevel::ReadOnly));
        let result =
            tool.execute(json!({"filePath": "out.txt", "content": "should-block"})).await.unwrap();

        assert!(!result.success);
        assert!(result.error.as_deref().unwrap_or("").contains("read-only"));
        assert!(!dir.join("out.txt").exists());

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn file_write_blocks_symlink_target_file() {
        use std::os::unix::fs::symlink;

        let root = std::env::temp_dir().join("vibewindow_test_file_write_symlink_target");
        let workspace = root.join("workspace");
        let outside = root.join("outside");

        let _ = tokio::fs::remove_dir_all(&root).await;
        tokio::fs::create_dir_all(&workspace).await.unwrap();
        tokio::fs::create_dir_all(&outside).await.unwrap();

        tokio::fs::write(outside.join("target.txt"), "original").await.unwrap();
        symlink(outside.join("target.txt"), workspace.join("linked.txt")).unwrap();

        let tool = FileWriteTool::new(test_security(workspace.clone()));
        let result = tool
            .execute(json!({"filePath": "linked.txt", "content": "overwritten"}))
            .await
            .unwrap();

        assert!(!result.success, "writing through symlink must be blocked");
        assert!(
            result.error.as_deref().unwrap_or("").contains("symlink"),
            "error should mention symlink"
        );

        let content = tokio::fs::read_to_string(outside.join("target.txt")).await.unwrap();
        assert_eq!(content, "original", "original file must not be modified");

        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    #[tokio::test]
    async fn file_write_blocks_null_byte_in_path() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_null");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let result =
            tool.execute(json!({"filePath": "file\u{0000}.txt", "content": "bad"})).await.unwrap();
        assert!(!result.success, "paths with null bytes must be blocked");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_accepts_path_alias() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_path_alias");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let result = tool.execute(json!({"path": "out.txt", "content": "ok"})).await.unwrap();
        assert!(result.success);

        let content = tokio::fs::read_to_string(dir.join("out.txt")).await.unwrap();
        assert_eq!(content, "ok");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_accepts_file_path_alias() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_file_path_alias");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let result = tool.call(json!({"file_path": "out.txt", "content": "ok"})).await.unwrap();

        assert!(result.is_success(), "error: {:?}", result.error_text());
        assert_eq!(result.data["kind"], json!("create"));
        assert_eq!(tokio::fs::read_to_string(dir.join("out.txt")).await.unwrap(), "ok");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[tokio::test]
    async fn file_write_call_rejects_invalid_parameters() {
        let tool = FileWriteTool::new(test_security(std::env::temp_dir()));
        let result = tool.call(json!({"filePath": "missing-content.txt"})).await;

        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Missing or invalid parameters"));
    }

    #[tokio::test]
    async fn file_write_supports_notebook_paths() {
        let dir = std::env::temp_dir().join("vibewindow_test_file_write_notebook");
        let _ = tokio::fs::remove_dir_all(&dir).await;
        tokio::fs::create_dir_all(&dir).await.unwrap();

        let tool = FileWriteTool::new(test_security(dir.clone()));
        let result = tool
            .call(json!({
                "filePath": "demo.ipynb",
                "content": "{}\n"
            }))
            .await
            .unwrap();

        assert!(result.is_success(), "error: {:?}", result.error_text());
        assert_eq!(tokio::fs::read_to_string(dir.join("demo.ipynb")).await.unwrap(), "{}\n");

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}
