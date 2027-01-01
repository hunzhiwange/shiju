use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::row_layout;

pub const TREE_ROW_HEIGHT: f32 = 21.0;
pub const DEFAULT_VIRTUAL_VIEWPORT_HEIGHT: f32 = 640.0;
pub const DEFAULT_VIRTUAL_OVERSCAN: usize = 8;

#[derive(Debug, Clone, Default)]
pub struct FileTreeNode {
    pub children: BTreeMap<String, FileTreeNode>,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibleTreeRowKind {
    ProjectRoot,
    Directory,
    File,
    CreateDraft,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleTreeRow {
    pub kind: VisibleTreeRowKind,
    pub rel_path: String,
    pub abs_path: String,
    pub display_name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub is_expanded: bool,
    pub git_changed: bool,
    pub expand_key: String,
}

#[derive(Debug, Clone, Default)]
pub struct VisibleTreeList {
    pub rows: Vec<VisibleTreeRow>,
    pub max_estimated_width: f32,
    pub filtering: bool,
    pub has_tree_entries: bool,
}

impl VisibleTreeList {
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn row_index_by_abs_path(&self, abs_path: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.abs_path == abs_path)
    }

    pub fn row_index_by_rel_path(&self, rel_path: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.rel_path == rel_path)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FileTreeViewport {
    pub scroll_offset_y: f32,
    pub viewport_height: f32,
    pub overscan: usize,
}

impl Default for FileTreeViewport {
    fn default() -> Self {
        Self {
            scroll_offset_y: 0.0,
            viewport_height: DEFAULT_VIRTUAL_VIEWPORT_HEIGHT,
            overscan: DEFAULT_VIRTUAL_OVERSCAN,
        }
    }
}

impl FileTreeViewport {
    pub fn new(scroll_offset_y: f32, viewport_height: f32) -> Self {
        Self {
            scroll_offset_y: scroll_offset_y.max(0.0),
            viewport_height: viewport_height.max(0.0),
            overscan: DEFAULT_VIRTUAL_OVERSCAN,
        }
    }

    pub fn with_overscan(mut self, overscan: usize) -> Self {
        self.overscan = overscan;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VirtualRowRange {
    pub start: usize,
    pub end: usize,
    pub top_spacer_height: f32,
    pub bottom_spacer_height: f32,
    pub total_height: f32,
}

impl VirtualRowRange {
    pub fn mounted_len(self) -> usize {
        self.end.saturating_sub(self.start)
    }
}

pub fn compute_virtual_row_range(
    total_rows: usize,
    row_height: f32,
    viewport: FileTreeViewport,
) -> VirtualRowRange {
    if total_rows == 0 || row_height <= 0.0 {
        return VirtualRowRange {
            start: 0,
            end: 0,
            top_spacer_height: 0.0,
            bottom_spacer_height: 0.0,
            total_height: 0.0,
        };
    }

    let total_height = total_rows as f32 * row_height;
    let viewport_h = if viewport.viewport_height > 0.0 {
        viewport.viewport_height
    } else {
        DEFAULT_VIRTUAL_VIEWPORT_HEIGHT
    };
    let max_scroll = (total_height - viewport_h).max(0.0);
    let scroll_y = viewport.scroll_offset_y.clamp(0.0, max_scroll);
    let first_visible = (scroll_y / row_height).floor().max(0.0) as usize;
    let visible_count = ((viewport_h / row_height).ceil().max(1.0) as usize).saturating_add(1);
    let last_visible = first_visible.saturating_add(visible_count).min(total_rows);
    let start = first_visible.saturating_sub(viewport.overscan);
    let end = last_visible.saturating_add(viewport.overscan).min(total_rows);
    let top_spacer_height = start as f32 * row_height;
    let bottom_spacer_height = total_rows.saturating_sub(end) as f32 * row_height;

    VirtualRowRange { start, end, top_spacer_height, bottom_spacer_height, total_height }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleTreeCacheKey {
    pub project_root: String,
    pub tree_revision: u64,
    pub expanded_revision: u64,
    pub filter_query: String,
    pub root_collapsed: bool,
    pub git_changes_revision: u64,
    pub create_parent: Option<String>,
    pub rename_path: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct VisibleTreeCache {
    key: Option<VisibleTreeCacheKey>,
    list: Arc<VisibleTreeList>,
    rebuilds: u64,
}

impl VisibleTreeCache {
    pub fn get_or_build(
        &mut self,
        key: VisibleTreeCacheKey,
        build: impl FnOnce() -> VisibleTreeList,
    ) -> Arc<VisibleTreeList> {
        if self.key.as_ref() == Some(&key) {
            return Arc::clone(&self.list);
        }
        let built = Arc::new(build());
        self.key = Some(key);
        self.list = Arc::clone(&built);
        self.rebuilds = self.rebuilds.wrapping_add(1);
        built
    }

    pub fn cached(&self) -> Option<&VisibleTreeList> {
        self.key.as_ref().map(|_| self.list.as_ref())
    }

    pub fn cached_for(&self, key: &VisibleTreeCacheKey) -> Option<&VisibleTreeList> {
        (self.key.as_ref() == Some(key)).then_some(self.list.as_ref())
    }

    pub fn invalidate(&mut self) {
        self.key = None;
        self.list = Arc::new(VisibleTreeList::default());
    }

    pub fn rebuild_count(&self) -> u64 {
        self.rebuilds
    }
}

impl FileTreeNode {
    pub fn has_entries(&self) -> bool {
        !self.files.is_empty() || !self.children.is_empty()
    }

    pub(crate) fn filtered(&self, query: &str) -> Self {
        let files =
            self.files.iter().filter(|path| matches_file_filter(path, query)).cloned().collect();
        let children = self
            .children
            .iter()
            .filter_map(|(name, child)| {
                let child = child.filtered(query);
                child.has_entries().then(|| (name.clone(), child))
            })
            .collect();
        Self { files, children }
    }
}

pub(crate) fn normalize_file_filter(query: &str) -> String {
    query.trim().replace('\\', "/").to_lowercase()
}

#[inline]
fn fold_path_ascii_byte(byte: u8) -> u8 {
    if byte == b'\\' { b'/' } else { byte.to_ascii_lowercase() }
}

fn contains_path_ascii_lower(path: &str, needle_lower_ascii: &str) -> bool {
    let needle = needle_lower_ascii.as_bytes();
    if needle.is_empty() {
        return true;
    }
    if needle.iter().any(|&b| b.is_ascii_uppercase() || b == b'\\') {
        return false;
    }
    let haystack = path.as_bytes();
    if haystack.len() < needle.len() {
        return false;
    }
    let first = needle[0];
    let limit = haystack.len() - needle.len();
    for start in 0..=limit {
        if fold_path_ascii_byte(haystack[start]) != first {
            continue;
        }
        let mut matched = true;
        for offset in 1..needle.len() {
            if fold_path_ascii_byte(haystack[start + offset]) != needle[offset] {
                matched = false;
                break;
            }
        }
        if matched {
            return true;
        }
    }
    false
}

pub(crate) fn matches_file_filter(path: &str, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    if query.is_ascii() {
        return contains_path_ascii_lower(path, query);
    }
    if !path.contains('\\') && path.contains(query) {
        return true;
    }
    path.replace('\\', "/").to_lowercase().contains(query)
}

pub(crate) fn join_project_path(root: &str, rel: &str) -> String {
    if rel.is_empty() {
        return root.to_owned();
    }
    if root.is_empty() {
        return rel.to_owned();
    }
    Path::new(root).join(rel).to_string_lossy().into_owned()
}

fn project_root_display_name(root: &str) -> String {
    root.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(root)
        .to_owned()
}

#[allow(clippy::too_many_arguments)]
pub fn flatten_file_tree(
    root: &str,
    tree: &FileTreeNode,
    expanded: &HashSet<String>,
    root_collapsed: bool,
    filter_query: &str,
    changed_paths: &HashSet<String>,
    create_parent: Option<&str>,
    rename_path: Option<&str>,
) -> VisibleTreeList {
    if root.is_empty() {
        return VisibleTreeList::default();
    }

    let query = normalize_file_filter(filter_query);
    let filtering = !query.is_empty();
    let collapsed = !filtering && root_collapsed;

    let root_name = project_root_display_name(root);
    let mut max_estimated_width = row_layout::estimate_name_width(0, &root_name, true);
    let mut rows = Vec::with_capacity(if collapsed { 1 } else { 32 });
    rows.push(VisibleTreeRow {
        kind: VisibleTreeRowKind::ProjectRoot,
        rel_path: String::new(),
        abs_path: root.to_owned(),
        display_name: root_name,
        depth: 0,
        is_dir: true,
        is_expanded: !collapsed,
        git_changed: !changed_paths.is_empty(),
        expand_key: String::new(),
    });

    if collapsed {
        return VisibleTreeList {
            rows,
            max_estimated_width,
            filtering,
            has_tree_entries: tree.has_entries(),
        };
    }

    #[allow(clippy::too_many_arguments)]
    fn visit_dir(
        root: &str,
        node: &FileTreeNode,
        prefix: &str,
        dir_abs: &str,
        depth: usize,
        expanded: &HashSet<String>,
        query: &str,
        filtering: bool,
        changed_paths: &HashSet<String>,
        create_parent: Option<&str>,
        rename_path: Option<&str>,
        rows: &mut Vec<VisibleTreeRow>,
        max_width: &mut f32,
    ) -> bool {
        let mut matched_any = false;
        if let Some(parent) = create_parent
            && Path::new(parent) == Path::new(dir_abs)
        {
            matched_any = true;
            *max_width = max_width.max(row_layout::estimate_editor_width(depth));
            rows.push(VisibleTreeRow {
                kind: VisibleTreeRowKind::CreateDraft,
                rel_path: prefix.to_owned(),
                abs_path: dir_abs.to_owned(),
                display_name: String::new(),
                depth,
                is_dir: false,
                is_expanded: false,
                git_changed: false,
                expand_key: String::new(),
            });
        }

        for (name, child_node) in &node.children {
            let full = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            let is_expanded = filtering || expanded.contains(&full);
            let abs = join_project_path(root, &full);
            let display_name = full.rsplit('/').next().unwrap_or(&full).to_owned();
            let dir_idx = rows.len();

            rows.push(VisibleTreeRow {
                kind: VisibleTreeRowKind::Directory,
                rel_path: full.clone(),
                abs_path: abs.clone(),
                display_name: display_name.clone(),
                depth,
                is_dir: true,
                is_expanded,
                git_changed: changed_paths.contains(&full),
                expand_key: full.clone(),
            });

            if filtering {
                let child_matched = visit_dir(
                    root,
                    child_node,
                    &full,
                    &abs,
                    depth + 1,
                    expanded,
                    query,
                    true,
                    changed_paths,
                    create_parent,
                    rename_path,
                    rows,
                    max_width,
                );
                if !child_matched {
                    rows.truncate(dir_idx);
                    continue;
                }
                matched_any = true;
            } else {
                matched_any = true;
                if is_expanded {
                    let _ = visit_dir(
                        root,
                        child_node,
                        &full,
                        &abs,
                        depth + 1,
                        expanded,
                        query,
                        false,
                        changed_paths,
                        create_parent,
                        rename_path,
                        rows,
                        max_width,
                    );
                }
            }

            let row_width = if rename_path == Some(abs.as_str()) {
                row_layout::estimate_editor_width(depth)
            } else {
                row_layout::estimate_name_width(depth, &display_name, false)
            };
            *max_width = max_width.max(row_width);
        }

        for rel in &node.files {
            if filtering && !matches_file_filter(rel, query) {
                continue;
            }
            matched_any = true;
            let file_name =
                Path::new(rel).file_name().and_then(|s| s.to_str()).unwrap_or(rel).to_owned();
            let abs = join_project_path(root, rel);
            let row_width = if rename_path == Some(abs.as_str()) {
                row_layout::estimate_editor_width(depth)
            } else {
                row_layout::estimate_name_width(depth, &file_name, false)
            };
            *max_width = max_width.max(row_width);
            rows.push(VisibleTreeRow {
                kind: VisibleTreeRowKind::File,
                rel_path: rel.clone(),
                abs_path: abs,
                display_name: file_name,
                depth,
                is_dir: false,
                is_expanded: false,
                git_changed: changed_paths.contains(rel),
                expand_key: String::new(),
            });
        }

        matched_any
    }

    let has_tree_entries = visit_dir(
        root,
        tree,
        "",
        root,
        1,
        expanded,
        &query,
        filtering,
        changed_paths,
        create_parent,
        rename_path,
        &mut rows,
        &mut max_estimated_width,
    );

    VisibleTreeList { rows, max_estimated_width, filtering, has_tree_entries }
}

pub fn flatten_changes_list(
    root: &str,
    files: &[String],
    expanded: &HashSet<String>,
    filter_query: &str,
    rename_path: Option<&str>,
) -> VisibleTreeList {
    let query = normalize_file_filter(filter_query);
    let filtering = !query.is_empty();

    #[derive(Default)]
    struct ChangeDirNode {
        children: BTreeMap<String, ChangeDirNode>,
        files: Vec<String>,
    }

    let mut tree = ChangeDirNode::default();
    for file in files.iter().filter(|path| matches_file_filter(path, &query)) {
        let mut parts = file.split('/').filter(|segment| !segment.is_empty()).peekable();
        let Some(first) = parts.next() else {
            continue;
        };
        if parts.peek().is_none() {
            tree.files.push(file.clone());
            continue;
        }
        let mut node = tree.children.entry(first.to_owned()).or_default();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                node.files.push(file.clone());
                break;
            }
            node = node.children.entry(part.to_owned()).or_default();
        }
    }

    fn visit_change_dir(
        root: &str,
        node: ChangeDirNode,
        prefix: &str,
        depth: usize,
        expanded: &HashSet<String>,
        filtering: bool,
        rename_path: Option<&str>,
        rows: &mut Vec<VisibleTreeRow>,
        max_width: &mut f32,
    ) {
        for (name, child) in node.children {
            let full = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
            let key = format!("chg:{full}");
            let is_expanded = filtering || expanded.contains(&key);
            let abs = join_project_path(root, &full);
            let display_name = full.rsplit('/').next().unwrap_or(&full).to_owned();
            let row_width = if rename_path == Some(abs.as_str()) {
                row_layout::estimate_editor_width(depth)
            } else {
                row_layout::estimate_name_width(depth, &display_name, false)
            };
            *max_width = max_width.max(row_width);
            rows.push(VisibleTreeRow {
                kind: VisibleTreeRowKind::Directory,
                rel_path: full.clone(),
                abs_path: abs,
                display_name,
                depth,
                is_dir: true,
                is_expanded,
                git_changed: false,
                expand_key: key,
            });
            if is_expanded {
                visit_change_dir(
                    root,
                    child,
                    &full,
                    depth + 1,
                    expanded,
                    filtering,
                    rename_path,
                    rows,
                    max_width,
                );
            }
        }

        for rel in node.files {
            let file_name =
                Path::new(&rel).file_name().and_then(|s| s.to_str()).unwrap_or(&rel).to_owned();
            let abs = join_project_path(root, &rel);
            let row_width = if rename_path == Some(abs.as_str()) {
                row_layout::estimate_editor_width(depth)
            } else {
                row_layout::estimate_name_width(depth, &file_name, false)
            };
            *max_width = max_width.max(row_width);
            rows.push(VisibleTreeRow {
                kind: VisibleTreeRowKind::File,
                rel_path: rel,
                abs_path: abs,
                display_name: file_name,
                depth,
                is_dir: false,
                is_expanded: false,
                git_changed: false,
                expand_key: String::new(),
            });
        }
    }

    let mut rows = Vec::new();
    let mut max_estimated_width = 0.0;
    visit_change_dir(
        root,
        tree,
        "",
        0,
        expanded,
        filtering,
        rename_path,
        &mut rows,
        &mut max_estimated_width,
    );

    let has_tree_entries = !rows.is_empty();
    VisibleTreeList { rows, max_estimated_width, filtering, has_tree_entries }
}

pub fn subtree<'a>(node: &'a FileTreeNode, prefix: &str) -> Option<&'a FileTreeNode> {
    if prefix.is_empty() {
        return Some(node);
    }

    let mut current = node;
    for segment in prefix.split('/').filter(|segment| !segment.is_empty()) {
        current = current.children.get(segment)?;
    }

    Some(current)
}

fn to_rel(project_root: &str, path: &str) -> String {
    fn normalize(value: &str) -> String {
        value.trim().replace('\\', "/")
    }

    fn strip_root_prefix<'a>(path: &'a str, root: &str) -> Option<&'a str> {
        path.strip_prefix(root)
            .map(|rest| rest.trim_start_matches('/'))
            .filter(|rest| !rest.is_empty())
    }

