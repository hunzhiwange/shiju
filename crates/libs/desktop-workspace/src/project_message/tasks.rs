use desktop_file_tree::state::{FindInFolderMatch, ReplaceAction};
use desktop_i18n::input::Feedback;
use iced::Task;
use std::sync::Arc;
#[derive(Clone)]
pub struct SearchCompletion {
    pub request_id: u64,
    pub tab_id: String,
    pub title: String,
    pub scope_path: String,
    pub query: String,
    pub replace_text: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub use_regex: bool,
    pub matches: Vec<FindInFolderMatch>,
    pub error: Option<String>,
    pub localized_error: Option<desktop_i18n::input::Feedback>,
    pub limit_reached: bool,
}
async fn spawn_blocking_opt<F, T>(f: F) -> Option<T>
where
    F: FnOnce() -> Option<T> + Send + 'static,
    T: Send + 'static,
{
    #[cfg(target_arch = "wasm32")]
    {
        f()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        tokio::task::spawn_blocking(f).await.unwrap_or(None)
    }
}
pub async fn replace_matches(
    client: Result<vw_gateway_client::GatewayClient, String>,
    root: String,
    matches: Vec<FindInFolderMatch>,
    replacement: String,
    unsaved: bool,
) -> ReplaceAction {
    if unsaved {
        return ReplaceAction::Finished(Err(Feedback::new("请先保存匹配文件中的更改。", vec![])));
    }
    let client = match client {
        Ok(client) => gateway_files::GatewayFilesClient::new(client.transport().clone()),
        Err(error) => {
            return ReplaceAction::Finished(Err(Feedback::new("替换失败：%s", vec![error.into()])));
        }
    };
    let mut ranges = Vec::with_capacity(matches.len());
    for item in matches {
        let relative = std::path::Path::new(&item.path).strip_prefix(&root);
        let Ok(path) = relative else {
            return ReplaceAction::Finished(Err(Feedback::new(
                "作用域必须是项目内的相对路径",
                vec![],
            )));
        };
        if path.as_os_str().is_empty()
            || !path.components().all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            return ReplaceAction::Finished(Err(Feedback::new(
                "作用域必须是项目内的相对路径",
                vec![],
            )));
        }
        let start = item.column.saturating_sub(1);
        ranges.push(gateway_files::DirectoryTextMatch {
            path: path.to_string_lossy().into_owned(),
            line_number: item.line,
            line: item.preview,
            start,
            end: start.saturating_add(item.match_len),
        });
    }
    ReplaceAction::Finished(
        client.replace_directory_matches(&root, ranges, &replacement).await.map_err(|failure| {
            match failure.gateway_error {
                Some(error) => Feedback::new(
                    "已替换 %u 处，处理 %s 时停止：%s",
                    vec![failure.completed.into(), failure.path.into(), error.into()],
                ),
                None => Feedback::new(
                    "已替换 %u 处，%s 内容已变化，请重新搜索。",
                    vec![failure.completed.into(), failure.path.into()],
                ),
            }
        }),
    )
}

pub fn run_find_task(
    request_id: u64,
    tab_id: String,
    title: String,
    scope_path: String,
    query: String,
    replace_text: String,
    case_sensitive: bool,
    whole_word: bool,
    use_regex: bool,
    files: Vec<String>,
) -> Task<SearchCompletion> {
    let tab_id_for_msg = tab_id.clone();
    let title_for_msg = title.clone();
    let scope_for_msg = scope_path.clone();
    let query_for_msg = query.clone();
    let replace_for_msg = replace_text.clone();

    Task::perform(
        async move {
            let request = Arc::new(());
            let worker = Arc::downgrade(&request);
            let result = spawn_blocking_opt(move || {
                Some(super::search::search_cancellable(
                    scope_path,
                    query,
                    case_sensitive,
                    whole_word,
                    use_regex,
                    files,
                    || worker.strong_count() == 0,
                ))
            })
            .await;
            drop(request);
            result.unwrap_or((
                Vec::new(),
                Some(desktop_i18n::input::Feedback::new("搜索失败", vec![])),
                false,
            ))
        },
        move |(matches, error, limit_reached)| SearchCompletion {
            request_id,
            tab_id: tab_id_for_msg.clone(),
            title: title_for_msg.clone(),
            scope_path: scope_for_msg.clone(),
            query: query_for_msg.clone(),
            replace_text: replace_for_msg.clone(),
            case_sensitive,
            whole_word,
            use_regex,
            matches,
            error: error.as_ref().map(|feedback| feedback.fallback.clone()),
            localized_error: error,
            limit_reached,
        },
    )
}

pub async fn refresh_index(
    client: Result<vw_gateway_client::GatewayClient, String>,
    tenant: vw_api_project::TenantScopeDto,
    root: String,
    cache_directory: Option<std::path::PathBuf>,
    allow_local_scan: bool,
) -> (Option<super::data::FileTreeIndexSnapshot>, Option<String>) {
    let remote = async {
        let client = client?;
        let context = super::gateway::resolve_gateway_file_context(&client, &tenant, &root).await?;
        let response = gateway_files::GatewayFilesClient::new(client.transport().clone())
            .file_list(&vw_api_file::file::ListFilesRequest {
                project_id: context.project_id,
                worktree_id: context.worktree_id,
                path: None,
                depth: None,
            })
            .await?;
        Ok::<_, String>(super::data::FileTreeIndexSnapshot::from_dto(
            &context.base_directory,
            &response.root,
        ))
    }
    .await;
    match remote {
        Ok(snapshot) => (Some(snapshot), None),
        Err(error) if !allow_local_scan => (None, Some(error)),
        Err(error) => {
            let scan_root = root.clone();
            let files = spawn_blocking_opt(move || {
                Some(file_index::refresh_file_index(&scan_root, cache_directory.as_deref()))
            })
            .await
            .unwrap_or_default();
            let tree = desktop_file_tree::model::build_file_tree_model(&root, &files);
            (Some(super::data::FileTreeIndexSnapshot { files, tree }), Some(error))
        }
    }
}

impl SearchCompletion {
    pub fn into_message<P, H, U>(self) -> super::message::ProjectMessage<P, H, U> {
        let SearchCompletion {
            request_id,
            tab_id,
            title,
            scope_path,
            query,
            replace_text,
            case_sensitive,
            whole_word,
            use_regex,
            matches,
            error,
            localized_error,
            limit_reached,
        } = self;
        super::message::ProjectMessage::FileTreeFindCompleted {
            request_id: Some(request_id),
            tab_id,
            title,
            scope_path,
            query,
            replace_text,
            case_sensitive,
            whole_word,
            use_regex,
            matches,
            error,
            localized_error,
            limit_reached,
        }
    }
}
