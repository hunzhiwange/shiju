#[path = "desktop_skills_sync.rs"]
mod sync;

use axum::Json;
use axum::Router;
use axum::extract::Query;
use axum::routing::{get, post};
use agent_skills::bundled::{BUNDLED_SKILLS, bundled_skill_dir, bundled_skills_root, install_bundled_skill};
use once_cell::sync::Lazy;
use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use {gateway_desktop_settings::DesktopSkillCatalogEntryDto, gateway_desktop_settings::DesktopSkillDetailDto, gateway_desktop_settings::DesktopSkillPathDto};

use gateway_types::ApiError;
use agent_skills::local_sources::{LocalSkillSourceKind, discover_local_skill_source_dirs, workspace_skills_dir};
use agent_skills::local::{is_local_skill_disabled, local_skill_disabled_marker_path};
use agent_skills::loader::read_markdown_skill_metadata;

static RECOMMENDED_SKILL_IDS: &[&str] = &["create-task-plans", "do-task-plans", "rustcodegraph"];
static BUILT_IN_SKILLS: Lazy<Vec<BuiltInSkillMeta>> = Lazy::new(discover_built_in_skills);

const NEW_SKILL_TEMPLATE: &str = r#"---
name: {name}
description: 当用户需要 {name} 相关帮助时使用该技能。
---

# {title}

## 目的

说明该技能要解决的问题。

## 使用方式

1. 明确输入内容。
2. 根据目标执行步骤。
3. 返回结果并说明限制。
"#;

pub fn router<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route("/skills", get(catalog_get))
        .route("/skills/detail", get(detail_get))
        .route("/skills/create", post(create_post))
        .route("/skills/install-built-in", post(install_builtin_post))
        .route("/skills/set-enabled", post(set_enabled_post))
        .route("/skills/delete", post(delete_post))
        .route("/skills/sync", post(sync::sync_post))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum BuiltInSkillGroup {
    Recommended,
    System,
}

#[derive(Debug, Clone)]
struct BuiltInSkillMeta {
    id: String,
    title: String,
    description: String,
    group: BuiltInSkillGroup,
    resource_count: usize,
}

#[derive(Debug, Deserialize)]
struct SkillFrontmatter {
    name: Option<String>,
    description: Option<String>,
}