    let normalized_path = normalize(path);
    if normalized_path.is_empty() || normalized_path == "." {
        return String::new();
    }

    let normalized_root = normalize(project_root).trim_end_matches('/').to_string();
    if normalized_root.is_empty() {
        return normalized_path.trim_start_matches("./").trim_start_matches('/').to_string();
    }

    if let Some(relative) = strip_root_prefix(&normalized_path, &normalized_root) {
        return relative.trim_start_matches("./").trim_start_matches('/').to_string();
    }

    let root_name = std::path::Path::new(&normalized_root)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    if !root_name.is_empty() {
        let root_prefix = format!("{root_name}/");
        if let Some(relative) = normalized_path.strip_prefix(&root_prefix) {
            return relative.to_string();
        }
    }

    normalized_path.trim_start_matches("./").trim_start_matches('/').to_string()
}

pub fn build_recursive_file_tree(rel_files: &[String]) -> FileTreeNode {
    let mut tree = FileTreeNode::default();

    for rel in rel_files {
        let parts = rel.split('/').filter(|segment| !segment.is_empty()).collect::<Vec<_>>();
        if parts.is_empty() {
            continue;
        }

        if parts.len() == 1 {
            tree.files.push(rel.clone());
            continue;
        }

        let mut node = &mut tree;
        for dir_name in &parts[..parts.len() - 1] {
            node = node.children.entry((*dir_name).to_string()).or_default();
        }

        node.files.push(rel.clone());
    }

    tree
}

