use std::collections::HashSet;
use std::fs;
#[cfg(unix)]
use std::fs::OpenOptions;
#[cfg(unix)]
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use rusqlite::{Connection, TransactionBehavior};

use super::config::DatabaseProvider;
use super::{
    GlobalDatabase, absolute_config_path, current_test_global_database_home, move_legacy_database,
    remove_if_exists, run_isolated, run_sync_database,
};

#[tokio::test]
async fn run_isolated_returns_worker_value_from_named_database_thread() -> Result<()> {
    let (thread_name, has_tokio_runtime) = run_isolated(|| {
        (
            std::thread::current().name().map(str::to_owned),
            tokio::runtime::Handle::try_current().is_ok(),
        )
    })
    .await?;

    assert_eq!(thread_name.as_deref(), Some("vibewindow-database"));
    assert!(!has_tokio_runtime);
    Ok(())
}

#[tokio::test]
async fn run_isolated_reports_worker_termination_before_result() {
    let error = run_isolated::<()>(|| panic!("intentional isolated worker failure"))
        .await
        .expect_err("worker termination must be reported");

    assert!(error.to_string().contains("terminated before returning"));
}

#[tokio::test]
async fn for_home_uses_thread_local_test_home_inside_isolated_worker() -> Result<()> {
    let build_home = option_env!("HOME").context("test build HOME must be available")?;
    let expected = config_runtime_paths::global_database_path(current_test_global_database_home());

    let direct = GlobalDatabase::for_home(Path::new(build_home))?;
    let isolated = run_isolated(move || {
        Ok::<_, anyhow::Error>(
            GlobalDatabase::for_home(Path::new(build_home))?.path().to_path_buf(),
        )
    })
    .await??;

    assert_eq!(direct.path(), expected);
    assert_eq!(isolated, expected);
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn run_sync_database_leaves_multithread_tokio_runtime_before_running_operation() -> Result<()>
{
    run_sync_database(|| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .context("build nested test runtime")?;
        runtime.block_on(async { Ok::<(), anyhow::Error>(()) })
    })?;
    Ok(())
}

#[tokio::test]
async fn run_sync_database_uses_an_isolated_thread_for_current_thread_tokio_runtime() -> Result<()>
{
    let has_tokio_runtime =
        run_sync_database(|| Ok(tokio::runtime::Handle::try_current().is_ok()))?;

    assert!(!has_tokio_runtime);
    Ok(())
}

#[test]
fn global_database_path_helpers_handle_relative_and_missing_paths() -> Result<()> {
    let relative = Path::new("database/config.json");
    assert_eq!(absolute_config_path(relative)?, std::env::current_dir()?.join(relative));

    let temp_dir = tempfile::tempdir()?;
    let missing = temp_dir.path().join("missing.sqlite3");
    remove_if_exists(&missing)?;
    assert!(!missing.exists());

    let error = GlobalDatabase::new(PathBuf::new()).expect_err("empty path must be rejected");
    assert_eq!(error.to_string(), "global database path must name a file");
    Ok(())
}

#[test]
fn global_database_reports_directory_creation_context() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let blocked_parent = temp_dir.path().join("not-a-directory");
    fs::write(&blocked_parent, b"file blocks directory creation")?;

    let error = GlobalDatabase::new(blocked_parent.join("database.sqlite3"))
        .expect_err("file parent must block database directory creation");

    assert!(format!("{error:#}").contains("create global database directory"));
    Ok(())
}

#[test]
fn sqlite_backend_rejects_postgres_only_accessors_and_pool_comparisons() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let database = GlobalDatabase::new(temp_dir.path().join("database.sqlite3"))?;

    assert!(database.initialize_postgres_schema(|_| unreachable!()).is_err());
    assert!(database.postgres_pool_settings().is_err());
    assert!(!database.shares_postgres_pool_with(&database));
    Ok(())
}

#[test]
fn sqlite_connect_reports_pragma_failure_for_invalid_database_file() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let path = temp_dir.path().join("database.sqlite3");
    let database = GlobalDatabase::new(&path)?;
    fs::write(&path, b"not a sqlite database")?;

    let error = database.connect_sqlite().expect_err("invalid SQLite file must fail pragmas");

    assert!(format!("{error:#}").contains("file is not a database"));
    Ok(())
}

#[test]
fn sqlite_schema_initialization_reports_lock_context() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let path = temp_dir.path().join("database.sqlite3");
    let database = GlobalDatabase::new(&path)?;
    fs::create_dir(path.with_extension("lock"))?;

    let error = database
        .initialize_schema(|_| unreachable!())
        .expect_err("directory at lock path must fail schema initialization");

    assert!(format!("{error:#}").contains("lock SQLite global database schema"));
    Ok(())
}

