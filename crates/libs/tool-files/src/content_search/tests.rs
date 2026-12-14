use super::super::content_search::{
    build_grep_command, build_rg_command, format_grep_output, format_line_output,
    parse_content_line, parse_count_line, relativize_path, truncate_utf8,
};
use super::*;
use tool_types::Tool;
use agent_security::{AutonomyLevel, SecurityPolicy};
use serde_json::json;
use std::path::PathBuf;
use tempfile::TempDir;

fn test_security(workspace: PathBuf) -> Arc<SecurityPolicy> {
    Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        workspace_dir: workspace,
        ..SecurityPolicy::default()
    })
}

fn create_test_files(dir: &TempDir) {
    std::fs::write(dir.path().join("hello.rs"), "fn main() {\n    println!(\"hello\");\n}\n")
        .unwrap();
    std::fs::write(dir.path().join("lib.rs"), "pub fn greet() {\n    println!(\"greet\");\n}\n")
        .unwrap();
    std::fs::write(dir.path().join("readme.txt"), "This is a readme file.\n").unwrap();
}

#[test]
fn content_search_name_and_schema() {
    let tool = ContentSearchTool::new(test_security(std::env::temp_dir()));
    assert_eq!(tool.name(), "content_search");
    assert!(tool.description().contains("ripgrep"));
    assert!(tool.description().contains("files_with_matches"));

    let schema = tool.parameters_schema();
    assert!(schema["properties"]["pattern"].is_object());
    assert!(schema["properties"]["path"].is_object());
    assert!(schema["properties"]["output_mode"].is_object());
    assert!(schema["required"].as_array().unwrap().contains(&json!("pattern")));
}

#[tokio::test]
async fn content_search_max_results_parameter_limits_formatted_results() {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("one.txt"), "needle one\n").unwrap();
    std::fs::write(dir.path().join("two.txt"), "needle two\n").unwrap();

    let tool = ContentSearchTool::new(test_security(dir.path().to_path_buf()));
    let result = tool.execute(json!({"pattern": "needle", "max_results": 1})).await.unwrap();

    assert!(result.success);
    assert!(result.output.contains("[Results truncated: showing first 1 results]"));
}

#[tokio::test]
async fn content_search_basic_match() {
    let dir = TempDir::new().unwrap();
    create_test_files(&dir);

    let tool = ContentSearchTool::new(test_security(dir.path().to_path_buf()));
    let result = tool.execute(json!({"pattern": "fn main"})).await.unwrap();

    assert!(result.success);
    assert!(result.output.contains("hello.rs"));
    assert!(result.output.contains("fn main"));
}

#[tokio::test]
async fn content_search_files_with_matches_mode() {
    let dir = TempDir::new().unwrap();
    create_test_files(&dir);

    let tool = ContentSearchTool::new(test_security(dir.path().to_path_buf()));
    let result = tool
        .execute(json!({"pattern": "println", "output_mode": "files_with_matches"}))
        .await
        .unwrap();

    assert!(result.success);
    assert!(result.output.contains("hello.rs"));
    assert!(result.output.contains("lib.rs"));
    assert!(!result.output.contains("readme.txt"));
    assert!(result.output.contains("Total: 2 files"));
}

#[tokio::test]
async fn content_search_count_mode() {
    let dir = TempDir::new().unwrap();
    create_test_files(&dir);

    let tool = ContentSearchTool::new(test_security(dir.path().to_path_buf()));
    let result = tool.execute(json!({"pattern": "println", "output_mode": "count"})).await.unwrap();

    assert!(result.success);
    assert!(result.output.contains("hello.rs"));
    assert!(result.output.contains("lib.rs"));
    assert!(result.output.contains("Total:"));
}

#[tokio::test]
async fn content_search_case_insensitive() {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("test.txt"), "Hello World\nhello world\n").unwrap();

    let tool = ContentSearchTool::new(test_security(dir.path().to_path_buf()));
    let result = tool.execute(json!({"pattern": "HELLO", "case_sensitive": false})).await.unwrap();

    assert!(result.success);
    assert!(result.output.contains("Hello World"));
    assert!(result.output.contains("hello world"));
}

#[tokio::test]
async fn content_search_include_filter() {
    let dir = TempDir::new().unwrap();
    create_test_files(&dir);

    let tool = ContentSearchTool::new(test_security(dir.path().to_path_buf()));
    let result = tool.execute(json!({"pattern": "fn", "include": "*.rs"})).await.unwrap();

    assert!(result.success);
    assert!(result.output.contains("hello.rs"));
    assert!(!result.output.contains("readme.txt"));
}

#[tokio::test]
async fn content_search_context_lines() {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("ctx.rs"), "line1\nline2\ntarget_line\nline4\nline5\n").unwrap();

    let tool = ContentSearchTool::new(test_security(dir.path().to_path_buf()));
    let result = tool
        .execute(json!({"pattern": "target_line", "context_before": 1, "context_after": 1}))
        .await
        .unwrap();

    assert!(result.success);
    assert!(result.output.contains("target_line"));
    assert!(result.output.contains("line2"));
    assert!(result.output.contains("line4"));
}

