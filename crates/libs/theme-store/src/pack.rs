use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use theme_model::{ThemeDefinition, ThemeIconSource};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::ThemeStore;
use super::assets::{
    MAX_THEME_ICON_BYTES, resolve_theme_asset_path, resolve_theme_icon_asset_path,
    supported_image_extension, validate_relative_asset_name, validate_relative_icon_asset_path,
    validate_svg_icon_bytes,
};

const THEME_JSON: &str = "theme.json";
const ICONS_DIR_ENTRY: &str = "icons/";
const MAX_THEME_PACK_BYTES: u64 = 32 * 1024 * 1024;

struct ValidatedPackAssets {
    image_assets: BTreeSet<String>,
    icon_assets: BTreeSet<String>,
}

struct ArchiveEntries {
    files: BTreeMap<String, usize>,
    icon_files: BTreeMap<String, usize>,
}

pub fn export_theme_dir_to_pack(
    theme_dir: impl AsRef<Path>,
    pack_path: impl AsRef<Path>,
) -> Result<()> {
    let theme_dir = theme_dir.as_ref();
    let pack_path = pack_path.as_ref();
    if !theme_dir.is_dir() {
        bail!("theme directory does not exist: {}", theme_dir.display());
    }

    let theme_json_path = theme_dir.join(THEME_JSON);
    let theme_json = fs::read(&theme_json_path)
        .with_context(|| format!("failed to read theme file {}", theme_json_path.display()))?;
    let definition = parse_and_validate_definition(&theme_json)?;
    let directory_id = theme_dir.file_name().and_then(|name| name.to_str());
    if directory_id != Some(definition.id.as_str()) {
        bail!(
            "theme id mismatch: directory `{}` but theme.json has `{}`",
            directory_id.unwrap_or("(invalid)"),
            definition.id
        );
    }

    let canonical_json =
        serde_json::to_vec_pretty(&definition).context("failed to serialize theme definition")?;
    write_theme_pack(&definition, &canonical_json, Some(theme_dir), pack_path)
}

pub fn export_theme_definition_to_pack(
    definition: &ThemeDefinition,
    pack_path: impl AsRef<Path>,
) -> Result<()> {
    let mut definition = definition.clone();
    definition.normalize();
    definition.validate()?;
    let has_icon_assets =
        definition.icons.overrides.values().any(|source| source.as_asset_path().is_some());
    if !definition.assets.is_empty() || has_icon_assets {
        bail!("theme definition with assets must be exported from its theme directory");
    }
    let theme_json =
        serde_json::to_vec_pretty(&definition).context("failed to serialize theme definition")?;
    write_theme_pack(&definition, &theme_json, None, pack_path)
}