pub fn build_file_tree_model(project_root: &str, files: &[String]) -> FileTreeNode {
    let rel_files = files.iter().map(|path| to_rel(project_root, path)).collect::<Vec<_>>();
    build_recursive_file_tree(&rel_files)
}

#[cfg(test)]
pub fn build_file_tree_subtree(project_root: &str, files: &[String], prefix: &str) -> FileTreeNode {
    subtree(&build_file_tree_model(project_root, files), prefix).cloned().unwrap_or_default()
}

pub fn build_file_tree_model_from_dto(
    project_root: &str,
    root: &vw_api_file::file::FileNodeDto,
) -> FileTreeNode {
    use vw_api_file::file::{FileNodeDto, FileNodeKind};
    fn insert(project_root: &str, dto: &FileNodeDto, tree: &mut FileTreeNode) {
        let normalized = dto.path.replace('\\', "/");
        let normalized_root = project_root.replace('\\', "/");
        let root_prefix = format!("{}/", normalized_root.trim_end_matches('/'));
        let relative = if normalized == normalized_root {
            String::new()
        } else {
            to_rel("", normalized.strip_prefix(&root_prefix).unwrap_or(&normalized))
        };
        let parts = relative.split('/').filter(|part| !part.is_empty()).collect::<Vec<_>>();
        let mut node = &mut *tree;
        match dto.kind {
            FileNodeKind::Directory => {
                for part in &parts {
                    node = node.children.entry((*part).to_string()).or_default();
                }
                if let Some(children) = &dto.children {
                    for child in children {
                        insert(project_root, child, tree);
                    }
                }
            }
            FileNodeKind::File => {
                if parts.is_empty() {
                    return;
                }
                for part in &parts[..parts.len() - 1] {
                    node = node.children.entry((*part).to_string()).or_default();
                }
                node.files.push(relative);
            }
        }
    }
    let mut tree = FileTreeNode::default();
    insert(project_root, root, &mut tree);
    fn sort_files(node: &mut FileTreeNode) {
        node.files.sort();
        for child in node.children.values_mut() {
            sort_files(child);
        }
    }
    sort_files(&mut tree);
    tree
}
