//! 项目上下文适配；命令类型、注册和事件实现归 agent-commands。
use crate::app::agent::{config, project::instance, skill};
use std::sync::Arc;

pub use agent_commands::{ExecutedEvent, Info, Source, State, event, hints, r#default};

/// 首次访问时加载并缓存状态；不同项目实例各自隔离。
fn instance_state()
-> impl Fn() -> crate::app::agent::project::BoxFuture<Arc<State>> + Send + Sync + 'static {
    instance::state(
        "command",                                                           // 模块标识符
        || async { load_state().await },                                     // 状态加载函数
        None::<fn(Arc<State>) -> crate::app::agent::project::BoxFuture<()>>, // 无状态变更回调
    )
}

/// 按名称查询当前项目缓存中的命令。
pub async fn get(name: &str) -> Option<Info> {
    instance_state()().await.commands.get(name).cloned()
}

/// 返回当前项目缓存中的全部命令，不保证列表顺序。
pub async fn list() -> Vec<Info> {
    instance_state()().await.commands.values().cloned().collect()
}

/// 将 `command.executed` 事件发布到当前项目实例目录；序列化失败时返回错误。
pub fn publish_executed(evt: ExecutedEvent) -> Result<(), serde_json::Error> {
    agent_commands::publish_executed(evt, instance::directory())
}

/// 保留配置加载与技能发现的原有顺序及项目缓存语义。
async fn load_state() -> State {
    let _cfg = config::get().await;
    let worktree = instance::worktree();
    let skills = skill::all().await.into_iter().map(|skill| agent_commands::SkillCommand {
        name: skill.name,
        description: skill.description,
        content: skill.content,
    });
    agent_commands::load_state(&worktree, skills)
}