#[derive(Debug, Clone)]
struct LocalCatalogSkillMeta {
    id: String,
    title: String,
    description: String,
    resource_count: usize,
    enabled: bool,
    source: String,
    source_path: Option<String>,
    origin: Option<String>,
    namespace: Option<String>,
    package_type: Option<String>,
    source_pack: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct LocalMarketMetadata {
    origin: Option<String>,
    source: Option<String>,
    namespace: Option<String>,
    package_type: Option<String>,
    source_pack: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SkillTomlCatalogManifest {
    skill: SkillTomlCatalogMeta,
}

#[derive(Debug, Deserialize)]
struct SkillTomlCatalogMeta {
    name: String,
    description: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SkillsCatalogQuery {
    #[serde(default)]
    pub(crate) project_path: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SkillsDetailQuery {
    #[serde(default)]
    pub(crate) project_path: Option<String>,
    pub(crate) skill_id: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SkillsProjectRequest {
    pub(crate) project_path: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SkillsInstallBuiltInRequest {
    pub(crate) project_path: String,
    pub(crate) skill_id: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SkillsMutationRequest {
    #[serde(default)]
    pub(crate) project_path: Option<String>,
    pub(crate) skill_id: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SkillsSetEnabledRequest {
    #[serde(default)]
    pub(crate) project_path: Option<String>,
    pub(crate) skill_id: String,
    pub(crate) enabled: bool,
}

pub(crate) async fn catalog_get(
    Query(query): Query<SkillsCatalogQuery>,
) -> Result<Json<Vec<DesktopSkillCatalogEntryDto>>, ApiError> {
    let project_path = normalize_optional_project_path(query.project_path);
    let config = agent_config::runtime::get().await;
    let items = tokio::task::spawn_blocking(move || {
        let mut items = collect_catalog_skills(project_path.as_deref())?;
        let plugins = plugin_catalog(project_path.as_deref(), &config)?;
        merge_plugin_catalog(&mut items, plugins);
        Ok::<_, String>(items)
    })
    .await
    .map_err(|err| ApiError::internal(format!("desktop skills catalog task failed: {err}")))?
    .map_err(ApiError::bad_request)?;

    Ok(Json(items))
}

pub(crate) async fn detail_get(
    Query(query): Query<SkillsDetailQuery>,
) -> Result<Json<DesktopSkillDetailDto>, ApiError> {
    let project_path = normalize_optional_project_path(query.project_path);
    let skill_id = query.skill_id.trim().to_string();
    if skill_id.is_empty() {
        return Err(ApiError::bad_request("skill_id is required"));
    }
    let config = agent_config::runtime::get().await;

    let detail = tokio::task::spawn_blocking(move || {
        if skill_id.starts_with("plugin:") {
            let item = plugin_catalog(project_path.as_deref(), &config)?
                .into_iter().find(|item| item.id == skill_id)
                .ok_or_else(|| format!("未找到插件技能: {skill_id}"))?;
            let path = PathBuf::from(item.source_path.as_deref().ok_or("插件技能缺少路径")?);
            let (document_name, document_content) = read_local_skill_document(&path)?;
            return Ok(DesktopSkillDetailDto {
                id: item.id, title: item.title, description: item.description,
                kind: item.kind, installed: true, enabled: item.enabled,
                source: item.source, source_path: item.source_path,
                document_name, document_content,
                can_install: false, can_toggle: false, can_delete: false,
            });
        }
        resolve_skill_detail(project_path.as_deref(), &skill_id)
    })
    .await
    .map_err(|err| ApiError::internal(format!("desktop skill detail task failed: {err}")))?
    .map_err(ApiError::bad_request)?;

    Ok(Json(detail))
}

pub(crate) async fn create_post(
    Json(body): Json<SkillsProjectRequest>,
) -> Result<Json<DesktopSkillPathDto>, ApiError> {
    let project_path = resolve_project_path(&body.project_path).map_err(ApiError::bad_request)?;
    let path = tokio::task::spawn_blocking(move || {
        create_new_skill_scaffold(&project_path)
    })
    .await
    .map_err(|err| ApiError::internal(format!("desktop skills create task failed: {err}")))?
    .map_err(ApiError::bad_request)?;

    Ok(Json(DesktopSkillPathDto { path }))
}

pub(crate) async fn install_builtin_post(
    Json(body): Json<SkillsInstallBuiltInRequest>,
) -> Result<Json<DesktopSkillPathDto>, ApiError> {
    let project_path = resolve_project_path(&body.project_path).map_err(ApiError::bad_request)?;
    let skill_id = body.skill_id.trim().to_string();
    if skill_id.is_empty() {
        return Err(ApiError::bad_request("skill_id is required"));
    }

    let path = tokio::task::spawn_blocking(move || {
        install_built_in_skill(&project_path, &skill_id)
    })
    .await
    .map_err(|err| ApiError::internal(format!("desktop skills install task failed: {err}")))?
    .map_err(ApiError::bad_request)?;

    Ok(Json(DesktopSkillPathDto { path }))
}

pub(crate) async fn set_enabled_post(
    Json(body): Json<SkillsSetEnabledRequest>,
) -> Result<Json<DesktopSkillPathDto>, ApiError> {
    let project_path = normalize_optional_project_path(body.project_path);
    let skill_id = body.skill_id.trim().to_string();
    if skill_id.is_empty() {
        return Err(ApiError::bad_request("skill_id is required"));
    }
    let config = agent_config::runtime::get().await;

    let enabled = body.enabled;
    let path = tokio::task::spawn_blocking(move || {
        reject_plugin_mutation(project_path.as_deref(), &skill_id, &config)?;
        set_local_skill_enabled(project_path.as_deref(), &skill_id, enabled)
    })
    .await
    .map_err(|err| ApiError::internal(format!("desktop skill toggle task failed: {err}")))?
    .map_err(ApiError::bad_request)?;

    Ok(Json(DesktopSkillPathDto { path }))
}

pub(crate) async fn delete_post(
    Json(body): Json<SkillsMutationRequest>,
) -> Result<Json<DesktopSkillPathDto>, ApiError> {
    let project_path = normalize_optional_project_path(body.project_path);
    let skill_id = body.skill_id.trim().to_string();
    if skill_id.is_empty() {
        return Err(ApiError::bad_request("skill_id is required"));
    }
    let config = agent_config::runtime::get().await;

    let path = tokio::task::spawn_blocking(move || {
        reject_plugin_mutation(project_path.as_deref(), &skill_id, &config)?;
        delete_local_skill(project_path.as_deref(), &skill_id)
    })
    .await
    .map_err(|err| ApiError::internal(format!("desktop skill delete task failed: {err}")))?
    .map_err(ApiError::bad_request)?;

    Ok(Json(DesktopSkillPathDto { path }))
}

fn collect_catalog_skills(
    project_path: Option<&str>,
) -> Result<Vec<DesktopSkillCatalogEntryDto>, String> {
    let local_skills = discover_local_skills(project_path)?;
    let local_skill_ids = local_skills.iter().map(|skill| skill.id.as_str()).collect::<HashSet<_>>();
    let bundled_root = bundled_skills_root().ok();
    let mut items = BUILT_IN_SKILLS
        .iter()
        .map(|skill| DesktopSkillCatalogEntryDto {
            id: if local_skill_ids.contains(skill.id.as_str()) {
                format!("bundled:{}", skill.id)
            } else {
                skill.id.clone()
            },
            title: skill.title.clone(),
            description: skill.description.clone(),
            kind: built_in_skill_kind(skill.group).to_string(),
            resource_count: skill.resource_count,
            installed: true,
            enabled: true,
            source: "bundled".to_string(),
            source_path: bundled_root
                .as_ref()
                .map(|root| root.join(&skill.id).display().to_string()),
            origin: None,
            namespace: None,
            package_type: None,
            source_pack: None,
        })
        .collect::<Vec<_>>();

    items.extend(local_skills.into_iter().map(|skill| DesktopSkillCatalogEntryDto {
        kind: find_built_in_skill(&skill.id)
            .map_or("personal", |builtin| built_in_skill_kind(builtin.group))
            .to_string(),
        id: skill.id,
        title: skill.title,
        description: skill.description,
        resource_count: skill.resource_count,
        installed: true,
        enabled: skill.enabled,
        source: skill.source,
        source_path: skill.source_path,
        origin: skill.origin,
        namespace: skill.namespace,
        package_type: skill.package_type,
        source_pack: skill.source_pack,
    }));

    items.sort_by(|left, right| {
        skill_kind_sort_key(&left.kind)
            .cmp(&skill_kind_sort_key(&right.kind))
            .then_with(|| left.title.to_ascii_lowercase().cmp(&right.title.to_ascii_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });

    Ok(items)
}

fn reject_plugin_mutation(
    project_path: Option<&str>,
    skill_id: &str,
    config: &agent_config::runtime::Config,
) -> Result<(), String> {
    let directory = resolve_local_skill_dir(project_path, skill_id)?;
    let directory = std::fs::canonicalize(directory).map_err(|error| error.to_string())?;
    let workspace = project_path.map(Path::new).unwrap_or(&config.workspace_dir);
    let config_dir = config.config_path.parent().unwrap_or(&config.workspace_dir);
    let options = agent_plugins::PluginDiscoveryOptions::new(
        workspace, config_dir, config.plugins.clone(),
    );
    let discovery = agent_plugins::discover_plugins(&options).map_err(|error| error.to_string())?;
    for plugin in discovery.installed {
        if directory.starts_with(&plugin.manifest.root) {
            return Err("插件技能由所属插件管理，不能单独切换或删除".into());
        }
    }
    Ok(())
}

fn plugin_catalog(
    project_path: Option<&str>,
    config: &agent_config::runtime::Config,
) -> Result<Vec<DesktopSkillCatalogEntryDto>, String> {
    let workspace = project_path.map(Path::new).unwrap_or(&config.workspace_dir);
    let skills = agent_plugins::skills::catalog_skills(workspace, config)
        .map_err(|error| format!("读取插件技能失败: {error}"))?;
    Ok(skills.into_iter().filter_map(|(skill, enabled)| {
        let owner = skill.plugin_source?;
        let directory = skill.location?.parent()?.to_path_buf();
        let identity = serde_json::to_string(&(
            &owner.plugin_id, &owner.relative_skill_path,
        )).ok()?;
        Some(DesktopSkillCatalogEntryDto {
            id: format!("plugin:{identity}"), title: skill.name,
            description: skill.description, kind: "personal".into(),
            resource_count: count_skill_resources(&directory), installed: true, enabled,
            source: "plugin".into(), source_path: Some(directory.to_string_lossy().into_owned()),
            origin: Some("plugin".into()), namespace: Some(owner.namespace),
            package_type: Some("plugin-skill".into()), source_pack: Some(owner.plugin_id),
        })
    }).collect())
}

fn merge_plugin_catalog(
    items: &mut Vec<DesktopSkillCatalogEntryDto>,
    plugins: Vec<DesktopSkillCatalogEntryDto>,
) {
    for plugin in plugins {
        items.retain(|item| {
            match (item.source_path.as_deref(), plugin.source_path.as_deref()) {
                (Some(left), Some(right)) => {
                    match (std::fs::canonicalize(left), std::fs::canonicalize(right)) {
                        (Ok(left), Ok(right)) => left != right,
                        _ => left != right,
                    }
                }
                _ => true,
            }
        });
        items.push(plugin);
    }
}

fn built_in_skill_kind(group: BuiltInSkillGroup) -> &'static str {
    match group {
        BuiltInSkillGroup::Recommended => "recommended",
        BuiltInSkillGroup::System => "system",
    }
}

fn skill_kind_sort_key(kind: &str) -> u8 {
    match kind {
        "recommended" => 0,
        "system" => 1,
        "personal" => 2,
        _ => 3,
    }
}

fn discover_built_in_skills() -> Vec<BuiltInSkillMeta> {
    let mut skills = Vec::new();

    for (skill_id, dir) in BUNDLED_SKILLS {
        let Some(skill_file) = dir.get_file("SKILL.md") else {
            continue;
        };
        let Ok(skill_markdown) = std::str::from_utf8(skill_file.contents()) else {
            continue;
        };

        let frontmatter = parse_skill_frontmatter(skill_markdown);
        let title = frontmatter
            .as_ref()
            .and_then(|meta| meta.name.as_ref())
            .filter(|name| !name.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| humanize_skill_id(skill_id));
        let description = frontmatter
            .as_ref()
            .and_then(|meta| meta.description.as_ref())
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "内置技能，由 gateway service 提供目录视图。".to_string());

        let group = if RECOMMENDED_SKILL_IDS.contains(skill_id) {
            BuiltInSkillGroup::Recommended
        } else {
            BuiltInSkillGroup::System
        };
        let resource_count = dir.files().count().saturating_sub(1) + dir.dirs().count();

        skills.push(BuiltInSkillMeta {
            id: (*skill_id).to_string(),
            title,
            description,
            group,
            resource_count,
        });
    }

    skills.sort_by(|left, right| {
        left.group
            .cmp(&right.group)
            .then_with(|| left.title.to_ascii_lowercase().cmp(&right.title.to_ascii_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });
    skills
}

fn discover_local_skills(
    project_path: Option<&str>,
) -> Result<Vec<LocalCatalogSkillMeta>, String> {
    let workspace_dir = project_path.map(resolve_project_path).transpose()?;
    let mut skills = Vec::new();
    let mut seen_ids = HashSet::new();

    for source_dir in discover_local_skill_source_dirs(workspace_dir.as_deref()) {
        let entries = match std::fs::read_dir(&source_dir.path) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => {
                return Err(format!("读取 skills 目录失败 {}: {err}", source_dir.path.display()));
            }
        };

        for entry in entries.filter_map(Result::ok) {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_dir() {
                continue;
            }

            let skill_id = entry.file_name().to_string_lossy().to_string();
            if !seen_ids.insert(skill_id.clone()) {
                continue;
            }

            let Some((title, description)) = read_local_catalog_metadata(&entry.path(), &skill_id)
            else {
                continue;
            };

            let local_origin = local_skill_source_key(source_dir.kind);
            let market = read_local_market_metadata(&entry.path());
            let market_source = market
                .source
                .as_deref()
                .map(str::trim)
                .filter(|source| !source.is_empty())
                .map(str::to_string);
            skills.push(LocalCatalogSkillMeta {
                id: skill_id,
                title,
                description,
                resource_count: count_skill_resources(&entry.path()),
                enabled: !is_local_skill_disabled(&entry.path()),
                source: market_source.clone().unwrap_or_else(|| local_origin.to_string()),
                source_path: Some(entry.path().display().to_string()),
                origin: market_source.map(|_| {
                    market
                        .origin
                        .as_deref()
                        .map(str::trim)
                        .filter(|origin| !origin.is_empty())
                        .unwrap_or(local_origin)
                        .to_string()
                }),
                namespace: normalized_metadata_value(market.namespace),
                package_type: normalized_metadata_value(market.package_type),
                source_pack: normalized_metadata_value(market.source_pack),
            });
        }
    }

    skills.sort_by(|left, right| left.title.cmp(&right.title).then_with(|| left.id.cmp(&right.id)));
    Ok(skills)
}

fn read_local_market_metadata(skill_dir: &Path) -> LocalMarketMetadata {
    let Ok(content) = std::fs::read_to_string(skill_dir.join("_meta.json")) else {
        return LocalMarketMetadata::default();
    };
    serde_json::from_str(&content).unwrap_or_default()
}

fn normalized_metadata_value(value: Option<String>) -> Option<String> {
    value.and_then(|value| {
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

fn read_local_catalog_metadata(skill_dir: &Path, skill_id: &str) -> Option<(String, String)> {
    let toml_path = skill_dir.join("SKILL.toml");
    if toml_path.is_file() {
        let content = std::fs::read_to_string(&toml_path).ok()?;
        let manifest: SkillTomlCatalogManifest = toml::from_str(&content).ok()?;
        let title = manifest.skill.name.trim();
        let description = manifest.skill.description.trim();
        return Some((
            if title.is_empty() { humanize_skill_id(skill_id) } else { title.to_string() },
            if description.is_empty() {
                "本地技能。".to_string()
            } else {
                description.to_string()
            },
        ));
    }

    let md_path = skill_dir.join("SKILL.md");
    let metadata = read_markdown_skill_metadata(&md_path).ok()?;
    Some((
        metadata.display_name.unwrap_or_else(|| humanize_skill_id(skill_id)),
        metadata.description.unwrap_or_else(|| "本地技能。".to_string()),
    ))
}

fn count_skill_resources(skill_dir: &Path) -> usize {
    std::fs::read_dir(skill_dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| {
                    let name = entry.file_name().to_string_lossy().to_string();
                    !name.eq_ignore_ascii_case("SKILL.md")
                        && !name.eq_ignore_ascii_case("SKILL.toml")
                })
                .count()
        })
        .unwrap_or(0)
}

fn local_skill_source_key(kind: LocalSkillSourceKind) -> &'static str {
    match kind {
        LocalSkillSourceKind::Workspace => "workspace",
        LocalSkillSourceKind::Ancestor => "ancestor",
        LocalSkillSourceKind::Global => "global",
    }
}

fn parse_skill_frontmatter(markdown: &str) -> Option<SkillFrontmatter> {
    let mut lines = markdown.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }

    let mut yaml = String::new();
    for line in lines {
        if line.trim() == "---" {
            return serde_yaml::from_str(&yaml).ok();
        }
        yaml.push_str(line);
        yaml.push('\n');
    }

    None
}

fn find_built_in_skill(skill_id: &str) -> Option<&'static BuiltInSkillMeta> {
    BUILT_IN_SKILLS.iter().find(|skill| skill.id == skill_id)
}

fn resolve_skill_detail(
    project_path: Option<&str>,
    skill_id: &str,
) -> Result<DesktopSkillDetailDto, String> {
    if let Some(bundled_id) = skill_id.strip_prefix("bundled:") {
        return built_in_skill_detail(skill_id, bundled_id);
    }

    if let Some(local_skill) = discover_local_skills(project_path)?
        .into_iter()
        .find(|skill| skill.id == skill_id)
    {
        let skill_dir = local_skill
            .source_path
            .as_deref()
            .map(PathBuf::from)
            .ok_or_else(|| format!("技能缺少本地路径: {skill_id}"))?;
        let (document_name, document_content) = read_local_skill_document(&skill_dir)?;
        let kind = match find_built_in_skill(skill_id).map(|skill| skill.group) {
            Some(BuiltInSkillGroup::Recommended) => "recommended".to_string(),
            Some(BuiltInSkillGroup::System) => "system".to_string(),
            None => "personal".to_string(),
        };

        return Ok(DesktopSkillDetailDto {
            id: local_skill.id,
            title: local_skill.title,
            description: local_skill.description,
            kind,
            installed: true,
            enabled: local_skill.enabled,
            source: local_skill.source,
            source_path: local_skill.source_path,
            document_name,
            document_content,
            can_install: false,
            can_toggle: true,
            can_delete: true,
        });
    }

    built_in_skill_detail(skill_id, skill_id)
}

fn built_in_skill_detail(entry_id: &str, skill_id: &str) -> Result<DesktopSkillDetailDto, String> {
    let built_in_skill =
        find_built_in_skill(skill_id).ok_or_else(|| format!("未找到技能: {skill_id}"))?;
    let document_content = read_built_in_skill_markdown(skill_id)?;

    Ok(DesktopSkillDetailDto {
        id: entry_id.to_string(),
        title: built_in_skill.title.clone(),
        description: built_in_skill.description.clone(),
        kind: built_in_skill_kind(built_in_skill.group).to_string(),
        installed: true,
        enabled: true,
        source: "bundled".to_string(),
        source_path: bundled_skills_root().ok().map(|root| root.join(skill_id).display().to_string()),
        document_name: "SKILL.md".to_string(),
        document_content,
        can_install: false,
        can_toggle: false,
        can_delete: false,
    })
}

fn read_built_in_skill_markdown(skill_id: &str) -> Result<String, String> {
    let skill_dir = bundled_skill_dir(skill_id)
        .ok_or_else(|| format!("未找到内置技能: {skill_id}"))?;
    let skill_file = skill_dir.get_file("SKILL.md")
        .ok_or_else(|| format!("内置技能缺少 SKILL.md: {skill_id}"))?;

    std::str::from_utf8(skill_file.contents())
        .map(|content| content.to_string())
        .map_err(|err| format!("读取内置技能文档失败: {err}"))
}

fn read_local_skill_document(skill_dir: &Path) -> Result<(String, String), String> {
    let md_path = skill_dir.join("SKILL.md");
    if md_path.is_file() {
        return std::fs::read_to_string(&md_path)
            .map(|content| ("SKILL.md".to_string(), content))
            .map_err(|err| format!("读取 SKILL.md 失败: {err}"));
    }

    let toml_path = skill_dir.join("SKILL.toml");
    if toml_path.is_file() {
        return std::fs::read_to_string(&toml_path)
            .map(|content| ("SKILL.toml".to_string(), content))
            .map_err(|err| format!("读取 SKILL.toml 失败: {err}"));
    }

    Err(format!("技能目录缺少 SKILL.md 或 SKILL.toml: {}", skill_dir.display()))
}

fn resolve_local_skill_dir(
    project_path: Option<&str>,
    skill_id: &str,
) -> Result<PathBuf, String> {
    if skill_id.starts_with("plugin:") {
        return Err("插件技能由所属插件管理，不能单独切换或删除".into());
    }
    let skill = discover_local_skills(project_path)?
        .into_iter()
        .find(|item| item.id == skill_id)
        .ok_or_else(|| format!("未找到可管理的本地技能: {skill_id}"))?;

    skill
        .source_path
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| format!("技能缺少本地路径: {skill_id}"))
}

fn set_local_skill_enabled(
    project_path: Option<&str>,
    skill_id: &str,
    enabled: bool,
) -> Result<String, String> {
    let skill_dir = resolve_local_skill_dir(project_path, skill_id)?;
    let marker_path = local_skill_disabled_marker_path(&skill_dir);

    if enabled {
        if marker_path.exists() {
            std::fs::remove_file(&marker_path).map_err(|err| format!("移除禁用标记失败: {err}"))?;
        }
    } else if !marker_path.exists() {
        std::fs::write(&marker_path, b"disabled\n")
            .map_err(|err| format!("写入禁用标记失败: {err}"))?;
    }

    Ok(skill_dir.display().to_string())
}

fn delete_local_skill(project_path: Option<&str>, skill_id: &str) -> Result<String, String> {
    let skill_dir = resolve_local_skill_dir(project_path, skill_id)?;
    std::fs::remove_dir_all(&skill_dir).map_err(|err| format!("删除技能目录失败: {err}"))?;
    Ok(skill_dir.display().to_string())
}

fn humanize_skill_id(skill_id: &str) -> String {
    let words = skill_id
        .split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    let mut word = first.to_uppercase().to_string();
                    word.push_str(chars.as_str());
                    word
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>();

    if words.is_empty() { skill_id.to_string() } else { words.join(" ") }
}

fn normalize_optional_project_path(project_path: Option<String>) -> Option<String> {
    project_path.and_then(|path| {
        let trimmed = path.trim();
        if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
    })
}

fn resolve_project_path(project_path: &str) -> Result<PathBuf, String> {
    let trimmed = project_path.trim();
    if trimmed.is_empty() {
        return Err("project_path is required".to_string());
    }

    let path = PathBuf::from(trimmed);
    if !path.is_dir() {
        return Err(format!("项目目录不存在: {trimmed}"));
    }
    Ok(path)
}

fn unique_skill_directory(skills_root: &Path) -> PathBuf {
    let base = skills_root.join("new-skill");
    if !base.exists() {
        return base;
    }

    for index in 2..1000 {
        let candidate = skills_root.join(format!("new-skill-{index}"));
        if !candidate.exists() {
            return candidate;
        }
    }

    skills_root.join(format!("new-skill-{}", uuid_suffix()))
}

fn uuid_suffix() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs().to_string())
        .unwrap_or_else(|_| "custom".to_string())
}

fn create_new_skill_scaffold(project_path: &Path) -> Result<String, String> {
    let skills_root = workspace_skills_dir(project_path);
    std::fs::create_dir_all(&skills_root).map_err(|err| format!("创建 skills 目录失败: {err}"))?;

    let skill_dir = unique_skill_directory(&skills_root);
    std::fs::create_dir_all(&skill_dir).map_err(|err| format!("创建技能目录失败: {err}"))?;

    let skill_name =
        skill_dir.file_name().and_then(|name| name.to_str()).unwrap_or("new-skill").to_string();
    let title = skill_name.replace('-', " ");
    let content = NEW_SKILL_TEMPLATE.replace("{name}", &skill_name).replace("{title}", &title);
    std::fs::write(skill_dir.join("SKILL.md"), content)
        .map_err(|err| format!("写入 SKILL.md 失败: {err}"))?;

    Ok(skill_dir.display().to_string())
}

fn install_built_in_skill(project_path: &Path, skill_id: &str) -> Result<String, String> {
    if bundled_skill_dir(skill_id).is_none() {
        return Err(format!("未找到内置技能: {skill_id}"));
    }

    install_bundled_skill(&workspace_skills_dir(project_path), skill_id, None)
        .map(|path| path.display().to_string())
        .map_err(|err| format!("安装内置技能失败: {err:#}"))
}

#[cfg(test)]
#[path = "desktop_skills_tests.rs"]
mod desktop_skills_tests;
