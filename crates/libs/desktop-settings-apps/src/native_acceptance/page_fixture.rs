use crate::system_settings_apps as domain;
use desktop_i18n::I18n;
pub use domain::lifecycle_update::LifecycleMessage;
use domain::{Action, catalog::CatalogRow};
use iced::{
    Element, Theme,
    widget::column,
};
type Context = desktop_apps_ui::AgentAppsContext;
#[derive(Clone, Debug)]
pub enum Message {
    Settings(SettingsMessage),
    CopyCode(String),
    View(ViewMessage),
    None,
}
#[derive(Clone, Debug)]
pub enum ViewMessage {
    OpenUrlExternal(String),
}
#[derive(Clone, Debug)]
pub enum SettingsMessage {
    AppsCatalog(AppsCatalogMessage),
}
#[derive(Clone)]
pub enum AppsCatalogMessage {
    EnsureLoaded,
    LocalReady {
        context: Context,
        generation: u64,
        result: Result<local_app_auth::Credentials, String>,
    },
    Refresh,
    HostInput(String),
    TokenInput(String),
    Lifecycle(LifecycleMessage),
}
pub fn message(event: AppsCatalogMessage) -> Message {
    Message::Settings(SettingsMessage::AppsCatalog(event))
}
pub use crate::system_settings_apps::catalog_update::CatalogState as AppsCatalogState;
fn view_state(state: &AppsCatalogState) -> domain::ViewState<'_> {
    domain::ViewState {
        rows: &state.rows,
        lifecycle: &state.lifecycle,
        host: &state.host,
        loading: state.loading,
        expanded: state.expanded,
    }
}
fn action(action: Action) -> Message {
    use AppsCatalogMessage as M;
    message(match action {
        Action::Preview(v) => M::Lifecycle(LifecycleMessage::Preview(v)),
        Action::LifecycleClose => M::Lifecycle(LifecycleMessage::Close),
        Action::LifecycleConfirm => M::Lifecycle(LifecycleMessage::Confirm),
        Action::LifecycleRefresh => M::Lifecycle(LifecycleMessage::Refresh),
        Action::LifecycleCancel => M::Lifecycle(LifecycleMessage::Cancel),
        Action::Download => return Message::View(ViewMessage::OpenUrlExternal(
            domain::uninstall::MANUAL_DOWNLOAD_URL.into(),
        )),
    })
}
impl desktop_ui_controls::selectable_text::markdown_selection::SelectionMessage for Message {
    fn none() -> Self {
        Self::None
    }
    fn copy(text: String) -> Self {
        Self::CopyCode(text)
    }
    fn context(effect: desktop_ui_controls::text_editor_context_menu::TextContextEffect) -> Self {
        match effect {
            desktop_ui_controls::text_editor_context_menu::TextContextEffect::Copy(text) => {
                Self::CopyCode(text)
            }
            _ => Self::None,
        }
    }
    fn selection(_: String, _: usize, _: usize, _: Option<String>) -> Self {
        Self::None
    }
}
pub fn view(state: &AppsCatalogState, i18n: I18n) -> Element<'_, Message> {
    let input = view_state(state);
    let details = state.rows.first().map(|row| {
        domain::details::view(i18n,
            &input,
            row,
            column![].into(),
            domain::uninstall::MANUAL_GUIDANCE,
            action,
        )
    });
    let progress = domain::lifecycle_view::progress(i18n, &state.lifecycle, action);
    column![progress, details.unwrap_or_else(|| column![].into())].into()
}
pub fn view_overlays<'a>(
    state: &'a AppsCatalogState,
    i18n: I18n,
    _theme: &Theme,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    lifecycle::overlay(i18n, &state.lifecycle, &state.host, base)
}
pub mod lifecycle {
    use super::*;
    pub use domain::lifecycle::*;
    pub fn overlay<'a>(
        i18n: I18n,
        state: &'a LifecycleState,
        host: &'a str,
        base: Element<'a, Message>,
    ) -> Element<'a, Message> {
        let guidance = state
            .preview
            .as_ref()
            .map(|p| domain::uninstall::guidance(p.request.app_id))
            .unwrap_or("");
        domain::lifecycle_view::overlay(i18n, state, host, base, guidance, action)
    }
}
pub mod details {
    use super::*;
use iced::widget::column;
    pub fn view<'a>(state: &'a AppsCatalogState, row: &'a CatalogRow) -> Element<'a, Message> {
        let i18n = I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
        domain::details::view(i18n,
            &view_state(state),
            row,
            column![].into(),
            domain::uninstall::MANUAL_GUIDANCE,
            action,
        )
    }
}

pub fn catalog_route(state: &mut AppsCatalogState, event: AppsCatalogMessage) {
    use domain::catalog_update::RefreshDecision;
    match event {
        AppsCatalogMessage::HostInput(value) => state.input().credentials(Some(value), None),
        AppsCatalogMessage::TokenInput(value) => state.input().credentials(None, Some(value)),
        AppsCatalogMessage::Refresh | AppsCatalogMessage::EnsureLoaded => {
            let cached = matches!(event, AppsCatalogMessage::EnsureLoaded);
            if state.input().refresh_decision(cached, false) == RefreshDecision::Load {
                state.begin(state.context.clone().unwrap());
            }
        }
        AppsCatalogMessage::LocalReady { context, generation, result } => {
            let current = state.context.clone();
            if state.input().local_ready(current.as_ref(), &context, generation, result) == Ok(true)
            {
                catalog_route(state, AppsCatalogMessage::Refresh);
            }
        }
        _ => {}
    }
}

impl std::fmt::Debug for AppsCatalogMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AppsCatalogMessage")
    }
}
