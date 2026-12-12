use super::types::{ChangeFile, ChangeFileSummary};

fn extract_changes_block(s: &str) -> Option<String> {
    let start = s.find("<changes>")? + "<changes>".len();
    let end = start + s[start..].find("</changes>")?;
    if end <= start {
        return None;
    }
    Some(s[start..end].trim_matches('\n').to_string())
}

pub fn parse_changes_files(output: &str) -> Vec<ChangeFile> {
    let Some(block) = extract_changes_block(output) else {
        return Vec::new();
    };

    let Ok(v) = serde_json::from_str::<serde_json::Value>(block.trim()) else {
        return Vec::new();
    };

    let Some(files) = v.get("files").and_then(|x| x.as_array()) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for f in files {
        let Some(path) = f.get("path").and_then(|x| x.as_str()).map(|s| s.to_string()) else {
            continue;
        };

        let additions = f.get("additions").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        let deletions = f.get("deletions").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        let before = f.get("before").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let after = f.get("after").and_then(|x| x.as_str()).unwrap_or("").to_string();

        out.push(ChangeFile { path, additions, deletions, before, after });
    }

    out
}

pub fn parse_changes_file_summaries(output: &str) -> Vec<ChangeFileSummary> {
    let Some(block) = extract_changes_block(output) else {
        return Vec::new();
    };

    let Ok(v) = serde_json::from_str::<serde_json::Value>(block.trim()) else {
        return Vec::new();
    };

    let Some(files) = v.get("files").and_then(|x| x.as_array()) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for f in files {
        let Some(path) = f.get("path").and_then(|x| x.as_str()).map(|s| s.to_string()) else {
            continue;
        };

        let additions = f.get("additions").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        let deletions = f.get("deletions").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        let before = f.get("before").and_then(|x| x.as_str()).unwrap_or("");
        let after = f.get("after").and_then(|x| x.as_str()).unwrap_or("");
        let kind = if before.is_empty() && !after.is_empty() {
            'A'
        } else if !before.is_empty() && after.is_empty() {
            'D'
        } else {
            'M'
        };

        out.push(ChangeFileSummary { kind, path, additions, deletions });
    }

    out
}

#[cfg(test)]
#[path = "tests/changes.rs"]
mod tests;

#[cfg(test)]
#[path = "changes_tests.rs"]
mod coverage_tests;
