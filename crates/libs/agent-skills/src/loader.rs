use crate::types::{Skill, SkillLoadMode, SkillManifest, SkillMetadataManifest};
use anyhow::{Context, Result};
use config_skills::SkillSecurityConfig;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, RwLock};
use std::time::UNIX_EPOCH;

const MAX_SKILL_DIR_CACHE_ENTRIES: usize = 512;
const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SkillCacheKey {
    canonical_dir: PathBuf,
    security_bits: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SkillDirFingerprint {
    file_count: u64,
    max_mtime_ns: u128,
    total_bytes: u64,
    metadata_hash: u64,
}

struct CachedSkillDirEntry {
    fingerprint: SkillDirFingerprint,
    last_used: u64,
    slots: [Option<Option<Arc<Skill>>>; 4],
}

static SKILL_DIR_CACHE: LazyLock<RwLock<HashMap<SkillCacheKey, CachedSkillDirEntry>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));
static SKILL_DIR_CACHE_TICK: AtomicU64 = AtomicU64::new(1);

#[cfg(test)]
static TEST_AUDIT_COUNTS: LazyLock<std::sync::Mutex<HashMap<PathBuf, usize>>> =
    LazyLock::new(|| std::sync::Mutex::new(HashMap::new()));

#[cfg(test)]
fn record_test_audit(canonical_dir: &Path) {
    let mut counts = TEST_AUDIT_COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    *counts.entry(canonical_dir.to_path_buf()).or_insert(0) += 1;
}

#[cfg(test)]
fn test_audit_count(dir: &Path) -> usize {
    let canonical = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let counts = TEST_AUDIT_COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    counts.get(&canonical).copied().unwrap_or(0)
}

fn fnv_update(hash: &mut u64, bytes: &[u8]) {
    for &byte in bytes {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }
}

fn security_config_fingerprint(security: &SkillSecurityConfig) -> u8 {
    let SkillSecurityConfig {
        require_manifest,
        reject_symlinks,
        reject_script_files,
        reject_oversized_text_files,
        detect_high_risk_content,
        detect_shell_chaining,
        validate_manifest,
        validate_markdown_links,
    } = security;
    u8::from(*require_manifest)
        | (u8::from(*reject_symlinks) << 1)
        | (u8::from(*reject_script_files) << 2)
        | (u8::from(*reject_oversized_text_files) << 3)
        | (u8::from(*detect_high_risk_content) << 4)
        | (u8::from(*detect_shell_chaining) << 5)
        | (u8::from(*validate_manifest) << 6)
        | (u8::from(*validate_markdown_links) << 7)
}

fn cache_slot_index(markdown_only: bool, load_mode: SkillLoadMode) -> usize {
    (usize::from(markdown_only) << 1) | usize::from(matches!(load_mode, SkillLoadMode::Full))
}

fn compute_skill_dir_fingerprint(canonical_root: &Path) -> Result<SkillDirFingerprint> {
    let mut stack = vec![canonical_root.to_path_buf()];
    let mut file_count = 0u64;
    let mut max_mtime_ns = 0u128;
    let mut total_bytes = 0u64;
    let mut hash = FNV_OFFSET_BASIS;

    while let Some(current) = stack.pop() {
        let metadata = std::fs::symlink_metadata(&current)
            .with_context(|| format!("failed to read metadata for {}", current.display()))?;
        let rel = current.strip_prefix(canonical_root).unwrap_or(&current);
        fnv_update(&mut hash, rel.as_os_str().as_encoded_bytes());
        fnv_update(&mut hash, &[0xff]);

        let file_type = metadata.file_type();
        let kind_tag = if file_type.is_symlink() {
            2u8
        } else if file_type.is_dir() {
            0u8
        } else if file_type.is_file() {
            1u8
        } else {
            3u8
        };
        let len = metadata.len();
        let mtime_ns = metadata
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0u128, |d| d.as_nanos());

        max_mtime_ns = max_mtime_ns.max(mtime_ns);
        if file_type.is_file() {
            file_count = file_count.saturating_add(1);
            total_bytes = total_bytes.saturating_add(len);
        } else if file_type.is_symlink() {
            file_count = file_count.saturating_add(1);
            if let Ok(target) = std::fs::read_link(&current) {
                fnv_update(&mut hash, target.as_os_str().as_encoded_bytes());
            }
        }

        fnv_update(&mut hash, &[kind_tag]);
        fnv_update(&mut hash, &len.to_le_bytes());
        fnv_update(&mut hash, &mtime_ns.to_le_bytes());
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            fnv_update(&mut hash, &metadata.ino().to_le_bytes());
            fnv_update(&mut hash, &metadata.ctime().to_le_bytes());
            fnv_update(&mut hash, &metadata.ctime_nsec().to_le_bytes());
        }

        if file_type.is_dir() {
            let mut children = Vec::new();
            for entry in std::fs::read_dir(&current)
                .with_context(|| format!("failed to read directory {}", current.display()))?
            {
                children.push(entry?.path());
            }
            children.sort();
            for child in children.into_iter().rev() {
                stack.push(child);
            }
        }
    }

    Ok(SkillDirFingerprint { file_count, max_mtime_ns, total_bytes, metadata_hash: hash })
}

