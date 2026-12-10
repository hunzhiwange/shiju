use super::*;

#[tokio::test]
async fn installation_rejects_unknown_agents_before_spawning() {
    assert!(
        install_post(Path("custom; echo unsafe".into()), Query(InstallQuery::default()), Bytes::new())
            .await
            .is_err()
    );
    assert!(INSTALLING.lock().unwrap().is_none());
}

#[tokio::test]
async fn harn_install_note_matches_gateway_platform() {
    let Json(harn) = install_get(Path("harn".into()), Query(InstructionsQuery::default())).await;
    assert_eq!(harn.note.is_some(), cfg!(all(target_os = "macos", target_arch = "aarch64")));
    let Json(codex) = install_get(Path("codex".into()), Query(InstructionsQuery::default())).await;
    assert!(codex.note.is_none());
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn acp_linux_install_http_corust_requires_current_reviewed_architecture() {
    let Json(instructions) = install_get(Path("corust-agent".into()), Query(InstructionsQuery::default())).await;
    assert_eq!(instructions.supported, cfg!(all(target_env = "gnu", target_arch = "x86_64")));
    assert!(instructions.commands.is_empty());
    if !instructions.supported {
        let result = install_post(Path("corust-agent".into()), Query(InstallQuery::default()), Bytes::new()).await;
        assert!(result.is_err());
        assert!(INSTALLING.lock().unwrap().is_none());
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn acp_linux_install_http_missing_profile_never_runs_the_legacy_installer() {
    for agent in ["auggie", "aionrs"] {
        let Json(instructions) = install_get(Path(agent.into()), Query(InstructionsQuery::default())).await;
        assert!(!instructions.supported, "{agent}");
        assert!(instructions.commands.is_empty(), "{agent}");
        assert!(install_post(Path(agent.into()), Query(InstallQuery::default()), Bytes::new()).await.is_err());
    }

    let Json(instructions) = install_get(Path("autohand".into()), Query(InstructionsQuery::default())).await;
    assert!(instructions.supported);
    assert!(instructions.commands.iter().any(|line| line.contains("autohand-cli@0.9.11")));
}

#[cfg(windows)]
#[tokio::test]
async fn windows_acp_install_rejects_unknown_keys_and_authenticated_host() {
    for (agent, message) in [
        ("unknown-acp", "未知的内置 ACP"),
        ("employee-acp", "数字员工 ACP 由认证宿主提供"),
    ] {
        let Json(instructions) = install_get(Path(agent.into()), Query(InstructionsQuery::default())).await;
        assert!(!instructions.supported);
        assert!(instructions.commands.is_empty());
        assert_eq!(instructions.unavailable_reason.as_deref(), Some(message));
        let error = install_post(Path(agent.into()), Query(InstallQuery::default()), Bytes::new())
            .await.unwrap_err();
        assert_eq!(error.message, message);
    }
    assert!(INSTALLING.lock().unwrap().is_none());
}

#[cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]
#[tokio::test]
async fn windows_acp_install_glm_uses_the_managed_installer() {
    let Json(instructions) = install_get(Path("glm-acp-agent".into()), Query(InstructionsQuery::default())).await;
    assert!(instructions.supported);
    assert!(instructions.commands.is_empty());
    assert!(instructions.unavailable_reason.is_none());
}

#[cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]
#[tokio::test]
async fn windows_poolside_http_publishes_terms_and_rejects_missing_stale_or_declined_consent() {
    let Json(info) = install_get(Path("poolside".into()), Query(InstructionsQuery::default())).await;
    assert!(info.supported);
    let terms = info.terms.unwrap();
    assert_eq!(terms.version, "1.0.16");
    assert_eq!(terms.terms_url, "https://poolside.ai/eula");
    let request = InstallRequest::default();
    assert_eq!(install_post(Path("poolside".into()), Query(InstallQuery::default()), Bytes::from(serde_json::to_vec(&request).unwrap()))
        .await.unwrap_err().message, acp_agent_registry::INSTALL_CONSENT_REQUIRED);
    for stale in [false, true] {
        let mut consent = acp_agent_registry::InstallConsent {
            accepted: !stale,
            terms: acp_agent_registry::builtin_agent_install_terms("poolside").unwrap(),
        };
        if !stale { consent.terms.version = "wrong-version".into(); }
        let error = install_post(Path("poolside".into()), Query(InstallQuery::default()),
            Bytes::from(serde_json::to_vec(&InstallRequest { consent: Some(consent) }).unwrap())).await.unwrap_err();
        assert_eq!(error.message, acp_agent_registry::INSTALL_CONSENT_REQUIRED);
    }
}

#[cfg(all(windows, any(target_arch = "x86_64", target_arch = "aarch64")))]
#[tokio::test]
async fn windows_poolside_http_never_treats_malformed_or_unexpected_body_as_consent() {
    for body in [b"not json".as_slice(), br#"{"accepted":true}"#, br#"{"consent":{"accepted":true}}"#] {
        let error = install_post(Path("poolside".into()), Query(InstallQuery::default()),
            Bytes::copy_from_slice(body)).await.unwrap_err();
        assert_eq!(error.message, "Invalid ACP installation consent body");
    }
    for report in [false, true] {
        let error = install_post(Path("poolside".into()),
            Query(InstallQuery { report, install_id: Some("other-request".into()) }),
            Bytes::new()).await.unwrap_err();
        assert_eq!(error.message, acp_agent_registry::INSTALL_CONSENT_REQUIRED);
    }
}