#[test]
fn sqlite_schema_and_transactions_commit_and_roll_back_expected_changes() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let database = GlobalDatabase::new(temp_dir.path().join("database.sqlite3"))?;

    database.initialize_schema(|connection| {
        connection.execute_batch("CREATE TABLE fixture (value TEXT NOT NULL);")?;
        Ok(())
    })?;

    let committed = database.with_transaction(TransactionBehavior::Immediate, |transaction| {
        transaction.execute("INSERT INTO fixture VALUES (?1)", ["committed"])?;
        Ok("ok")
    })?;
    assert_eq!(committed, "ok");

    let error = database
        .with_transaction(TransactionBehavior::Immediate, |transaction| -> Result<()> {
            transaction.execute("INSERT INTO fixture VALUES (?1)", ["rolled-back"])?;
            anyhow::bail!("stop before commit")
        })
        .expect_err("operation errors must leave the transaction uncommitted");
    assert_eq!(error.to_string(), "stop before commit");

    let values = database
        .connect()?
        .prepare("SELECT value FROM fixture ORDER BY value")?
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    assert_eq!(values, vec!["committed"]);
    Ok(())
}

#[test]
fn move_legacy_database_reports_disappeared_source_without_creating_target() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let source = temp_dir.path().join("legacy.sqlite3");
    let target = temp_dir.path().join("database/vibe-window.sqlite3");

    let error = move_legacy_database(&source, &target).expect_err("missing source must fail");

    assert!(error.to_string().contains("disappeared"));
    assert!(!target.exists());
    Ok(())
}

#[test]
fn move_legacy_database_treats_missing_source_as_done_when_target_exists() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let source = temp_dir.path().join("legacy.sqlite3");
    let target = temp_dir.path().join("database/vibe-window.sqlite3");
    fs::create_dir_all(target.parent().expect("target parent"))?;
    fs::write(&target, b"already migrated")?;

    move_legacy_database(&source, &target)?;

    assert!(!source.with_extension("lock").exists());
    assert_eq!(fs::read(&target)?, b"already migrated");
    Ok(())
}

#[test]
fn remove_if_exists_reports_non_file_removal_context() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let directory = temp_dir.path().join("not-a-file");
    fs::create_dir(&directory)?;

    let error = remove_if_exists(&directory).expect_err("directory removal must fail");

    assert!(format!("{error:#}").contains("remove migrated source"));
    Ok(())
}

