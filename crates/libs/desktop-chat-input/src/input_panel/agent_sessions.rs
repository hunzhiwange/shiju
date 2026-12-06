//! 投影运行中的子会话，并定位所属的计划运行任务。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use session_info::Info;
use session_ui_types::ChatMessage;

use super::agent_children::{
    AgentChildSession, AgentChildSessionKind, AgentChildSessionStatus, PlanRunSessionControl,
    agent_child_session_projection, plan_run_session_controls_from_content,
};

const PLANNING_TITLE_PREFIX: &str = "规划 · ";

fn planning_row_label(title: &str, session_id: &str) -> String {
    let task_id = title
        .trim()
        .strip_prefix(PLANNING_TITLE_PREFIX)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| session_id.trim().strip_suffix("-plan"))
        .filter(|value| !value.is_empty())
        .unwrap_or(session_id.trim());
    format!("规划 · {task_id} · 计划任务")
}

fn known_sessions<'a>(sessions: impl IntoIterator<Item = &'a Info>) -> Vec<&'a Info> {
    let mut seen = HashSet::<&str>::new();
    sessions.into_iter().filter(|session| seen.insert(session.id.as_str())).collect()
}

fn plan_run_controls(chat: &[ChatMessage], cached_chat_lookup: &impl Fn(&str) -> Option<Arc<[ChatMessage]>>, sessions: &[&Info]) -> HashMap<String, PlanRunSessionControl> {
    let mut controls = HashMap::new();
    for message in chat {
        for control in plan_run_session_controls_from_content(&message.content) {
            let previous_task_path = controls
                .get(&control.session_id)
                .and_then(|previous: &PlanRunSessionControl| previous.task_path.clone());
            let mut control = control;
            if control.task_path.is_none() {
                control.task_path = previous_task_path;
            }
            controls.insert(control.session_id.clone(), control);
        }
    }
    for session in sessions {
        let Some(chat) = cached_chat_lookup(&session.id) else {
            continue;
        };
        for message in chat.iter() {
            for control in plan_run_session_controls_from_content(&message.content) {
                let previous_task_path = controls
                    .get(&control.session_id)
                    .and_then(|previous| previous.task_path.clone());
                let mut control = control;
                if control.task_path.is_none() {
                    control.task_path = previous_task_path;
                }
                controls.insert(control.session_id.clone(), control);
            }
        }
    }
    controls
}

fn append_running_descendants(
    active_session_id: Option<&str>, current_chat: &[ChatMessage],
    cached_chat_lookup: &impl Fn(&str) -> Option<Arc<[ChatMessage]>>,
    requesting: &impl Fn(&str) -> bool, session_title: &impl Fn(&str, &str) -> String,
    parent_session_id: &str,
    depth: usize,
    sessions: &[&Info],
    controls: &HashMap<String, PlanRunSessionControl>,
    visited: &mut HashSet<String>,
    projected: &mut Vec<AgentChildSession>,
) {
    let cached_chat = cached_chat_lookup(parent_session_id);
    let chat = if active_session_id == Some(parent_session_id) {
        current_chat
    } else {
        cached_chat.as_deref().unwrap_or_default()
    };
    let agent_children =
        agent_child_session_projection(Some(parent_session_id), chat, sessions.iter().copied());
    for mut child in agent_children {
        if !visited.insert(child.session_id.clone()) {
            continue;
        }
        child.depth = depth;
        let child_session_id = child.session_id.clone();
        projected.push(child);
        append_running_descendants(
            active_session_id, current_chat, cached_chat_lookup, requesting, session_title,
            &child_session_id,
            depth.saturating_add(1),
            sessions,
            controls,
            visited,
            projected,
        );
    }

    for session in sessions {
        let belongs_to_parent =
            session.parent_id.as_deref().map(str::trim) == Some(parent_session_id);
        if !belongs_to_parent
            || !session.is_plan_run()
            || !requesting(&session.id)
            || !visited.insert(session.id.clone())
        {
            continue;
        }

        let is_planning = session.title.trim().starts_with(PLANNING_TITLE_PREFIX);
        let control = controls.get(&session.id);
        projected.push(AgentChildSession {
            default_title: false,
            session_id: session.id.clone(),
            agent: "子智能体".to_string(),
            task: if is_planning { String::new() } else { "工作流执行".to_string() },
            title: if is_planning {
                planning_row_label(&session.title, &session.id)
            } else {
                session_title(&session.id, &session.title)
            },
            directory: session.directory.clone(),
            kind: if is_planning {
                AgentChildSessionKind::WorkflowPlanning
            } else {
                AgentChildSessionKind::WorkflowExecution
            },
            status: control
                .map(|control| control.status)
                .unwrap_or(AgentChildSessionStatus::Running),
            depth,
            plan_run_task_id: control.map(|control| control.task_id.clone()),
            task_path: control.and_then(|control| control.task_path.clone()),
        });
        append_running_descendants(
            active_session_id, current_chat, cached_chat_lookup, requesting, session_title,
            &session.id,
            depth.saturating_add(1),
            sessions,
            controls,
            visited,
            projected,
        );
    }
}

/// 合并当前会话及其运行中后代，并按层级生成输入面板投影。
pub fn running_agent_sessions<'a>(
    active_session_id: Option<&str>, current_chat: &[ChatMessage], sessions: impl Iterator<Item = &'a Info> + Clone,
    cached_chat_lookup: &impl Fn(&str) -> Option<Arc<[ChatMessage]>>,
    requesting: &impl Fn(&str) -> bool, session_title: &impl Fn(&str, &str) -> String,
) -> Vec<AgentChildSession> {
    let Some(parent_session_id) =
        active_session_id.map(str::trim).filter(|id| !id.is_empty())
    else {
        return Vec::new();
    };
    // Most conversations have no running descendants. Do not build global ID maps
    // or scan other sessions' cached transcripts for an empty projection.
    let has_agent_children = !agent_child_session_projection(
        Some(parent_session_id),
        current_chat,
        std::iter::empty::<&Info>(),
    )
    .is_empty();
    let has_plan_children =
        sessions.clone().any(|session| {
            session.parent_id.as_deref().map(str::trim) == Some(parent_session_id)
                && session.is_plan_run()
                && requesting(&session.id)
        });
    if !has_agent_children && !has_plan_children {
        return Vec::new();
    }
    let sessions = known_sessions(sessions);
    let controls = plan_run_controls(current_chat, cached_chat_lookup, &sessions);
    let mut visited = HashSet::from([parent_session_id.to_string()]);
    let mut projected = Vec::new();
    append_running_descendants(
        active_session_id, current_chat, cached_chat_lookup, requesting, session_title,
        parent_session_id,
        0,
        &sessions,
        &controls,
        &mut visited,
        &mut projected,
    );
    projected
}

/// 返回可停止的工作流子会话所属的计划运行任务 ID。
pub fn stoppable_plan_run_task_id(child: &AgentChildSession) -> Option<&str> {
    if !matches!(
        child.kind,
        AgentChildSessionKind::WorkflowExecution | AgentChildSessionKind::WorkflowPlanning
    ) {
        return None;
    }
    child.plan_run_task_id.as_deref().map(str::trim).filter(|id| !id.is_empty())
}
