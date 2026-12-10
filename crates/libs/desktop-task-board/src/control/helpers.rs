//! 员工看板的工位状态、活动与日志投影。

use desktop_task_model::agent_activity::{ActivitySlot, AgentActivity, project_activity};

use crate::control::ControlView;

/// 将 Worktree 槽位状态转换为中文显示标签。
pub(super) fn worktree_state_label(
    state: desktop_task_executor::executor::state::WorktreeState,
) -> &'static str {
    match state {
        desktop_task_executor::executor::state::WorktreeState::Idle => "空闲",
        desktop_task_executor::executor::state::WorktreeState::Busy => "忙碌",
        desktop_task_executor::executor::state::WorktreeState::Tainted => "污染",
        desktop_task_executor::executor::state::WorktreeState::Recycling => "回收中",
        desktop_task_executor::executor::state::WorktreeState::Dead => "失效",
    }
}

/// 根据当前时间生成动态的点动画，用于表示运行中状态。
pub(super) fn running_dots(now_ms: u64) -> &'static str {
    match ((now_ms / 1000) % 3) as u8 {
        0 => "·",
        1 => "··",
        _ => "···",
    }
}

/// 格式化持续时间（毫秒）为可读字符串。
pub(super) fn format_duration_ms(duration_ms: u64) -> String {
    let secs = (duration_ms / 1000) as i64;
    let value = display_format::format_duration(secs);
    if value.is_empty() { "0s".to_string() } else { value }
}

/// 从 Worktree 槽位快照中获取关联的任务对象。
pub(super) fn slot_task<'a>(
    app: &ControlView<'a>,
    slot: &'a desktop_task_executor::executor::state::WorktreeSlotSnapshot,
) -> Option<&'a desktop_task_model::Task> {
    let task_id = slot.leased_task_id.as_deref()?;
    app.task_board_tasks.iter().find(|task| task.id == task_id)
}

/// 获取 Worktree 状态的提示文本。
pub(super) fn worktree_state_hint(
    state: desktop_task_executor::executor::state::WorktreeState,
) -> &'static str {
    match state {
        desktop_task_executor::executor::state::WorktreeState::Idle => {
            "新任务到达后可立即执行；脏现场会在执行前统一整理"
        }
        desktop_task_executor::executor::state::WorktreeState::Busy => "当前正在处理任务",
        desktop_task_executor::executor::state::WorktreeState::Tainted => "需要人工或自动修复",
        desktop_task_executor::executor::state::WorktreeState::Recycling => "正在回收与整理",
        desktop_task_executor::executor::state::WorktreeState::Dead => "当前暂不可用",
    }
}

/// 截断日志行到指定字符数。
pub(super) fn truncate_log_line(value: &str, max_chars: usize) -> String {
    let trimmed = value.trim();
    let mut result = String::new();
    let mut count = 0usize;

    for ch in trimmed.chars() {
        if count >= max_chars {
            result.push_str("...");
            return result;
        }
        result.push(ch);
        count += 1;
    }

    if result.is_empty() { "...".to_string() } else { result }
}

/// 获取 Worktree 槽位的日志预览行。
pub(super) fn worktree_log_preview_lines(
    app: &ControlView<'_>,
    slot: &desktop_task_executor::executor::state::WorktreeSlotSnapshot,
    now_ms: u64,
) -> Vec<String> {
    let Some(task_id) = slot.leased_task_id.as_deref() else {
        return vec![desktop_i18n::I18n::new(app.desktop_locale).__("等待任务日志...").to_string()];
    };

    let Some(task) = slot_task(app, slot) else {
        return vec![
            desktop_i18n::I18n::new(app.desktop_locale)
                .format("任务 %s", &[truncate_log_line(task_id, 52).into()])
                .expect("valid task label"),
        ];
    };

    let mut lines = task
        .logs
        .iter()
        .rev()
        .filter_map(|entry| {
            let line = crate::helpers::logs::localized_log_message(
                desktop_i18n::I18n::new(app.desktop_locale),
                entry,
            )
            .replace('\n', " ");
            let trimmed = line.trim();
            if trimmed.is_empty() { None } else { Some(truncate_log_line(trimmed, 52)) }
        })
        .take(6)
        .collect::<Vec<_>>();

    if lines.is_empty() {
        lines.push(desktop_i18n::I18n::new(app.desktop_locale).__("任务已启动...").to_string());
    }

    lines.reverse();

    let visible = 3usize.min(lines.len());
    let offset = lines.len().saturating_sub(visible);
    let _ = now_ms;
    lines.into_iter().skip(offset).take(visible).collect()
}

/// 沿用任务池的智能体活动投影，保留已停用或已移除的智能体标识。
pub(super) fn employee_activity(
    app: &ControlView<'_>,
    slot: &desktop_task_executor::executor::state::WorktreeSlotSnapshot,
) -> AgentActivity {
    project_activity(
        &[ActivitySlot {
            agent_id: slot.agent_id.as_deref(),
            run_id: slot.run_id.as_deref(),
            leased_task_id: slot.leased_task_id.as_deref(),
            busy: slot.state == desktop_task_executor::executor::state::WorktreeState::Busy,
        }],
        &app.agent_entries,
        app.task_board_tasks,
    )
    .remove(0)
}

#[cfg(test)]
#[path = "helpers_tests.rs"]
mod helpers_tests;