#[tokio::test]
async fn content_search_no_matches() {
    let dir = TempDir::new().unwrap();
    create_test_files(&dir);

    let tool = ContentSearchTool::new(test_security(dir.path().to_path_buf()));
    let result = tool.execute(json!({"pattern": "nonexistent_string_xyz"})).await.unwrap();

    assert!(result.success);
    assert!(result.output.contains("No matches found"));
}

#[tokio::test]
async fn content_search_empty_pattern_rejected() {
    let tool = ContentSearchTool::new(test_security(std::env::temp_dir()));
    let result = tool.execute(json!({"pattern": ""})).await.unwrap();

    assert!(!result.success);
    assert!(result.error.as_ref().unwrap().contains("Empty pattern"));
}

#[tokio::test]
async fn content_search_missing_pattern() {
    let tool = ContentSearchTool::new(test_security(std::env::temp_dir()));
    let result = tool.execute(json!({})).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn content_search_invalid_output_mode_rejected() {
    let dir = TempDir::new().unwrap();
    create_test_files(&dir);

    let tool = ContentSearchTool::new(test_security(dir.path().to_path_buf()));
    let result =
        tool.execute(json!({"pattern": "fn", "output_mode": "invalid_mode"})).await.unwrap();

    assert!(!result.success);
    assert!(result.error.as_ref().unwrap().contains("Invalid output_mode"));
}

#[tokio::test]
async fn content_search_subdirectory() {
    let dir = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join("sub/deep")).unwrap();
    std::fs::write(dir.path().join("sub/deep/nested.rs"), "fn nested() {}\n").unwrap();
    std::fs::write(dir.path().join("root.rs"), "fn root() {}\n").unwrap();

    let tool = ContentSearchTool::new(test_security(dir.path().to_path_buf()));
    let result = tool.execute(json!({"pattern": "fn nested", "path": "sub"})).await.unwrap();

    assert!(result.success);
    assert!(result.output.contains("nested"));
    assert!(!result.output.contains("root"));
}

#[tokio::test]
async fn content_search_rejects_absolute_path() {
    let tool = ContentSearchTool::new(test_security(std::env::temp_dir()));
    let result = tool.execute(json!({"pattern": "test", "path": "/etc"})).await.unwrap();

    assert!(!result.success);
    assert!(result.error.as_ref().unwrap().contains("Absolute paths"));
}

#[tokio::test]
async fn content_search_rejects_path_traversal() {
    let tool = ContentSearchTool::new(test_security(std::env::temp_dir()));
    let result = tool.execute(json!({"pattern": "test", "path": "../../../etc"})).await.unwrap();

    assert!(!result.success);
    assert!(result.error.as_ref().unwrap().contains("Path traversal"));
}

#[cfg(unix)]
#[tokio::test]
async fn content_search_symlink_escape_blocked() {
    use std::os::unix::fs::symlink;

    let root = TempDir::new().unwrap();
    let workspace = root.path().join("workspace");
    let outside = root.path().join("outside");

    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "secret data\n").unwrap();

    symlink(&outside, workspace.join("escape_dir")).unwrap();
    std::fs::write(workspace.join("legit.txt"), "legit data\n").unwrap();

    let tool = ContentSearchTool::new(test_security(workspace.clone()));
    let result = tool.execute(json!({"pattern": "data"})).await.unwrap();

    assert!(result.success);
    assert!(result.output.contains("legit.txt"));
}

#[tokio::test]
async fn content_search_multiline_without_rg() {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("test.txt"), "line1\nline2\n").unwrap();

    let tool = ContentSearchTool::new_with_backend(
        test_security(dir.path().to_path_buf()),
        false,
    );
    let result = tool.execute(json!({"pattern": "line1", "multiline": true})).await.unwrap();

    assert!(!result.success);
    assert!(result.error.as_ref().unwrap().contains("ripgrep"));
}

#[test]
fn relativize_path_strips_prefix() {
    let result = relativize_path("/workspace/src/main.rs:42:fn main()", "/workspace");
    assert_eq!(result, "src/main.rs:42:fn main()");
}

#[test]
fn relativize_path_no_prefix() {
    let result = relativize_path("src/main.rs:42:fn main()", "/workspace");
    assert_eq!(result, "src/main.rs:42:fn main()");
}

#[test]
fn format_line_output_content_counts_match_lines_only() {
    let raw =
        "src/main.rs-1-use std::fmt;\nsrc/main.rs:2:fn main() {}\n--\nsrc/lib.rs:10:pub fn f() {}";
    let output = format_line_output(raw, std::path::Path::new("/workspace"), "content", 100);
    assert!(output.contains("Total: 2 matching lines in 2 files"));
}

