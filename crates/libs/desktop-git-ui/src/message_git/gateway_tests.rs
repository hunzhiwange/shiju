use super::validate_commit_response;
use vw_api_git::{GitCommitDto, GitCommitResponse};

#[test]
fn existing_head_sha_does_not_confirm_a_new_commit() {
    let mut response = GitCommitResponse {
        ok: true,
        created: false,
        commit: GitCommitDto {
            sha: "a".repeat(40),
            message: "docs: update skill".into(),
        },
    };
    assert_eq!(
        validate_commit_response(response.clone()),
        Err("未创建提交，请刷新并检查所选变更".to_string()),
    );

    response.created = true;
    assert_eq!(validate_commit_response(response), Ok(()));
}
