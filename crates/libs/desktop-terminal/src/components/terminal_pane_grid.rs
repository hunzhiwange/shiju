use super::{fullscreen_button, pane_view, split_menu, toolbar_icon_button, toolbar_tooltip};
use crate::message::TerminalMessage;
use crate::panes::TerminalPanes;
use crate::{ViewInput, message::Message};
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::tab_panes::{self, GridAction};
use iced::Element;
use iced::widget::pane_grid::Pane;
use iced::widget::{Id, row};

pub(super) fn view<'a, M: Clone + 'a>(
    app: ViewInput<'a>,
    chat_actions: bool,
    show_dock_controls: bool,
    on_message: impl Fn(Message) -> M + Clone + 'a,
    launch: impl Fn(Pane) -> Element<'a, M> + 'a,
    wrap_pane: impl Fn(
        Pane,
        Option<u64>,
        (Element<'a, M>, Element<'a, M>),
    ) -> (Element<'a, M>, Element<'a, M>)
    + 'a,
) -> Element<'a, M> {
    let shortcut_focus = app
        .focused
        .then(|| {
            app.tabs.iter().find(|tab| Some(tab.id) == app.active_id && tab.edit_title.is_none())
        })
        .flatten()
        .map(|tab| tab.term.widget_id());
    let on_grid = on_message.clone();
    shared(
        app.panes,
        shortcut_focus,
        move |event| on_grid(Message::Terminal(event)),
        move |pane, state, top_right| {
            let tabs = state
                .tabs
                .iter()
                .filter_map(|id| app.tabs.iter().find(|tab| tab.id == *id))
                .collect();
            let i18n = I18n::new(app.desktop_locale);
            let new_shell = TerminalMessage::AddToPane(pane);
            let mut controls = row![launch(pane)];
            if state.active_id.is_some() {
                controls =
                    controls.push(split_menu::split_button(app, pane).map(on_message.clone()));
            }
            if top_right && show_dock_controls {
                controls = controls
                    .push(
                        toolbar_tooltip(
                            toolbar_icon_button(Icon::EyeSlash, Message::Hide),
                            i18n.__("隐藏终端面板"),
                        )
                        .map(on_message.clone()),
                    )
                    .push(fullscreen_button(app).map(on_message.clone()));
            }

            let parts = pane_view(
                app,
                tabs,
                state.active_id,
                controls,
                new_shell,
                chat_actions,
                on_message.clone(),
            );
            wrap_pane(pane, state.active_id, parts)
        },
    )
}

pub(super) fn shared<'a, M: Clone + 'a>(
    panes: &'a TerminalPanes,
    shortcut_focus: Option<&'a Id>,
    on_message: impl Fn(TerminalMessage) -> M + Clone + 'a,
    content: impl Fn(Pane, &crate::panes::TerminalPane, bool) -> (Element<'a, M>, Element<'a, M>) + 'a,
) -> Element<'a, M> {
    tab_panes::view(
        panes,
        0.0,
        shortcut_focus.map(|id| (id, split_menu::shortcut as fn(&iced::keyboard::Event) -> _)),
        None::<fn(Pane) -> M>,
        move |event| {
            let instance = panes.instance.clone();
            on_message(match event {
                GridAction::ResizePane(event) => TerminalMessage::ResizePane(instance, event),
                GridAction::SwapTabs(tab, other) => TerminalMessage::SwapTabs(instance, tab, other),
                GridAction::DockTab(pane, tab, target) => {
                    TerminalMessage::DockTab(instance, pane, tab, target)
                }
                GridAction::Split(pane, direction) => {
                    TerminalMessage::Split(instance, pane, direction)
                }
                GridAction::TogglePaneMaximized(pane) => {
                    TerminalMessage::TogglePaneMaximized(instance, pane)
                }
            })
        },
        move |pane, state, top_right, _| content(pane, state, top_right),
    )
}