#[test]
fn global_database_pins_one_backend_without_cross_backend_access_or_hot_switch() -> Result<()> {
    let home = tempfile::tempdir()?;
    let sqlite_path = config_runtime_paths::global_database_path(home.path());
    let database = GlobalDatabase::for_home_with_environment(home.path(), |_| {
        panic!("default SQLite startup must not read the PostgreSQL URL")
    })?;
    database
        .connect_sqlite()?
        .execute_batch("CREATE TABLE backend_marker (value TEXT NOT NULL);")?;

    assert_eq!(database.provider(), DatabaseProvider::Sqlite);
    assert_eq!(database.sqlite_path()?, sqlite_path);
    assert!(database.connect_postgres().is_err());

    let config_path = config_runtime_paths::global_database_config_path(home.path());
    fs::write(&config_path, r#"{"provider":"postgres","schema":"changed_after_start"}"#)?;

    assert_eq!(database.provider(), DatabaseProvider::Sqlite);
    assert_eq!(database.clone().provider(), DatabaseProvider::Sqlite);
    assert!(database.connect_sqlite().is_ok());
    assert!(database.connect_postgres().is_err());

    let reopened = GlobalDatabase::for_home_with_environment(home.path(), |_| {
        panic!("process-pinned SQLite backend must not reload PostgreSQL configuration")
    })?;
    assert_eq!(reopened.provider(), DatabaseProvider::Sqlite);
    assert_eq!(reopened.sqlite_path()?, sqlite_path);
    assert!(reopened.connect_postgres().is_err());

    let postgres_home = tempfile::tempdir()?;
    let postgres_config_path =
        config_runtime_paths::global_database_config_path(postgres_home.path());
    fs::create_dir_all(postgres_config_path.parent().expect("database config parent"))?;
    fs::write(postgres_config_path, r#"{"provider":"postgres","schema":"invalid_tls_test"}"#)?;
    let secret_url = "postgres://secret-user:secret-password@localhost/database?sslmode=prefer";
    let error = GlobalDatabase::for_home_with_environment(postgres_home.path(), |_| {
        Some(secret_url.to_string())
    })
    .expect_err("unsupported TLS policy must fail before any PostgreSQL connection");
    let message = format!("{error:#}");
    assert!(message.contains("sslmode"));
    assert!(!message.contains(secret_url));
    assert!(!message.contains("secret-user"));
    assert!(!message.contains("secret-password"));
    assert!(sqlite_path.exists(), "PostgreSQL selection must not mutate the SQLite database");

    Ok(())
}

#[test]
fn global_database_for_home_moves_previous_shared_database_filename_once() -> Result<()> {
    let home = tempfile::tempdir()?;
    let previous_path = previous_shared_database_path(home.path());
    drop(create_legacy_database(&previous_path, "preserved")?);

    let database = GlobalDatabase::for_home(home.path())?;

    assert_eq!(database.path(), config_runtime_paths::global_database_path(home.path()));
    assert!(!previous_path.exists());
    assert!(!previous_path.with_extension("sqlite3-wal").exists());
    assert!(!previous_path.with_extension("sqlite3-shm").exists());
    assert!(!previous_path.with_extension("lock").exists());
    assert_eq!(read_marker(database.path())?, "preserved");
    Ok(())
}

#[test]
fn global_database_for_home_moves_legacy_scheduler_database_once() -> Result<()> {
    let home = tempfile::tempdir()?;
    let legacy_path = legacy_database_path(home.path());
    drop(create_legacy_database(&legacy_path, "preserved")?);

    let first = GlobalDatabase::for_home(home.path())?;

    let target_path = config_runtime_paths::global_database_path(home.path());
    assert_eq!(first.path(), target_path);
    assert!(!legacy_path.exists());
    assert!(!legacy_path.with_extension("sqlite3-wal").exists());
    assert!(!legacy_path.with_extension("sqlite3-shm").exists());
    assert!(!legacy_path.with_extension("lock").exists());
    assert_eq!(read_marker(first.path())?, "preserved");

    let second = GlobalDatabase::for_home(home.path())?;
    assert_eq!(second.path(), first.path());
    assert_eq!(read_marker(second.path())?, "preserved");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let database_dir = target_path.parent().expect("global database parent");
        assert_eq!(fs::metadata(database_dir)?.permissions().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(&target_path)?.permissions().mode() & 0o777, 0o600);
    }

    Ok(())
}

#[test]
fn global_database_for_home_rejects_two_legacy_source_paths() -> Result<()> {
    let home = tempfile::tempdir()?;
    let previous_path = previous_shared_database_path(home.path());
    let legacy_path = legacy_database_path(home.path());
    drop(create_legacy_database(&previous_path, "previous")?);
    drop(create_legacy_database(&legacy_path, "legacy")?);

    let error = GlobalDatabase::for_home(home.path()).expect_err("ambiguous sources must fail");
    let message = error.to_string();

    assert!(message.contains("both source paths"));
    assert_eq!(read_marker(&previous_path)?, "previous");
    assert_eq!(read_marker(&legacy_path)?, "legacy");
    assert!(!config_runtime_paths::global_database_path(home.path()).exists());
    Ok(())
}

#[test]
fn global_database_for_home_ignores_legacy_workflow_databases() -> Result<()> {
    let home = tempfile::tempdir()?;
    let lifecycle_path =
        config_runtime_paths::home_config_dir(home.path()).join("task-lifecycle/workflows.sqlite");
    let saved_workflow_path = home.path().join("workflow/workflows.sqlite");
    drop(create_legacy_database(&lifecycle_path, "lifecycle")?);
    drop(create_legacy_database(&saved_workflow_path, "saved-workflow")?);

    let database = GlobalDatabase::for_home(home.path())?;
    let connection = database.connect()?;

    assert_eq!(database.path(), config_runtime_paths::global_database_path(home.path()));
    assert_eq!(read_marker(&lifecycle_path)?, "lifecycle");
    assert_eq!(read_marker(&saved_workflow_path)?, "saved-workflow");
    assert_eq!(
        connection.query_row(
            "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table' AND name = 'migration_fixture'",
            [],
            |row| row.get::<_, i64>(0),
        )?,
        0
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn global_database_for_home_checkpoints_wal_before_move() -> Result<()> {
    let home = tempfile::tempdir()?;
    let legacy_path = legacy_database_path(home.path());
    let legacy_connection = create_legacy_database(&legacy_path, "from-wal")?;
    let legacy_wal_path = legacy_path.with_extension("sqlite3-wal");
    assert!(legacy_wal_path.exists(), "fixture must contain a real WAL sidecar");

    let database = GlobalDatabase::for_home(home.path())?;
    drop(legacy_connection);

    assert_eq!(read_marker(database.path())?, "from-wal");
    assert!(!legacy_path.exists());
    assert!(!legacy_wal_path.exists());
    assert!(!legacy_path.with_extension("sqlite3-shm").exists());
    Ok(())
}

#[test]
fn global_database_path_cutover_rejects_conflicting_source_and_target() -> Result<()> {
    let home = tempfile::tempdir()?;
    let legacy_path = legacy_database_path(home.path());
    drop(create_legacy_database(&legacy_path, "legacy")?);
    let target_path = config_runtime_paths::global_database_path(home.path());
    drop(create_legacy_database(&target_path, "target")?);

    let error = GlobalDatabase::for_home(home.path()).expect_err("path conflict must fail");

    assert!(error.to_string().contains("both"));
    assert_eq!(read_marker(&legacy_path)?, "legacy");
    assert_eq!(read_marker(&target_path)?, "target");
    Ok(())
}

#[test]
fn move_legacy_database_rejects_existing_target_after_lock_acquire() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let source = temp_dir.path().join("legacy.sqlite3");
    let target = temp_dir.path().join("database/vibe-window.sqlite3");
    drop(create_legacy_database(&source, "legacy")?);
    drop(create_legacy_database(&target, "target")?);

    let error = move_legacy_database(&source, &target).expect_err("target conflict must fail");

    assert!(error.to_string().contains("both source and target exist"));
    assert_eq!(read_marker(&source)?, "legacy");
    assert_eq!(read_marker(&target)?, "target");
    assert!(source.with_extension("lock").exists());
    Ok(())
}

#[test]
fn move_legacy_database_reports_target_directory_creation_context() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let source = temp_dir.path().join("legacy.sqlite3");
    let blocked_parent = temp_dir.path().join("blocked-parent");
    let target = blocked_parent.join("vibe-window.sqlite3");
    drop(create_legacy_database(&source, "legacy")?);
    fs::write(&blocked_parent, b"file blocks target directory")?;

    let error = move_legacy_database(&source, &target)
        .expect_err("blocked target directory must fail migration");

    assert!(format!("{error:#}").contains("create global database directory"));
    assert_eq!(read_marker(&source)?, "legacy");
    Ok(())
}

#[cfg(unix)]
#[test]
fn move_legacy_database_rejects_active_write_connection() -> Result<()> {
    let home = tempfile::tempdir()?;
    let source = legacy_database_path(home.path());
    let target = config_runtime_paths::global_database_path(home.path());
    let connection = create_legacy_database(&source, "busy")?;
    connection.execute_batch(
        "BEGIN IMMEDIATE;
         INSERT INTO migration_fixture VALUES ('uncheckpointed');",
    )?;

    let error =
        move_legacy_database(&source, &target).expect_err("active writer must block checkpoint");

    assert!(format!("{error:#}").contains("active write connection"));
    assert_eq!(read_marker(&source)?, "busy");
    Ok(())
}

#[test]
fn drop_postgres_schema_for_test_at_url_rejects_non_test_schema_before_connecting() {
    let error = GlobalDatabase::drop_postgres_schema_for_test_at_url(
        "postgres://postgres:postgres@localhost:1/database?sslmode=disable",
        "vibewindow",
    )
    .expect_err("non-test schema must be rejected before a connection is attempted");

    assert!(error.to_string().contains("vw_test_"));
}

#[test]
fn drop_postgres_schema_for_test_at_url_drops_existing_test_schema_when_configured() -> Result<()> {
    let database_url = match std::env::var("VIBEWINDOW_TEST_POSTGRES_URL") {
        Ok(database_url) => database_url,
        Err(_) => {
            eprintln!(
                "skipping PostgreSQL schema drop coverage: VIBEWINDOW_TEST_POSTGRES_URL is not configured"
            );
            return Ok(());
        }
    };
    let schema = format!("vw_test_{}", uuid::Uuid::new_v4().simple());
    let quoted_schema = super::postgres::quoted_identifier(&schema)?;
    let mut client = ::postgres::Client::connect(&database_url, ::postgres::NoTls)?;
    client.batch_execute(&format!("CREATE SCHEMA {quoted_schema}"))?;

    GlobalDatabase::drop_postgres_schema_for_test_at_url(&database_url, &schema)?;

    let exists: bool =
        client.query_one("SELECT to_regnamespace($1) IS NOT NULL", &[&schema])?.get(0);
    assert!(!exists);
    Ok(())
}

#[test]
fn global_database_path_cutover_preserves_invalid_source() -> Result<()> {
    let home = tempfile::tempdir()?;
    let legacy_path = legacy_database_path(home.path());
    fs::create_dir_all(legacy_path.parent().expect("legacy database parent"))?;
    fs::write(&legacy_path, b"not a sqlite database")?;

    let error = GlobalDatabase::for_home(home.path()).expect_err("invalid source must fail");

    assert!(error.to_string().contains("integrity"));
    assert_eq!(fs::read(&legacy_path)?, b"not a sqlite database");
    assert!(!config_runtime_paths::global_database_path(home.path()).exists());
    Ok(())
}

#[cfg(unix)]
#[test]
fn global_database_path_cutover_preserves_locked_source() -> Result<()> {
    let home = tempfile::tempdir()?;
    let legacy_path = legacy_database_path(home.path());
    drop(create_legacy_database(&legacy_path, "locked")?);
    let lock_path = legacy_path.with_extension("lock");
    let lock_file = OpenOptions::new().read(true).write(true).open(&lock_path)?;
    let lock_result = unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    assert_eq!(lock_result, 0);

    let error = GlobalDatabase::for_home(home.path()).expect_err("locked source must fail");

    assert!(error.to_string().contains("lock"));
    assert_eq!(read_marker(&legacy_path)?, "locked");
    assert!(!config_runtime_paths::global_database_path(home.path()).exists());
    Ok(())
}

#[test]
fn initialize_sqlite_schema_once_runs_once_per_key_skips_lock_on_hit_and_retries_after_error()
-> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let path = temp_dir.path().join("database.sqlite3");
    let database = GlobalDatabase::new(&path)?;

    let alpha_runs = AtomicUsize::new(0);
    database.initialize_sqlite_schema_once("schema_alpha", |connection| {
        alpha_runs.fetch_add(1, Ordering::SeqCst);
        connection.execute_batch("CREATE TABLE IF NOT EXISTS alpha (id INTEGER PRIMARY KEY);")?;
        Ok(())
    })?;
    database.initialize_sqlite_schema_once("schema_alpha", |_| {
        alpha_runs.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })?;
    assert_eq!(alpha_runs.load(Ordering::SeqCst), 1);

    let lock_path = path.with_extension("lock");
    remove_if_exists(&lock_path)?;
    fs::create_dir(&lock_path)?;

    database.initialize_sqlite_schema_once("schema_alpha", |_| {
        alpha_runs.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })?;
    drop(database);

    let reopened = GlobalDatabase::new(&path)?;
    reopened.initialize_sqlite_schema_once("schema_alpha", |_| {
        alpha_runs.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })?;
    assert_eq!(alpha_runs.load(Ordering::SeqCst), 1);

    fs::remove_dir(&lock_path)?;

    let beta_runs = AtomicUsize::new(0);
    reopened.initialize_sqlite_schema_once("schema_beta", |connection| {
        beta_runs.fetch_add(1, Ordering::SeqCst);
        connection.execute_batch("CREATE TABLE IF NOT EXISTS beta (id INTEGER PRIMARY KEY);")?;
        Ok(())
    })?;
    reopened.initialize_sqlite_schema_once("schema_beta", |_| {
        beta_runs.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })?;
    assert_eq!(beta_runs.load(Ordering::SeqCst), 1);

    let retry_runs = AtomicUsize::new(0);
    let error = reopened
        .initialize_sqlite_schema_once("schema_retry", |_| {
            retry_runs.fetch_add(1, Ordering::SeqCst);
            anyhow::bail!("transient schema failure")
        })
        .expect_err("failed initialization must propagate error");
    assert!(error.to_string().contains("transient schema failure"));
    assert_eq!(retry_runs.load(Ordering::SeqCst), 1);

    reopened.initialize_sqlite_schema_once("schema_retry", |connection| {
        retry_runs.fetch_add(1, Ordering::SeqCst);
        connection.execute_batch("CREATE TABLE IF NOT EXISTS gamma (id INTEGER PRIMARY KEY);")?;
        Ok(())
    })?;
    reopened.initialize_sqlite_schema_once("schema_retry", |_| {
        retry_runs.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })?;
    assert_eq!(retry_runs.load(Ordering::SeqCst), 2);

    fs::remove_file(&path)?;
    remove_if_exists(&path.with_extension("sqlite3-wal"))?;
    remove_if_exists(&path.with_extension("sqlite3-shm"))?;

    reopened.initialize_sqlite_schema_once("schema_alpha", |connection| {
        alpha_runs.fetch_add(1, Ordering::SeqCst);
        connection.execute_batch("CREATE TABLE IF NOT EXISTS alpha (id INTEGER PRIMARY KEY);")?;
        Ok(())
    })?;
    assert_eq!(alpha_runs.load(Ordering::SeqCst), 2);
    Ok(())
}

