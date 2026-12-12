use super::*;
use crate::{Memory, MemoryCategory, SqliteMemory};
use tempfile::TempDir;

fn default_cfg() -> MemoryConfig {
    MemoryConfig::default()
}

#[test]
fn hygiene_state_path_uses_user_worktree_dir() {
    let tmp = TempDir::new().unwrap();
    let workspace = tmp.path();

    let path = state_path(workspace).unwrap();
    let home = directories::UserDirs::new().unwrap().home_dir().to_path_buf();

    assert!(
        path.starts_with(config_runtime_paths::home_config_dir(home).join("worktree")),
        "state path should stay in the user VibeWindow worktree state directory"
    );
    assert!(path.components().any(|component| component.as_os_str() == "workspaces"));
    assert!(
        !path.starts_with(workspace),
        "state path should not be written inside the project workspace"
    );
}

#[test]
fn archives_old_daily_memory_files() {
    let tmp = TempDir::new().unwrap();
    let workspace = tmp.path();
    let storage = paths::project_data_dir(workspace).unwrap();
    fs::create_dir_all(storage.join("memory")).unwrap();

    let old = (Local::now().date_naive() - Duration::days(10)).format("%Y-%m-%d").to_string();
    let today = Local::now().date_naive().format("%Y-%m-%d").to_string();

    let old_file = storage.join("memory").join(format!("{old}.md"));
    let today_file = storage.join("memory").join(format!("{today}.md"));
    fs::write(&old_file, "old note").unwrap();
    fs::write(&today_file, "fresh note").unwrap();

    run_if_due(&default_cfg(), workspace).unwrap();

    assert!(!old_file.exists(), "old daily file should be archived");
    assert!(
        !workspace.join("state").exists(),
        "hygiene state should not be created inside the project workspace"
    );
    assert!(
        storage.join("memory").join("archive").join(format!("{old}.md")).exists(),
        "old daily file should exist in memory/archive"
    );
    assert!(today_file.exists(), "today file should remain in place");
}

#[test]
fn archives_old_session_files() {
    let tmp = TempDir::new().unwrap();
    let workspace = tmp.path();
    let storage = paths::project_data_dir(workspace).unwrap();
    fs::create_dir_all(storage.join("sessions")).unwrap();

    let old = (Local::now().date_naive() - Duration::days(10)).format("%Y-%m-%d").to_string();
    let old_name = format!("{old}-agent.log");
    let old_file = storage.join("sessions").join(&old_name);
    fs::write(&old_file, "old session").unwrap();

    run_if_due(&default_cfg(), workspace).unwrap();

    assert!(!old_file.exists(), "old session file should be archived");
    assert!(
        storage.join("sessions").join("archive").join(&old_name).exists(),
        "archived session file should exist"
    );
}

#[test]
fn skips_second_run_within_cadence_window() {
    let tmp = TempDir::new().unwrap();
    let workspace = tmp.path();
    let storage = paths::project_data_dir(workspace).unwrap();
    fs::create_dir_all(storage.join("memory")).unwrap();

    let old_a = (Local::now().date_naive() - Duration::days(10)).format("%Y-%m-%d").to_string();
    let file_a = storage.join("memory").join(format!("{old_a}.md"));
    fs::write(&file_a, "first").unwrap();

    run_if_due(&default_cfg(), workspace).unwrap();
    assert!(!file_a.exists(), "first old file should be archived");

    let old_b = (Local::now().date_naive() - Duration::days(9)).format("%Y-%m-%d").to_string();
    let file_b = storage.join("memory").join(format!("{old_b}.md"));
    fs::write(&file_b, "second").unwrap();

    run_if_due(&default_cfg(), workspace).unwrap();
    assert!(file_b.exists(), "second file should remain because run is throttled");
}

#[test]
fn purges_old_memory_archives() {
    let tmp = TempDir::new().unwrap();
    let workspace = tmp.path();
    let storage = paths::project_data_dir(workspace).unwrap();
    let archive_dir = storage.join("memory").join("archive");
    fs::create_dir_all(&archive_dir).unwrap();

    let old = (Local::now().date_naive() - Duration::days(40)).format("%Y-%m-%d").to_string();
    let keep = (Local::now().date_naive() - Duration::days(5)).format("%Y-%m-%d").to_string();

    let old_file = archive_dir.join(format!("{old}.md"));
    let keep_file = archive_dir.join(format!("{keep}.md"));
    fs::write(&old_file, "expired").unwrap();
    fs::write(&keep_file, "recent").unwrap();

    run_if_due(&default_cfg(), workspace).unwrap();

    assert!(!old_file.exists(), "old archived file should be purged");
    assert!(keep_file.exists(), "recent archived file should remain");
}

