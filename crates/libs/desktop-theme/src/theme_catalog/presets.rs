use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use include_dir::{Dir, include_dir};

static BUNDLED_PRESETS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/assets/presets");

pub const SHIJU_THEME_ID: &str = "shiju";
pub const MONOCHROME_THEME_ID: &str = "shiju-monochrome";
pub const OBSIDIAN_GLASS_THEME_ID: &str = "obsidian-glass";
pub const PORCELAIN_GLASS_THEME_ID: &str = "porcelain-glass";
pub const WINDOWS_XP_BLISS_THEME_ID: &str = "windows-xp-bliss";
pub const WINDOWS_XP_BLISS_DARK_THEME_ID: &str = "windows-xp-bliss-dark";
pub const WINDOWS_XP_CLASSIC_THEME_ID: &str = "windows-xp-classic";
pub const WINDOWS_XP_CLASSIC_DARK_THEME_ID: &str = "windows-xp-classic-dark";
pub const WINDOWS_7_AERO_THEME_ID: &str = "windows-7-aero";
pub const WINDOWS_7_AERO_DARK_THEME_ID: &str = "windows-7-aero-dark";
pub const WINDOWS_7_GLASS_THEME_ID: &str = "windows-7-glass";
pub const WINDOWS_7_GLASS_DARK_THEME_ID: &str = "windows-7-glass-dark";
pub const QQ_2009_THEME_ID: &str = "qq-2009";
pub const QQ_2009_DARK_THEME_ID: &str = "qq-2009-dark";
pub const WECHAT_THEME_ID: &str = "wechat";
pub const WECHAT_DARK_THEME_ID: &str = "wechat-dark";
pub const CROSSFIRE_THEME_ID: &str = "crossfire";
pub const CROSSFIRE_DARK_THEME_ID: &str = "crossfire-dark";
pub const QQ_SPEED_THEME_ID: &str = "qq-speed";
pub const QQ_SPEED_DARK_THEME_ID: &str = "qq-speed-dark";
pub const NEED_FOR_SPEED_THEME_ID: &str = "need-for-speed";
pub const NEED_FOR_SPEED_DARK_THEME_ID: &str = "need-for-speed-dark";
pub const AVA_WARFARE_THEME_ID: &str = "ava-warfare";
pub const AVA_WARFARE_DARK_THEME_ID: &str = "ava-warfare-dark";
pub const HONOR_OF_KINGS_THEME_ID: &str = "honor-of-kings";
pub const HONOR_OF_KINGS_DARK_THEME_ID: &str = "honor-of-kings-dark";
pub const DOTA1_ANCIENTS_THEME_ID: &str = "dota1-ancients";
pub const DOTA1_ANCIENTS_DARK_THEME_ID: &str = "dota1-ancients-dark";
pub const DOTA2_MAP_THEME_ID: &str = "dota2-map";
pub const DOTA2_MAP_DARK_THEME_ID: &str = "dota2-map-dark";
pub const QQ_XUANWU_THEME_ID: &str = "qq-xuanwu";
pub const AUDITION_THEME_ID: &str = "audition";
pub const QQ_XUANWU_DARK_THEME_ID: &str = "qq-xuanwu-dark";
pub const AUDITION_DARK_THEME_ID: &str = "audition-dark";
pub const COUNTER_STRIKE_THEME_ID: &str = "counter-strike";
pub const COUNTER_STRIKE_DARK_THEME_ID: &str = "counter-strike-dark";
pub const TTPLAYER_CLASSIC_THEME_ID: &str = "ttplayer-classic";
pub const TTPLAYER_CLASSIC_DARK_THEME_ID: &str = "ttplayer-classic-dark";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnsurePresetsReport {
    pub seeded: Vec<String>,
    pub skipped: Vec<String>,
}

pub fn list_bundled_preset_ids() -> Vec<String> {
    let mut ids: Vec<String> = BUNDLED_PRESETS.dirs().filter_map(|dir| dir_id(dir)).collect();
    ids.sort();
    ids
}

pub fn is_bundled_preset_id(id: &str) -> bool {
    let id = id.trim();
    if id.is_empty() {
        return false;
    }
    BUNDLED_PRESETS.get_dir(id).is_some()
}