#[test]
fn with_sqlite_connection_and_transaction_reuse_pooled_connection_and_apply_pragmas() -> Result<()>
{
    let temp_dir = tempfile::tempdir()?;
    let path = temp_dir.path().join("pooled.sqlite3");
    let database = GlobalDatabase::new(&path)?;
    let second_handle = GlobalDatabase::new(&path)?;
    assert!(database.shares_sqlite_pool_with(&second_handle));

    database.initialize_sqlite_schema_once("pooled_items", |connection| {
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS pooled_items (id INTEGER PRIMARY KEY, label TEXT NOT NULL);",
        )?;
        Ok(())
    })?;

    database.with_sqlite_connection(|connection| {
        let busy_timeout: i64 =
            connection.pragma_query_value(None, "busy_timeout", |r| r.get(0))?;
        let journal_mode: String =
            connection.pragma_query_value(None, "journal_mode", |r| r.get(0))?;
        let synchronous: i64 = connection.pragma_query_value(None, "synchronous", |r| r.get(0))?;
        let foreign_keys: i64 =
            connection.pragma_query_value(None, "foreign_keys", |r| r.get(0))?;
        let temp_store: i64 = connection.pragma_query_value(None, "temp_store", |r| r.get(0))?;
        let cache_size: i64 = connection.pragma_query_value(None, "cache_size", |r| r.get(0))?;

        assert_eq!(busy_timeout, 5000);
        assert_eq!(journal_mode.to_ascii_lowercase(), "wal");
        assert_eq!(synchronous, 1);
        assert_eq!(foreign_keys, 1);
        assert_eq!(temp_store, 2);
        assert_eq!(cache_size, -8000);

        connection.execute_batch(
            "CREATE TEMP TABLE pool_reuse_probe (token TEXT NOT NULL);
             INSERT INTO pool_reuse_probe VALUES ('reused-connection');",
        )?;
        let mut statement = connection.prepare_cached("SELECT token FROM pool_reuse_probe")?;
        let token: String = statement.query_row([], |row| row.get(0))?;
        assert_eq!(token, "reused-connection");
        Ok(())
    })?;

    let seen_via_second_handle = second_handle.with_sqlite_connection(|connection| {
        let mut statement = connection.prepare_cached("SELECT token FROM pool_reuse_probe")?;
        Ok(statement.query_row([], |row| row.get::<_, String>(0))?)
    })?;
    assert_eq!(seen_via_second_handle, "reused-connection");

    let seen_via_transaction =
        database.with_sqlite_transaction(TransactionBehavior::Immediate, |transaction| {
            let token: String =
                transaction
                    .query_row("SELECT token FROM pool_reuse_probe", [], |row| row.get(0))?;
            transaction.execute("INSERT INTO pooled_items (label) VALUES (?1)", ["tx-item"])?;
            Ok(token)
        })?;
    assert_eq!(seen_via_transaction, "reused-connection");

    database.with_sqlite_connection(|connection| {
        connection.execute_batch("BEGIN IMMEDIATE;")?;
        Ok(())
    })?;

    let has_probe_after_dirty_eviction = database.with_sqlite_connection(|connection| {
        assert!(connection.is_autocommit());
        let count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM sqlite_temp_master WHERE type = 'table' AND name = 'pool_reuse_probe'",
            [],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    })?;
    assert!(
        !has_probe_after_dirty_eviction,
        "connection left inside uncommitted transaction must be discarded instead of recycled"
    );

    let worker_count = 8usize;
    let inserts_per_worker = 10usize;
    let shared_db = Arc::new(database);
    let mut handles = Vec::with_capacity(worker_count);
    for worker in 0..worker_count {
        let db = Arc::clone(&shared_db);
        handles.push(std::thread::spawn(move || -> Result<()> {
            for idx in 0..inserts_per_worker {
                let label = format!("w{worker}-{idx}");
                db.with_sqlite_transaction(TransactionBehavior::Immediate, |tx| {
                    let mut stmt =
                        tx.prepare_cached("INSERT INTO pooled_items (label) VALUES (?1)")?;
                    stmt.execute([&label])?;
                    Ok(())
                })?;
                let _: i64 = db.with_sqlite_connection(|conn| {
                    let mut stmt = conn.prepare_cached("SELECT COUNT(*) FROM pooled_items")?;
                    Ok(stmt.query_row([], |row| row.get(0))?)
                })?;
            }
            Ok(())
        }));
    }
    for handle in handles {
        handle.join().expect("worker thread must not panic")?;
    }

    let total_rows = shared_db.with_sqlite_connection(|conn| {
        Ok(conn.query_row("SELECT COUNT(*) FROM pooled_items", [], |row| row.get::<_, i64>(0))?)
    })?;
    assert_eq!(total_rows, 1 + (worker_count * inserts_per_worker) as i64);
    Ok(())
}

