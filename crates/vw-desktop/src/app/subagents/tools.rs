use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::LazyLock;

use desktop_chat_tools::card_input::{CardInput, Message as CardMessage};
use desktop_assets::assets::Icon;
use desktop_chat_tools::card_style::{
    eye_icon_button_style, eye_icon_svg_style, icon_svg, simplified_block_style, single_line_preview,
};
use desktop_chat_tools::tool_text_support::ToolTextState;
use desktop_chat_tools::tools::command_summary_view::panel_command_summary_view;
use desktop_chat_tools::tools::explore_input::{ExploreInput, ExploreSummaryAnimationState};
use desktop_chat_tools::tools::explore_summary_view::panel_explore_summary_view;
use desktop_chat_tools::tools::tool_meta::{tool_activity_header, tool_verb, tool_visual_state};
use desktop_chat_tools::tools::tool_parse::{tool_name_from_raw, tool_status_from_raw};
use desktop_chat_view::message_view::render_snapshot::ToolViews;
use desktop_i18n::I18n;
use desktop_session::message::chat::input::interactions::toggle_tool_block;
use iced::widget::{button, container};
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
    OpenDetail(usize, usize, String),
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
        Action::OpenDetail(..) | Action::Ignore => {}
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
        expand_shell_by_default: app.general_settings.dialogue_flow_expand_shell_tool_section,
        expand_edits_by_default: app.general_settings.dialogue_flow_expand_edit_tool_section,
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
    let emit_card = emit.clone();
    let emit_command = emit.clone();

    ToolViews {
        card: Rc::new(move |message, tool, raw| {
            Some(tool_activity(i18n, raw, emit_card(Action::OpenDetail(message, tool, raw.to_owned()))))
        }),
        commands: Rc::new(move |message, items| {
            let emit = emit_command.clone();
            panel_command_summary_view(&commands, message, items)
                .map(|view| view.map(move |action| emit(summary_action(action))))
        }),
        explore: Rc::new(move |message, group, items, running, closed| {
            let emit = emit.clone();
            panel_explore_summary_view(&exploration, message, group, items, running, closed)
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
        CardMessage::OpenToolDetail(message, tool, raw) => Action::OpenDetail(message, tool, raw),
        _ => Action::Ignore,
    }
}

fn tool_activity(i18n: I18n, raw: &str, open: Message) -> Element<'static, Message> {
    let name = tool_name_from_raw(raw).unwrap_or_default();
    let status = tool_status_from_raw(raw).unwrap_or_default();
    let verb = tool_verb(&name);
    let summary = if verb == "工具" { single_line_preview(&name, 40) } else { String::new() };
    let details = button(
        icon_svg(Icon::ChevronRight)
            .width(Length::Fixed(10.0))
            .height(Length::Fixed(10.0))
            .style(eye_icon_svg_style),
    )
    .padding([2, 4])
    .style(eye_icon_button_style)
    .on_press(open);
    container(tool_activity_header(
        &name,
        i18n.__(verb),
        summary,
        tool_visual_state(&status),
        details.into(),
    ))
    .width(Length::Fill)
    .style(simplified_block_style)
    .into()
}
