//! libgit2 远端传输与拉取；优先快进，分叉时仅自动提交无冲突的合并。
use git2::{Cred, CredentialType, FetchOptions, PushOptions, RemoteCallbacks, Repository};
use std::time::{Duration, Instant};
use vw_api_git::GitRemoteAction;

#[path = "remote_ssh.rs"]
mod ssh;

const NETWORK_TIMEOUT: Duration = Duration::from_secs(120);

fn callbacks(
    deadline: Instant,
    config: git2::Config,
    mut ssh: ssh::Credentials,
) -> RemoteCallbacks<'static> {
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
            // 仅复用用户配置的认证助手；仓库数据传输始终由 libgit2 完成。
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
    callbacks.push_negotiation(move |_| {
        if Instant::now() > deadline {
            return Err(git2::Error::from_str("Git transfer timed out"));
        }
        Ok(())
    });
    callbacks.push_update_reference(|_, rejection| match rejection {
        Some(reason) => Err(git2::Error::from_str(reason)),
        None => Ok(()),
    });
    callbacks
}

pub(super) fn sync(path: &str, action: GitRemoteAction) -> Result<(), String> {
    sync_inner(path, action).map_err(|error| error.to_string())
}

fn sync_inner(path: &str, action: GitRemoteAction) -> Result<(), git2::Error> {
    let repo = Repository::open(path)?;
    let snapshot =
        super::history::snapshot(path, 0).map_err(|error| git2::Error::from_str(&error))?;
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
            let mut options = PushOptions::new();
            options.remote_callbacks(callbacks(deadline, repo.config()?, credentials));
            remote
                .push(&[format!("refs/heads/{branch}:refs/heads/{target}")], Some(&mut options))?;
            if !snapshot.upstream {
                // 对持久配置建立上游关系，避开本次连接的应用级配置。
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
                return Ok(());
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
        }
    }
    Ok(())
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
        return Err(git2::Error::from_str("拉取存在合并冲突，请手动合并远端分支"));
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
