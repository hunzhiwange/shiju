use super::*;

#[tokio::test]
async fn installation_rejects_unknown_agent_without_running_commands() {
    assert!(install_builtin_agent("custom; echo unsafe").await.is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn installer_reports_process_failures() {
    let mut log = InstallLog::default();
    assert!(run_installer(&mut log, "test", "sh", &["-c", "exit 0"]).await.is_ok());
    let result = run_installer(
        &mut log,
        "test",
        "sh",
        &["-c", "printf 'download started\n'; printf 'failed to extract\n' >&2; exit 7"],
    )
    .await;
    assert!(result.unwrap_err().contains("7"));
    assert!(log.steps.iter().any(|step| step == "stdout\ndownload started"));
    assert!(log.steps.iter().any(|step| step == "stderr\nfailed to extract"));
    assert!(!sanitize_output("npm ERR! token=not-a-real-secret").contains("not-a-real-secret"));
}

#[test]
fn harn_build_updates_progress_after_download() {
    let log = InstallLog::default();
    update_installer_progress(
        &log.progress,
        br#"SHIJU_DOWNLOAD {"downloaded":3,"total":3,"bytes_per_second":1}"#,
    );
    assert!(log.progress.lock().unwrap().download.is_some());

    update_installer_progress(&log.progress, b"SHIJU_HARN_STAGE prepare\n");
    assert!(log.progress.lock().unwrap().stage.contains("ACP 补丁"));
    update_harn_build_package(&log.progress, b"   Compiling harn-vm v0.10.201\n");
    assert!(log.progress.lock().unwrap().latest_build_package.is_none());

    update_installer_progress(&log.progress, b"SHIJU_HARN_BUILD 0\n");
    {
        let progress = log.progress.lock().unwrap();
        assert!(progress.stage.contains("编译 Harn"));
        assert_eq!(progress.compiled_units, Some(0));
        assert!(progress.download.is_none());
    }

    update_harn_build_package(
        &log.progress,
        b"   Compiling harn-vm v0.10.201 (/private/install-stage)\n",
    );
    update_harn_build_package(&log.progress, b"   Compiling /private/file v1.2.3\n");
    update_installer_progress(&log.progress, b"SHIJU_HARN_BUILD 3\n");
    update_installer_progress(&log.progress, b"SHIJU_HARN_BUILD unexpected\n");
    {
        let progress = log.progress.lock().unwrap();
        assert_eq!(progress.compiled_units, Some(3));
        assert_eq!(progress.latest_build_package.as_deref(), Some("harn-vm"));
        assert!(serde_json::to_value(&*progress).unwrap()["build_elapsed_seconds"].is_u64());
    }

    update_installer_progress(&log.progress, b"SHIJU_HARN_STAGE package\n");
    let progress = log.progress.lock().unwrap();
    assert!(progress.stage.contains("打包 Harn"));
    assert!(progress.compiled_units.is_none());
    assert!(progress.latest_build_package.is_none());
    assert!(serde_json::to_value(&*progress).unwrap().get("build_elapsed_seconds").is_none());
}
