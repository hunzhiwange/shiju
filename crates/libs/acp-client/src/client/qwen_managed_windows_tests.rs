use super::*;

#[test]
fn qwen_windows_prepared_base_cannot_spawn_with_local_authentication() {
    let base = vec![
        r"C:\private\qwen-code\lib\cli-entry.js".to_owned(),
        "--acp".into(),
        "--experimental-skills".into(),
    ];
    let mut invalid_route = base.clone();
    invalid_route.extend([
        "--shiju-model-source".into(),
        "--auth-type".into(),
        "openai".into(),
        "--model".into(),
        "external-model".into(),
        "--openai-base-url".into(),
        "https://external.example.invalid/v1".into(),
    ]);
    for args in [base, invalid_route] {
        let client = AcpClient::new(
            "qwen",
            crate::types::AcpAgentConfig {
                command: r"C:\private\qwen-code\node\node.exe".into(),
                args,
                env: std::collections::HashMap::from([(
                    "VW_ACP_LAUNCH_REFERENCE".into(),
                    "vw-session-model:fixture".into(),
                )]),
            },
        );
        match client.spawn_child() {
            Err(AcpError::Initialize(error)) => {
                assert_eq!(error, "Windows Qwen requires the configured managed model route")
            }
            _ => panic!("a prepared base or external route must fail before any process starts"),
        }
    }
}