pub fn ensure_bundled_presets(themes_root: impl AsRef<Path>) -> Result<EnsurePresetsReport> {
    let themes_root = themes_root.as_ref();
    fs::create_dir_all(themes_root)
        .with_context(|| format!("failed to create themes root {}", themes_root.display()))?;

    let mut report = EnsurePresetsReport::default();
    let mut dirs: Vec<&Dir<'_>> = BUNDLED_PRESETS.dirs().collect();
    dirs.sort_by_key(|dir| dir.path());

    for dir in dirs {
        let Some(id) = dir_id(dir) else {
            continue;
        };
        let theme_json = themes_root.join(&id).join("theme.json");
        if theme_json.is_file() {
            report.skipped.push(id);
            continue;
        }
        seed_embedded_dir(dir, themes_root).with_context(|| {
            format!("failed to seed bundled preset `{id}` into {}", themes_root.display())
        })?;
        if !theme_json.is_file() {
            bail!(
                "bundled preset `{id}` is missing theme.json after seed at {}",
                theme_json.display()
            );
        }
        report.seeded.push(id);
    }

    Ok(report)
}

pub fn bundled_preset_is_modified(themes_root: impl AsRef<Path>, id: &str) -> Result<bool> {
    let id = id.trim();
    let Some(embedded) = BUNDLED_PRESETS.get_dir(id) else {
        bail!("unknown bundled preset id `{id}`");
    };

    embedded_dir_is_modified(embedded, themes_root.as_ref())
}

pub fn restore_bundled_preset(themes_root: impl AsRef<Path>, id: &str) -> Result<()> {
    let themes_root = themes_root.as_ref();
    let id = id.trim();
    let Some(embedded) = BUNDLED_PRESETS.get_dir(id) else {
        bail!("unknown bundled preset id `{id}`");
    };

    let preset_dir = themes_root.join(id);
    match fs::remove_dir_all(&preset_dir) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(err).with_context(|| {
                format!("failed to remove local bundled preset directory {}", preset_dir.display())
            });
        }
    }

    seed_embedded_dir(embedded, themes_root).with_context(|| {
        format!("failed to restore bundled preset `{id}` into {}", themes_root.display())
    })?;

    let theme_json = preset_dir.join("theme.json");
    if !theme_json.is_file() {
        bail!(
            "bundled preset `{id}` is missing theme.json after restore at {}",
            theme_json.display()
        );
    }

    Ok(())
}

fn dir_id(dir: &Dir<'_>) -> Option<String> {
    dir.path()
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string)
        .filter(|id| !id.is_empty())
}

fn embedded_dir_is_modified(embedded: &Dir<'_>, themes_root: &Path) -> Result<bool> {
    for file in embedded.files() {
        let local_path = join_embedded_path(themes_root, file.path())?;
        let local_contents = match fs::read(&local_path) {
            Ok(contents) => contents,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(true),
            Err(err) => {
                return Err(err).with_context(|| {
                    format!("failed to read local theme asset {}", local_path.display())
                });
            }
        };
        if local_contents != file.contents() {
            return Ok(true);
        }
    }
    for child in embedded.dirs() {
        if embedded_dir_is_modified(child, themes_root)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn seed_embedded_dir(embedded: &Dir<'_>, themes_root: &Path) -> Result<()> {
    for file in embedded.files() {
        let dest = join_embedded_path(themes_root, file.path())?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("failed to create theme asset directory {}", parent.display())
            })?;
        }
        fs::write(&dest, file.contents())
            .with_context(|| format!("failed to write theme asset {}", dest.display()))?;
    }
    for child in embedded.dirs() {
        seed_embedded_dir(child, themes_root)?;
    }
    Ok(())
}

fn join_embedded_path(themes_root: &Path, relative: &Path) -> Result<PathBuf> {
    if relative.is_absolute() {
        bail!("embedded theme path must be relative: {}", relative.display());
    }
    for component in relative.components() {
        use std::path::Component;
        match component {
            Component::Normal(_) => {}
            Component::CurDir => {}
            _ => bail!("embedded theme path has unsafe component: {}", relative.display()),
        }
    }
    Ok(themes_root.join(relative))
}
