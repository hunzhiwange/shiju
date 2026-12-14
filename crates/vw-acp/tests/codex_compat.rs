use vw_acp::{is_codex_acp_command, is_codex_invocation};

#[test]
fn is_codex_acp_command_matches_binary_name_or_args() {
    assert!(is_codex_acp_command("/usr/local/bin/codex-acp", &[]));
    assert!(is_codex_acp_command("node", &["/tmp/wrapper/codex-acp.js".to_string()]));
    assert!(!is_codex_acp_command("/usr/local/bin/vwacp", &["serve".to_string()]));
}

#[test]
fn windows_codex_compat_recognizes_bridge_without_treating_engine_as_acp() {
    let root = r"C:\Program Files\识矩\codex-acp";
    let node = r"C:\Program Files\识矩\node.exe";
    let bridge = format!(r"{root}\dist\index.js");
    let engine = format!(r"{root}\engine\bin\codex.exe");

    assert!(is_codex_acp_command(node, &[bridge]));
    assert!(is_codex_acp_command(&format!(r"{root}\codex-acp.exe"), &[]));
    assert!(!is_codex_acp_command(&engine, &["app-server".into()]));
}

#[test]
fn is_codex_invocation_matches_agent_name_or_command_token() {
    assert!(is_codex_invocation("codex", "anything"));
    assert!(is_codex_invocation("other", "npx codex-acp --stdio"));
    assert!(!is_codex_invocation("other", "npx codex-acp-wrapper --stdio"));
}
