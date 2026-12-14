//! libgit2 远端传输与拉取；优先快进，分叉时仅自动提交无冲突的合并。
use git2::{Cred, CredentialType, FetchOptions, PushOptions, RemoteCallbacks, Repository};
use std::time::{Duration, Instant};
use vw_api_git::{GitRemoteAction, GitTrackingStatus};

#[path = "remote_ssh.rs"]
mod ssh;

const NETWORK_TIMEOUT: Duration = Duration::from_secs(vw_api_transport::GIT_TIMEOUT_SECS);

fn callbacks<'a>(
    deadline: Instant,
    config: git2::Config,
    mut ssh: ssh::Credentials,
) -> RemoteCallbacks<'a> {
    let mut callbacks = RemoteCallbacks::new();
    let mut attempts = 0;
    callbacks.credentials(move |url, username, allowed| {
        if Instant::now() > deadline {
            return Err(git2::Error::from_str("Git authentication timed out"));
        }
        if allowed.contains(CredentialType::SSH_KEY) {
            return ssh.next(username.unwrap_or("git"));
        }
        attempts += 1;
        if attempts > 3 {
            return Err(git2::Error::from_str("Git authentication failed"));
        }
        if allowed.contains(CredentialType::USERNAME) {
            return Cred::username(username.unwrap_or_else(|| ssh.username()));
        }
        if allowed.contains(CredentialType::USER_PASS_PLAINTEXT) {
            return Cred::credential_helper(&config, url, username);
        }
        if allowed.contains(CredentialType::DEFAULT) {
            return Cred::default();
        }
        Err(git2::Error::from_str(
            "远端需要认证，请在网关配置凭据助手或 SSH agent；不支持交互式密码输入",
        ))
    });
    callbacks.transfer_progress(move |_| Instant::now() <= deadline);
    callbacks.sideband_progress(move |_| Instant::now() <= deadline);
    callbacks.push_update_reference(|_, rejection| match rejection {
        Some(reason) => Err(git2::Error::from_str(reason)),
        None => Ok(()),
    });
    callbacks
}

pub(super) fn sync(
    path: &str,
    action: GitRemoteAction,
) -> Result<Option<GitTrackingStatus>, String> {
    sync_inner(path, action).map_err(|error| {
        if action == GitRemoteAction::Push && error.code() == git2::ErrorCode::NotFastForward {
            "远端有新提交，请先拉取再推送".to_owned()
        } else {
            error.to_string()
        }
    })
}

fn sync_inner(
    path: &str,
    action: GitRemoteAction,
) -> Result<Option<GitTrackingStatus>, git2::Error> {
    let repo = Repository::open(path)?;
    let snapshot = super::history::read_snapshot(&repo, 0)?;
    let name = snapshot
        .remote
        .as_deref()
        .ok_or_else(|| git2::Error::from_str("未找到可用远端，请先配置分支跟踪关系"))?;
    let remote = repo.find_remote(name)?;
    let pushing = matches!(action, GitRemoteAction::Push);
    let url = if pushing {
        remote.pushurl_bytes().unwrap_or_else(|| remote.url_bytes())
    } else {
        remote.url_bytes()
    };
    let (credentials, endpoint) = ssh::settings(url)?;
    let _endpoint_config = endpoint
        .as_deref()
        .map(|endpoint| ssh::override_endpoint(&repo, name, pushing, endpoint))
        .transpose()?;
    let mut remote = if let Some(endpoint) = endpoint {
        let resolved = repo.find_remote(name)?;
        let url = if pushing {
            resolved.pushurl_bytes().unwrap_or_else(|| resolved.url_bytes())
        } else {
            resolved.url_bytes()
        };
        if url != endpoint.as_bytes() {
            return Err(git2::Error::from_str("Git URL 重写与 SSH 主机配置冲突"));
        }
        resolved
    } else {
        remote
    };
    let deadline = Instant::now() + NETWORK_TIMEOUT;
    match action {
        GitRemoteAction::Fetch => {
            let mut options = FetchOptions::new();
            options.remote_callbacks(callbacks(deadline, repo.config()?, credentials));
            remote.fetch::<&str>(&[], Some(&mut options), Some("fetch from Git panel"))?;
        }
        GitRemoteAction::Push => {
            let branch = snapshot
                .branch
                .as_deref()
                .ok_or_else(|| git2::Error::from_str("分离 HEAD 或尚无提交，无法推送"))?;
            let target = snapshot
                .remote_branch
                .as_deref()
                .ok_or_else(|| git2::Error::from_str("未配置远端分支"))?;
            let refspec = format!("refs/heads/{branch}:refs/heads/{target}");
            let started = Instant::now();
            let mut negotiated_ms = None;
            let mut first_progress_ms = None;
            let mut bytes_sent = 0;
            let result = {
                let mut callbacks = callbacks(deadline, repo.config()?, credentials);
                callbacks.push_negotiation(|_| {
                    negotiated_ms = Some(started.elapsed().as_millis() as u64);
                    if Instant::now() > deadline {
                        return Err(git2::Error::from_str("Git transfer timed out"));
                    }
                    Ok(())
                });
                callbacks.push_transfer_progress(|_, _, bytes| {
                    first_progress_ms.get_or_insert_with(|| started.elapsed().as_millis() as u64);
                    bytes_sent = bytes;
                });
                let mut options = PushOptions::new();
                // Zero lets libgit2 choose the pack worker count from available CPUs.
                options.packbuilder_parallelism(0).remote_callbacks(callbacks);
                remote.push(&[refspec], Some(&mut options))
            };
            tracing::info!(
                negotiated_ms,
                first_progress_ms,
                bytes_sent,
                total_ms = started.elapsed().as_millis() as u64,
                success = result.is_ok(),
                "Git push finished"
            );
            result?;
            if !snapshot.upstream {
                let mut config = Repository::open(path)?.config()?;
                config.set_str(&format!("branch.{branch}.remote"), name)?;
                config
                    .set_str(&format!("branch.{branch}.merge"), &format!("refs/heads/{target}"))?;
            }
        }
        GitRemoteAction::Pull => {
            if !snapshot.upstream {
                return Err(git2::Error::from_str("请先推送并建立上游分支，再拉取"));
            }
            ensure_clean(&repo)?;
            let head = repo.head()?;
            let refname = head.name()?.to_owned();
            let old = head.peel_to_commit()?.id();
            let target = snapshot
                .remote_branch
                .as_deref()
                .ok_or_else(|| git2::Error::from_str("未配置远端分支"))?;
            let tracking = format!("refs/remotes/{name}/{target}");
            let mut options = FetchOptions::new();
            options.remote_callbacks(callbacks(deadline, repo.config()?, credentials));
            remote.fetch(
                &[format!("refs/heads/{target}:{tracking}")],
                Some(&mut options),
                Some("pull from Git panel"),
            )?;
            let new = repo.find_reference(&tracking)?.peel_to_commit()?.id();
            if new == old || repo.graph_descendant_of(old, new)? {
                return Ok(tracking_status(&repo));
            }
            let (destination, log) = if repo.graph_descendant_of(new, old)? {
                (new, "pull: fast-forward")
            } else {
                (merge_for_pull(&repo, old, new, name, target)?, "pull: merge")
            };
            let mut transaction = repo.transaction()?;
            transaction.lock_ref(&refname)?;
            ensure_clean(&repo)?;
            let current = repo.head()?;
            if current.name()? != refname || current.target() != Some(old) {
                return Err(git2::Error::from_str("拉取期间当前分支发生变化，请刷新后重试"));
            }
            transaction.set_target(&refname, destination, None, log)?;
            let tree = repo.find_commit(destination)?.tree()?;
            let mut checkout = git2::build::CheckoutBuilder::new();
            checkout.safe();
            repo.checkout_tree(tree.as_object(), Some(&mut checkout))?;
            transaction.commit()?;
            return Ok(None);
        }
    }
    Ok(tracking_status(&repo))
}

