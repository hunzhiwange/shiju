use std::collections::BTreeSet;

use acp_agent_registry::{EMPLOYEE_ACP_BACKEND, agent_registry::built_in_agent_labels};

use super::*;

#[test]
fn catalog_matches_official_keys_and_locales() {
    let expected: BTreeSet<_> = built_in_agent_labels()
        .map(|(key, _)| key)
        .filter(|key| *key != EMPLOYEE_ACP_BACKEND)
        .collect();
    assert_eq!(expected.len(), 41);
    assert_eq!(SOURCES.len(), 5);
    let mut actual = BTreeSet::new();
    for source in SOURCES {
        let entries: Vec<Entry> = serde_json::from_str(source).expect("valid built-in help JSON");
        assert!(!entries.is_empty());
        for entry in entries {
            assert!(actual.insert(entry.key.clone()), "duplicate key: {}", entry.key);
            if let Some(url) = entry.doc_url.as_deref() {
                assert!(public_doc_url(url), "unreviewed or credential URL for {}", entry.key);
            }
        }
    }
    assert_eq!(actual.iter().map(String::as_str).collect::<BTreeSet<_>>(), expected);

    for locale in [
        DesktopLocale::SimplifiedChinese,
        DesktopLocale::TraditionalChinese,
        DesktopLocale::English,
    ] {
        for key in &expected {
            let help = guide(key, locale).unwrap_or_else(|| panic!("missing {key} / {locale:?}"));
            for step in [help.auth, help.model, help.verify] {
                assert!(!step.trim().is_empty(), "empty step for {key} / {locale:?}");
            }
            if let Some(limit) = help.limit {
                assert!(!limit.trim().is_empty(), "empty limit for {key} / {locale:?}");
            }
            let entry = catalog().iter().find(|entry| entry.key == *key).unwrap();
            let steps = match locale {
                DesktopLocale::SimplifiedChinese => &entry.simplified_chinese,
                DesktopLocale::TraditionalChinese => &entry.traditional_chinese,
                DesktopLocale::English => &entry.en,
            };
            assert_eq!(
                (help.auth, help.model, help.verify),
                (steps.auth.as_str(), steps.model.as_str(), steps.verify.as_str())
            );
            assert_eq!(help.doc_url, entry.doc_url.as_deref());
        }
        for key in [
            EMPLOYEE_ACP_BACKEND,
            "custom-acp",
            "",
            "CODEX",
            " codex ",
            "agentclientprotocol-claude",
            "auggie-cli",
            "auggie cli",
            "claude code",
            "claudecode",
            "codex-cli",
            "codex cli",
            "copilot-cli",
            "factory-droid",
            "factory droid",
            "factorydroid",
            "gemini-cli",
            "gemini cli",
            "github-copilot",
            "github copilot",
            "githubcopilot",
            "kiro agent",
            "kiro-agent",
            "kiro-cli-chat",
            "kimi-code",
            "kimi code",
            "kimi code cli",
            "kimi-code-cli",
            "open-code",
            "qoder cli",
            "pi-acp",
            "qoder-cli",
            "qwen code",
            "qwen-code",
            "trae cli",
            "trae-cli",
        ] {
            assert!(guide(key, locale).is_none(), "noncanonical key: {key}");
        }
    }
    for url in [
        "http://github.com/owner/repo",
        "https://user:password@github.com/owner/repo",
        "https://token@github.com/owner/repo",
        "https://github.com.evil.example/owner/repo",
        "https://github.com:443/owner/repo",
        "https://127.0.0.1/docs",
        "https://github.com/owner/repo?token=example",
        "https://github.com/owner/repo#token",
        "https://github.com\\@evil.example/docs",
        "https://github.com/owner/\nrepo",
        "https://%67ithub.com/owner/repo",
        "https://unreviewed.example/docs",
    ] {
        assert!(!public_doc_url(url), "unsafe URL accepted: {url}");
    }
}
