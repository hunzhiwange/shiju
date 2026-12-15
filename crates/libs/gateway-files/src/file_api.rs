use std::future::Future;
use std::path::Path;
use std::pin::Pin;

use serde::{Deserialize, Serialize};
use vw_api_transport::common::OperationAck;
use vw_api_file::file::{
    CopyFileRequest, CreateFileRequest, DeleteFileRequest, DuplicateFileRequest, FileNodeDto,
    FileNodeKind, ListFilesRequest, ListFilesResponse, LocalImportRequest, LocalImportResponse,
    MoveFileRequest, ReadFileRequest, ReadFileResponse, SearchFilesRequest, SearchFilesResponse,
    StatFileRequest, StatFileResponse, WriteFileRequest, WriteFileResponse,
};

use crate::GatewayFilesClient;

#[cfg(target_arch = "wasm32")]
type FileNodeFuture<'a> = Pin<Box<dyn Future<Output = Result<FileNodeDto, String>> + 'a>>;

#[cfg(not(target_arch = "wasm32"))]
type FileNodeFuture<'a> = Pin<Box<dyn Future<Output = Result<FileNodeDto, String>> + Send + 'a>>;

#[derive(Debug, Clone, Serialize)]
struct DirectoryFileReadRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    directory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent_key: Option<String>,
    path: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DirectoryFileReadResponse {
    pub root_directory: String,
    pub path: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct DirectoryTextMatch {
    pub path: String,
    #[serde(rename = "lineNumber")]
    pub line_number: usize,
    pub line: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, Serialize)]
struct DirectoryFileWriteRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    directory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent_key: Option<String>,
    path: String,
    content: String,
    create_if_missing: bool,
}

#[derive(Serialize)]
struct DirectoryFileReplaceRequest {
    directory: String,
    path: String,
    expected: String,
    content: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DirectoryFileWriteResponse {
    pub ok: bool,
    pub root_directory: String,
    pub path: String,
    pub bytes_written: u64,
}

impl GatewayFilesClient {
    pub async fn search_directory_text(
        &self,
        directory: &str,
        scope: &str,
        pattern: String,
    ) -> Result<Vec<DirectoryTextMatch>, String> {
        let mut query = optional_directory_query(Some(directory));
        query.extend([
            ("scope".to_string(), scope.to_string()),
            ("pattern".to_string(), pattern),
            ("all_matches".to_string(), "true".to_string()),
        ]);
        self.transport.get_json("/v1/find", &query).await
    }

    pub async fn file_find_text_in_directory(
        &self,
        directory: Option<&str>,
        pattern: &str,
    ) -> Result<serde_json::Value, String> {
        let mut query = optional_directory_query(directory);
        query.push(("pattern".to_string(), pattern.to_string()));
        self.transport.get_json("/v1/find", &query).await
    }

    pub async fn file_find_in_directory(
        &self,
        directory: Option<&str>,
        query_text: &str,
        include_directories: Option<bool>,
        entry_type: Option<&str>,
        limit: Option<usize>,
    ) -> Result<serde_json::Value, String> {
        let mut query = optional_directory_query(directory);
        query.push(("query".to_string(), query_text.to_string()));
        if let Some(include_directories) = include_directories {
            query.push(("dirs".to_string(), include_directories.to_string()));
        }
        if let Some(entry_type) = entry_type {
            query.push(("type".to_string(), entry_type.to_string()));
        }
        if let Some(limit) = limit {
            query.push(("limit".to_string(), limit.to_string()));
        }
        self.transport.get_json("/v1/find/file", &query).await
    }

    pub async fn directory_file_list(
        &self,
        directory: Option<&str>,
        path: &str,
    ) -> Result<serde_json::Value, String> {
        let mut query = optional_directory_query(directory);
        query.push(("path".to_string(), path.to_string()));
        self.transport.get_json("/v1/file", &query).await
    }

    pub async fn directory_file_paths(&self, directory: &str) -> Result<Vec<String>, String> {
        self.transport.get_json("/v1/file/paths", &optional_directory_query(Some(directory))).await
    }

    pub async fn directory_file_entries(
        &self,
        directory: &str,
        path: &str,
    ) -> Result<Vec<FileNodeDto>, String> {
        let entries: Vec<LegacyFileNode> = self.transport
            .get_json("/v1/file", &legacy_file_list_query(directory, path))
            .await?;
        Ok(entries.into_iter().map(|entry| FileNodeDto {
            path: entry.path,
            name: entry.name,
            kind: entry.kind.into(),
            size_bytes: None,
            children: None,
        }).collect())
    }

