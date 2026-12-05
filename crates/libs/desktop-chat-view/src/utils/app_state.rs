//! 聊天面板通用辅助函数。
//!
//! 本模块提供状态、路径、文本、主题、时间或菜单相关的小型工具，供聊天面板视图复用。

use web_time::{Duration as WebDuration, SystemTime as WebSystemTime};

pub fn get_session_title<'a>(active_session_id: Option<&str>, sessions: impl Iterator<Item = &'a session_info::Info>, i18n: desktop_i18n::I18n, render_title: impl Fn(&str, &str) -> String) -> String {
    if let Some(session_id) = active_session_id {
        let mut fallback = None;
        for session in sessions.filter(|session| session.id == session_id) {
            if !session.title.trim().is_empty() {
                return render_title(&session.id, &session.title);
            }
            fallback.get_or_insert(session);
        }
        if let Some(session) = fallback {
            return render_title(&session.id, &session.title);
        }
    }
    i18n.__("暂无").to_string()
}

pub fn current_project_path_label(project_path: Option<&str>, i18n: desktop_i18n::I18n) -> String {
    project_path.map(str::to_owned).unwrap_or_else(|| {
        i18n.__("未打开项目").to_string()
    })
}

pub fn current_branch_label(selected_branch: Option<&str>) -> String {
    selected_branch.map(str::to_owned).unwrap_or_else(|| "-".to_string())
}

pub fn is_recent_copy(last_copied_code_hash: Option<u64>, last_copy_time: Option<WebSystemTime>, content_hash: u64) -> bool {
    let Some(last_hash) = last_copied_code_hash else {
        return false;
    };
    if content_hash != last_hash {
        return false;
    }
    let Some(last_time) = last_copy_time else {
        return false;
    };
    WebSystemTime::now()
        .duration_since(last_time)
        .ok()
        .is_some_and(|d| d <= WebDuration::from_millis(1500))
}