#[tokio::test]
async fn run_isolated_reuses_worker_threads_and_preserves_test_home_isolation() -> Result<()> {
    let mut thread_ids = HashSet::new();
    for _ in 0..16 {
        let (thread_id, thread_name, has_tokio) = run_isolated(|| {
            (
                std::thread::current().id(),
                std::thread::current().name().map(str::to_owned),
                tokio::runtime::Handle::try_current().is_ok(),
            )
        })
        .await?;
        assert_eq!(thread_name.as_deref(), Some("vibewindow-database"));
        assert!(!has_tokio);
        thread_ids.insert(thread_id);
    }
    assert!(
        thread_ids.len() < 16,
        "sequential run_isolated calls must reuse pooled worker threads, got {} unique threads",
        thread_ids.len()
    );

    let build_home = option_env!("HOME").context("test build HOME must be available")?;
    let mut handles = Vec::new();
    for _ in 0..2 {
        let build_home = build_home.to_string();
        handles.push(std::thread::spawn(move || -> Result<(PathBuf, PathBuf)> {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
            let expected =
                config_runtime_paths::global_database_path(current_test_global_database_home());
            runtime.block_on(async move {
                let _ = run_isolated::<()>(|| panic!("test context cleanup after panic")).await;
                let observed = run_isolated(move || {
                    Ok::<_, anyhow::Error>(
                        GlobalDatabase::for_home(Path::new(&build_home))?.path().to_path_buf(),
                    )
                })
                .await??;
                Ok((expected, observed))
            })
        }));
    }

    let first = handles.remove(0).join().expect("first isolation thread")?;
    let second = handles.remove(0).join().expect("second isolation thread")?;
    assert_eq!(first.0, first.1);
    assert_eq!(second.0, second.1);
    assert_ne!(first.0, second.0);
    Ok(())
}

