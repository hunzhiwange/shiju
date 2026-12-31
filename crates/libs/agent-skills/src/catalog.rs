use crate::local_sources::{LocalSkillSourceKind, discover_local_skill_source_dirs};
use crate::{Skill, loader, types::SkillLoadMode};
use config_skills::{SkillSecurityConfig, SkillsConfig};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn extend_unique_skills(
    target: &mut Vec<Skill>,
    seen: &mut HashSet<(Option<String>, String)>,
    items: Vec<Skill>,
) {
    for skill in items {
        let key = match &skill.plugin_source {
            Some(source) => {
                if seen.contains(&(None, skill.name.clone())) {
                    tracing::warn!(
                        plugin = source.plugin_id,
                        skill = skill.name,
                        "plugin skill shadowed by a local skill"
                    );
                    continue;
                }
                (Some(source.plugin_id.clone()), skill.name.clone())
            }
            None => (None, skill.name.clone()),
        };
        if seen.insert(key) {
            target.push(skill);
        }
    }
}

fn extend_unique_skill_arcs(
    target: &mut Vec<Skill>,
    seen: &mut HashSet<(Option<String>, String)>,
    items: Vec<Arc<Skill>>,
) {
    for skill in items {
        let key = match &skill.plugin_source {
            Some(source) => {
                if seen.contains(&(None, skill.name.clone())) {
                    tracing::warn!(
                        plugin = source.plugin_id,
                        skill = skill.name,
                        "plugin skill shadowed by a local skill"
                    );
                    continue;
                }
                (Some(source.plugin_id.clone()), skill.name.clone())
            }
            None => (None, skill.name.clone()),
        };
        if seen.insert(key) {
            target.push((*skill).clone());
        }
    }
}

fn load_workspace_skills(
    workspace_dir: &Path,
    load_mode: SkillLoadMode,
    security: &config_skills::SkillSecurityConfig,
) -> Vec<Arc<Skill>> {
    discover_local_skill_source_dirs(Some(workspace_dir))
        .into_iter()
        .flat_map(|source| {
            loader::load_skills_from_directory_arcs(&source.path, load_mode, security)
        })
        .collect()
}

pub fn load_project_skills_with_config(
    workspace_dir: &Path,
    config: &config_skills::SkillsConfig,
) -> Vec<Skill> {
    let mut skills = Vec::new();
    let mut seen = HashSet::new();
    let load_mode = SkillLoadMode::MetadataOnly;

    for source in
        discover_local_skill_source_dirs(Some(workspace_dir)).into_iter().filter(|source| {
            matches!(source.kind, LocalSkillSourceKind::Workspace | LocalSkillSourceKind::Ancestor)
        })
    {
        extend_unique_skill_arcs(
            &mut skills,
            &mut seen,
            loader::load_skills_from_directory_arcs(&source.path, load_mode, &config.security),
        );
    }

    skills
}

pub fn load_skills(workspace: &Path) -> Vec<Skill> {
    load_catalog(
        workspace,
        SkillLoadMode::Full,
        &SkillSecurityConfig::default(),
        |_| Vec::new(),
        false,
    )
}

pub fn load_skills_with_config(
    workspace: &Path,
    config: &SkillsConfig,
    full: bool,
    plugin_skills: impl FnOnce(SkillLoadMode) -> Vec<Skill>,
) -> Vec<Skill> {
    let mode = if full { SkillLoadMode::Full } else { SkillLoadMode::MetadataOnly };
    load_catalog(workspace, mode, &config.security, plugin_skills, true)
}

#[cfg(not(target_arch = "wasm32"))]
fn load_bundled_skills(mode: SkillLoadMode, security: &SkillSecurityConfig) -> Vec<Arc<Skill>> {
    let root = match crate::bundled::bundled_skills_root() {
        Ok(root) => root,
        Err(error) => {
            tracing::warn!(%error, "could not prepare bundled skills");
            return Vec::new();
        }
    };

    crate::bundled::BUNDLED_SKILLS
        .iter()
        .filter_map(|(id, _)| {
            let path = root.join(id);
            if !crate::bundled::is_bundled_skill_file(&path.join("SKILL.md")) {
                tracing::warn!(skill = *id, "bundled skill cache does not match the package");
                return None;
            }
            match loader::load_skill_directory_arc(&path, mode, security, true) {
                Ok(skill) => skill,
                Err(error) => {
                    tracing::warn!(skill = *id, %error, "could not load bundled skill");
                    None
                }
            }
        })
        .collect()
}

#[cfg(target_arch = "wasm32")]
fn load_bundled_skills(_mode: SkillLoadMode, _security: &SkillSecurityConfig) -> Vec<Arc<Skill>> {
    Vec::new()
}

fn load_catalog(
    workspace: &Path,
    mode: SkillLoadMode,
    security: &SkillSecurityConfig,
    plugin_skills: impl FnOnce(SkillLoadMode) -> Vec<Skill>,
    include_bundled: bool,
) -> Vec<Skill> {
    let mut skills = Vec::new();
    let mut seen = HashSet::new();
    extend_unique_skill_arcs(
        &mut skills,
        &mut seen,
        load_workspace_skills(workspace, mode, security),
    );
    extend_unique_skills(&mut skills, &mut seen, plugin_skills(mode));
    if include_bundled {
        extend_unique_skill_arcs(&mut skills, &mut seen, load_bundled_skills(mode, security));
    }
    skills
}

pub fn skills_dir(workspace: &Path) -> PathBuf {
    workspace.join("skills")
}

pub trait SessionSkillInventory {
    fn validate(&self) -> anyhow::Result<()>;
    fn view(&self) -> Option<&crate::session_mounts::SessionSkillView>;
    fn mounts(&self) -> &[acp_types::SessionSkillMount];
}

pub fn extend_session_skills(
    sources: &impl SessionSkillInventory,
    mut skills: Vec<Skill>,
    security: &SkillSecurityConfig,
    full: bool,
) -> anyhow::Result<Vec<Skill>> {
    sources.validate()?;
    if let Some(view) = sources.view() {
        for mount in sources.mounts() {
            let skill = loader::load_skill_directory(
                &view.root().join(&mount.name),
                if full { SkillLoadMode::Full } else { SkillLoadMode::MetadataOnly },
                security,
                true,
            )?
            .ok_or_else(|| anyhow::anyhow!("session skill disabled or unavailable"))?;
            anyhow::ensure!(
                !skills.iter().any(|local| local
                    .invocation_name()
                    .eq_ignore_ascii_case(&skill.invocation_name())),
                "session skill conflicts with local source: {}",
                skill.invocation_name()
            );
            skills.push(skill);
        }
    }
    sources.validate()?;
    Ok(skills)
}

pub fn load_session_skills(
    workspace: &Path,
    config: &SkillsConfig,
    sources: &impl SessionSkillInventory,
    full: bool,
    plugin_skills: impl FnOnce(SkillLoadMode) -> Vec<Skill>,
) -> anyhow::Result<Vec<Skill>> {
    extend_session_skills(
        sources,
        load_skills_with_config(workspace, config, full, plugin_skills),
        &config.security,
        full,
    )
}
