use crate::source::parse_skills_sh_source;
use crate::types::{SkillDownloadPolicy, default_preloaded_skill_aliases};
use anyhow::{Context, Result};
use std::collections::HashSet;
use std::io::IsTerminal;
use std::path::Path;

const SKILL_DOWNLOAD_POLICY_FILE: &str = ".download-policy.toml";

pub fn load_or_init_skill_download_policy(
    skills_path: &Path,
) -> Result<SkillDownloadPolicy> {
    let path = download_policy_path(skills_path);
    if !path.exists() {
        let policy = SkillDownloadPolicy::default();
        save_skill_download_policy(skills_path, &policy)?;
        return Ok(policy);
    }

    let raw = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read skill download policy {}", path.display()))?;
    let mut policy: SkillDownloadPolicy = toml::from_str(&raw).unwrap_or_default();
    let mut policy_changed = false;
    for (alias, source) in default_preloaded_skill_aliases() {
        if let std::collections::btree_map::Entry::Vacant(entry) = policy.aliases.entry(alias) {
            entry.insert(source);
            policy_changed = true;
        }
    }
    let before_trusted = policy.trusted_domains.clone();
    let before_blocked = policy.blocked_domains.clone();
    normalize_domain_list(&mut policy.trusted_domains);
    normalize_domain_list(&mut policy.blocked_domains);
    if before_trusted != policy.trusted_domains || before_blocked != policy.blocked_domains {
        policy_changed = true;
    }
    if policy_changed {
        save_skill_download_policy(skills_path, &policy)?;
    }
    Ok(policy)
}

pub fn save_skill_download_policy(
    skills_path: &Path,
    policy: &SkillDownloadPolicy,
) -> Result<()> {
    let mut to_save = policy.clone();
    normalize_domain_list(&mut to_save.trusted_domains);
    normalize_domain_list(&mut to_save.blocked_domains);
    let serialized =
        toml::to_string_pretty(&to_save).context("failed to serialize skill download policy")?;
    let path = download_policy_path(skills_path);
    std::fs::write(&path, serialized)
        .with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

fn download_policy_path(skills_path: &Path) -> std::path::PathBuf {
    skills_path.join(SKILL_DOWNLOAD_POLICY_FILE)
}

fn normalize_domain_entry(raw: &str) -> String {
    let mut s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return s;
    }
    if let Some(rest) = s.strip_prefix("https://") {
        s = rest.to_string();
    } else if let Some(rest) = s.strip_prefix("http://") {
        s = rest.to_string();
    }
    s = s.split(&['/', '?', '#'][..]).next().unwrap_or("").trim().to_string();
    s = s.trim_start_matches("*.").trim_start_matches('.').to_string();
    if let Some((host, _port)) = s.split_once(':') {
        return host.to_string();
    }
    s
}

fn normalize_domain_list(entries: &mut Vec<String>) {
    let mut normalized = entries
        .iter()
        .map(|entry| normalize_domain_entry(entry))
        .filter(|entry| !entry.is_empty())
        .collect::<Vec<_>>();
    normalized.sort();
    normalized.dedup();
    *entries = normalized;
}

fn host_matches_trusted_domain(host: &str, trusted_domain: &str) -> bool {
    let host = normalize_domain_entry(host);
    let trusted = normalize_domain_entry(trusted_domain);
    if host.is_empty() || trusted.is_empty() {
        return false;
    }
    host == trusted || host.ends_with(&format!(".{trusted}"))
}

fn host_matches_any_domain(host: &str, entries: &[String]) -> bool {
    entries.iter().any(|entry| host_matches_trusted_domain(host, entry))
}

fn extract_link_host(url: &str) -> Option<String> {
    let trimmed = url.strip_prefix("zip:").unwrap_or(url);
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .or_else(|| trimmed.strip_prefix("ssh://"))
        .or_else(|| trimmed.strip_prefix("git://"))?;
    let host_part = rest.split(&['/', '?', '#'][..]).next().unwrap_or("");
    let host_part = host_part.rsplit('@').next().unwrap_or(host_part);
    let host = host_part.split(':').next().unwrap_or("");
    let normalized = normalize_domain_entry(host);
    if normalized.is_empty() { None } else { Some(normalized) }
}

fn source_urls_for_trust_check(source: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    let mut push_unique = |url: String| {
        if seen.insert(url.clone()) {
            urls.push(url);
        }
    };

    if source.starts_with("https://")
        || source.starts_with("http://")
        || source.starts_with("ssh://")
        || source.starts_with("git://")
    {
        push_unique(source.to_string());
    }

    if let Some(skills_source) = parse_skills_sh_source(source) {
        push_unique(skills_source.github_repo_url());
    }

    urls
}

pub fn resolve_skill_source_alias(source: &str, policy: &SkillDownloadPolicy) -> String {
    policy.aliases.get(source.trim()).cloned().unwrap_or_else(|| source.to_string())
}

pub fn ensure_source_domain_trust(
    source: &str,
    policy: &mut SkillDownloadPolicy,
    skills_path: &Path,
) -> Result<()> {
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    ensure_source_domain_trust_with_interactivity(source, policy, skills_path, interactive)
}

fn ensure_source_domain_trust_with_interactivity(
    source: &str,
    policy: &mut SkillDownloadPolicy,
    skills_path: &Path,
    interactive: bool,
) -> Result<()> {
    let urls = source_urls_for_trust_check(source);
    if urls.is_empty() {
        return Ok(());
    }

    let mut policy_changed = false;

    for url in urls {
        let Some(host) = extract_link_host(&url) else {
            continue;
        };

        if host_matches_any_domain(&host, &policy.blocked_domains) {
            anyhow::bail!(
                "Domain '{host}' is explicitly blocked for skill downloads. \
                 Remove it from {}/{} to allow download.",
                skills_path.display(),
                SKILL_DOWNLOAD_POLICY_FILE
            );
        }
        if host_matches_any_domain(&host, &policy.trusted_domains) {
            continue;
        }

        if !interactive {
            anyhow::bail!(
                "Refusing to download skill from untrusted domain '{host}' in non-interactive mode. \
                 Re-run interactively to approve, or add the domain to trusted_domains in {}/{}.",
                skills_path.display(),
                SKILL_DOWNLOAD_POLICY_FILE
            );
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            let trust = dialoguer::Confirm::new()
                .with_prompt(format!(
                    "First time downloading a skill from '{host}'. Trust this domain for future downloads?"
                ))
                .default(false)
                .interact()
                .context("failed to read domain trust confirmation")?;

            if trust {
                policy.trusted_domains.push(host);
                policy_changed = true;
                continue;
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            anyhow::bail!(
                "Cannot confirm trust interactively in WASM. Add domain to trusted_domains manually."
            );
        }

        policy.blocked_domains.push(host);
        save_skill_download_policy(skills_path, policy)?;
        anyhow::bail!("Skill download canceled because the source domain was not trusted.");
    }

    if policy_changed {
        save_skill_download_policy(skills_path, policy)?;
    }

    Ok(())
}
#[cfg(test)]
#[path = "policy_tests.rs"]
mod policy_tests;
