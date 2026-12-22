use super::panel::summarize_names;

#[test]
fn summarize_names_lists_up_to_three_names_and_hidden_count() {
    assert_eq!(summarize_names(&[]), "");
    assert_eq!(summarize_names(&["a".into(), "b".into()]), "a、b");
    assert_eq!(summarize_names(&["a".into(), "b".into(), "c".into()]), "a、b、c");
    assert_eq!(summarize_names(&["a".into(), "b".into(), "c".into(), "d".into()]), "a、b、c +1");
}


use super::panel::{popover_item_style, bottom_bar_round_toggle};
use super::icons::icon_svg;
use desktop_assets::assets::Icon;
use iced::{Element, Theme};

#[test]
fn popover_item_style_delegates_selected_and_unselected_states() {
    let selected = popover_item_style(&Theme::Dark, iced::widget::button::Status::Hovered, true);
    let unselected = popover_item_style(&Theme::Dark, iced::widget::button::Status::Active, false);

    assert_ne!(selected.background, unselected.background);
}

#[test]
fn bottom_bar_round_toggle_builds_tooltip_wrapped_icon_button() {
    let icon: Element<'_, ()> = icon_svg(Icon::Sliders, 14.0).into();
    let element = bottom_bar_round_toggle(
        icon,
        "toggle",
        (),
    );

    assert_eq!(element.as_widget().children().len(), 2);
}

use super::knowledge::{apply_edit, confirm_draft};
use desktop_chat_tools::state::{KnowledgeEntry, KnowledgeRefresh, KnowledgeSelection};
use desktop_session::message::chat::selection::KnowledgeMessage;

#[test]
fn chat_knowledge_picker_confirms_once_and_clears_selection() {
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let mut editor = iced::widget::text_editor::Content::with_text("已有草稿");
    let mut state = KnowledgeSelection::default();
    let request = state.begin_refresh();
    let entries = ["alpha", "beta"].map(|name| KnowledgeEntry {
        id: name.into(),
        name: format!("Library {name}"),
        description: String::new(),
        document_count: 3,
        chunk_count: 8,
    });
    state.finish_refresh(&request, Some(entries.into()));
    apply_edit(&mut state, KnowledgeMessage::Toggle("alpha".into()));
    apply_edit(&mut state, KnowledgeMessage::Search("BET".into()));
    assert_eq!(state.visible().len(), 1);
    apply_edit(&mut state, KnowledgeMessage::Toggle("beta".into()));
    assert_eq!(state.snapshot(), ["beta", "alpha"]);
    assert_eq!(state.label("alpha"), "Library alpha");
    apply_edit(&mut state, KnowledgeMessage::Search(String::new()));
    apply_edit(&mut state, KnowledgeMessage::Toggle("beta".into()));
    assert_eq!(state.visible()[0].id, "beta");
    assert_eq!(state.snapshot(), ["alpha"]);
    apply_edit(&mut state, KnowledgeMessage::Clear);
    apply_edit(&mut state, KnowledgeMessage::Toggle("alpha".into()));
    apply_edit(&mut state, KnowledgeMessage::Toggle("beta".into()));
    assert_eq!(editor.text(), "已有草稿");
    assert!(confirm_draft(&mut state, &mut editor, i18n));
    assert_eq!(editor.text(), "已有草稿\n请按需使用本地知识库：\"Library beta\", \"Library alpha\"。");
    assert!(state.snapshot().is_empty());
    assert!(!confirm_draft(&mut state, &mut editor, i18n));
    apply_edit(&mut state, KnowledgeMessage::Toggle("alpha".into()));
    assert!(confirm_draft(&mut state, &mut editor, i18n));
    assert_eq!(editor.text(), "已有草稿\n请按需使用本地知识库：\"Library alpha\"。");
    assert_eq!(state.take_draft().unwrap().ids, ["alpha"]);
    assert!(state.take_draft().is_none());
}

#[test]
fn chat_knowledge_picker_retry_ignores_late_listing() {
    let mut state = KnowledgeSelection::default();
    state.restore("tenant", "one", vec!["a".into()]);
    let late = state.begin_refresh();
    let retry = state.begin_refresh();
    assert_eq!(state.finish_refresh(&retry, None), KnowledgeRefresh::Failed);
    assert_eq!(state.finish_refresh(&late, Some(vec![])), KnowledgeRefresh::Stale);
    assert!(state.refresh_failed);
    assert!(state.is_selected("a"));
    let next = state.begin_refresh();
    assert_eq!(state.finish_refresh(&next, Some(vec![])), KnowledgeRefresh::Updated(vec!["a".into()]));
}
