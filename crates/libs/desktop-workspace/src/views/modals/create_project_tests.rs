use std::path::PathBuf;

use iced::widget::text;

use super::{CreateProjectModalState, Event, with_create_project_modal};

#[test]
fn resolved_target_path_rejects_empty_and_traversal_names() {
    let mut state = CreateProjectModalState::new("/workspace".into());
    assert!(!state.can_submit());
    assert_eq!(state.resolved_target_path(), None);

    for invalid in ["   ", ".", "..", "foo/bar", "foo\\bar", "bad\0name"] {
        state.name = invalid.into();
        assert_eq!(state.resolved_target_path(), None, "must reject {invalid:?}");
        assert!(!state.can_submit());
    }

    state.name = "  my-new-app  ".into();
    assert_eq!(state.resolved_target_path(), Some(PathBuf::from("/workspace/my-new-app")));
    assert!(state.can_submit());

    state.creating = true;
    assert!(!state.can_submit());

    state.creating = false;
    state.parent_directory = "   ".into();
    assert_eq!(state.resolved_target_path(), None);
    assert!(!state.can_submit());
}

#[test]
fn with_create_project_modal_renders_passthrough_and_all_locales() {
    let passthrough = with_create_project_modal(
        None,
        config_ui::DesktopLocale::SimplifiedChinese,
        |ev: Event| ev,
        text("root").into(),
    );
    std::hint::black_box(passthrough);

    let mut modal = CreateProjectModalState::new("/Users/dev/work".into());
    modal.name = "shiju-demo".into();
    modal.error = Some("Folder already exists".into());

    for locale in [
        config_ui::DesktopLocale::SimplifiedChinese,
        config_ui::DesktopLocale::TraditionalChinese,
        config_ui::DesktopLocale::English,
    ] {
        let rendered = with_create_project_modal(
            Some(&modal),
            locale,
            |ev: Event| ev,
            text("root").into(),
        );
        std::hint::black_box(rendered);
    }
}
