use super::*;

#[test]
fn windows_poolside_consent_is_bound_to_every_artifact_identity_field() {
    for arch in ["x86_64", "aarch64"] {
        let terms = poolside_terms(arch).expect("reviewed Windows archive");
        assert_eq!(terms.version, "1.0.16");
        assert_eq!(terms.terms_url, "https://poolside.ai/eula");
        let choice = InstallConsent { accepted: true, terms: terms.clone() };
        assert!(require_consent(Some(&terms), Some(&choice)).is_ok());
        assert!(require_consent(Some(&terms), None).is_err());
        assert!(require_consent(None, Some(&choice)).is_err());
        let mut declined = choice.clone();
        declined.accepted = false;
        assert!(require_consent(Some(&terms), Some(&declined)).is_err());
        for field in ["agent", "version", "architecture", "digest", "url"] {
            let mut stale = choice.clone();
            match field {
                "agent" => stale.terms.agent = "other".into(),
                "version" => stale.terms.version = "1.0.15".into(),
                "architecture" => stale.terms.architecture = "other".into(),
                "digest" => stale.terms.archive_sha256 = "0".repeat(64),
                "url" => stale.terms.terms_url = "https://example.invalid/eula".into(),
                _ => unreachable!(),
            }
            assert!(require_consent(Some(&terms), Some(&stale)).is_err(), "{field}");
        }
        // An accepted request never authorizes a later request or other architecture.
        assert!(require_consent(Some(&terms), None).is_err());
        let other = poolside_terms(if arch == "x86_64" { "aarch64" } else { "x86_64" }).unwrap();
        assert!(require_consent(Some(&other), Some(&choice)).is_err());
        assert!(validate_install_consent("glm-acp-agent", Some(&choice)).is_err());
    }
    assert!(poolside_terms("x86").is_none());
}

#[cfg(windows)]
#[tokio::test]
async fn windows_poolside_all_legacy_install_entries_reject_before_staging() {
    assert_eq!(
        crate::install_builtin_agent("poolside").await.unwrap_err(),
        INSTALL_CONSENT_REQUIRED
    );
    let mut log = crate::InstallLog::default();
    assert_eq!(
        crate::install_builtin_agent_with_log("poolside", &mut log).await.unwrap_err(),
        INSTALL_CONSENT_REQUIRED
    );
    let mut choice =
        InstallConsent { accepted: true, terms: builtin_agent_install_terms("poolside").unwrap() };
    choice.terms.version = "wrong-version".into();
    assert_eq!(
        crate::install_builtin_agent_with_consent("poolside", &mut log, Some(&choice))
            .await
            .unwrap_err(),
        INSTALL_CONSENT_REQUIRED
    );
    assert!(log.steps.is_empty());
}

#[test]
fn windows_poolside_consent_payload_requires_an_explicit_boolean_and_exact_shape() {
    let terms = poolside_terms("x86_64").unwrap();
    assert!(serde_json::from_value::<InstallConsent>(serde_json::json!({"terms":terms})).is_err());
    assert!(
        serde_json::from_value::<InstallConsent>(
            serde_json::json!({"accepted":"true","terms":terms})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<InstallConsent>(
            serde_json::json!({"accepted":true,"terms":terms,"all_versions":true})
        )
        .is_err()
    );
}
