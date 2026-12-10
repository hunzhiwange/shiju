//! Read-only, build-time native-model setup guidance for canonical ACP keys.

use std::sync::OnceLock;

use config_ui::DesktopLocale;
use serde::Deserialize;

const SOURCES: [&str; 5] = [
    include_str!("acp_native_model_help/codex-adapters.json"),
    include_str!("acp_native_model_help/vendor-accounts.json"),
    include_str!("acp_native_model_help/provider-config.json"),
    include_str!("acp_native_model_help/platform-conditions.json"),
    include_str!("acp_native_model_help/additional-agents.json"),
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Steps {
    auth: String,
    model: String,
    verify: String,
    limit: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    key: String,
    doc_url: Option<String>,
    #[serde(rename = "zh-CN")]
    simplified_chinese: Steps,
    #[serde(rename = "zh-TW")]
    traditional_chinese: Steps,
    en: Steps,
}

/// Borrowed text stays valid across card redraws; no account or host state is read.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NativeModelGuide {
    pub(crate) auth: &'static str,
    pub(crate) model: &'static str,
    pub(crate) verify: &'static str,
    pub(crate) limit: Option<&'static str>,
    pub(crate) doc_url: Option<&'static str>,
}

fn catalog() -> &'static [Entry] {
    static CATALOG: OnceLock<Vec<Entry>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        SOURCES
            .iter()
            .flat_map(|source| {
                serde_json::from_str::<Vec<Entry>>(source)
                    .expect("built-in ACP native-model help must match its schema")
            })
            .collect()
    })
}

// These origins are the reviewed public sources used by the bundled JSON.
// Queries are unnecessary for these pages and could carry tokens or signatures.
fn public_doc_url(url: &str) -> bool {
    if url.chars().any(|ch| ch.is_whitespace() || ch.is_control()) || url.contains(['\\', '?', '#'])
    {
        return false;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let Some((host, path)) = rest.split_once('/') else {
        return false;
    };
    !path.is_empty()
        && matches!(
            host,
            "antigravity.google"
                | "github.com"
                | "learn.chatgpt.com"
                | "code.claude.com"
                | "docs.github.com"
                | "geminicli.com"
                | "kilo.ai"
                | "opencode.ai"
                | "qwenlm.github.io"
                | "www.codebuddy.ai"
                | "cursor.com"
                | "docs.factory.com"
                | "www.kimi.com"
                | "kiro.dev"
                | "docs.qoder.com"
                | "docs.trae.cn"
                | "reference.langchain.com"
                | "hermesagent.com"
                | "docs.openclaw.ai"
                | "docs.mistral.ai"
                | "docs.snowflake.com"
                | "docs.grok.com"
                | "junie.jetbrains.com"
        )
}

pub(crate) fn guide(agent: &str, locale: DesktopLocale) -> Option<NativeModelGuide> {
    if agent == acp_agent_registry::EMPLOYEE_ACP_BACKEND
        || !acp_agent_registry::agent_registry::built_in_agent_labels().any(|(key, _)| key == agent)
    {
        return None;
    }
    let entry = catalog().iter().find(|entry| entry.key == agent)?;
    let steps = match locale {
        DesktopLocale::SimplifiedChinese => &entry.simplified_chinese,
        DesktopLocale::TraditionalChinese => &entry.traditional_chinese,
        DesktopLocale::English => &entry.en,
    };
    Some(NativeModelGuide {
        auth: &steps.auth,
        model: &steps.model,
        verify: &steps.verify,
        limit: steps.limit.as_deref(),
        doc_url: entry.doc_url.as_deref().filter(|url| public_doc_url(url)),
    })
}

#[cfg(test)]
mod tests;
