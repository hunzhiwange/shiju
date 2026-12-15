use vw_api_transport::common::OperationAck;
use vw_api_file::file::{
    CopyFileRequest, DeleteFileRequest, DuplicateFileRequest,
    ListFilesRequest, ListFilesResponse, LocalImportRequest, LocalImportResponse, MoveFileRequest,
    ReadFileRequest, ReadFileResponse, SearchFilesRequest, SearchFilesResponse, StatFileRequest,
    StatFileResponse, WriteFileRequest, WriteFileResponse,
};

use super::GatewayClient;
use gateway_files::{DirectoryFileReadResponse, DirectoryFileWriteResponse};

impl GatewayClient {
    pub async fn file_find_text_in_directory(
        &self,
        directory: Option<&str>,
        pattern: &str,
    ) -> Result<serde_json::Value, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_find_text_in_directory(directory, pattern).await
    }

    pub async fn file_find_in_directory(
        &self,
        directory: Option<&str>,
        query_text: &str,
        include_directories: Option<bool>,
        entry_type: Option<&str>,
        limit: Option<usize>,
    ) -> Result<serde_json::Value, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_find_in_directory(directory, query_text, include_directories, entry_type, limit).await
    }

    pub async fn directory_file_list(
        &self,
        directory: Option<&str>,
        path: &str,
    ) -> Result<serde_json::Value, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .directory_file_list(directory, path).await
    }

    pub async fn file_content_in_directory(
        &self,
        directory: Option<&str>,
        path: &str,
    ) -> Result<serde_json::Value, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_content_in_directory(directory, path).await
    }

    pub async fn file_status_in_directory(
        &self,
        directory: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_status_in_directory(directory).await
    }

    pub async fn file_list(&self, request: &ListFilesRequest) -> Result<ListFilesResponse, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_list(request).await
    }

    pub async fn file_read(&self, request: &ReadFileRequest) -> Result<ReadFileResponse, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_read(request).await
    }

    pub async fn file_write(
        &self,
        request: &WriteFileRequest,
    ) -> Result<WriteFileResponse, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_write(request).await
    }

    pub async fn file_move(&self, request: &MoveFileRequest) -> Result<OperationAck, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_move(request).await
    }

    pub async fn file_copy(&self, request: &CopyFileRequest) -> Result<OperationAck, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_copy(request).await
    }

    pub async fn file_duplicate(
        &self,
        request: &DuplicateFileRequest,
    ) -> Result<OperationAck, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_duplicate(request).await
            .map(|response| OperationAck { ok: response.ok, message: response.message })
    }

    pub async fn file_import_local(
        &self,
        request: &LocalImportRequest,
    ) -> Result<LocalImportResponse, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_import_local(request).await
    }

    pub async fn file_delete(&self, request: &DeleteFileRequest) -> Result<OperationAck, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_delete(request).await
    }

    pub async fn file_search(
        &self,
        request: &SearchFilesRequest,
    ) -> Result<SearchFilesResponse, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_search(request).await
    }

    pub async fn file_stat(&self, request: &StatFileRequest) -> Result<StatFileResponse, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_stat(request).await
    }

    pub async fn file_read_in_directory(
        &self,
        directory: Option<&str>,
        agent_key: Option<&str>,
        path: &str,
    ) -> Result<DirectoryFileReadResponse, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_read_in_directory(directory, agent_key, path).await
    }

    pub async fn file_write_in_directory(
        &self,
        directory: Option<&str>,
        agent_key: Option<&str>,
        path: &str,
        content: &str,
        create_if_missing: bool,
    ) -> Result<DirectoryFileWriteResponse, String> {
        gateway_files::GatewayFilesClient::new(self.transport.clone())
            .file_write_in_directory(directory, agent_key, path, content, create_if_missing).await
    }
}

#[cfg(test)]
#[path = "file_api_tests.rs"]
mod file_api_tests;
