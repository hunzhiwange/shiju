pub use file_index::{FileIndexLoadResult, index_files};

pub fn load_file_index(root: &str) -> FileIndexLoadResult {
    let cache_dir = super::project_dirs()
        .map(|dirs| dirs.data_local_dir().join("file_index_cache"));
    file_index::load_file_index(root, cache_dir.as_deref())
}

pub fn refresh_file_index(root: &str) -> Vec<String> {
    let cache_dir = super::project_dirs()
        .map(|dirs| dirs.data_local_dir().join("file_index_cache"));
    file_index::refresh_file_index(root, cache_dir.as_deref())
}
