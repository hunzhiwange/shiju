//! Tool activity within the current child transcript.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::LazyLock;

use desktop_chat_tools::card_input::{CardInput, Message as CardMessage};
use desktop_chat_tools::card_style::{simplified_block_style, single_line_preview};
use desktop_chat_tools::tool_text_support::ToolTextState;
use desktop_chat_tools::tools::command_summary_view::read_only_command_summary_view;
use desktop_chat_tools::tools::explore_input::{ExploreInput, ExploreSummaryAnimationState};
use desktop_chat_tools::tools::explore_summary_view::read_only_explore_summary_view;
use desktop_chat_tools::tools::tool_meta::{tool_activity_header, tool_verb, tool_visual_state};
use desktop_chat_tools::tools::tool_parse::{tool_name_from_raw, tool_status_from_raw};
use desktop_chat_view::message_view::render_snapshot::ToolViews;
use desktop_i18n::I18n;
use desktop_session::message::chat::input::interactions::toggle_tool_block;
use iced::widget::{Space, container};
use iced::{Element, Length};

use crate::app::{App, Message};

#[derive(Default)]
pub(super) struct State {
    commands_expanded: HashSet<u64>,
    exploration_expanded: HashSet<u64>,
}

#[derive(Clone, Debug)]
pub enum Action {
    ToggleCommands(usize, usize),
    ToggleExploration(usize, usize),
    Ignore,
}

pub(super) fn update(state: &mut State, action: Action) {
    match action {
        Action::ToggleCommands(message, group) => {
            toggle_tool_block(&mut state.commands_expanded, message, group);
        }
        Action::ToggleExploration(message, group) => {
            toggle_tool_block(&mut state.exploration_expanded, message, group);
        }
        Action::Ignore => {}
    }
}

pub(super) fn views<'a>(
    app: &'a App,
    state: &'a State,
    text: ToolTextState<'a>,
    emit: Rc<dyn Fn(Action) -> Message + 'a>,
) -> ToolViews<'a, Message> {
    static NO_EXPANDED_FILES: LazyLock<HashSet<String>> = LazyLock::new(HashSet::new);
    static NO_EXPLORE_ANIMATIONS: LazyLock<HashMap<u128, ExploreSummaryAnimationState>> =
        LazyLock::new(HashMap::new);

    let i18n = I18n::new(app.general_settings.desktop_locale);
    let commands = CardInput {
        i18n,
        hovered: None,
        expanded: &state.commands_expanded,
        file_expanded: &NO_EXPANDED_FILES,
        project_path: None,
        text: text.clone(),
    };
    let exploration = ExploreInput {
        i18n,
        hovered: None,
        chat_explore_expanded: &state.exploration_expanded,
        chat_explore_summary_animations: &NO_EXPLORE_ANIMATIONS,
        text,
        now_ms: crate::app::time::now_ms(),
        status_animation_frame: app.status_animation_frame,
    };
    let emit_command = emit.clone();

    ToolViews {
        card: Rc::new(move |_, _, raw| Some(tool_activity(i18n, raw))),
        commands: Rc::new(move |message, items| {
            let emit = emit_command.clone();
            read_only_command_summary_view(&commands, message, items)
                .map(|view| view.map(move |action| emit(summary_action(action))))
        }),
        explore: Rc::new(move |message, group, items, running, closed| {
            let emit = emit.clone();
            read_only_explore_summary_view(&exploration, message, group, items, running, closed)
                .map(|view| view.map(move |action| emit(summary_action(action))))
        }),
        editor: Rc::new(|_, _| None),
    }
}

fn summary_action(action: CardMessage) -> Action {
    match action {
        CardMessage::ToggleTool(message, group) => Action::ToggleCommands(message, group),
        CardMessage::ToggleExploreSummary(message, group) => {
            Action::ToggleExploration(message, group)
        }
        _ => Action::Ignore,
    }
}

fn tool_activity(i18n: I18n, raw: &str) -> Element<'static, Message> {
    let name = tool_name_from_raw(raw).unwrap_or_default();
    let status = tool_status_from_raw(raw).unwrap_or_default();
    let verb = tool_verb(&name);
    let summary = if verb == "工具" { single_line_preview(&name, 40) } else { String::new() };
    container(tool_activity_header(
        &name,
        i18n.__(verb),
        summary,
        tool_visual_state(&status),
        Space::new().into(),
    ))
    .width(Length::Fill)
    .style(simplified_block_style)
    .into()
}
