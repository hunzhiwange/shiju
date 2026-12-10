use super::validate_antigravity_model_args;

#[test]
fn antigravity_model_launch_accepts_only_the_managed_argument_layout() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().to_str().unwrap();
    let base = ["acp", "--gemini-dir", path, "--disable-telemetry", "--process-per-session"];
    let mut args = base.map(String::from).to_vec();
    assert!(validate_antigravity_model_args(&args).is_ok());
    args.extend(["--add-dir".into(), path.into()]);
    assert!(validate_antigravity_model_args(&args).is_ok());

    let mut relative = args.clone();
    relative[6] = "relative".into();
    assert!(validate_antigravity_model_args(&relative).is_err());
    args.push("--dangerously-skip-permissions".into());
    assert!(validate_antigravity_model_args(&args).is_err());
    let mut relative_state = base.map(String::from);
    relative_state[2] = "relative".into();
    assert!(validate_antigravity_model_args(&relative_state).is_err());
}