#[tokio::test]
async fn prunes_only_old_conversation_rows_in_sqlite_backend() {
    let tmp = TempDir::new().unwrap();
    let workspace = tmp.path();

    let storage = paths::project_data_dir(workspace).unwrap();
    let mem: SqliteMemory = SqliteMemory::new(workspace).unwrap();
    mem.store("conv_old", "outdated", MemoryCategory::Conversation, None).await.unwrap();
    mem.store("conv_recent", "current", MemoryCategory::Conversation, None).await.unwrap();
    mem.store("core_keep", "durable", MemoryCategory::Core, None).await.unwrap();
    drop(mem);

    let db_path = storage.join("memory").join("brain.db");
    let conn = Connection::open(&db_path).unwrap();
    let old_cutoff = (Local::now() - Duration::days(60)).to_rfc3339();
    conn.execute(
        "UPDATE memories SET created_at = ?1, updated_at = ?1 \
         WHERE key IN ('conv_old', 'core_keep')",
        params![old_cutoff],
    )
    .unwrap();
    drop(conn);

    assert_eq!(prune_conversation_rows(&storage, 30).unwrap(), 1);

    let mem2: SqliteMemory = SqliteMemory::new(workspace).unwrap();
    let conv_old = mem2.get("conv_old").await.unwrap();
    assert!(conv_old.is_none(), "old conversation rows should be pruned");
    let conv_recent = mem2.get("conv_recent").await.unwrap();
    assert!(conv_recent.is_some(), "recent conversation rows should remain");
    let core_keep = mem2.get("core_keep").await.unwrap();
    assert!(core_keep.is_some(), "old core memory should remain");
}

#[test]
fn prune_conversation_rows_reports_missing_memories_table() {
    let tmp = TempDir::new().unwrap();
    let memory_dir = tmp.path().join("memory");
    fs::create_dir_all(&memory_dir).unwrap();
    let connection = Connection::open(memory_dir.join("brain.db")).unwrap();
    drop(connection);

    let error = prune_conversation_rows(tmp.path(), 30).unwrap_err();

    assert!(error.to_string().contains("memories"));
}

#[test]
fn move_to_archive_handles_nameless_and_missing_sources_conservatively() {
    let tmp = TempDir::new().unwrap();
    let archive_dir = tmp.path().join("archive");
    fs::create_dir_all(&archive_dir).unwrap();

    move_to_archive(Path::new(""), &archive_dir).unwrap();

    let missing = tmp.path().join("missing.log");
    assert!(move_to_archive(&missing, &archive_dir).is_err());
    assert!(!archive_dir.join("missing.log").exists());
}

#[test]
fn date_helpers_reject_ambiguous_and_unicode_prefixes() {
    let leap_day = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();

    assert_eq!(memory_date_from_filename("2024-02-29_.md"), Some(leap_day));
    assert_eq!(memory_date_from_filename("2024-02-29_notes.MD"), None);
    assert_eq!(memory_date_from_filename("2024-02-29.md.backup"), None);
    assert_eq!(date_prefix("2024-02-29"), Some(leap_day));
    assert_eq!(date_prefix("数据2024-02-29-session"), None);
    assert_eq!(split_name("report."), ("report", ""));
    assert_eq!(split_name(".env"), ("", "env"));
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn filesystem_scans_ignore_non_utf8_entries() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let tmp = TempDir::new().unwrap();
    let storage = tmp.path();
    let memory_dir = storage.join("memory");
    let sessions_dir = storage.join("sessions");
    let memory_archive = memory_dir.join("archive");
    let sessions_archive = sessions_dir.join("archive");
    fs::create_dir_all(&memory_archive).unwrap();
    fs::create_dir_all(&sessions_archive).unwrap();

    let invalid_markdown = OsString::from_vec(vec![0xff, b'.', b'm', b'd']);
    let invalid_session = OsString::from_vec(vec![0xff, b'.', b'l', b'o', b'g']);
    let memory_file = memory_dir.join(&invalid_markdown);
    let session_file = sessions_dir.join(&invalid_session);
    let archived_memory_file = memory_archive.join(&invalid_markdown);
    let archived_session_file = sessions_archive.join(&invalid_session);
    for path in [&memory_file, &session_file, &archived_memory_file, &archived_session_file] {
        if let Err(error) = fs::write(path, "keep") {
            if error.raw_os_error() == Some(92) {
                return;
            }
            panic!("non-UTF-8 fixture should be written: {error}");
        }
    }

    assert_eq!(archive_daily_memory_files(storage, 1).unwrap(), 0);
    assert_eq!(archive_session_files(storage, 1).unwrap(), 0);
    assert_eq!(purge_memory_archives(storage, 1).unwrap(), 0);
    assert_eq!(purge_session_archives(storage, 1).unwrap(), 0);
    assert!(memory_file.exists());
    assert!(session_file.exists());
    assert!(archived_memory_file.exists());
    assert!(archived_session_file.exists());
}