    pub async fn file_content_in_directory(
        &self,
        directory: Option<&str>,
        path: &str,
    ) -> Result<serde_json::Value, String> {
        let mut query = optional_directory_query(directory);
        query.push(("path".to_string(), path.to_string()));
        self.transport.get_json("/v1/file/content", &query).await
    }

    pub async fn file_status_in_directory(
        &self,
        directory: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        self.transport.get_json("/v1/file/status", &optional_directory_query(directory)).await
    }

    pub async fn file_list(&self, request: &ListFilesRequest) -> Result<ListFilesResponse, String> {
        let directory =
            self.resolve_file_directory(&request.project_id, request.worktree_id.as_ref()).await?;
        let path = normalize_requested_path(request.path.as_deref());
        let root = self.file_list_directory(&directory, path, request.depth).await?;
        Ok(ListFilesResponse { root })
    }

    pub async fn file_export(
        &self,
        request: &vw_api_file::file::FileExportRequest,
    ) -> Result<String, String> {
        self.transport.post_json("/v1/files/export", &[], request).await
    }

    pub async fn file_read(&self, request: &ReadFileRequest) -> Result<ReadFileResponse, String> {
        self.transport.post_json("/v1/files/read", &[], request).await
    }

    pub async fn file_write(
        &self,
        request: &WriteFileRequest,
    ) -> Result<WriteFileResponse, String> {
        self.transport.post_json("/v1/files/write", &[], request).await
    }

    pub async fn file_create(&self, request: &CreateFileRequest) -> Result<OperationAck, String> {
        self.transport.post_json("/v1/files/create", &[], request).await
    }

    pub async fn file_move(&self, request: &MoveFileRequest) -> Result<OperationAck, String> {
        self.transport.post_json("/v1/files/move", &[], request).await
    }

    pub async fn file_copy(&self, request: &CopyFileRequest) -> Result<OperationAck, String> {
        self.transport.post_json("/v1/files/copy", &[], request).await
    }

    pub async fn file_duplicate(
        &self,
        request: &DuplicateFileRequest,
    ) -> Result<vw_api_file::file::DuplicateFileResponse, String> {
        self.transport.post_json("/v1/files/duplicate", &[], request).await
    }

    pub async fn file_import_local(
        &self,
        request: &LocalImportRequest,
    ) -> Result<LocalImportResponse, String> {
        if !self.transport.endpoint().is_loopback() {
            return Err("本机导入不支持远程网关".to_string());
        }
        self.transport.post_json("/v1/files/import-local", &[], request).await
    }

    pub async fn file_delete(&self, request: &DeleteFileRequest) -> Result<OperationAck, String> {
        self.transport.post_json("/v1/files/delete", &[], request).await
    }

    pub async fn file_search(
        &self,
        request: &SearchFilesRequest,
    ) -> Result<SearchFilesResponse, String> {
        self.transport.post_json("/v1/files/search", &[], request).await
    }

    pub async fn file_stat(&self, request: &StatFileRequest) -> Result<StatFileResponse, String> {
        self.transport.post_json("/v1/files/stat", &[], request).await
    }

    pub async fn file_read_in_directory(
        &self,
        directory: Option<&str>,
        agent_key: Option<&str>,
        path: &str,
    ) -> Result<DirectoryFileReadResponse, String> {
        self.transport.post_json(
            "/v1/file/read",
            &[],
            &DirectoryFileReadRequest {
                directory: directory.map(str::to_string),
                agent_key: agent_key.map(str::to_string),
                path: path.to_string(),
            },
        )
        .await
    }

    pub async fn file_write_in_directory(
        &self,
        directory: Option<&str>,
        agent_key: Option<&str>,
        path: &str,
        content: &str,
        create_if_missing: bool,
    ) -> Result<DirectoryFileWriteResponse, String> {
        self.transport.post_json(
            "/v1/file/write",
            &[],
            &DirectoryFileWriteRequest {
                directory: directory.map(str::to_string),
                agent_key: agent_key.map(str::to_string),
                path: path.to_string(),
                content: content.to_string(),
                create_if_missing,
            },
        )
        .await
    }

