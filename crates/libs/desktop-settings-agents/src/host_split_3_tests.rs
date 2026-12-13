#![cfg(not(target_arch = "wasm32"))]
use super::{command_settings, tool_approvals};
use crate::autonomy_message::Message;
use crate::autonomy_test_support::*;
use config_ui::DesktopLocale;
use desktop_i18n::I18n;
use desktop_settings_security::app_init::state::{
    AutonomyListKind, AutonomySettingsState,
};
use iced::{Size, mouse};

#[tokio::test(flavor = "multi_thread")]
async fn autonomy_tool_search_filters_without_changing_approval() {
    use iced::advanced::input_method;
    use iced_runtime::user_interface::UserInterface;

    if !isolated(module_path!(), "autonomy_tool_search_filters_without_changing_approval") {
        return;
    }
    let mut renderer = renderer().await;
    let i18n = I18n::new(DesktopLocale::SimplifiedChinese);
    let mut state = AutonomySettingsState::default();
    state.auto_approve = vec!["fixture_tool_00".into()];
    let tools: Vec<String> = (0..28).map(|index| format!("fixture_tool_{index:02}")).collect();
    let editor = tool_approvals(i18n, &state, &tools);
    let mut ui = scene(editor, &mut renderer, Size::new(640, 460));
    let positions = geometry(&mut ui, &renderer);
    let input = positions.focusable[0];
    let cursor = mouse::Cursor::Available(input.center());
    assert!(click(&mut ui, &mut renderer, input.center()).is_empty());
    let draft = send(
        &mut ui,
        &mut renderer,
        cursor,
        &[iced::Event::InputMethod(input_method::Event::Commit("fixture_tool_27".into()))],
    );
    let [message @ Message::AutonomyToolQueryChanged(value)] =
        draft.as_slice()
    else {
        panic!("the focused search field must receive input");
    };
    assert_eq!(value, "fixture_tool_27");

    let cache = ui.into_cache();
    assert!(!crate::autonomy_update::update(&mut state, message.clone()));
    let editor = tool_approvals(i18n, &state, &tools);
    let mut ui = UserInterface::build(editor, Size::new(640.0, 460.0), cache, &mut renderer);
    let positions = geometry(&mut ui, &renderer);
    positions.label("fixture_tool_27");
    assert!(!positions.labels.iter().any(|(name, _)| name == "fixture_tool_00"));
    assert_eq!(state.auto_approve, ["fixture_tool_00"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn settings_help_gap_11_list_editor_explanations() {
    if !isolated(module_path!(), "settings_help_gap_11_list_editor_explanations") {
        return;
    }
    let mut state = AutonomySettingsState::default();
    state.allowed_commands = vec!["fixture-tool --inspect".into()];
    state.forbidden_paths =
        vec![
            "/workspace/虚构/測試/long-fixture-directory/another-long-folder/deny-only-this-root"
                .into();
            12
        ];
    let tools: Vec<String> = (0..28).map(|index| format!("fixture_tool_{index:02}")).collect();
    let kind = AutonomyListKind::AllowedCommands;
    state.list_editor.set_draft(kind, "fixture-command".into());
    let mut confirming = state.clone();
    confirming.list_editor.request_remove(kind, 0);
    let mut renderer = renderer().await;
    for (locale, theme) in HELP_LOCALE_THEMES {
        let app = inputs(&state, &tools, locale, &theme);
        let t = |key| I18n::new(locale).__(key);
        for width in [420, 760] {
            let size = Size::new(width, 1300);
            let mut ui = scene(command_settings(&app), &mut renderer, size);
            for (title, old_description, help) in [
                (
                    "允许命令",
                    "Shell 白名单，每次添加一个命令。",
                    "Shell 白名单，每次添加一个命令。",
                ),
                (
                    "环境变量透传",
                    "允许透传到 shell 的环境变量名，每次添加一个。",
                    "允许透传到 shell 的环境变量名，每次添加一个。",
                ),
            ] {
                assert_help_card(
                    &app,
                    &mut ui,
                    &mut renderer,
                    size,
                    t(title),
                    t(old_description),
                    t(help),
                );
            }
            let positions = geometry(&mut ui, &renderer);
            assert!(matches!(
                click(&mut ui, &mut renderer, positions.label(t("添加")).center()).as_slice(),
                [Message::AutonomyListAdd(AutonomyListKind::AllowedCommands)]
            ));

            let app = inputs(&confirming, &tools, locale, &theme);
            let mut ui = scene(command_settings(&app), &mut renderer, size);
            let open = geometry(&mut ui, &renderer);
            let chip = open.label("×");
            let title = open.label(t("确认删除该列表项？"));
            assert_eq!(open.inputs, positions.inputs);
            assert!((title.x - chip.x).abs() < 12.0);
            assert!((0.0..40.0).contains(&(title.y - chip.y)));
            assert!(matches!(
                click(&mut ui, &mut renderer, positions.label(t("添加")).center()).as_slice(),
                [Message::AutonomyListRemoveCanceled]
            ));
            assert!(matches!(
                send(
                    &mut ui,
                    &mut renderer,
                    mouse::Cursor::Unavailable,
                    &[key(iced::keyboard::key::Named::Escape)],
                )
                .as_slice(),
                [Message::AutonomyListRemoveCanceled]
            ));
            assert!(matches!(
                click(&mut ui, &mut renderer, open.label(t("确认删除")).center()).as_slice(),
                [Message::AutonomyListRemoveConfirmed(AutonomyListKind::AllowedCommands, 0)]
            ));
        }
    }
}
