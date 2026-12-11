use super::*;
use crate::app::message::{ViewMessage, preview};
use crate::app::resource_tabs::{self as tabs, Event, tests::project};
use desktop_navigation::panel::tabs::TabCloseScope;

const ROOT: &str = "/workspace/one";

fn ids(app: &App) -> Vec<u64> {
    tabs::panel_tabs(app).map(|tab| tab.id).collect()
}

#[test]
fn restart_restores_order_without_loading_files_browsers_or_terminal_groups() {
    let mut app = project();
    let _ = tabs::update(&mut app, Event::New);
    let browser = active(&app).unwrap();
    let _ = tabs::update(
        &mut app,
        Event::AddressChanged(browser, "https://example.org/help?q=private#anchor".into()),
    );
    let _ = tabs::update(&mut app, Event::OpenAddress(browser));
    tabs::dynamic_browser_mut(&mut app, browser).unwrap().state.address = "unsubmitted".into();
    tabs::insert(&mut app, Kind::File(format!("{ROOT}/src/app.go")));
    tabs::insert(&mut app, Kind::New("private draft".into()));
    tabs::insert(&mut app, Kind::Terminal(Some(77)));
    tabs::insert(&mut app, Kind::Terminal(Some(78)));
    tabs::insert(&mut app, Kind::Usage);
    let changes = take_changes(&mut app);
    assert_eq!(
        changes[ROOT],
        json!([
            {"kind":"browser","url":"https://example.org/help"},
            {"kind":"file","path":"src/app.go"}, {"kind":"new"},
            {"kind":"terminal"}, {"kind":"terminal"}, {"kind":"usage"}
        ])
    );

    let mut restored = project();
    let cfg = json!({(KEY): changes});
    restored.apply_bootstrap_app_config(cfg.clone());
    restored.apply_bootstrap_app_config(cfg);
    let order = ids(&restored);
    assert_eq!(order.len(), 6);
    assert_eq!(active(&restored), None);
    assert_eq!(tabs::title(&restored, order[0]), "example.org");
    assert_eq!(tabs::title(&restored, order[1]), "app.go");
    assert!(tabs::browser_ids(&restored).next().is_none());
    assert!(restored.navigation_tabs.standalone_preview_tabs.is_empty());
    assert!(restored.terminal.resource_group().is_none());
    for &id in &order[3..5] {
        assert!(matches!(tabs::find(&restored, id).unwrap().kind, Kind::Terminal(None)));
    }
    assert!(take_changes(&mut restored).is_empty());
    let _ = restored.update(tabs::message(Event::Select(order[1])));
    assert_eq!(
        preview::tab::active_document(&restored).unwrap().path,
        format!("{ROOT}/src/app.go")
    );
    assert!(tabs::browser_ids(&restored).next().is_none());
    let _ = restored.update(tabs::message(Event::Select(order[0])));
    let browser = tabs::dynamic_browser(&restored, order[0]).unwrap();
    assert_eq!(browser.state.navigation_url(), Some("https://example.org/help"));
    assert!(restored.terminal.resource_group().is_none());
}

#[test]
fn restored_browser_only_saves_a_new_navigation_after_submit() {
    use crate::app::message::view::panel;
    use desktop_web_runtime::work_browser::Message as Browser;

    let mut app = project();
    restore(
        &mut app,
        &json!({(KEY): {(ROOT): [
            {"kind":"browser", "url":"https://example.org/first"},
            {"kind":"browser", "url":"https://example.org/second"}
        ]}}),
    );
    let order = ids(&app);
    let _ = app.update(tabs::message(Event::Select(order[0])));
    assert_eq!(tabs::browser_ids(&app).collect::<Vec<_>>(), [order[0]]);
    let send = |app: &mut App, message| {
        let _ = panel::update(app, ViewMessage::DynamicWorkBrowser(order[0], message));
    };
    send(&mut app, Browser::WorkBrowserAddressChanged("https://example.org/next?q=private".into()));
    assert!(take_changes(&mut app).is_empty());
    send(&mut app, Browser::WorkBrowserNavigate);
    let mut fields = Map::new();
    let _ = sync(&mut app, &mut fields);
    assert_eq!(
        fields[KEY][ROOT],
        json!([
            {"kind":"browser", "url":"https://example.org/next"},
            {"kind":"browser", "url":"https://example.org/second"}
        ])
    );
}

#[test]
fn early_edits_merge_once_and_bulk_close_only_clears_the_current_project() {
    let mut app = project();
    let _ = app.update(tabs::message(Event::New));
    let local = active(&app).unwrap();
    let cfg = json!({(KEY): {
        (ROOT): [
            {"kind":"file","path":"../escape"}, {"kind":"file","path":"/outside"},
            {"kind":"file","path":"C:/outside"}, {"kind":"browser","url":"file:///bad"},
            {"kind":"usage"}, {"kind":"usage"}, {"kind":"file","path":"a"}, {"kind":"file","path":"a"}
        ],
        "/workspace/two": [{"kind":"terminal"}]
    }});
    restore(&mut app, &cfg);
    assert_eq!(active(&app), Some(local));
    assert_eq!(
        take_changes(&mut app)[ROOT],
        json!([
            {"kind":"new"}, {"kind":"usage"}, {"kind":"file","path":"a"}
        ])
    );
    let _ = tabs::update(&mut app, Event::CloseTabs(local, TabCloseScope::All));
    assert_eq!(json!(take_changes(&mut app)), json!({(ROOT): []}));
    restore(&mut app, &cfg);
    assert!(ids(&app).is_empty());
    app.navigation_tabs.project_path = Some("/workspace/two".into());
    assert_eq!(ids(&app).len(), 1);
}

#[test]
fn moving_between_bars_and_changing_gateways_never_reuses_old_resource_ids() {
    let mut app = project();
    let cfg = json!({(KEY): {(ROOT): [{"kind":"new"}]}});
    restore(&mut app, &cfg);
    let original = ids(&app)[0];
    let _ = tabs::update(&mut app, Event::Promote(original));
    assert_eq!(take_changes(&mut app)[ROOT], json!([]));
    let _ = crate::app::message::view::panel::tabs::update(
        &mut app,
        ViewMessage::MoveResourceTabToPanel(original),
    );
    assert_eq!(take_changes(&mut app)[ROOT], json!([{"kind":"new"}]));
    clear_for_gateway_change(&mut app);
    assert!(ids(&app).is_empty());
    assert!(take_changes(&mut app).is_empty());
    restore(&mut app, &cfg);
    let fresh = ids(&app)[0];
    assert_ne!(original, fresh);
    let _ = tabs::update(&mut app, Event::Close(original));
    assert_eq!(ids(&app), [fresh]);
}
