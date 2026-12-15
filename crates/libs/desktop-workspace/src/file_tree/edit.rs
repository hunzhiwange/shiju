use desktop_file_tree::model::FileTreeNode;
use std::collections::HashSet;
use std::path::{Component, Path};
use vw_api_file::file::FileNodeKind;

/// Only entries confirmed by the gateway. Tree paths are relative, search paths are absolute.
pub enum TreeEdit<'a> {
    Create(&'a str, FileNodeKind),
    Delete(&'a [String]),
    Move(&'a [(String, String)]),
    Copy(&'a [(String, String)]),
}

enum Entry {
    File,
    Directory(FileTreeNode),
}

fn relative(root: &Path, path: &str) -> Option<String> {
    let path = Path::new(path).strip_prefix(root).ok()?;
    if path.as_os_str().is_empty()
        || !path.components().all(|part| matches!(part, Component::Normal(_)))
    {
        return None;
    }
    Some(path.to_string_lossy().replace('\\', "/"))
}

fn parent_and_name(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

fn source_entry(tree: &mut FileTreeNode, path: &str, copy: bool) -> Option<Entry> {
    let (parent, name) = parent_and_name(path);
    let mut node = tree;
    for part in parent.split('/').filter(|part| !part.is_empty()) {
        node = node.children.get_mut(part)?;
    }
    if let Some(i) = node.files.iter().position(|file| file == path) {
        if !copy {
            node.files.remove(i);
        }
        return Some(Entry::File);
    }
    let child = if copy { node.children.get(name).cloned() } else { node.children.remove(name) };
    child.map(Entry::Directory)
}

fn visit_files(node: &mut FileTreeNode, visit: &mut impl FnMut(&mut String)) {
    for path in &mut node.files {
        visit(path);
    }
    for child in node.children.values_mut() {
        visit_files(child, visit);
    }
}

fn insert(tree: &mut FileTreeNode, path: String, entry: Entry) {
    let (parent, name) = parent_and_name(&path);
    let mut node = tree;
    for part in parent.split('/').filter(|part| !part.is_empty()) {
        node = node.children.entry(part.to_owned()).or_default();
    }
    match entry {
        Entry::Directory(child) => {
            node.children.entry(name.to_owned()).or_insert(child);
        }
        Entry::File => {
            if !node.files.contains(&path) {
                node.files.push(path);
                node.files.sort_unstable();
            }
        }
    }
}

impl TreeEdit<'_> {
    pub fn apply(self, root: &str, tree: &mut FileTreeNode, index: Option<&mut Vec<String>>) {
        let root = Path::new(root);
        let absolute = |path: &str| root.join(path).to_string_lossy().into_owned();
        let mut removed = HashSet::new();
        let mut added = Vec::new();
        let copy = matches!(&self, Self::Copy(_));
        match self {
            Self::Create(path, kind) => {
                let Some(relative) = relative(root, path) else { return };
                let entry = match kind {
                    FileNodeKind::Directory => Entry::Directory(FileTreeNode::default()),
                    FileNodeKind::File => {
                        added.push(path.to_owned());
                        Entry::File
                    }
                };
                insert(tree, relative, entry);
            }
            Self::Delete(paths) => {
                for path in paths {
                    let Some(relative) = relative(root, path) else { continue };
                    let entry = source_entry(tree, &relative, false);
                    if index.is_some() {
                        match entry {
                            Some(Entry::File) => {
                                removed.insert(path.clone());
                            }
                            Some(Entry::Directory(mut child)) => {
                                visit_files(&mut child, &mut |file| {
                                    removed.insert(absolute(file));
                                })
                            }
                            None => {}
                        }
                    }
                }
            }
            Self::Move(paths) | Self::Copy(paths) => {
                for (from, to) in paths {
                    let Some((old, new)) = relative(root, from).zip(relative(root, to)) else {
                        continue;
                    };
                    let Some(mut entry) = source_entry(tree, &old, copy) else { continue };
                    match &mut entry {
                        Entry::File => {
                            if !copy {
                                removed.insert(from.clone());
                            }
                            added.push(to.clone());
                        }
                        Entry::Directory(child) => visit_files(child, &mut |file| {
                            if let Some(updated) = super::replace_path_prefix(file, &old, &new) {
                                if index.is_some() {
                                    if !copy {
                                        removed.insert(absolute(file));
                                    }
                                    added.push(absolute(&updated));
                                }
                                *file = updated;
                            }
                        }),
                    }
                    insert(tree, new, entry);
                }
            }
        }
        if let Some(files) = index {
            if removed.len() == 1 {
                let path = removed.into_iter().next().unwrap();
                files.retain(|file| file != &path);
            } else if !removed.is_empty() {
                files.retain(|path| !removed.contains(path));
            }
            // Gateway snapshots are sorted. Local scans can have a different traversal order.
            if added.len() == 1 && files.is_sorted() {
                let path = added.pop().unwrap();
                if let Err(i) = files.binary_search(&path) {
                    files.insert(i, path);
                }
            } else if !added.is_empty() {
                files.extend(added);
                files.sort_unstable();
                files.dedup();
            }
        }
    }
}
