//! 任务列表（Todo）辅助处理模块
//!
//! 本模块提供会话处理过程中的任务列表状态检查与更新功能。
//! 主要用于：
//! - 检查任务完成状态
//! - 读取任务列表数据
//! - 批量更新任务状态
//!
//! 会话处理器可以在没有进行中任务时将首个待处理任务标记为进行中。

use crate::processor_events::StreamEvent;
use crate::runner_host::RunnerHost;
use todo_types as todo;
use tool_assembly::runtime::ToolRuntimeContext;

/// 检查会话中是否还有需要处理的待办。
pub fn has_incomplete_todos(session: &str) -> bool {
    count_incomplete_todos(session) > 0
}

pub(crate) fn count_incomplete_todos(session: &str) -> usize {
    read_todos_or_empty(session).iter().filter(|todo| is_open(todo)).count()
}

fn is_open(todo: &todo::Todo) -> bool {
    !matches!(todo.status.as_str(), "completed" | "cancelled")
}

/// 读取任务列表，失败时返回空列表
///
/// 尝试从存储中读取并解析任务列表。如果读取或解析失败，返回空列表而不是错误。
///
/// # 参数
///
/// - `ctx`: 工具执行上下文，提供访问任务列表所需的配置和路径信息
///
/// # 返回值
///
/// 成功时返回任务列表的克隆；
/// 读取或解析失败时返回空的 `Vec<todo::Todo>`。
///
/// # 示例
///
/// ```ignore
/// let todos = read_todos_or_empty(&ctx.session);
/// println!("当前任务数量: {}", todos.len());
/// ```
pub fn read_todos_or_empty(session: &str) -> Vec<todo::Todo> {
    // 尝试读取原始任务列表数据，失败则返回空列表
    let Ok(raw) = tool_services::todo::read_for_session(session) else {
        return Vec::new();
    };
    // 解析任务列表，失败时返回默认值（空列表）
    serde_json::from_str::<Vec<todo::Todo>>(raw.trim()).unwrap_or_default()
}

/// 构建任务状态更新补丁列表
///
/// 根据任务列表生成需要更新的状态补丁。可以更新所有符合条件的任务，
/// 或仅更新第一个符合条件的任务。
///
/// # 参数
///
/// - `items`: 任务列表引用
/// - `target_status`: 目标状态（如 "completed"、"in_progress" 等）
/// - `only_first_incomplete`: 是否仅处理第一个未完成的任务
///   - `true`: 只更新第一个需要改变状态的任务
///   - `false`: 更新所有需要改变状态的任务
///
/// # 返回值
///
/// 返回包含状态更新信息的 JSON 对象列表，每个对象包含：
/// - `id`: 任务 ID
/// - `status`: 目标状态
///
/// # 处理逻辑
///
/// - 跳过已完成或已取消的任务
/// - 跳过已经是目标状态的任务
/// - 根据 `only_first_incomplete` 决定是处理一个还是全部
///
/// # 示例
///
/// ```ignore
/// let patches = build_todo_status_patches(&todos, "completed", false);
/// // patches 可能是: [{"id": "1", "status": "completed"}, {"id": "2", "status": "completed"}]
/// ```
pub fn build_todo_status_patches(
    items: &[todo::Todo],
    target_status: &str,
    only_first_incomplete: bool,
) -> Vec<serde_json::Value> {
    let mut out: Vec<serde_json::Value> = Vec::new();
    for t in items {
        if !is_open(t) {
            continue;
        }
        // 跳过已经是目标状态的任务
        if t.status == target_status {
            if only_first_incomplete {
                break;
            }
            continue;
        }
        // 添加状态更新补丁
        out.push(serde_json::json!({ "id": t.id, "status": target_status }));
        // 如果只需要第一个，则立即退出
        if only_first_incomplete {
            break;
        }
    }
    out
}

/// 没有进行中任务时，将首个需要处理的待办标记为进行中。
///
/// # 参数
///
/// - `session`: 会话实例的可变引用，用于执行工具
/// - `ctx`: 工具执行上下文，提供访问任务列表所需的配置和路径信息
/// - `tool_state`: 工具会话状态的可变引用，用于记录执行状态
///
/// # 行为说明
///
/// - 仅更新第一个符合条件的任务（`only_first_incomplete` = true）
/// - 使用静默模式执行（不触发事件回调）
/// - 如果读取、解析失败或没有需要更新的任务，则静默返回
///
/// # 副作用
///
/// - 会调用 `todowrite` 工具来更新任务状态
/// - 会更新 `tool_state`
///
/// # 示例
///
/// ```ignore
/// maybe_mark_todo_in_progress::<H>(&mut session, &ctx, &mut tool_state);
/// // 第一个未完成的任务现在可能被标记为 "in_progress"
/// ```
pub fn maybe_mark_todo_in_progress<H: RunnerHost>(
    session: &mut crate::session_memory::Session,
    ctx: &ToolRuntimeContext<H::CtxHost>,
    tool_state: &mut crate::runner_types::ToolSessionState,
) {
    let items = read_todos_or_empty(&ctx.session);
    if items.iter().any(|todo| todo.status == "in_progress") {
        return;
    }
    // 构建将第一个未完成任务标记为进行中的状态补丁
    let patches = build_todo_status_patches(&items, "in_progress", true);
    // 如果没有需要更新的任务，静默返回
    if patches.is_empty() {
        return;
    }
    // 构建工具输入参数：任务补丁列表和合并标志
    let input = serde_json::json!({ "todos": patches, "merge": true }).to_string();
    // 创建静默事件处理器（忽略所有事件）
    let mut noop = |_ev: StreamEvent| true;
    // 执行 todowrite 工具并记录结果，使用静默模式（false 表示不记录到历史）
    let _ = crate::tools_exec::run_tool_and_record::<H::CtxHost>(session, "todowrite", &input, ctx, false, &mut noop, tool_state);
}

#[cfg(test)]
#[path = "runner_todos_tests.rs"]
mod tests;
