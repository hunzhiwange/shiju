use vw_api_git::{
    GitCommandRequest, GitCommandResponse, GitCommitRequest, GitCommitResponse, GitMergeRequest,
    GitMergeResponse,
};

use super::GatewayProjectClient;

impl GatewayProjectClient {
    pub async fn git_repository(
        &self,
        request: &vw_api_git::GitRepositoryRequest,
    ) -> Result<vw_api_git::GitRepositoryDto, String> {
        self.transport.post_json("/v1/git/repository", &[], request).await
    }
    pub async fn git_history_detail(
        &self,
        request: &vw_api_git::GitHistoryDetailRequest,
    ) -> Result<vw_api_git::GitHistoryDetailDto, String> {
        self.transport.post_json("/v1/git/history/detail", &[], request).await
    }
    pub async fn git_remote(
        &self,
        request: &vw_api_git::GitRemoteRequest,
    ) -> Result<vw_api_git::GitRemoteResponse, String> {
        self.transport.post_json("/v1/git/remote", &[], request).await
    }

    pub async fn git_commit(
        &self,
        request: &GitCommitRequest,
    ) -> Result<GitCommitResponse, String> {
        self.transport.post_json("/v1/git/commit", &[], request).await
    }

    pub async fn git_command(
        &self,
        request: &GitCommandRequest,
    ) -> Result<GitCommandResponse, String> {
        self.transport.post_json("/v1/git/command", &[], request).await
    }

    pub async fn git_merge(&self, request: &GitMergeRequest) -> Result<GitMergeResponse, String> {
        self.transport.post_json("/v1/git/merge", &[], request).await
    }
}

#[cfg(test)]
#[path = "git_api_tests.rs"]
mod git_api_tests;
