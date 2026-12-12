#[test]
fn bottom_panel_builds_terminal_when_visible() {
    let mut app = crate::app::App::new().0;
    app.terminal.is_visible = true;
    app.terminal.height = 240.0;
    std::hint::black_box(super::bottom_panel(&app));
}