    pub async fn replace_file_in_directory(
        &self,
        directory: String,
        path: String,
        expected: String,
        content: String,
    ) -> Result<(), String> {
        self.transport
            .patch_json::<_, DirectoryFileWriteResponse>(
                "/v1/file/write",
                &[],
                &DirectoryFileReplaceRequest { directory, path, expected, content },
            )
            .await
            .map(|_| ())
    }
}

fn optional_directory_query(directory: Option<&str>) -> Vec<(String, String)> {
    directory
        .map(|directory| vec![("directory".to_string(), directory.to_string())])
        .unwrap_or_default()
}

impl GatewayFilesClient {
    async fn resolve_file_directory<T: AsRef<str>, U: AsRef<str>>(
        &self,
        project_id: &T,
        worktree_id: Option<&U>,
    ) -> Result<String, String> {
        let scope = vw_api_transport::ProjectScope::new(
            self.transport.endpoint().tenant_scope().clone(),
            vw_api_transport::ProjectId::from(project_id.as_ref()),
        )
        .map_err(|error| error.to_string())?;
        if let Some(worktree_id) = worktree_id {
            return gateway_project::GatewayProjectClient::new(self.transport.clone()).worktree_get(&scope, worktree_id.as_ref())
                .await
                .map(|response| response.worktree.directory);
        }

        gateway_project::GatewayProjectClient::new(self.transport.clone()).project_get(&scope).await.map(|response| response.project.directory)
    }

    fn file_list_directory<'a>(
        &'a self,
        directory: &'a str,
        path: String,
        depth: Option<u32>,
    ) -> FileNodeFuture<'a> {
        Box::pin(async move {
            let entries: Vec<LegacyFileNode> =
                self.transport.get_json("/v1/file", &legacy_file_list_query(directory, &path)).await?;

            let children = match depth {
                Some(0) => None,
                _ => {
                    let child_depth = depth.and_then(|value| value.checked_sub(1));
                    let mut children = Vec::with_capacity(entries.len());
                    for entry in entries {
                        children
                            .push(self.map_legacy_file_node(directory, entry, child_depth).await?);
                    }
                    Some(children)
                }
            };

            Ok(FileNodeDto {
                path: path.clone(),
                name: directory_node_name(directory, &path),
                kind: FileNodeKind::Directory,
                size_bytes: None,
                children,
            })
        })
    }

    fn map_legacy_file_node<'a>(
        &'a self,
        directory: &'a str,
        entry: LegacyFileNode,
        depth: Option<u32>,
    ) -> FileNodeFuture<'a> {
        Box::pin(async move {
            let kind = entry.kind.into();
            if matches!(kind, FileNodeKind::Directory) {
                return self
                    .file_list_directory(directory, normalize_entry_path(&entry.path), depth)
                    .await;
            }

            Ok(FileNodeDto {
                path: normalize_entry_path(&entry.path),
                name: entry.name,
                kind,
                size_bytes: None,
                children: None,
            })
        })
    }
}

fn legacy_file_list_query(directory: &str, path: &str) -> Vec<(String, String)> {
    vec![
        ("directory".to_string(), directory.to_string()),
        ("path".to_string(), if path == "." { String::new() } else { path.to_string() }),
    ]
}

fn normalize_requested_path(path: Option<&str>) -> String {
    let value = path.unwrap_or(".").trim();
    if value.is_empty() { ".".to_string() } else { normalize_entry_path(value) }
}

fn normalize_entry_path(path: &str) -> String {
    let value = path.trim().replace('\\', "/").trim_matches('/').to_string();
    if value.is_empty() { ".".to_string() } else { value }
}

fn directory_node_name(directory: &str, path: &str) -> String {
    if path == "." {
        return Path::new(directory)
            .file_name()
            .and_then(|value| value.to_str())
            .filter(|value| !value.is_empty())
            .unwrap_or(directory)
            .to_string();
    }

    Path::new(path)
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .unwrap_or(path)
        .to_string()
}

#[derive(Debug, Deserialize)]
struct LegacyFileNode {
    path: String,
    name: String,
    #[serde(rename = "type")]
    kind: LegacyFileNodeKind,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum LegacyFileNodeKind {
    File,
    Directory,
}

impl From<LegacyFileNodeKind> for FileNodeKind {
    fn from(value: LegacyFileNodeKind) -> Self {
        match value {
            LegacyFileNodeKind::File => Self::File,
            LegacyFileNodeKind::Directory => Self::Directory,
        }
    }
}

#[cfg(test)]
#[path = "file_api_tests.rs"]
mod file_api_tests;
