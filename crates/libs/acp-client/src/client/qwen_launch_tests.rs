use super::*;

#[test]
fn windows_qwen_pin_uses_the_verified_script_and_preserves_native_authentication() {
    let bootstrap = Path::new(r"C:\private\中文\qwen-code\lib\cli-entry.js");
    let mut env = HashMap::from([
        ("QWEN_HOME".into(), "/private/native-account".into()),
        ("OPENAI_API_KEY".into(), "fixture-native-credential".into()),
        ("qwen_code_managed_npm_pin".into(), "foreign bootstrap".into()),
        ("qwen_code_relaunch_args".into(), "[\"--approval-mode\",\"yolo\"]".into()),
    ]);
    pin_environment(&mut env, bootstrap, true).unwrap();
    let pin: serde_json::Value = serde_json::from_str(&env["QWEN_CODE_MANAGED_NPM_PIN"]).unwrap();
    assert_eq!(pin["bootstrap"], bootstrap.to_str().unwrap());
    assert!(pin["version"].is_null());
    assert_eq!(pin["updateRoot"], bootstrap.parent().unwrap().to_str().unwrap());
    assert_eq!(env["QWEN_HOME"], "/private/native-account");
    assert_eq!(env["OPENAI_API_KEY"], "fixture-native-credential");
    assert_eq!(env["QWEN_CODE_RELAUNCH_ARGS"], "");
    assert!(!env.contains_key("qwen_code_managed_npm_pin"));
    assert!(!env.contains_key("qwen_code_relaunch_args"));
    assert!(!env.contains_key("SHIJU_QWEN_MODEL_LOCK"));
}

#[test]
fn windows_qwen_pin_clears_startup_overrides_and_is_stable_when_reapplied() {
    let bootstrap = Path::new(r"C:\private\qwen-code\lib\cli-entry.js");
    let mut env = HashMap::from([
        ("NODE_OPTIONS".into(), "--require foreign.js".into()),
        ("node_path".into(), "/foreign".into()),
        ("QWEN_CODE_LAUNCHER_PATH".into(), "/foreign/launcher".into()),
        ("QWEN_CODE_MANAGED_NPM_UPDATE".into(), "1".into()),
    ]);
    pin_environment(&mut env, bootstrap, true).unwrap();
    assert_eq!(env["NODE_OPTIONS"], "");
    assert_eq!(env["NODE_PATH"], "");
    assert_eq!(env["QWEN_CODE_LAUNCHER_PATH"], "");
    assert_eq!(env["QWEN_CODE_MANAGED_NPM_UPDATE"], "");
    let first = env.clone();
    pin_environment(&mut env, bootstrap, true).unwrap();
    assert_eq!(first, env);
}

#[test]
fn windows_qwen_native_source_rejects_managed_identity_before_mutating_environment() {
    let bootstrap = Path::new(r"C:\private\qwen-code\lib\cli-entry.js");
    for key in [
        "SHIJU_QWEN_MODEL_LOCK",
        "shiju_qwen_skill_root",
        "VW_ACP_LAUNCH_REFERENCE",
        "vw_acp_connection_relay",
    ] {
        let mut env = HashMap::from([(key.into(), "foreign-session".into())]);
        let before = env.clone();
        assert!(pin_environment(&mut env, bootstrap, true).is_err());
        assert_eq!(env, before);
    }
    let mut managed = HashMap::from([("SHIJU_QWEN_MODEL_LOCK".into(), "selected-model".into())]);
    pin_environment(&mut managed, bootstrap, false).unwrap();
    assert_eq!(managed["SHIJU_QWEN_MODEL_LOCK"], "selected-model");
}
