use super::*;

#[test]
fn upstream_sources_are_selected_from_builtin_install_config() {
    assert!(matches!(Upstream::for_agent("gemini"), Some(Upstream::Npm("@google/gemini-cli"))));
    assert!(matches!(
        Upstream::for_agent("codex"),
        Some(Upstream::Npm("@agentclientprotocol/codex-acp"))
    ));
    assert!(matches!(Upstream::for_agent("vibe"), Some(Upstream::PyPi("mistral-vibe"))));
    assert!(Upstream::for_agent("cursor").is_none());
    assert!(Upstream::for_agent("https://example.com/latest").is_none());
}

#[test]
fn github_latest_accepts_stable_tags_from_the_expected_repository() {
    let repo = "JetBrains/junie";
    assert_eq!(
        github_tag(repo, "https://github.com/JetBrains/junie/releases/tag/4326.1").as_deref(),
        Some("4326.1"),
    );
    for location in [
        "https://other.example/JetBrains/junie/releases/tag/4326.1",
        "https://github.com/elsewhere/junie/releases/tag/4326.1",
        "https://github.com/JetBrains/junie/releases/tag/v1.2.3-rc.1",
    ] {
        assert!(github_tag(repo, location).is_none(), "{location}");
    }
}

#[test]
fn version_order_uses_numeric_precedence() {
    let newer = stable_version("v1.10.0").unwrap();
    let pinned = parse_version("1.9.9+shiju.5").unwrap();
    assert!(newer.cmp_precedence(&pinned).is_gt());
    assert!(stable_version("1.9.9").unwrap().cmp_precedence(&pinned).is_eq());
    assert!(stable_version("1.11.0-rc.1").is_none());
}

#[tokio::test]
async fn ordinary_metadata_does_not_check_upstream() {
    let info = version_info("codex", false).await.unwrap();
    assert!(info.upstream.is_none());
    assert!(info.upstream_url.is_some());
    assert!(version_info("unknown-agent", true).await.is_none());
}

#[cfg(any(
    all(target_os = "macos", target_arch = "aarch64"),
    all(
        target_os = "linux",
        target_env = "gnu",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ),
    all(windows, any(target_arch = "x86_64", target_arch = "aarch64"))
))]
#[tokio::test]
async fn codex_uses_the_gateway_platform_pin() {
    let info = version_info("codex", false).await.unwrap();
    assert_eq!(info.policy, AcpUpgradePolicy::Managed);
    assert!(info.pinned_installed.is_some());
    let pinned = info.pinned.unwrap();
    let expected = if cfg!(target_os = "macos") { "2.13.0" } else { "2.5.0" };
    assert_eq!(pinned.version, expected);
}
