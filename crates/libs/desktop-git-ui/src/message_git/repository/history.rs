use super::{Effect, Gateway, load_history_detail};
use crate::git_panel::repository_ops::{HistoryCopyKind, RepositoryState, short_commit_sha};
use desktop_i18n::workflow::Feedback;
use iced::{Point, Task};
use vw_api_git::GitHistoryCommitDto;

#[derive(Debug, Clone)]
pub enum Message {
    ToggleHash(String),
    OpenCommitMenu(String, Point),
    CloseCommitMenu,
    Copy(String, HistoryCopyKind),
    CopyTextReady { generation: u64, request: u64, result: Result<String, Feedback> },
    HashCopyFinished(HashCopy, bool),
    HashCopyExpired(HashCopy),
}

#[derive(Debug, Clone)]
pub struct HashCopy {
    generation: u64,
    request: u64,
    key: (String, HistoryCopyKind),
}

pub(super) fn update(
    state: &mut RepositoryState,
    path: Option<&str>,
    gateway: Gateway,
    effects: &mut Vec<Effect>,
    message: Message,
) -> Task<Message> {
    let path = path.filter(|path| state.repo_path.as_deref() == Some(*path));
    if path.is_none() && !matches!(&message, Message::HashCopyExpired(_)) {
        return Task::none();
    }

    match message {
        Message::ToggleHash(sha) => {
            if state.selected.as_deref() == Some(sha.as_str()) {
                state.show_full_hash = !state.show_full_hash;
            }
        }
        Message::OpenCommitMenu(sha, position) => {
            state.file_menu = None;
            state.commit_menu = Some((sha, position));
        }
        Message::CloseCommitMenu => state.commit_menu = None,
        Message::Copy(sha, kind) => {
            state.commit_menu = None;
            let Some(commit) = state.snapshot.commits.iter().find(|commit| commit.sha == sha)
            else {
                return Task::none();
            };
            state.copy_request = state.copy_request.wrapping_add(1);
            let request = state.copy_request;
            let generation = state.generation;
            match kind {
                HistoryCopyKind::ShortHash | HistoryCopyKind::FullHash => {
                    let text = if kind == HistoryCopyKind::ShortHash {
                        short_commit_sha(&sha)
                    } else {
                        sha.clone()
                    };
                    let copy = HashCopy { generation, request, key: (sha, kind) };
                    effects.push(Effect::CopyHistoryHash(copy, text));
                }
                HistoryCopyKind::Record | HistoryCopyKind::Message => {
                    if state.selected.as_deref() == Some(sha.as_str())
                        && let Some(detail) = state.detail.as_ref()
                    {
                        effects.push(Effect::CopyCode(copy_text(commit, kind, &detail.message)));
                    } else if let Some(path) = path {
                        let path = path.to_owned();
                        let commit = commit.clone();
                        return Task::perform(
                            async move {
                                load_history_detail(gateway, &path, &commit.sha)
                                    .await
                                    .map(|detail| copy_text(&commit, kind, &detail.message))
                            },
                            move |result| Message::CopyTextReady { generation, request, result },
                        );
                    }
                }
            }
        }
        Message::CopyTextReady { generation, request, result } => {
            if state.generation == generation && state.copy_request == request {
                effects.push(match result {
                    Ok(text) => Effect::CopyCode(text),
                    Err(_) => Effect::Toast {
                        success: false,
                        message: "读取提交信息失败，未复制".into(),
                    },
                });
            }
        }
        Message::HashCopyFinished(copy, success) => {
            if state.generation != copy.generation {
                return Task::none();
            }
            if success {
                let latest = state.copied_hashes.entry(copy.key.clone()).or_default();
                if *latest < copy.request {
                    *latest = copy.request;
                    effects.push(Effect::ScheduleHashCopyExpiry(copy));
                }
            } else {
                effects.push(Effect::Toast {
                    success: false,
                    message: "复制失败：系统剪贴板不可用或访问被拒绝".into(),
                });
            }
        }
        Message::HashCopyExpired(copy) => {
            if state.copied_hashes.get(&copy.key) == Some(&copy.request) {
                state.copied_hashes.remove(&copy.key);
            }
        }
    }
    Task::none()
}

fn copy_text(commit: &GitHistoryCommitDto, kind: HistoryCopyKind, message: &str) -> String {
    if kind == HistoryCopyKind::Record {
        let date = chrono::DateTime::from_timestamp(commit.time, 0)
            .map(|time| {
                time.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S %z").to_string()
            })
            .unwrap_or_else(|| commit.time.to_string());
        format!("commit {}\nAuthor: {}\nDate:   {date}\n\n{message}", commit.sha, commit.author)
    } else {
        message.to_owned()
    }
}
