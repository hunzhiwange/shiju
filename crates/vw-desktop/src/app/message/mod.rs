//! 按功能域组织桌面消息定义与处理器，并提供跨平台任务辅助函数。

pub mod account;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod agent_apps_auth;
pub(crate) mod agent_apps_diagnostics;
pub mod chat;
pub mod editor;
pub mod gateway_health;
pub mod git;
pub mod knowledge_tool;
pub mod notification;
pub mod preview;
pub mod project;
pub(crate) mod project_worktrees;
pub mod search;
pub mod settings;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod shiju_apps;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod skill_hub;
pub mod task_board;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod task_quick_actions;
pub mod terminal;
pub mod view;

/// 延迟指定时长后发送消息。
pub fn after(
    duration: std::time::Duration,
    message: crate::app::Message,
) -> iced::Task<crate::app::Message> {
    iced::Task::perform(sleep(duration), move |_| message)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_native_clipboard(text: String) -> iced::Task<Result<(), String>> {
    iced::Task::future(async move {
        arboard::Clipboard::new()
            .and_then(|mut clipboard| clipboard.set_text(text))
            .map_err(|_| "系统剪贴板不可用或访问被拒绝".to_string())
    })
}

/// 原生平台在 Tokio 阻塞线程池执行闭包；任务取消或 panic 时返回 `None`。
/// WASM 平台直接同步执行闭包。
///
/// # 示例
///
/// ```rust,ignore
/// // 执行一个可能失败的阻塞计算
/// let result = spawn_blocking_opt(|| {
///     // 一些阻塞操作
///     std::fs::read_to_string("config.txt").ok()
/// }).await;
///
/// match result {
///     Some(content) => println!("文件内容: {}", content),
///     None => println!("读取失败或文件不存在"),
/// }
/// ```
pub async fn spawn_blocking_opt<F, T>(f: F) -> Option<T>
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

/// 原生平台使用 Tokio；WASM 使用浏览器定时器。
/// WASM 无窗口时立即返回，延迟上限为 `i32::MAX` 毫秒。
async fn sleep(duration: std::time::Duration) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::{JsCast, JsValue, closure::Closure};

        let millis = duration.as_millis().min(i32::MAX as u128) as i32;

        let Some(window) = web_sys::window() else {
            return;
        };

        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            let Ok(resolve) = resolve.dyn_into::<js_sys::Function>() else {
                return;
            };

            let cb = Closure::once(move || {
                let _ = resolve.call0(&JsValue::NULL);
            });

            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                millis,
            );

            // 使用 forget() 让回调在 JavaScript 侧保持存活直到被执行
            // 这是必要的，因为 Rust 无法知道 JavaScript 何时会调用这个回调
            cb.forget();
        });

        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        tokio::time::sleep(duration).await;
    }
}


pub use crate::app::views::workflow_manager::WorkflowManagerMessage;
pub(crate) use account::AccountMessage;
pub use chat::ChatMessage;
pub use editor::EditorMessage;
pub use git::GitMessage;
pub use knowledge_tool::KnowledgeToolMessage;
pub use notification::NotificationMessage;
pub use preview::PreviewMessage;
pub use project::ProjectMessage;
pub use search::SearchMessage;
pub(crate) use settings::{GeneralSettingsMessage, SettingsMessage};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use shiju_apps::ShijuAppsMessage;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use skill_hub::SkillHubMessage;
pub use task_board::TaskBoardMessage;
pub use terminal::TerminalMessage;
pub use view::ViewMessage;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "editor_tests.rs"]
mod editor_tests;


#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "skill_hub_tests.rs"]
mod skill_hub_tests;

pub(crate) mod app_providers;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice_draft;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice_recordings;

#[cfg(not(target_arch = "wasm32"))]
mod voice_hotkeys;

pub(crate) mod project_profiles;
