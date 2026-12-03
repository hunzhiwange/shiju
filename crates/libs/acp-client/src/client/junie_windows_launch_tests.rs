use super::*;

fn client() -> AcpClient {
    AcpClient::new(
        "junie",
        AcpAgentConfig {
            command: "junie.exe".into(),
            args: vec!["--acp=true".into()],
            env: [
                ("VW_ACP_LAUNCH_REFERENCE".into(), "fixture".into()),
                ("SHIJU_JUNIE_CONFIG".into(), r"C:\private\junie.json".into()),
            ]
            .into(),
        },
    )
    .with_full_access(true)
    .with_permission_mode(PermissionMode::ApproveAll)
    .with_desktop_workspace(Some(PathBuf::from(r"C:\workspace")))
}

#[test]
fn windows_junie_accepts_only_current_full_access_scope() {
    assert!(validate(&client()).is_ok());
    let mut safe = client();
    safe.full_access = false;
    assert!(validate(&safe).is_err());
    let mut reads = client();
    reads.permission_mode = PermissionMode::ApproveReads;
    assert!(validate(&reads).is_err());
    let mut unbound = client();
    unbound.desktop_workspace = None;
    assert!(validate(&unbound).is_err());
}

#[test]
fn windows_junie_rejects_custom_java_environment_or_arguments() {
    let mut custom = client();
    custom.config.env.insert("JAVA_TOOL_OPTIONS".into(), "-javaagent:unreviewed.jar".into());
    assert!(validate(&custom).is_err());
    let mut custom = client();
    custom.config.args.push("--brave".into());
    assert!(validate(&custom).is_err());
}

#[test]
fn windows_junie_production_spawn_keeps_unreviewed_model_sources_closed() {
    let error = spawn(&client(), Some(Path::new(r"C:\workspace"))).err().unwrap();
    assert!(error.to_string().contains("no reviewed launch for the selected model source"));
}

#[test]
fn windows_junie_native_command_uses_pinned_java_and_private_home() {
    let state = Path::new(r"C:\private directory\状态");
    let workspace = Path::new(r"C:\workspace");
    let java = Path::new(r"C:\pinned\runtime\bin\java.exe");
    let arguments = vec![format!("-Duser.home={}", state.display()), "--acp=true".into()];
    let command = native_command(java, &arguments, workspace, state).unwrap();
    let command = command.as_std();
    assert_eq!(command.get_program(), java.as_os_str());
    assert_eq!(command.get_current_dir(), Some(workspace));
    assert_eq!(
        command.get_args().collect::<Vec<_>>(),
        arguments.iter().map(std::ffi::OsStr::new).collect::<Vec<_>>()
    );
    let environment: std::collections::HashMap<_, _> = command.get_envs().collect();
    assert_eq!(
        environment[std::ffi::OsStr::new("JUNIE_HOME")],
        Some(state.join("junie").as_os_str())
    );
    assert_eq!(environment[std::ffi::OsStr::new("USERPROFILE")], Some(state.as_os_str()));
    for key in [
        "JAVA_TOOL_OPTIONS",
        "JDK_JAVA_OPTIONS",
        "_JAVA_OPTIONS",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "SHIJU_JUNIE_CONFIG",
    ] {
        assert!(!environment.contains_key(std::ffi::OsStr::new(key)));
    }
}
