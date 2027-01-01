use crate::app::{App, QueueItem, i18n::I18n};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use desktop_session::message::chat::session::compose_query_with_context;
use serde_json::json;
use session_ui_types::WorkbenchRuntime as Runtime;

pub(super) const WORKBENCH_SKILL: &str = "shiju-cli-workbench";

pub(in crate::app::message::chat) fn main_turn(app: &App, mut item: QueueItem) -> QueueItem {
    let Some(mut send) = item.collaboration.take_if(|send| send.uses_main_session()) else {
        return item;
    };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let mut instructions = Vec::new();
    if send.attachments.is_empty() && send.draft.file_scan_body().trim().is_empty() {
        instructions
            .push(i18n.__("用户只点名了智能体。请先询问要完成的任务，暂不启动或委派任务。"));
    } else {
        instructions.push(i18n.__("在当前主会话中按正文和点名顺序安排任务，核对结果后在这里答复。下方是目标数据。遇到权限或配置问题请说明，不要替换目标。"));
        if send.draft.mentions.len() > send.draft.workbench.len() {
            instructions.push(
                i18n.__(
                    "对 agent 目标调用 AgentTool，将 key 作为 agent 参数，等待并核对实际返回。",
                ),
            );
        }
        if !send.draft.workbench.is_empty() {
            let skill = super::bundled_skill_id(app, WORKBENCH_SKILL);
            if !send.skills.contains(&skill) {
                send.skills.push(skill);
            }
            instructions.push(i18n.__("对工作台目标使用 shiju-cli-workbench 核对项目和目录，按 key 和指定参数启动对应会话。用 send、wait、read 投递并核对 ACP 结果。原生终端用 --prompt-stdin 传入任务，只报告已确认的状态。"));
        }
    }

    // Keep the binding for every occurrence, even for repeated names and mixed runtimes.
    let mut targets = Vec::new();
    for mention in &send.draft.mentions {
        let mut entry = json!({"label": mention.label, "key": mention.key, "start": mention.start});
        if let Some(target) = send.draft.workbench.get(&mention.start) {
            entry["project"] = json!(target.project);
            entry["directory"] = json!(target.directory);
            match &target.runtime {
                Runtime::ClientAcp { model, .. } => {
                    entry["target"] = json!("acp");
                    entry["--model-source"] = json!("session-model");
                    entry["--model"] = json!(model);
                }
                Runtime::NativeAcp { selection, .. } => {
                    entry["target"] = json!("acp");
                    entry["--model-source"] = json!("cli-local");
                    if let Some(selection) = selection {
                        let bytes = json!(selection).to_string();
                        entry["--acp-native-selection"] = json!(URL_SAFE_NO_PAD.encode(bytes));
                    }
                }
                Runtime::Tui => entry["target"] = json!("native-cli"),
            }
        } else {
            entry["target"] = json!("agent");
        }
        targets.push(entry);
    }
    let bindings = serde_json::Value::Array(targets).to_string().replace('<', r"\u003c");
    let mut context = instructions.join("\n");
    if let Some(layout) = send.layout {
        context.push('\n');
        context.push_str(&layout);
    }
    item.query = compose_query_with_context(
        &send.draft.body,
        &send.tools,
        &send.skills,
        &send.shiju_skills,
        Some(format!("{context}\n{bindings}")),
    );
    item
}