fn adapt_cached_skill_for_path(skill: &Arc<Skill>, requested_dir: &Path) -> Arc<Skill> {
    if skill.location.as_ref().and_then(|loc| loc.parent()) == Some(requested_dir) {
        return Arc::clone(skill);
    }
    let mut cloned = (**skill).clone();
    if let Some(loc) = skill.location.as_ref()
        && let Some(file_name) = loc.file_name()
    {
        let is_md = file_name.to_str().is_some_and(|name| name.eq_ignore_ascii_case("SKILL.md"));
        if is_md && requested_dir.file_name() != loc.parent().and_then(Path::file_name) {
            cloned.name =
                requested_dir.file_name().and_then(|n| n.to_str()).unwrap_or("unknown").to_string();
        }
        cloned.location = Some(requested_dir.join(file_name));
    }
    Arc::new(cloned)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum StringOrStrings {
    One(String),
    Many(Vec<String>),
}

impl StringOrStrings {
    fn into_vec(self) -> Vec<String> {
        match self {
            Self::One(value) => sanitize_frontmatter_value(Some(&value)).into_iter().collect(),
            Self::Many(values) => values
                .into_iter()
                .filter_map(|value| sanitize_frontmatter_value(Some(&value)))
                .collect(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct MarkdownSkillFrontmatter {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    when_to_use: Option<String>,
    #[serde(default, rename = "allowed-tools")]
    allowed_tools: Option<StringOrStrings>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default, rename = "disable-model-invocation")]
    disable_model_invocation: bool,
    #[serde(default = "default_user_invocable", rename = "user-invocable")]
    user_invocable: bool,
    #[serde(default)]
    hooks: Option<serde_yaml::Value>,
    #[serde(default)]
    context: Option<String>,
    #[serde(default)]
    paths: Option<StringOrStrings>,
    #[serde(default)]
    effort: Option<String>,
    #[serde(default, rename = "argument-hint")]
    argument_hint: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MarkdownSkillMetadata {
    pub display_name: Option<String>,
    pub description: Option<String>,
}

fn default_user_invocable() -> bool {
    true
}

pub fn read_markdown_skill_metadata(path: &Path) -> Result<MarkdownSkillMetadata> {
    let content = std::fs::read_to_string(path)?;
    Ok(parse_markdown_skill_metadata(&content))
}

pub fn parse_markdown_skill_metadata(content: &str) -> MarkdownSkillMetadata {
    let (frontmatter, body) = parse_markdown_frontmatter_and_body(content);
    let display_name =
        frontmatter.as_ref().and_then(|meta| sanitize_frontmatter_value(meta.name.as_deref()));
    let description = frontmatter
        .as_ref()
        .and_then(|meta| sanitize_frontmatter_value(meta.description.as_deref()))
        .or_else(|| extract_description_from_body(body));

    MarkdownSkillMetadata { display_name, description }
}

fn split_markdown_frontmatter(content: &str) -> (Option<&str>, &str) {
    let mut parts = content.split_inclusive('\n');
    let Some(first) = parts.next() else {
        return (None, content);
    };
    if first.trim() != "---" {
        return (None, content);
    }

    let start = first.len();
    let mut consumed = start;
    for part in parts {
        if part.trim() == "---" {
            let yaml = &content[start..consumed];
            let body = &content[consumed + part.len()..];
            return (Some(yaml), body);
        }
        consumed += part.len();
    }

    (None, content)
}

fn parse_markdown_frontmatter_and_body(content: &str) -> (Option<MarkdownSkillFrontmatter>, &str) {
    let (yaml, body) = split_markdown_frontmatter(content);
    let frontmatter = yaml.and_then(|raw| serde_yaml::from_str(raw).ok());
    (frontmatter, body)
}

fn sanitize_frontmatter_value(value: Option<&str>) -> Option<String> {
    value.map(str::trim).filter(|value| !value.is_empty()).map(ToString::to_string)
}

fn extract_description_from_body(content: &str) -> Option<String> {
    content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#') && *line != "---")
        .map(ToString::to_string)
}

pub fn load_skills_from_directory(
    skills_dir: &Path,
    load_mode: SkillLoadMode,
    security: &SkillSecurityConfig,
) -> Vec<Skill> {
    load_skills_from_directory_arcs(skills_dir, load_mode, security)
        .into_iter()
        .map(|skill| (*skill).clone())
        .collect()
}

pub fn load_skills_from_directory_arcs(
    skills_dir: &Path,
    load_mode: SkillLoadMode,
    security: &SkillSecurityConfig,
) -> Vec<Arc<Skill>> {
    if !skills_dir.exists() {
        return Vec::new();
    }

    crate::discovery::discover_skill_directories(skills_dir)
        .into_iter()
        .filter_map(|path| match load_skill_directory_arc(&path, load_mode, security, false) {
            Ok(skill) => skill,
            Err(error) => {
                tracing::warn!("skipping skill directory {}: {error:#}", path.display());
                None
            }
        })
        .collect()
}

pub fn load_skill_directory(
    path: &Path,
    load_mode: SkillLoadMode,
    security: &SkillSecurityConfig,
    markdown_only: bool,
) -> Result<Option<Skill>> {
    Ok(load_skill_directory_arc(path, load_mode, security, markdown_only)?
        .map(|skill| (*skill).clone()))
}

pub fn load_skill_directory_arc(
    path: &Path,
    load_mode: SkillLoadMode,
    security: &SkillSecurityConfig,
    markdown_only: bool,
) -> Result<Option<Arc<Skill>>> {
    if crate::local::is_local_skill_disabled(path) {
        return Ok(None);
    }
    if !path.exists() || !path.is_dir() {
        let report = crate::audit::audit_skill_directory_with_security(path, security)?;
        anyhow::ensure!(report.is_clean(), "insecure skill directory: {}", report.summary());
        return Ok(None);
    }

    let canonical_dir = path
        .canonicalize()
        .with_context(|| format!("failed to canonicalize {}", path.display()))?;
    let fingerprint = compute_skill_dir_fingerprint(&canonical_dir)?;
    let key = SkillCacheKey {
        canonical_dir: canonical_dir.clone(),
        security_bits: security_config_fingerprint(security),
    };
    let slot_idx = cache_slot_index(markdown_only, load_mode);

    let audit_cached = {
        let cache = SKILL_DIR_CACHE.read().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = cache.get(&key).filter(|entry| entry.fingerprint == fingerprint) {
            if let Some(cached) = &entry.slots[slot_idx] {
                return Ok(cached.as_ref().map(|skill| adapt_cached_skill_for_path(skill, path)));
            }
            true
        } else {
            false
        }
    };

    if !audit_cached {
        #[cfg(test)]
        record_test_audit(&canonical_dir);
        let report = crate::audit::audit_skill_directory_with_security(path, security)?;
        if !report.is_clean() {
            let mut cache = SKILL_DIR_CACHE.write().unwrap_or_else(|e| e.into_inner());
            cache.remove(&key);
            anyhow::bail!("insecure skill directory: {}", report.summary());
        }
    }

    let loaded = load_skill_manifest(path, load_mode, markdown_only)?.map(Arc::new);
    let tick = SKILL_DIR_CACHE_TICK.fetch_add(1, Ordering::Relaxed);
    {
        let mut cache = SKILL_DIR_CACHE.write().unwrap_or_else(|e| e.into_inner());
        if !cache.contains_key(&key) && cache.len() >= MAX_SKILL_DIR_CACHE_ENTRIES {
            if let Some(evict_key) =
                cache.iter().min_by_key(|(_, entry)| entry.last_used).map(|(k, _)| k.clone())
            {
                cache.remove(&evict_key);
            }
        }
        let entry = cache.entry(key).or_insert_with(|| CachedSkillDirEntry {
            fingerprint,
            last_used: tick,
            slots: [None, None, None, None],
        });
        if entry.fingerprint != fingerprint {
            entry.fingerprint = fingerprint;
            entry.slots = [None, None, None, None];
        }
        entry.last_used = tick;
        entry.slots[slot_idx] = Some(loaded.clone());
    }

    Ok(loaded)
}

fn load_skill_manifest(
    path: &Path,
    load_mode: SkillLoadMode,
    markdown_only: bool,
) -> Result<Option<Skill>> {
    let manifest_path = path.join("SKILL.toml");
    let md_path = path.join("SKILL.md");
    if !markdown_only && manifest_path.exists() {
        load_skill_toml(&manifest_path, load_mode).map(Some)
    } else if md_path.exists() {
        load_skill_md(&md_path, path, load_mode).map(Some)
    } else {
        Ok(None)
    }
}

pub(crate) fn load_skill_toml(path: &Path, load_mode: SkillLoadMode) -> Result<Skill> {
    let content = std::fs::read_to_string(path)?;

    match load_mode {
        SkillLoadMode::Full => {
            let manifest: SkillManifest = toml::from_str(&content)
                .map_err(|_| anyhow::anyhow!("invalid skill TOML manifest: {}", path.display()))?;

            Ok(Skill {
                name: manifest.skill.name,
                description: manifest.skill.description,
                version: manifest.skill.version,
                author: manifest.skill.author,
                tags: manifest.skill.tags,
                tools: manifest.tools,
                prompts: manifest.prompts,
                location: Some(path.to_path_buf()),
                ..Skill::default()
            })
        }
        SkillLoadMode::MetadataOnly => {
            let manifest: SkillMetadataManifest = toml::from_str(&content)
                .map_err(|_| anyhow::anyhow!("invalid skill TOML manifest: {}", path.display()))?;

            Ok(Skill {
                name: manifest.skill.name,
                description: manifest.skill.description,
                version: manifest.skill.version,
                author: manifest.skill.author,
                tags: manifest.skill.tags,
                tools: Vec::new(),
                prompts: Vec::new(),
                location: Some(path.to_path_buf()),
                ..Skill::default()
            })
        }
    }
}

fn load_skill_md(path: &Path, dir: &Path, load_mode: SkillLoadMode) -> Result<Skill> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("unknown").to_string();
    let content = std::fs::read_to_string(path)?;
    let (frontmatter, body) = parse_markdown_frontmatter_and_body(&content);
    let description = frontmatter
        .as_ref()
        .and_then(|meta| sanitize_frontmatter_value(meta.description.as_deref()))
        .or_else(|| extract_description_from_body(body))
        .unwrap_or_else(|| "No description".to_string());
    let (
        when_to_use,
        allowed_tools,
        model,
        disable_model_invocation,
        user_invocable,
        hooks,
        context,
        paths,
        effort,
        argument_hint,
    ) = match frontmatter {
        Some(meta) => (
            frontmatter_string(meta.when_to_use.as_deref()),
            meta.allowed_tools.map(StringOrStrings::into_vec).unwrap_or_default(),
            frontmatter_string(meta.model.as_deref()),
            meta.disable_model_invocation,
            meta.user_invocable,
            meta.hooks.and_then(|hooks| serde_json::to_value(hooks).ok()),
            frontmatter_string(meta.context.as_deref()),
            meta.paths.map(StringOrStrings::into_vec).unwrap_or_default(),
            frontmatter_string(meta.effort.as_deref()),
            frontmatter_string(meta.argument_hint.as_deref()),
        ),
        None => (
            None,
            Vec::new(),
            None,
            false,
            default_user_invocable(),
            None,
            None,
            Vec::new(),
            None,
            None,
        ),
    };
    let prompts = match load_mode {
        SkillLoadMode::Full => vec![content],
        SkillLoadMode::MetadataOnly => Vec::new(),
    };

    Ok(Skill {
        name,
        description,
        short_description: None,
        plugin_source: None,
        agent_metadata: None,
        version: "0.1.0".to_string(),
        author: None,
        tags: Vec::new(),
        tools: Vec::new(),
        prompts,
        location: Some(path.to_path_buf()),
        when_to_use,
        allowed_tools,
        model,
        disable_model_invocation,
        user_invocable,
        hooks,
        context,
        paths,
        effort,
        argument_hint,
    })
}

fn frontmatter_string(value: Option<&str>) -> Option<String> {
    sanitize_frontmatter_value(value)
}

#[cfg(test)]
fn extract_description(content: &str) -> String {
    parse_markdown_skill_metadata(content)
        .description
        .unwrap_or_else(|| "No description".to_string())
}

#[cfg(test)]
fn extract_description_from_markdown(path: &Path) -> Result<String> {
    Ok(read_markdown_skill_metadata(path)?
        .description
        .unwrap_or_else(|| "No description".to_string()))
}
#[cfg(test)]
#[path = "loader_tests.rs"]
mod loader_tests;