fn write_theme_pack(
    definition: &ThemeDefinition,
    theme_json: &[u8],
    theme_dir: Option<&Path>,
    pack_path: impl AsRef<Path>,
) -> Result<()> {
    let pack_path = pack_path.as_ref();
    let pack_assets = validated_pack_assets(definition)?;
    let mut total_size =
        u64::try_from(theme_json.len()).context("theme definition is too large to package")?;

    for name in &pack_assets.image_assets {
        let theme_dir = theme_dir.context("theme assets require a source directory")?;
        let path = resolve_theme_asset_path(theme_dir, name)?;
        let metadata = fs::symlink_metadata(&path)
            .with_context(|| format!("failed to read theme asset {}", path.display()))?;
        if metadata.file_type().is_symlink() {
            bail!("theme asset must not be a symlink: {}", path.display());
        }
        if !metadata.is_file() {
            bail!("theme asset is not a file: {}", path.display());
        }
        total_size = total_size.checked_add(metadata.len()).context("theme pack size overflow")?;
    }

    let mut icon_payloads = Vec::with_capacity(pack_assets.icon_assets.len());
    if !pack_assets.icon_assets.is_empty() {
        let theme_dir = theme_dir.context("theme icon assets require a source directory")?;
        let icons_dir = theme_dir.join("icons");
        if fs::symlink_metadata(&icons_dir).is_ok_and(|meta| meta.file_type().is_symlink()) {
            bail!("theme icons directory must not be a symlink: {}", icons_dir.display());
        }
        for icon_path in &pack_assets.icon_assets {
            let path = resolve_theme_icon_asset_path(theme_dir, icon_path)?;
            let metadata = fs::symlink_metadata(&path)
                .with_context(|| format!("failed to read theme icon asset {}", path.display()))?;
            if metadata.file_type().is_symlink() {
                bail!("theme icon asset must not be a symlink: {}", path.display());
            }
            if !metadata.is_file() {
                bail!("theme icon asset is not a file: {}", path.display());
            }
            if metadata.len() > MAX_THEME_ICON_BYTES as u64 {
                bail!(
                    "theme icon asset `{icon_path}` exceeds the {} KiB size limit",
                    MAX_THEME_ICON_BYTES / 1024
                );
            }
            let file = fs::File::open(&path)
                .with_context(|| format!("failed to open theme icon asset {}", path.display()))?;
            let mut bytes = Vec::new();
            file.take((MAX_THEME_ICON_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
                .with_context(|| format!("failed to read theme icon asset {}", path.display()))?;
            validate_svg_icon_bytes(&bytes)
                .with_context(|| format!("invalid theme icon asset `{icon_path}`"))?;
            let icon_len = u64::try_from(bytes.len()).context("theme icon asset size overflow")?;
            total_size = total_size.checked_add(icon_len).context("theme pack size overflow")?;
            icon_payloads.push((icon_path.clone(), bytes));
        }
    }

    ensure_size_within_limit(total_size)?;

    let cursor = Cursor::new(Vec::new());
    let mut archive = ZipWriter::new(cursor);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    archive.start_file(THEME_JSON, options).context("failed to add theme.json to theme pack")?;
    archive.write_all(theme_json).context("failed to write theme.json to theme pack")?;

    for name in &pack_assets.image_assets {
        let theme_dir = theme_dir.context("theme assets require a source directory")?;
        let path = resolve_theme_asset_path(theme_dir, name)?;
        archive
            .start_file(name, options)
            .with_context(|| format!("failed to add theme asset `{name}` to theme pack"))?;
        let mut source = fs::File::open(&path)
            .with_context(|| format!("failed to open theme asset {}", path.display()))?;
        std::io::copy(&mut source, &mut archive)
            .with_context(|| format!("failed to write theme asset `{name}` to theme pack"))?;
    }

    for (icon_path, bytes) in icon_payloads {
        archive
            .start_file(&icon_path, options)
            .with_context(|| format!("failed to add theme icon `{icon_path}` to theme pack"))?;
        archive
            .write_all(&bytes)
            .with_context(|| format!("failed to write theme icon `{icon_path}` to theme pack"))?;
    }

    let pack_bytes = archive.finish().context("failed to finish theme pack")?.into_inner();
    fs::write(pack_path, pack_bytes)
        .with_context(|| format!("failed to write theme pack {}", pack_path.display()))?;
    Ok(())
}

pub fn import_theme_pack_into_store(
    pack_path: impl AsRef<Path>,
    store: &ThemeStore,
) -> Result<ThemeDefinition> {
    let pack_path = pack_path.as_ref();
    let file = fs::File::open(pack_path)
        .with_context(|| format!("failed to open theme pack {}", pack_path.display()))?;
    let mut archive = ZipArchive::new(file)
        .with_context(|| format!("failed to read theme pack {}", pack_path.display()))?;
    let entries = inspect_archive(&mut archive)?;
    let theme_index = *entries.files.get(THEME_JSON).context("theme pack is missing theme.json")?;
    let mut actual_total_bytes = 0u64;
    let theme_json = read_archive_entry(&mut archive, theme_index, THEME_JSON)?;
    actual_total_bytes = accumulate_pack_bytes(actual_total_bytes, theme_json.len())?;

    let mut definition = parse_and_validate_definition(&theme_json)?;
    let pack_assets = validated_pack_assets(&definition)?;

    let mut validated_icon_bytes = BTreeMap::new();
    for (icon_name, &index) in &entries.icon_files {
        let bytes = read_archive_icon_entry(&mut archive, index, icon_name)?;
        actual_total_bytes = accumulate_pack_bytes(actual_total_bytes, bytes.len())?;
        validate_svg_icon_bytes(&bytes)
            .with_context(|| format!("theme pack contains invalid icon `{icon_name}`"))?;
        validated_icon_bytes.insert(icon_name.clone(), bytes);
    }

    let mut image_assets = Vec::with_capacity(pack_assets.image_assets.len());
    for name in pack_assets.image_assets {
        let index = *entries
            .files
            .get(&name)
            .with_context(|| format!("theme pack is missing declared asset `{name}`"))?;
        let bytes = read_archive_entry(&mut archive, index, &name)?;
        actual_total_bytes = accumulate_pack_bytes(actual_total_bytes, bytes.len())?;
        image_assets.push((name, bytes));
    }

    let mut icon_assets = Vec::with_capacity(pack_assets.icon_assets.len());
    for icon_path in pack_assets.icon_assets {
        let bytes = validated_icon_bytes
            .remove(&icon_path)
            .with_context(|| format!("theme pack is missing declared icon asset `{icon_path}`"))?;
        icon_assets.push((icon_path, bytes));
    }

    let (installed_id, theme_dir) = create_unique_theme_dir(store, &definition.id)?;
    definition.id = installed_id;
    let install_result =
        install_validated_theme(&theme_dir, &definition, &image_assets, &icon_assets)
            .and_then(|()| store.load(&definition.id));
    match install_result {
        Ok(installed) => Ok(installed),
        Err(err) => {
            let _ = fs::remove_dir_all(&theme_dir);
            Err(err)
        }
    }
}

fn inspect_archive<R: Read + std::io::Seek>(archive: &mut ZipArchive<R>) -> Result<ArchiveEntries> {
    let mut files = BTreeMap::new();
    let mut icon_files = BTreeMap::new();
    let mut seen_icons_dir = false;
    let mut total_size = 0u64;

    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .with_context(|| format!("failed to inspect theme pack entry {index}"))?;
        let name = entry.name()?.into_owned();
        if entry.is_symlink() {
            bail!("theme pack entry `{name}` must not be a symlink");
        }
        if name == ICONS_DIR_ENTRY {
            if !entry.is_dir() || entry.size() != 0 {
                bail!("invalid theme pack directory entry `{name}`");
            }
            if seen_icons_dir {
                bail!("theme pack contains duplicate entry `{name}`");
            }
            seen_icons_dir = true;
            continue;
        }
        if entry.is_dir() {
            bail!("invalid theme pack directory entry `{name}`");
        }

        if name.starts_with(ICONS_DIR_ENTRY) {
            validate_relative_icon_asset_path(&name)?;
            if entry.size() > MAX_THEME_ICON_BYTES as u64 {
                bail!(
                    "theme pack icon `{name}` exceeds the {} KiB size limit",
                    MAX_THEME_ICON_BYTES / 1024
                );
            }
            if icon_files.insert(name.clone(), index).is_some() {
                bail!("theme pack contains duplicate entry `{name}`");
            }
        } else {
            validate_archive_entry_name(&name)?;
            if files.insert(name.clone(), index).is_some() {
                bail!("theme pack contains duplicate entry `{name}`");
            }
        }

        total_size = total_size.checked_add(entry.size()).context("theme pack size overflow")?;
        ensure_size_within_limit(total_size)?;
    }

    Ok(ArchiveEntries { files, icon_files })
}

fn validate_archive_entry_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.starts_with('/')
        || name.starts_with('\\')
        || name.contains("..")
        || name.contains('/')
        || name.contains('\\')
    {
        bail!(
            "invalid theme pack entry path `{name}`: expected a single relative filename or `icons/<slot>.svg`"
        );
    }
    Ok(())
}

