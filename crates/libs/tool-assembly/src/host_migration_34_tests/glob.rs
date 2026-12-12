use super::*;
use tool_types::Tool;
use serde_json::json;
use std::sync::Arc;
use std::path::PathBuf;

#[allow(dead_code)]
mod tests {
    use super::*;

    use agent_security::{AutonomyLevel, SecurityPolicy};
    use tempfile::TempDir;

    fn test_security(workspace: PathBuf) -> Arc<SecurityPolicy> {
        Arc::new(SecurityPolicy {
            autonomy: AutonomyLevel::Supervised,
            workspace_dir: workspace,
            ..SecurityPolicy::default()
        })
    }

    #[test]
    fn glob_name_and_schema() {
        let tool = GlobTool::new(test_security(std::env::temp_dir()));
        assert_eq!(tool.name(), "glob");

        let schema = tool.parameters_schema();
        assert!(schema["properties"]["pattern"].is_object());
        assert!(schema["properties"]["path"].is_object());
    }

    #[tokio::test]
    async fn glob_finds_matches() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("a.txt"), "").unwrap();
        std::fs::write(dir.path().join("b.rs"), "").unwrap();

        let tool = GlobTool::new(test_security(dir.path().to_path_buf()));
        let result = tool.execute(json!({ "pattern": "*.txt" })).await.unwrap();

        assert!(result.success);
        assert!(result.output.contains("a.txt"));
        assert!(!result.output.contains("b.rs"));
    }

    #[tokio::test]
    async fn readonly_glob_lists_files_under_the_selected_directory() {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("src/nested")).unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), "").unwrap();
        std::fs::write(dir.path().join("src/nested/item.rs"), "").unwrap();
        std::fs::write(dir.path().join("outside.txt"), "").unwrap();
        let tool = GlobTool::new(Arc::new(SecurityPolicy {
            autonomy: AutonomyLevel::ReadOnly,
            workspace_dir: dir.path().to_path_buf(),
            workspace_only: true,
            ..SecurityPolicy::default()
        }));
        let result = tool.execute(json!({"path": "src", "pattern": "**/*"})).await.unwrap();
        assert!(result.success, "{:?}", result.error);
        assert!(result.output.contains("src/lib.rs"));
        assert!(result.output.contains("src/nested/item.rs"));
        assert!(!result.output.contains("outside.txt"));
    }

    #[tokio::test]
    async fn glob_uses_relative_path_argument() {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub/inside.md"), "").unwrap();

        let tool = GlobTool::new(test_security(dir.path().to_path_buf()));
        let result = tool.execute(json!({ "pattern": "*.md", "path": "sub" })).await.unwrap();

        assert!(result.success);
        assert!(result.output.contains("inside.md"));
    }

    #[tokio::test]
    async fn glob_accepts_cwd_alias() {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub/inside.md"), "").unwrap();

        let tool = GlobTool::new(test_security(dir.path().to_path_buf()));
        let result = tool.execute(json!({ "pattern": "*.md", "cwd": "sub" })).await.unwrap();

        assert!(result.success);
        assert!(result.output.contains("inside.md"));
    }

    #[tokio::test]
    async fn glob_returns_not_found_message() {
        let dir = TempDir::new().unwrap();
        let tool = GlobTool::new(test_security(dir.path().to_path_buf()));
        let result = tool.execute(json!({ "pattern": "*.missing" })).await.unwrap();

        assert!(result.success);
        assert_eq!(result.output, "未找到文件");
    }

    #[tokio::test]
    async fn glob_rejects_blank_pattern() {
        let dir = TempDir::new().unwrap();
        let tool = GlobTool::new(test_security(dir.path().to_path_buf()));

        let result = tool.execute(json!({ "pattern": "  " })).await.unwrap();

        assert!(!result.success);
        assert_eq!(result.error.as_deref(), Some("Missing pattern"));
    }

    #[tokio::test]
    async fn glob_rejects_missing_search_path() {
        let dir = TempDir::new().unwrap();
        let tool = GlobTool::new(test_security(dir.path().to_path_buf()));

        let result = tool.execute(json!({ "pattern": "*", "path": "missing" })).await.unwrap();

        assert!(!result.success);
        assert!(result.error.as_deref().unwrap_or_default().contains("does not exist"));
    }

    #[tokio::test]
    async fn glob_rejects_file_as_search_path() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("not-a-directory.txt"), "content").unwrap();
        let tool = GlobTool::new(test_security(dir.path().to_path_buf()));

        let result =
            tool.execute(json!({ "pattern": "*", "path": "not-a-directory.txt" })).await.unwrap();

        assert!(!result.success);
        assert!(result.error.as_deref().unwrap_or_default().contains("not a directory"));
    }

    #[tokio::test]
    async fn glob_rejects_forbidden_path() {
        let dir = TempDir::new().unwrap();
        let tool = GlobTool::new(test_security(dir.path().to_path_buf()));
        let result = tool.execute(json!({ "pattern": "*", "path": "../../etc" })).await.unwrap();

        assert!(!result.success);
        assert!(result.error.as_ref().unwrap().contains("Path not allowed"));
    }

}