#[tokio::test]
async fn for_home_cache_hit_returns_shared_backend_without_reloading_config() -> Result<()> {
    let home = tempfile::tempdir()?;
    let first = GlobalDatabase::for_home(home.path())?;

    let config_path = config_runtime_paths::global_database_config_path(home.path());
    fs::create_dir_all(config_path.parent().expect("database config parent"))?;
    fs::write(&config_path, "{invalid json that would fail if reloaded")?;

    let second = GlobalDatabase::for_home(home.path())?;

    assert!(first.shares_backend_with(&second));
    assert!(first.shares_sqlite_pool_with(&second));
    assert_eq!(first.path(), second.path());
    Ok(())
}

#[tokio::test]
async fn run_sync_database_supports_borrowed_data_and_recovers_from_panic_in_tokio() -> Result<()> {
    let borrowed = String::from("scoped-borrow");
    let (value, has_tokio) = run_sync_database(|| {
        Ok((borrowed.as_str().to_string(), tokio::runtime::Handle::try_current().is_ok()))
    })?;
    assert_eq!(value, "scoped-borrow");
    assert!(!has_tokio);

    let error = run_sync_database::<()>(|| panic!("intentional sync database panic"))
        .expect_err("panic in run_sync_database must return error");
    assert!(error.to_string().contains("panicked"));

    let recovered = run_sync_database(|| Ok(borrowed.len()))?;
    assert_eq!(recovered, "scoped-borrow".len());
    Ok(())
}

