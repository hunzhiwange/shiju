use super::super::*;
use tempfile::TempDir;

#[test]
fn backup_creates_timestamped_directory() {
    let tmp = TempDir::new().unwrap();

    let mem_dir = tmp.path().join("memory");
    std::fs::create_dir_all(&mem_dir).unwrap();

    let db_path = mem_dir.join("brain.db");
    std::fs::write(&db_path, "fake db content").unwrap();

    let result = backup_target_memory(tmp.path()).unwrap();
    assert!(result.is_some(), "backup should be created when files exist");

    let backup_dir = result.unwrap();
    assert!(backup_dir.exists());
    assert!(
        backup_dir.to_string_lossy().contains("openclaw-"),
        "backup dir must contain openclaw- prefix"
    );
}

#[test]
fn backup_returns_none_when_no_files() {
    let tmp = TempDir::new().unwrap();

    let result = backup_target_memory(tmp.path()).unwrap();
    assert!(result.is_none(), "backup should return None when no files to backup");
}
