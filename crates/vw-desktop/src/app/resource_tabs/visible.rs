//! Visible content is independent of keyboard focus. The active tab is still
//! the sole target for editing, menus and shortcuts.
use super::{App, LayoutMode, Screen, WorkResourceMode, work_resources};
use desktop_navigation::panel::tabs::parse_work_resource_tab_id;

pub(crate) fn main(app: &App, key: &str) -> bool {
    let nav = &app.navigation_tabs;
    match nav.active_group() {
        Some(group) => group.visible_tabs().any(|id| id == key),
        None => nav.active_tab_id.as_deref() == Some(key),
    }
}

fn main_screen(app: &App, screen: Screen) -> bool {
    let nav = &app.navigation_tabs;
    match nav.active_group() {
        Some(group) => group
            .visible_tabs()
            .any(|id| nav.open_tabs.iter().any(|tab| tab.id == id && tab.screen == screen)),
        None => nav.screen == screen,
    }
}

pub(crate) fn panel(app: &App) -> Option<WorkResourceMode> {
    let nav = &app.navigation_tabs;
    if app.mobile_layout.mode() != LayoutMode::Desktop || app.terminal.is_fullscreen {
        return None;
    }
    if let Some(group) = nav.active_group() {
        // Other projects only render their own conversation in this layout.
        let path = nav.project_path.as_deref()?;
        if !group.visible_tabs().any(|id| id.strip_prefix("project_") == Some(path)) {
            return None;
        }
    } else if nav.screen != Screen::Project || super::active_promoted(app).is_some() {
        return None;
    }
    let tab = work_resources::selected_mode(app, app.navigation_mode.workspace_mode);
    work_resources::panel_tab_visible(app, tab).then_some(tab)
}

pub(crate) fn resources(app: &App) -> impl Iterator<Item = u64> + '_ {
    let nav = &app.navigation_tabs;
    let group = nav.active_group();
    let standalone = if group.is_none() { super::active_promoted(app) } else { None };
    let panes = group
        .into_iter()
        .flat_map(|group| group.visible_tabs().filter_map(parse_work_resource_tab_id));
    let panel = match panel(app) {
        Some(WorkResourceMode::Dynamic(id)) => Some(id),
        _ => None,
    };
    standalone.into_iter().chain(panes).chain(panel)
}

pub(crate) fn resource(app: &App, id: u64) -> bool {
    resources(app).any(|visible| visible == id)
}

fn apps(app: &App) -> impl Iterator<Item = super::apps::Page> + '_ {
    resources(app).filter_map(move |id| {
        let super::Kind::App(page) = &super::find(app, id)?.kind else { return None };
        Some(*page)
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn workbench(app: &App) -> bool {
    main_screen(app, Screen::CliWorkbench)
        || apps(app).any(|page| matches!(page, super::apps::Page::Workbench))
}

pub(crate) fn usage_center(app: &App) -> bool {
    use super::apps::Page;
    main_screen(app, Screen::Usage)
        || main_screen(app, Screen::ThirdPartyAgents)
        || apps(app).any(|page| match page {
            Page::Agents => true,
            #[cfg(not(target_arch = "wasm32"))]
            Page::Standalone(entry) => entry.screen() == Screen::ThirdPartyAgents,
            _ => false,
        })
}

pub(crate) fn cron_history(app: &App) -> bool {
    use crate::app::state::CronSettingsTab;
    if main_screen(app, Screen::Cron) {
        let selected = crate::app::components::system_settings_cron::main_tab(app);
        if selected == CronSettingsTab::History {
            return true;
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    return apps(app).any(|page| {
        matches!(page, super::apps::Page::Standalone(entry)
        if entry.key == gateway_desktop_settings::ResourcePage::CronHistory)
    });
    #[cfg(target_arch = "wasm32")]
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn terminal_groups(app: &App) -> impl Iterator<Item = u64> + '_ {
    resources(app).filter_map(move |id| {
        let tab = super::find(app, id)?;
        let super::Kind::Terminal(group) = &tab.kind else { return None };
        if app.terminal.is_fullscreen || tab.project.as_deref() != app.terminal_project_path() {
            return None;
        }
        super::local_terminal_group(app, tab, *group)
    })
}
