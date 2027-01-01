#[test]
fn bottom_bar_maps_session_tabs_to_host_actions() {
    let source = include_str!("mod.rs");
    assert!(!source.contains("goal_btn"));
    assert!(!source.contains("agent_tab_btn"));
    assert!(include_str!("model_popover.rs").contains("agents.panel("));
    for tab in ["Tools", "Skills"] {
        assert!(source.contains(&format!("SessionToolSelectorTab::{tab}")));
        assert!(source.contains("OpenSessionToolSelectorTab"));
    }
    assert!(!source.contains("\"会话控制\""));
}

#[test]
fn main_composer_uses_compact_pickers_with_an_agent_configuration_button() {
    use crate::app::components::chat_panel::tool_selector::session_tool_selector_popover;
    use crate::app::state::SessionToolSelectorTab;
    use crate::app::{App, Message};
    use iced::advanced::widget::Tree;
    use iced::widget::{button, text};
    use iced::{Element, Length};

    let app = App::new().0;
    let button: Element<'_, Message> = button(text("配置智能体")).into();
    let button_tree = Tree::new(button.as_widget());
    for tab in [
        SessionToolSelectorTab::Agent,
        SessionToolSelectorTab::Tools,
        SessionToolSelectorTab::Skills,
    ] {
        let popover = session_tool_selector_popover(&app, tab);
        assert_eq!(popover.as_widget().size().width, Length::Fixed(326.0));
        let tree = Tree::new(popover.as_widget());
        assert_eq!(tree.children.len(), 2);
        if tab == SessionToolSelectorTab::Agent {
            assert_eq!(tree.children[0].tag, button_tree.tag);
            assert_eq!(tree.children[1].children.len(), 2);
        } else {
            assert_ne!(tree.children[0].tag, button_tree.tag);
        }
    }
}
