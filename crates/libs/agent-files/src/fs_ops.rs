use agent_bus as bus;
use base64::Engine;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

use super::pathing::{
    contains_path, image_mime_type, is_binary_by_extension, is_image_by_extension,
};
use super::{Content, ContentType, Error, Node, NodeType, event, ripgrep};

pub fn init_preload(cwd: impl AsRef<Path>) {
    let _ = ripgrep::files(ripgrep::FilesInput {
        cwd: cwd.as_ref().to_path_buf(),
        glob: None,
        hidden: Some(true),
        follow: Some(false),
        max_depth: None,
    });
}

pub fn publish_edited(file: impl Into<String>) {
    let mut props = Map::new();
    props.insert("file".to_string(), Value::String(file.into()));
    bus::publish_value(event::EDITED, Value::Object(props), None);
}

pub fn read(root: impl AsRef<Path>, file: &str) -> Result<Content, Error> {
    let root = root.as_ref();
    let full = root.join(file);

    if !contains_path(root, &full) {
        return Err(Error::AccessDenied(full.to_string_lossy().to_string()));
    }

    if is_image_by_extension(file) {
        if let Ok(bytes) = std::fs::read(&full) {
            let content = base64::engine::general_purpose::STANDARD.encode(bytes);
            return Ok(Content {
                r#type: ContentType::Text,
                content,
                diff: None,
                encoding: Some("base64".to_string()),
                mime_type: Some(image_mime_type(file)),
            });
        }

        return Ok(Content {
            r#type: ContentType::Text,
            content: String::new(),
            diff: None,
            encoding: None,
            mime_type: None,
        });
    }

    if is_binary_by_extension(file) {
        return Ok(Content {
            r#type: ContentType::Binary,
            content: String::new(),
            diff: None,
            encoding: None,
            mime_type: None,
        });
    }

    let content = match super::read_text(root, file) {
        Ok(content) => content.trim().to_string(),
        Err(Error::BinaryFile(_)) => {
            return Ok(Content {
                r#type: ContentType::Binary,
                content: String::new(),
                diff: None,
                encoding: None,
                mime_type: None,
            });
        }
        Err(Error::Io(err)) if err.kind() == std::io::ErrorKind::NotFound || full.is_dir() => {
            String::new()
        }
        Err(err) => return Err(err),
    };
    Ok(Content { r#type: ContentType::Text, content, diff: None, encoding: None, mime_type: None })
}

pub fn list(root: impl AsRef<Path>, dir: Option<&str>) -> Result<Vec<Node>, Error> {
    let root = root.as_ref();
    let resolved = if let Some(dir) = dir { root.join(dir) } else { root.to_path_buf() };

    if !contains_path(root, &resolved) {
        return Err(Error::AccessDenied(resolved.to_string_lossy().to_string()));
    }

    let mut nodes = Vec::new();
    let entries = std::fs::read_dir(&resolved)?;
    #[cfg(not(target_arch = "wasm32"))]
    let git_ignore = git_ignore_for_directory(&resolved);
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let is_dir = entry.file_type().ok().is_some_and(|file_type| file_type.is_dir());
        #[cfg(not(target_arch = "wasm32"))]
        if git_ignore.as_ref().is_some_and(|ignore| ignore(&file_name, is_dir)) {
            continue;
        }

        let full = entry.path();
        let rel = full.strip_prefix(root).unwrap_or(full.as_path());
        let rel = rel.to_string_lossy().to_string().replace('\\', "/");

        nodes.push(Node {
            name: file_name.to_string_lossy().into_owned(),
            path: rel,
            absolute: full.to_string_lossy().to_string(),
            r#type: if is_dir { NodeType::Directory } else { NodeType::File },
            ignored: false,
        });
    }

    nodes.sort_by(|a, b| match (&a.r#type, &b.r#type) {
        (NodeType::Directory, NodeType::File) => std::cmp::Ordering::Less,
        (NodeType::File, NodeType::Directory) => std::cmp::Ordering::Greater,
        _ => a.name.cmp(&b.name),
    });

    Ok(nodes)
}

pub fn list_paths(root: impl AsRef<Path>) -> Result<Vec<String>, Error> {
    let root = root.as_ref();
    #[cfg(not(target_arch = "wasm32"))]
    let git_ignore = git_ignore_for_directory(root);

    let mut paths = Vec::new();
    let mut stack = vec![(root.to_path_buf(), PathBuf::new())];
    while let Some((current_dir, rel_dir)) = stack.pop() {
        if !rel_dir.as_os_str().is_empty() {
            let meta = std::fs::symlink_metadata(&current_dir)?;
            if !meta.is_dir() || meta.file_type().is_symlink() {
                return Err(Error::AccessDenied(current_dir.to_string_lossy().to_string()));
            }
        }
        let entries = std::fs::read_dir(&current_dir)?;
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let is_dir = entry.file_type().ok().is_some_and(|file_type| file_type.is_dir());
            let rel_path = if rel_dir.as_os_str().is_empty() {
                PathBuf::from(&file_name)
            } else {
                rel_dir.join(&file_name)
            };
            #[cfg(not(target_arch = "wasm32"))]
            if git_ignore.as_ref().is_some_and(|ignore| ignore(rel_path.as_os_str(), is_dir)) {
                continue;
            }
            if is_dir {
                stack.push((entry.path(), rel_path));
            } else {
                paths.push(rel_path.to_string_lossy().replace('\\', "/"));
            }
        }
    }

    paths.sort();
    Ok(paths)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn git_ignore_for_directory(
    dir: &Path,
) -> Option<impl Fn(&std::ffi::OsStr, bool) -> bool + use<>> {
    let dir = dir.canonicalize().ok()?;
    let repo = git2::Repository::discover(&dir).ok()?;
    let workdir = repo.workdir()?.canonicalize().ok()?;
    let relative_dir = dir.strip_prefix(&workdir).ok()?.to_path_buf();
    let index = std::cell::OnceCell::new();

    Some(move |name: &std::ffi::OsStr, is_dir| {
        let path = relative_dir.join(name);
        if !repo.status_should_ignore(&path).unwrap_or(false) {
            return false;
        }

        let Some(index) = index.get_or_init(|| repo.index().ok()) else {
            return false;
        };
        if (0..=3).any(|stage| index.get_path(&path, stage).is_some()) {
            return false;
        }
        if is_dir {
            let mut prefix = path.as_os_str().as_encoded_bytes().to_vec();
            #[cfg(windows)]
            for byte in &mut prefix {
                if *byte == b'\\' {
                    *byte = b'/';
                }
            }
            prefix.push(b'/');
            return matches!(index.find_prefix(prefix), Err(err) if err.code() == git2::ErrorCode::NotFound);
        }
        true
    })
}
