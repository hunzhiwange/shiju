use crate::constants::SKILLS_SH_HOST;
use crate::types::SkillsShSource;
use std::collections::HashSet;

pub(crate) fn extract_link_host(url: &str) -> Option<String> {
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

pub(crate) fn source_urls_for_trust_check(source: &str) -> Vec<String> {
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

pub(crate) fn is_skills_sh_source(source: &str) -> bool {
    parse_skills_sh_source(source).is_some()
}

pub(crate) fn parse_skills_sh_source(source: &str) -> Option<SkillsShSource> {
    let rest = source.strip_prefix("https://")?;

    let rest = rest.strip_prefix(SKILLS_SH_HOST)?;

    let path = rest.trim_start_matches('/').split(&['?', '#'][..]).next().unwrap_or("");

    let mut segments = path.split('/').filter(|part| !part.trim().is_empty());

    let owner = segments.next()?;
    let repo = segments.next()?;
    let skill = segments.next()?;

    if owner.contains("..")
        || repo.contains("..")
        || skill.contains("..")
        || owner.contains('\\')
        || repo.contains('\\')
        || skill.contains('\\')
    {
        return None;
    }

    Some(SkillsShSource {
        owner: owner.to_string(),
        repo: repo.to_string(),
        skill: skill.to_string(),
    })
}

pub(crate) fn normalize_skills_sh_dir_name(s: &str) -> String {
    s.to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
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
#[cfg(test)]
#[path = "source_tests.rs"]
mod source_tests;
