use crate::app::{App, Message, message};
use desktop_chat_tools::card_input::{CardInput, Message as Local};
pub(super) fn input(app: &App) -> CardInput<'_> {
 CardInput { i18n: crate::app::i18n::I18n::new(app.general_settings.desktop_locale), hovered: app.chat_interaction.chat_tool_hovered_idx,
 expand_shell_by_default: app.general_settings.dialogue_flow_expand_shell_tool_section,
 expand_edits_by_default: app.general_settings.dialogue_flow_expand_edit_tool_section,
 expanded: &app.chat_view.chat_tool_expanded, file_expanded: &app.chat_view.chat_tool_file_expanded,
 project_path: app.chat_file_directory(), text: super::super::tool_text_support::text_state(app) }
}
pub(super) fn map(local: Local<Message>) -> Message { match local {
 Local::Diff(value) => value,
 Local::OpenInlineYaml {workflow_yaml,focus_node_id} => Message::WorkflowTool(Box::new(crate::apps::workflow::WorkflowMessage::OpenInlineYaml {workflow_yaml,focus_node_id})),
 Local::ToolFilesFilterChanged(v) => Message::Chat(Box::new(message::ChatMessage::ToolFilesFilterChanged(v))),
 Local::ToolFileHover(v) => Message::Chat(Box::new(message::ChatMessage::ToolFileHover(v))),
 Local::ToolFileHoverLeave => Message::Chat(Box::new(message::ChatMessage::ToolFileHoverLeave)),
 Local::ToggleExploreSummary(m,t) => Message::Chat(Box::new(message::ChatMessage::ToggleExploreSummary(m,t))),
 Local::OpenToolDetail(m,t,v) => Message::Chat(Box::new(message::ChatMessage::OpenToolDetail(m,t,v))),
 Local::OpenSubagent(id) => crate::app::subagents::message(crate::app::subagents::Event::Open(id)),
 Local::ToolHover(m,t) => Message::Chat(Box::new(message::ChatMessage::ToolHover(m,t))),
 Local::ToolHoverLeave => Message::Chat(Box::new(message::ChatMessage::ToolHoverLeave)),
 Local::ToggleTool(m,t) => Message::Chat(Box::new(message::ChatMessage::ToggleTool(m,t))),
 Local::ToggleToolFile(m,t,p) => Message::Chat(Box::new(message::ChatMessage::ToggleToolFile(m,t,p))),
 Local::OpenMessageContextMenu {target,x,y,text} => Message::Chat(Box::new(message::ChatMessage::OpenMessageContextMenu {target,x,y,text})),
 Local::FileMenu(request) => Message::Chat(Box::new(message::ChatMessage::OpenFileMenu(request))),
 Local::OpenPreview(path) => Message::Preview(Box::new(message::PreviewMessage::Open(path))),
 Local::OpenChatTextDiff {title,file,before,after} => Message::Git(Box::new(message::GitMessage::OpenChatTextDiff {title,file,before,after})),
 Local::Text(value) => super::super::tool_text_support::map_message(value),
} }
pub(super) fn map_card(local: Local) -> Message { match local {
 Local::Diff(never) => match never {},
 Local::OpenInlineYaml {workflow_yaml,focus_node_id} => map(Local::OpenInlineYaml {workflow_yaml,focus_node_id}),
 Local::ToolFilesFilterChanged(v) => Message::Chat(Box::new(message::ChatMessage::ToolFilesFilterChanged(v))),
 Local::ToolFileHover(v) => Message::Chat(Box::new(message::ChatMessage::ToolFileHover(v))),
 Local::ToolFileHoverLeave => Message::Chat(Box::new(message::ChatMessage::ToolFileHoverLeave)),
 Local::ToggleExploreSummary(m,t) => Message::Chat(Box::new(message::ChatMessage::ToggleExploreSummary(m,t))),
 Local::OpenToolDetail(m,t,v) => map(Local::OpenToolDetail(m,t,v)),
 Local::OpenSubagent(id) => map(Local::OpenSubagent(id)),
 Local::ToolHover(m,t) => map(Local::ToolHover(m,t)),
 Local::ToolHoverLeave => map(Local::ToolHoverLeave),
 Local::ToggleTool(m,t) => map(Local::ToggleTool(m,t)),
 Local::ToggleToolFile(m,t,p) => map(Local::ToggleToolFile(m,t,p)),
 Local::OpenMessageContextMenu {target,x,y,text} => map(Local::OpenMessageContextMenu {target,x,y,text}),
 Local::FileMenu(request) => map(Local::FileMenu(request)),
 Local::OpenPreview(path) => map(Local::OpenPreview(path)),
 Local::OpenChatTextDiff {title,file,before,after} => map(Local::OpenChatTextDiff {title,file,before,after}),
 Local::Text(value) => map(Local::Text(value)),
} }
