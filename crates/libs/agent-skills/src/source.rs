const SKILLS_SH_HOST: &str = "skills.sh";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillsShSource {
    pub owner: String,
    pub repo: String,
    pub skill: String,
}

impl SkillsShSource {
    pub fn github_repo_url(&self) -> String {
        format!("https://github.com/{}/{}.git", self.owner, self.repo)
    }
}

pub fn normalize_skills_sh_dir_name(s: &str) -> String {
    s.to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

pub fn parse_skills_sh_source(source: &str) -> Option<SkillsShSource> {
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

pub fn is_skills_sh_source(source: &str) -> bool {
    parse_skills_sh_source(source).is_some()
}
#[cfg(test)]
#[path = "source_tests.rs"]
mod source_tests;
