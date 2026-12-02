use super::{
    private_directory, reject_managed_configuration, verify_windows_launch,
    windows_managed_configuration,
};
use agent_config::schema::AcpAgentConfig;
use std::path::Path;

#[test]
fn windows_kilocode_rejects_npx_and_unreviewed_model_source() {
    let mut config = AcpAgentConfig {
        command: "npx.cmd".into(),
        args: vec!["-y".into(), "@kilocode/cli".into(), "acp".into()],
        ..Default::default()
    };
    assert_eq!(
        verify_windows_launch(&config).unwrap_err().to_string(),
        "Kilocode requires the native ACP entry in pure mode"
    );
    config.command = r"C:\fixture\kilo.exe".into();
    config.args = vec!["acp".into(), "--pure".into()];
    assert!(verify_windows_launch(&config).is_err());
}

#[test]
fn windows_kilocode_reuses_private_history_and_rejects_file() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("kilocode-state");
    private_directory(&state).unwrap();
    let session = state.join("fixture-session");
    private_directory(&session).unwrap();
    let marker = session.join("fixture.db");
    std::fs::write(&marker, b"history").unwrap();
    private_directory(&session).unwrap();
    assert!(private_directory(&marker).is_err());
    assert_eq!(std::fs::read(marker).unwrap(), b"history");
}

#[test]
fn windows_kilocode_preserves_administrator_configuration() {
    assert_eq!(
        windows_managed_configuration(None).unwrap(),
        Path::new(r"C:\ProgramData\kilo")
    );
    assert!(windows_managed_configuration(Some("relative".into())).is_err());
    let root = tempfile::tempdir().unwrap();
    let managed = windows_managed_configuration(Some(root.path().as_os_str().to_owned())).unwrap();
    reject_managed_configuration(&managed).unwrap();
    std::fs::create_dir(&managed).unwrap();
    assert!(reject_managed_configuration(&managed).is_err());
    assert!(managed.is_dir());
}

#[test]
fn windows_kilocode_keeps_restricted_launch_and_skill_selection_closed() {
    assert!(acp_client::AcpClient::ensure_desktop_native_access("kilocode", false).is_err());
    assert!(acp_client::AcpClient::ensure_desktop_native_access("kilocode", true).is_ok());
    assert!(crate::acp::skill_mounts::validate("kilocode", true).is_err());
    assert!(crate::acp::skill_mounts::validate("kilocode", false).is_ok());
}
