use crate::app::App;

pub(super) fn launcher_app() -> App {
    let mut app = App::new().0;
    let _ = crate::app::resource_tabs::update(&mut app, crate::app::resource_tabs::Event::NewMain);
    app
}

pub(super) fn launcher_view(app: &App) -> iced::Element<'_, crate::app::Message> {
    let base = iced::widget::container(iced::widget::Space::new()).into();
    super::with_launcher_modal(app, base)
}

fn root_child_count(app: &App) -> usize {
    launcher_view(app).as_widget().children().len()
}

#[test]
fn view_without_active_modal_returns_base_content() {
    let app = launcher_app();

    assert_eq!(root_child_count(&app), 1);
}

#[test]
fn view_with_add_bookmark_modal_stacks_overlay_above_base_content() {
    let mut app = launcher_app();
    app.web_navigation.show_web_links_menu = true;

    assert_eq!(root_child_count(&app), 2);
}

#[test]
fn view_with_edit_bookmark_modal_stacks_overlay_above_base_content() {
    let mut app = launcher_app();
    app.web_navigation.editing_web_bookmark = Some(0);

    assert_eq!(root_child_count(&app), 2);
}

#[test]
fn view_with_both_modal_flags_keeps_single_modal_stack() {
    let mut app = launcher_app();
    app.web_navigation.show_web_links_menu = true;
    app.web_navigation.editing_web_bookmark = Some(0);

    assert_eq!(root_child_count(&app), 2);
}