#[test]
fn parse_count_line_supports_colons_in_path() {
    let parsed = parse_count_line("dir:with:colon/file.rs:12");
    assert_eq!(parsed, Some(("dir:with:colon/file.rs", 12)));
}

#[test]
fn truncate_utf8_keeps_char_boundary() {
    let text = "abc你好";
    let truncated = truncate_utf8(text, 4);
    assert_eq!(truncated, "abc");
}

#[test]
fn search_command_builders_encode_requested_modes_without_execution() {
    let rg = build_rg_command(
        "needle",
        std::path::Path::new("src"),
        "count",
        Some("*.rs"),
        false,
        2,
        3,
        true,
    );
    let rg_args: Vec<String> =
        rg.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
    assert!(rg_args.contains(&"--count".to_string()));
    assert!(rg_args.contains(&"-i".to_string()));
    assert!(rg_args.contains(&"-U".to_string()));
    assert!(rg_args.contains(&"--multiline-dotall".to_string()));
    assert!(rg_args.windows(2).any(|pair| pair[0] == "--glob" && pair[1] == "*.rs"));
    assert!(rg_args.ends_with(&["--".to_string(), "needle".to_string(), "src".to_string()]));
    assert!(!rg_args.contains(&"-B".to_string()));
    assert!(!rg_args.contains(&"-A".to_string()));

    let grep = build_grep_command(
        "needle",
        std::path::Path::new("src"),
        "content",
        Some("*.md"),
        true,
        2,
        3,
    );
    let grep_args: Vec<String> =
        grep.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
    assert!(grep_args.windows(2).any(|pair| pair[0] == "-B" && pair[1] == "2"));
    assert!(grep_args.windows(2).any(|pair| pair[0] == "-A" && pair[1] == "3"));
    assert!(grep_args.windows(2).any(|pair| pair[0] == "--include" && pair[1] == "*.md"));
    assert!(!grep_args.contains(&"-i".to_string()));

    let grep_files = build_grep_command(
        "needle",
        std::path::Path::new("src"),
        "files_with_matches",
        None,
        false,
        0,
        0,
    );
    let grep_files_args: Vec<String> =
        grep_files.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
    assert!(grep_files_args.contains(&"-l".to_string()));
    assert!(grep_files_args.contains(&"-i".to_string()));
    assert!(!grep_files_args.contains(&"--include".to_string()));

    let grep_count =
        build_grep_command("needle", std::path::Path::new("src"), "count", None, true, 0, 0);
    let grep_count_args: Vec<String> =
        grep_count.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect();
    assert!(grep_count_args.contains(&"-c".to_string()));
}

#[test]
fn format_line_output_filters_zero_counts_and_reports_truncation() {
    let raw = "/workspace/a.rs:0\n/workspace/b.rs:3\n/workspace/c.rs:4";
    let output = format_line_output(raw, std::path::Path::new("/workspace"), "count", 1);

    assert!(!output.contains("a.rs:0"));
    assert!(output.starts_with("b.rs:3"));
    assert!(output.contains("[Results truncated: showing first 1 results]"));
    assert!(output.contains("Total: 3 matches in 1 files"));
}

#[test]
fn format_line_output_deduplicates_file_results() {
    let raw = "/workspace/a.rs\n/workspace/a.rs\n/workspace/b.rs";
    let output =
        format_line_output(raw, std::path::Path::new("/workspace"), "files_with_matches", 10);

    assert_eq!(output.matches("a.rs").count(), 1);
    assert!(output.contains("Total: 2 files"));
}

#[test]
fn format_line_output_covers_empty_lines_truncation_and_unparsed_content() {
    let files = "/workspace/a.rs\n\n/workspace/b.rs";
    let files_output =
        format_line_output(files, std::path::Path::new("/workspace"), "files_with_matches", 1);
    assert_eq!(files_output.matches(".rs").count(), 1);
    assert!(files_output.contains("[Results truncated: showing first 1 results]"));

    let content = "plain unmatched text\n/workspace/src.rs:3:needle";
    let content_output =
        format_line_output(content, std::path::Path::new("/workspace"), "content", 1);
    assert!(content_output.starts_with("plain unmatched text"));
    assert!(content_output.contains("Total: 1 matching lines in 0 files"));
    assert!(content_output.contains("[Results truncated: showing first 1 results]"));
}

#[test]
fn format_grep_output_delegates_to_common_line_formatter() {
    let output = format_grep_output(
        "/workspace/src/lib.rs:2",
        std::path::Path::new("/workspace"),
        "count",
        10,
    );

    assert!(output.contains("src/lib.rs:2"));
    assert!(output.contains("Total: 2 matches in 1 files"));
}

#[test]
fn parse_content_line_and_count_line_report_unparseable_input() {
    assert_eq!(parse_content_line("plain text without line number"), None);
    assert_eq!(parse_count_line("plain text without count"), None);
}

#[test]
fn truncate_utf8_returns_original_when_within_limit() {
    let text = "short";

    assert_eq!(truncate_utf8(text, text.len()), text);
}