// A failed status read must not turn a completed push into a failed operation.
fn tracking_status(repo: &Repository) -> Option<GitTrackingStatus> {
    let head = repo.head().ok()?;
    if !head.is_branch() {
        return None;
    }
    let branch = head.shorthand().ok()?;
    let local = head.target()?;
    let ahead_behind = super::history::ahead_behind(repo, branch, local).ok()??;
    Some(GitTrackingStatus { branch: branch.to_owned(), head_sha: local.to_string(), ahead_behind })
}

fn merge_for_pull(
    repo: &Repository,
    old: git2::Oid,
    new: git2::Oid,
    remote: &str,
    branch: &str,
) -> Result<git2::Oid, git2::Error> {
    // libgit2 可合并无共同祖先的历史，拉取时应拒绝这种情况。
    repo.merge_base(old, new).map_err(|error| {
        if error.code() == git2::ErrorCode::NotFound {
            git2::Error::from_str("本地与远端分支没有共同祖先，无法自动合并")
        } else {
            error
        }
    })?;
    let local = repo.find_commit(old)?;
    let upstream = repo.find_commit(new)?;
    // 在内存中合并，分支与工作区仍由拉取流程统一检查和更新。
    let mut index = repo.merge_commits(&local, &upstream, None)?;
    if index.has_conflicts() {
        // Only preview conflicts. Never write conflict markers into the user's checkout.
        let mut paths = Vec::new();
        for conflict in index.conflicts()?.take(3) {
            let conflict = conflict?;
            if let Some(entry) = conflict.our.or(conflict.their).or(conflict.ancestor) {
                paths.push(String::from_utf8_lossy(&entry.path).replace(char::is_control, " "));
            }
        }
        return Err(git2::Error::from_str(&format!(
            "拉取存在合并冲突，请手动合并远端分支。冲突示例：{}",
            paths.join(", ")
        )));
    }
    let signature = repo.signature().map_err(|_| {
        git2::Error::from_str("自动合并需要 Git 用户信息，请配置 user.name 和 user.email")
    })?;
    let tree = repo.find_tree(index.write_tree_to(repo)?)?;
    repo.commit(
        None,
        &signature,
        &signature,
        &format!("Merge remote-tracking branch '{remote}/{branch}'"),
        &tree,
        &[&local, &upstream],
    )
}

fn ensure_clean(repo: &Repository) -> Result<(), git2::Error> {
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true);
    if repo.state() != git2::RepositoryState::Clean
        || !repo.statuses(Some(&mut options))?.is_empty()
    {
        return Err(git2::Error::from_str(
            "工作区存在未提交变更或进行中的 Git 操作，请处理后再拉取",
        ));
    }
    Ok(())
}