fn read_archive_entry<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    index: usize,
    name: &str,
) -> Result<Vec<u8>> {
    let entry = archive
        .by_index(index)
        .with_context(|| format!("failed to open theme pack entry `{name}`"))?;
    let mut bytes = Vec::new();
    entry
        .take(MAX_THEME_PACK_BYTES + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("failed to read theme pack entry `{name}`"))?;
    ensure_size_within_limit(u64::try_from(bytes.len()).context("theme pack entry is too large")?)?;
    Ok(bytes)
}

fn read_archive_icon_entry<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    index: usize,
    name: &str,
) -> Result<Vec<u8>> {
    let entry = archive
        .by_index(index)
        .with_context(|| format!("failed to open theme pack icon `{name}`"))?;
    let mut bytes = Vec::new();
    entry
        .take((MAX_THEME_ICON_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .with_context(|| format!("failed to read theme pack icon `{name}`"))?;
    if bytes.len() > MAX_THEME_ICON_BYTES {
        bail!(
            "theme pack icon `{name}` exceeds the {} KiB size limit",
            MAX_THEME_ICON_BYTES / 1024
        );
    }
    Ok(bytes)
}

fn accumulate_pack_bytes(current: u64, added: usize) -> Result<u64> {
    let added = u64::try_from(added).context("theme pack entry is too large")?;
    let next = current.checked_add(added).context("theme pack size overflow")?;
    ensure_size_within_limit(next)?;
    Ok(next)
}

fn parse_and_validate_definition(bytes: &[u8]) -> Result<ThemeDefinition> {
    let mut definition: ThemeDefinition =
        serde_json::from_slice(bytes).context("failed to parse theme.json")?;
    definition.normalize();
    definition.validate()?;
    Ok(definition)
}

fn validated_pack_assets(definition: &ThemeDefinition) -> Result<ValidatedPackAssets> {
    let image_names = [
        definition.assets.cover.as_deref(),
        definition.assets.background.as_deref(),
        definition.assets.chat_header.as_deref(),
        definition.assets.chat_body.as_deref(),
        definition.assets.chat_input.as_deref(),
        definition.assets.sidebar_bg.as_deref(),
        definition.assets.composer_rim_texture.as_deref(),
    ];
    let mut image_assets = BTreeSet::new();
    for name in image_names.into_iter().flatten() {
        validate_relative_asset_name(name)?;
        if supported_image_extension(Path::new(name)).is_none() {
            bail!(
                "unsupported image extension for theme asset `{name}` (allowed: png, jpg, jpeg, webp)"
            );
        }
        image_assets.insert(name.to_string());
    }

    let mut icon_assets = BTreeSet::new();
    for source in definition.icons.overrides.values() {
        if let ThemeIconSource::Asset { path } = source {
            validate_relative_icon_asset_path(path)?;
            icon_assets.insert(path.clone());
        }
    }

    Ok(ValidatedPackAssets { image_assets, icon_assets })
}

fn create_unique_theme_dir(store: &ThemeStore, base_id: &str) -> Result<(String, PathBuf)> {
    let themes_root = store
        .theme_asset_path(base_id, THEME_JSON)
        .parent()
        .and_then(Path::parent)
        .context("failed to resolve themes root")?
        .to_path_buf();
    fs::create_dir_all(&themes_root)
        .with_context(|| format!("failed to create themes root {}", themes_root.display()))?;

    for suffix in 1..=10_000u32 {
        let candidate = theme_id_candidate(base_id, suffix);
        let theme_dir = themes_root.join(&candidate);
        match fs::create_dir(&theme_dir) {
            Ok(()) => return Ok((candidate, theme_dir)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(err) => {
                return Err(err).with_context(|| {
                    format!("failed to create theme directory {}", theme_dir.display())
                });
            }
        }
    }
    bail!("failed to allocate a unique id for imported theme `{base_id}`")
}

fn theme_id_candidate(base_id: &str, suffix: u32) -> String {
    if suffix == 1 {
        return base_id.to_string();
    }
    let suffix = format!("-{suffix}");
    let base_len = 64usize.saturating_sub(suffix.len());
    format!("{}{}", &base_id[..base_id.len().min(base_len)], suffix)
}

fn install_validated_theme(
    theme_dir: &Path,
    definition: &ThemeDefinition,
    image_assets: &[(String, Vec<u8>)],
    icon_assets: &[(String, Vec<u8>)],
) -> Result<()> {
    for (name, bytes) in image_assets {
        let path = resolve_theme_asset_path(theme_dir, name)?;
        fs::write(&path, bytes)
            .with_context(|| format!("failed to write theme asset {}", path.display()))?;
    }
    if !icon_assets.is_empty() {
        let icons_dir = theme_dir.join("icons");
        fs::create_dir_all(&icons_dir).with_context(|| {
            format!("failed to create theme icons directory {}", icons_dir.display())
        })?;
        for (relative, bytes) in icon_assets {
            let path = resolve_theme_icon_asset_path(theme_dir, relative)?;
            fs::write(&path, bytes)
                .with_context(|| format!("failed to write theme icon asset {}", path.display()))?;
        }
    }
    let theme_json =
        serde_json::to_vec_pretty(definition).context("failed to serialize theme definition")?;
    let theme_json_path = theme_dir.join(THEME_JSON);
    fs::write(&theme_json_path, theme_json)
        .with_context(|| format!("failed to write theme file {}", theme_json_path.display()))?;
    Ok(())
}

fn ensure_size_within_limit(size: u64) -> Result<()> {
    if size > MAX_THEME_PACK_BYTES {
        bail!(
            "theme pack exceeds the {} MiB uncompressed size limit",
            MAX_THEME_PACK_BYTES / 1024 / 1024
        );
    }
    Ok(())
}
