use super::*;
use tool_files::external_directory::{Kind, Options, normalize_path, resolve_full_path};
async fn assert_external_directory(security: &SecurityPolicy, target: Option<&str>, options: Option<Options>) -> Result<(), String> { tool_files::external_directory::assert_external_directory::<host::Host>(security, target, options).await }
use agent_security::{AutonomyLevel, SecurityPolicy};
use std::path::PathBuf;

fn test_policy(workspace: PathBuf) -> SecurityPolicy {
    SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        workspace_dir: workspace,
        ..SecurityPolicy::default()
    }
}

#[test]
fn default_options_enforce_file_checks() {
    let options = Options::default();

    assert!(!options.bypass);
    assert_eq!(options.kind, Kind::File);
}

#[test]
fn relative_paths_are_trimmed_joined_and_normalized() {
    let workspace = PathBuf::from(std::path::MAIN_SEPARATOR_STR).join("workspace");
    let policy = test_policy(workspace.clone());

    let resolved = resolve_full_path(&policy, "  nested/../target.txt  ");

    assert_eq!(normalize_path(&resolved), workspace.join("target.txt"));

    let absolute = PathBuf::from(std::path::MAIN_SEPARATOR_STR).join("external").join("data.txt");
    assert_eq!(resolve_full_path(&policy, &format!("  {}  ", absolute.display())), absolute);
}

#[tokio::test]
async fn empty_target_is_ok() {
    let policy = test_policy(std::env::temp_dir());
    assert!(assert_external_directory(&policy, None, None).await.is_ok());
    assert!(assert_external_directory(&policy, Some(""), None).await.is_ok());
    assert!(assert_external_directory(&policy, Some("   "), None).await.is_ok());
}

#[tokio::test]
async fn bypass_skips_checks() {
    let policy = test_policy(std::env::temp_dir());
    let options = Options { bypass: true, kind: Kind::Directory };
    assert!(
        assert_external_directory(&policy, Some("/tmp/somewhere"), Some(options)).await.is_ok()
    );
}

#[tokio::test]
async fn workspace_relative_path_is_allowed() {
    let root = tempfile::TempDir::new().unwrap();
    let policy = test_policy(root.path().to_path_buf());
    assert!(assert_external_directory(&policy, Some("nested/dir"), None).await.is_ok());
}

#[tokio::test]
async fn outside_workspace_is_denied_without_allowlist() {
    let root = tempfile::TempDir::new().unwrap();
    let policy = test_policy(root.path().to_path_buf());

    let outside = root.path().parent().unwrap().join("external_dir_for_test");

    let err = assert_external_directory(
        &policy,
        Some(outside.to_string_lossy().as_ref()),
        Some(Options { bypass: false, kind: Kind::Directory }),
    )
    .await
    .unwrap_err();

    assert!(err.contains("workspace allowlist") || err.contains("allowed_roots"));
}

#[tokio::test]
async fn outside_file_denial_reports_parent_directory() {
    let root = tempfile::TempDir::new().unwrap();
    let policy = test_policy(root.path().to_path_buf());
    let outside_parent = root.path().parent().unwrap().join("external_file_parent");
    let outside_file = outside_parent.join("secret.txt");

    let err = assert_external_directory(
        &policy,
        Some(outside_file.to_string_lossy().as_ref()),
        Some(Options { bypass: false, kind: Kind::File }),
    )
    .await
    .unwrap_err();

    assert!(err.contains(outside_parent.to_string_lossy().as_ref()));
    assert!(!err.contains("secret.txt"));
}

#[tokio::test]
async fn outside_file_denial_reports_original_path_when_parent_is_missing() {
    let root = tempfile::TempDir::new().unwrap();
    let policy = test_policy(root.path().to_path_buf());
    let filesystem_root = PathBuf::from(std::path::MAIN_SEPARATOR_STR);

    let err = assert_external_directory(
        &policy,
        Some(filesystem_root.to_string_lossy().as_ref()),
        Some(Options { bypass: false, kind: Kind::File }),
    )
    .await
    .unwrap_err();

    assert!(err.contains(filesystem_root.to_string_lossy().as_ref()));
}

#[tokio::test]
async fn allowed_roots_path_is_allowed() {
    let root = tempfile::TempDir::new().unwrap();

    let allowed = tempfile::TempDir::new().unwrap();

    let policy = SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        workspace_dir: root.path().to_path_buf(),
        allowed_roots: vec![allowed.path().to_path_buf()],
        ..SecurityPolicy::default()
    };

    assert!(
        assert_external_directory(
            &policy,
            Some(allowed.path().to_string_lossy().as_ref()),
            Some(Options { bypass: false, kind: Kind::Directory }),
        )
        .await
        .is_ok()
    );
}

#[tokio::test]
async fn tool_output_directory_is_allowed_outside_workspace() {
    let root = tempfile::TempDir::new().unwrap();
    let policy = test_policy(root.path().to_path_buf());
    let tool_output_file =
        agent_paths::paths().data.join("tool-output").join("result.txt");

    assert!(
        assert_external_directory(
            &policy,
            Some(tool_output_file.to_string_lossy().as_ref()),
            Some(Options { bypass: false, kind: Kind::File }),
        )
        .await
        .is_ok()
    );
}