#[test]
fn perf_guardrails_concurrent_multi_domain_reads_zero_write_lock_and_single_schema_init()
-> Result<()> {
    use std::sync::Barrier;

    const SCHEMA_KEYS: [&str; 4] = [
        "perf_guardrail_agent_config",
        "perf_guardrail_session_store",
        "perf_guardrail_agent_knowledge",
        "perf_guardrail_app_usage",
    ];
    const INIT_THREADS: usize = 12;
    const READER_THREADS: usize = 12;
    const READ_ROUNDS: usize = 25;

    let temp_dir = tempfile::tempdir()?;
    let path = temp_dir.path().join("guardrails.sqlite3");
    let database = GlobalDatabase::new(&path)?;

    let init_counts = Arc::new([
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
        AtomicUsize::new(0),
    ]);
    let init_barrier = Arc::new(Barrier::new(INIT_THREADS));
    let mut init_handles = Vec::with_capacity(INIT_THREADS);
    for _ in 0..INIT_THREADS {
        let path = path.clone();
        let root_db = database.clone();
        let counts = Arc::clone(&init_counts);
        let barrier = Arc::clone(&init_barrier);
        init_handles.push(std::thread::spawn(move || -> Result<()> {
            let handle = GlobalDatabase::new(&path)?;
            assert!(
                root_db.shares_sqlite_pool_with(&handle),
                "concurrent handles for the same canonical path must share one SQLite pool"
            );
            barrier.wait();
            handle.initialize_sqlite_schema_once(SCHEMA_KEYS[0], |conn| {
                counts[0].fetch_add(1, Ordering::SeqCst);
                conn.execute_batch(
                    "CREATE TABLE IF NOT EXISTS guardrail_agent_config (k TEXT PRIMARY KEY, v TEXT NOT NULL);",
                )?;
                Ok(())
            })?;
            handle.initialize_sqlite_schema_once(SCHEMA_KEYS[1], |conn| {
                counts[1].fetch_add(1, Ordering::SeqCst);
                conn.execute_batch(
                    "CREATE TABLE IF NOT EXISTS guardrail_session_store (id TEXT PRIMARY KEY, title TEXT NOT NULL);",
                )?;
                Ok(())
            })?;
            handle.initialize_sqlite_schema_once(SCHEMA_KEYS[2], |conn| {
                counts[2].fetch_add(1, Ordering::SeqCst);
                conn.execute_batch(
                    "CREATE TABLE IF NOT EXISTS guardrail_agent_knowledge (doc_id TEXT PRIMARY KEY, norm REAL NOT NULL);",
                )?;
                Ok(())
            })?;
            handle.initialize_sqlite_schema_once(SCHEMA_KEYS[3], |conn| {
                counts[3].fetch_add(1, Ordering::SeqCst);
                conn.execute_batch(
                    "CREATE TABLE IF NOT EXISTS guardrail_app_usage (bucket TEXT PRIMARY KEY, total INTEGER NOT NULL);",
                )?;
                Ok(())
            })?;
            Ok(())
        }));
    }
    for handle in init_handles {
        handle.join().expect("schema init thread must not panic")?;
    }
    for (idx, key) in SCHEMA_KEYS.iter().enumerate() {
        assert_eq!(
            init_counts[idx].load(Ordering::SeqCst),
            1,
            "schema key {key} must initialize exactly once under concurrent startup"
        );
    }

    database.with_sqlite_transaction(TransactionBehavior::Immediate, |tx| {
        tx.execute(
            "INSERT INTO guardrail_agent_config (k, v) VALUES (?1, ?2)",
            ["model", "fast-default"],
        )?;
        tx.execute(
            "INSERT INTO guardrail_session_store (id, title) VALUES (?1, ?2)",
            ["ses-1", "Guardrail Session"],
        )?;
        tx.execute(
            "INSERT INTO guardrail_agent_knowledge (doc_id, norm) VALUES (?1, ?2)",
            rusqlite::params!["doc-1", 1.0_f64],
        )?;
        tx.execute(
            "INSERT INTO guardrail_app_usage (bucket, total) VALUES (?1, ?2)",
            rusqlite::params!["2026-12-31", 42_i64],
        )?;
        Ok(())
    })?;

    // Block the OS schema lock path with a directory and hold an uncommitted SQLite write
    // transaction on a separate connection. Any read path that tries to acquire the schema lock
    // or a SQLite write lock will fail immediately or hit SQLITE_BUSY.
    let lock_path = path.with_extension("lock");
    remove_if_exists(&lock_path)?;
    fs::create_dir(&lock_path)?;

    let writer = Connection::open(&path)?;
    writer.busy_timeout(std::time::Duration::from_secs(5))?;
    writer.execute_batch(
        "BEGIN IMMEDIATE;
         INSERT INTO guardrail_app_usage (bucket, total) VALUES ('2027-01-01', 99);",
    )?;

    let read_barrier = Arc::new(Barrier::new(READER_THREADS));
    let mut reader_handles = Vec::with_capacity(READER_THREADS);
    for _ in 0..READER_THREADS {
        let path = path.clone();
        let root_db = database.clone();
        let counts = Arc::clone(&init_counts);
        let barrier = Arc::clone(&read_barrier);
        reader_handles.push(std::thread::spawn(move || -> Result<()> {
            let handle = GlobalDatabase::new(&path)?;
            assert!(root_db.shares_sqlite_pool_with(&handle));
            barrier.wait();
            for _ in 0..READ_ROUNDS {
                for (idx, &key) in SCHEMA_KEYS.iter().enumerate() {
                    handle.initialize_sqlite_schema_once(key, |_| {
                        counts[idx].fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    })?;
                }
                handle.with_sqlite_connection(|conn| {
                    let mut cfg =
                        conn.prepare_cached("SELECT v FROM guardrail_agent_config WHERE k = ?1")?;
                    let model: String = cfg.query_row(["model"], |row| row.get(0))?;
                    assert_eq!(model, "fast-default");

                    let mut sess = conn.prepare_cached(
                        "SELECT title FROM guardrail_session_store WHERE id = ?1",
                    )?;
                    let title: String = sess.query_row(["ses-1"], |row| row.get(0))?;
                    assert_eq!(title, "Guardrail Session");

                    let mut knowledge = conn.prepare_cached(
                        "SELECT norm FROM guardrail_agent_knowledge WHERE doc_id = ?1",
                    )?;
                    let norm: f64 = knowledge.query_row(["doc-1"], |row| row.get(0))?;
                    assert!((norm - 1.0).abs() < f64::EPSILON);

                    let mut usage =
                        conn.prepare_cached("SELECT SUM(total) FROM guardrail_app_usage")?;
                    let total: i64 = usage.query_row([], |row| row.get(0))?;
                    assert_eq!(total, 42);
                    Ok(())
                })?;
            }
            Ok(())
        }));
    }

    for handle in reader_handles {
        handle.join().expect("reader thread must not panic")?;
    }
    for (idx, key) in SCHEMA_KEYS.iter().enumerate() {
        assert_eq!(
            init_counts[idx].load(Ordering::SeqCst),
            1,
            "schema key {key} must not re-run on warm concurrent reads"
        );
    }

    writer.execute_batch("COMMIT;")?;
    drop(writer);
    fs::remove_dir(&lock_path)?;

    let committed_total = database.with_sqlite_connection(|conn| {
        Ok(conn.query_row("SELECT SUM(total) FROM guardrail_app_usage", [], |row| {
            row.get::<_, i64>(0)
        })?)
    })?;
    assert_eq!(committed_total, 141);
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn perf_guardrails_isolated_reads_succeed_concurrently_without_busy_errors() -> Result<()> {
    let temp_dir = tempfile::tempdir()?;
    let path = temp_dir.path().join("isolated-reads.sqlite3");
    let database = GlobalDatabase::new(&path)?;
    database.initialize_sqlite_schema_once("perf_guardrail_isolated", |conn| {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS isolated_kv (k TEXT PRIMARY KEY, v INTEGER NOT NULL);",
        )?;
        Ok(())
    })?;
    database.with_sqlite_transaction(TransactionBehavior::Immediate, |tx| {
        tx.execute(
            "INSERT INTO isolated_kv (k, v) VALUES (?1, ?2)",
            rusqlite::params!["n", 7_i64],
        )?;
        Ok(())
    })?;

    let mut tasks = Vec::with_capacity(24);
    for _ in 0..24 {
        let db = database.clone();
        tasks.push(tokio::spawn(async move {
            let outcome = run_isolated(move || -> Result<(i64, Option<String>, bool)> {
                let value = db.with_sqlite_connection(|conn| {
                    let mut stmt = conn.prepare_cached("SELECT v FROM isolated_kv WHERE k = ?1")?;
                    Ok(stmt.query_row(["n"], |row| row.get::<_, i64>(0))?)
                })?;
                Ok((
                    value,
                    std::thread::current().name().map(str::to_owned),
                    tokio::runtime::Handle::try_current().is_ok(),
                ))
            })
            .await??;
            Ok::<_, anyhow::Error>(outcome)
        }));
    }

    for task in tasks {
        let (value, thread_name, has_tokio) = task.await??;
        assert_eq!(value, 7);
        assert_eq!(thread_name.as_deref(), Some("vibewindow-database"));
        assert!(!has_tokio);
    }
    Ok(())
}

fn legacy_database_path(home: &Path) -> PathBuf {
    config_runtime_paths::home_config_dir(home).join("agent_scheduler").join("_index.sqlite3")
}

fn previous_shared_database_path(home: &Path) -> PathBuf {
    config_runtime_paths::home_config_dir(home).join("database").join("_index.sqlite3")
}

fn create_legacy_database(path: &Path, marker: &str) -> Result<Connection> {
    fs::create_dir_all(path.parent().expect("database parent"))?;
    let connection = Connection::open(path)?;
    connection.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA wal_autocheckpoint = 0;
         CREATE TABLE migration_fixture (marker TEXT NOT NULL);",
    )?;
    connection.execute("INSERT INTO migration_fixture VALUES (?1)", [marker])?;
    fs::write(path.with_extension("lock"), b"")?;
    Ok(connection)
}

fn read_marker(path: &Path) -> Result<String> {
    Ok(Connection::open(path)?
        .query_row("SELECT marker FROM migration_fixture", [], |row| row.get(0))?)
}
