use crate::{DirectoryTextMatch, GatewayFilesClient};

#[derive(Debug)]
pub struct ReplaceFailure {
    pub completed: usize,
    pub path: String,
    /// None means the reviewed line or byte range is stale.
    pub gateway_error: Option<String>,
}

impl GatewayFilesClient {
    /// Apply only the reviewed byte ranges. The gateway checks the original bytes under its file lock.
    pub async fn replace_directory_matches(
        &self,
        root: &str,
        mut matches: Vec<DirectoryTextMatch>,
        replacement: &str,
    ) -> Result<usize, ReplaceFailure> {
        matches.sort_unstable_by(|a, b| {
            (&a.path, a.line_number, a.start).cmp(&(&b.path, b.line_number, b.start))
        });
        let mut count = 0;
        for group in matches.chunk_by(|a, b| a.path == b.path) {
            let path = &group[0].path;
            let failure = |gateway_error| ReplaceFailure {
                completed: count,
                path: path.clone(),
                gateway_error,
            };
            let file = self
                .file_read_in_directory(Some(root), None, path)
                .await
                .map_err(|error| failure(Some(error)))?;
            let content =
                replace_matches(&file.content, group, replacement).ok_or_else(|| failure(None))?;
            if content != file.content {
                self.replace_file_in_directory(
                    root.to_owned(),
                    path.clone(),
                    file.content,
                    content,
                )
                .await
                .map_err(|error| failure(Some(error)))?;
                count += group.len();
            }
        }
        Ok(count)
    }
}

fn replace_matches(
    source: &str,
    matches: &[DirectoryTextMatch],
    replacement: &str,
) -> Option<String> {
    let mut pending = matches.iter().peekable();
    let mut output = String::with_capacity(source.len());
    let mut offset = 0;
    let mut copied = 0;
    for (index, raw) in source.split_inclusive('\n').enumerate() {
        // Match str::lines() while retaining the exact original line endings in the output.
        let line = raw.lines().next()?;
        while pending.peek().is_some_and(|hit| hit.line_number == index + 1) {
            let hit = pending.next()?;
            if hit.line != line || line.get(hit.start..hit.end).is_none() {
                return None;
            }
            output.push_str(source.get(copied..offset + hit.start)?);
            output.push_str(replacement);
            copied = offset + hit.end;
        }
        offset += raw.len();
    }
    if pending.next().is_some() {
        return None;
    }
    output.push_str(&source[copied..]);
    Some(output)
}

#[cfg(test)]
#[path = "replace_tests.rs"]
mod tests;
