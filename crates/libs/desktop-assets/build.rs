use serde_json::json;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{env, fs};

fn sanitize_icon_token(value: &str) -> Option<String> {
    let trimmed = value.trim().trim_end_matches(".svg");
    if trimmed.is_empty() {
        return None;
    }
    let mut normalized = String::with_capacity(trimmed.len());
    let mut previous_separator = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() {
            normalized.push(ch.to_ascii_lowercase());
            previous_separator = false;
        } else if matches!(ch, '-' | '_' | ' ') {
            if !previous_separator && !normalized.is_empty() {
                normalized.push('-');
                previous_separator = true;
            }
        } else {
            return None;
        }
    }
    while normalized.ends_with('-') {
        normalized.pop();
    }
    if normalized.is_empty() { None } else { Some(normalized) }
}

fn is_excluded_icon_file(family: &str, file_name: &str) -> bool {
    family == "bootstrap" && file_name.eq_ignore_ascii_case("bootstrap-icons.svg")
}

fn collect_named_icon_family_entries(
    dir: &Path,
    family: &str,
    rel_prefix: &str,
    icons: &mut BTreeSet<String>,
    svg_paths: &mut BTreeSet<String>,
    depth: usize,
) {
    if depth > 1 {
        return;
    }
    println!("cargo:rerun-if-changed={}", dir.display());
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entry_paths = entries.flatten().map(|entry| entry.path()).collect::<Vec<_>>();
    entry_paths.sort();

    for path in entry_paths {
        if path.is_dir() {
            let Some(subdir_name) = path.file_name().and_then(|value| value.to_str()) else {
                continue;
            };
            let next_prefix = format!("{rel_prefix}/{subdir_name}");
            collect_named_icon_family_entries(
                &path,
                family,
                &next_prefix,
                icons,
                svg_paths,
                depth + 1,
            );
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("svg") {
            continue;
        }
        let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if is_excluded_icon_file(family, file_name) {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let mut name = sanitize_icon_token(stem).unwrap_or_default();
        if family == "phosphor" {
            for suffix in ["-thin", "-light", "-bold", "-fill", "-duotone"] {
                if let Some(stripped) = name.strip_suffix(suffix) {
                    name = stripped.to_string();
                    break;
                }
            }
        }
        if !name.is_empty() {
            icons.insert(name);
            svg_paths.insert(format!("{rel_prefix}/{file_name}"));
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    let icon_assets_dir = manifest_dir.join("../../../assets/icons");
    println!("cargo:rerun-if-changed={}", icon_assets_dir.display());

    let icon_index_dir = out_dir.join("named_icon_index");
    fs::create_dir_all(&icon_index_dir).expect("create named icon index dir");

    let mut catalog_json = Vec::new();
    catalog_json.push(b'[');
    let mut family_range_rows = Vec::new();
    let mut svg_paths = BTreeSet::new();
    let mut first_family = true;

    let entries = fs::read_dir(&icon_assets_dir).expect("read icons assets dir");
    let mut family_paths = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect::<Vec<_>>();
    family_paths.sort();

    for path in family_paths {
        let Some(family_raw) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        let Some(family) = sanitize_icon_token(family_raw) else {
            continue;
        };

        let mut icons = BTreeSet::new();
        collect_named_icon_family_entries(
            &path,
            &family,
            family_raw,
            &mut icons,
            &mut svg_paths,
            0,
        );
        if icons.is_empty() {
            continue;
        }

        let icons = icons.into_iter().collect::<Vec<_>>();
        let family_json = json!({
            "family": family.clone(),
            "icons": icons,
        });
        let family_bytes = serde_json::to_vec(&family_json).expect("serialize family icon json");

        if !first_family {
            catalog_json.push(b',');
        }
        first_family = false;
        let start = catalog_json.len();
        catalog_json.extend_from_slice(&family_bytes);
        let end = catalog_json.len();

        family_range_rows.push(format!("    (\"{family}\", {start}, {end}),"));
    }
    catalog_json.push(b']');

    fs::write(icon_index_dir.join("catalog.json"), catalog_json)
        .expect("write named icon catalog json");

    let svg_include_rows = svg_paths
        .iter()
        .map(|rel_path| {
            format!(
                "    ({rel_path:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../../../assets/icons/{rel_path}\"))),"
            )
        })
        .collect::<Vec<_>>();

    let generated_rs = format!(
        "pub static NAMED_ICON_CATALOG_JSON: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/named_icon_index/catalog.json\"));\n\
pub static NAMED_ICON_FAMILY_RANGES: &[(&str, usize, usize)] = &[\n{}\n];\n\
pub static NAMED_ICON_SVGS: &[(&str, &[u8])] = &[\n{}\n];\n",
        family_range_rows.join("\n"),
        svg_include_rows.join("\n"),
    );
    fs::write(out_dir.join("named_icon_generated.rs"), generated_rs)
        .expect("write named icon generated include");
}
