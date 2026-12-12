use super::DiagItem;
use agent_config::runtime::Config;
use std::io::Write;
use std::path::{Path, PathBuf};

pub(super) fn check_workspace(config: &Config, items: &mut Vec<DiagItem>) {
    check_workspace_with_disk_probe(config, items, disk_available_mb);
}

pub(super) fn check_workspace_with_disk_probe(
    config: &Config,
    items: &mut Vec<DiagItem>,
    disk_probe: fn(&Path) -> Option<u64>,
) {
    let cat = "workspace";
    let workspace_dir = &config.workspace_dir;

    if workspace_dir.exists() {
        items.push(DiagItem::ok(cat, format!("directory exists: {}", workspace_dir.display())));
    } else {
        items.push(DiagItem::error(cat, format!("directory missing: {}", workspace_dir.display())));
        return;
    }

    let probe = workspace_probe_path(workspace_dir);
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(mut probe_file) => {
            let write_result = probe_file.write_all(b"probe");
            drop(probe_file);
            let _ = std::fs::remove_file(&probe);
            match write_result {
                Ok(()) => items.push(DiagItem::ok(cat, "directory is writable")),
                Err(err) => {
                    items.push(DiagItem::error(cat, format!("directory write probe failed: {err}")))
                }
            }
        }
        Err(err) => {
            items.push(DiagItem::error(cat, format!("directory is not writable: {err}")));
        }
    }

    append_disk_space_check(disk_probe(workspace_dir), cat, items);

    check_file_exists(workspace_dir, "AGENTS.md", false, cat, items);
}

pub(super) fn append_disk_space_check(
    available_mb: Option<u64>,
    category: &'static str,
    items: &mut Vec<DiagItem>,
) {
    if let Some(avail_mb) = available_mb {
        if avail_mb >= 100 {
            items.push(DiagItem::ok(category, format!("disk space: {avail_mb} MB available")));
        } else {
            items.push(DiagItem::warn(
                category,
                format!("low disk space: only {avail_mb} MB available"),
            ));
        }
    }
}

pub(super) fn check_file_exists(
    base: &Path,
    name: &str,
    required: bool,
    category: &'static str,
    items: &mut Vec<DiagItem>,
) {
    let path = base.join(name);
    if path.is_file() {
        items.push(DiagItem::ok(category, format!("{name} present")));
    } else if required {
        items.push(DiagItem::error(category, format!("{name} missing")));
    } else {
        items.push(DiagItem::warn(category, format!("{name} not found (optional)")));
    }
}

fn disk_available_mb(path: &Path) -> Option<u64> {
    let output = std::process::Command::new("df").arg("-m").arg(path).output().ok()?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_df_available_mb(&stdout)
}

pub(super) fn parse_df_available_mb(stdout: &str) -> Option<u64> {
    let line = stdout.lines().rev().find(|line| !line.trim().is_empty())?;
    let available = line.split_whitespace().nth(3)?;
    available.parse::<u64>().ok()
}

pub(super) fn workspace_probe_path(workspace_dir: &Path) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    workspace_dir.join(format!(".vibewindow_doctor_probe_{}_{}", std::process::id(), nanos))
}
