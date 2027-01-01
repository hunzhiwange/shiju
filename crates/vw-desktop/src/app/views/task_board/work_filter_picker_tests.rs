use super::{popover_glass_surface, popover_surface, view};
use crate::app::App;
use desktop_task_board::work_views::WorkFilterField;
use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};
use iced::{Background, Theme};

#[test]
fn popover_surface_uses_elevated_glass_tokens_across_themes() {
    for theme in [Theme::Dark, Theme::Light] {
        for mode in [
            VisualQualityMode::Ultra,
            VisualQualityMode::Balanced,
            VisualQualityMode::ReducedTransparency,
        ] {
            let tokens = resolve_glass_tokens(&theme, None, mode, false, false);
            let style = popover_glass_surface(&tokens);

            assert_eq!(style.border.width, 1.0);
            assert!(
                (12.0..=16.0).contains(&style.border.radius.top_left),
                "unexpected popover radius: {}",
                style.border.radius.top_left
            );
            assert_eq!(style.shadow, tokens.shadow_elevated);
            assert!(matches!(style.background, Some(Background::Gradient(_))));
        }

        let fallback = popover_surface(&theme);
        assert_eq!(fallback.border.width, 1.0);
        assert!(fallback.background.is_some());
    }
}

#[test]
fn work_filter_picker_view_builds_narrow_and_side_overlay_modes_across_themes() {
    let mut app = App::new().0;
    app.task_board.work_filter_field = Some(WorkFilterField::Priority);

    for theme in [Theme::Dark, Theme::Light] {
        app.appearance.glass_tokens =
            resolve_glass_tokens(&theme, None, VisualQualityMode::Ultra, false, false);
        std::hint::black_box(view(&app, false));
        std::hint::black_box(view(&app, true));
    }
}
