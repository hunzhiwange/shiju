use iced::widget::Space;

use super::{Event, with_custom_section_modal};
use crate::views::project::components::custom_sections::{
    CustomSectionModalMode, CustomSectionModalState,
};

#[test]
fn custom_section_modal_builds_create_rename_and_archive_confirm_states() {
    let root = || Space::new().into();
    let passthrough = with_custom_section_modal(
        None,
        config_ui::DesktopLocale::SimplifiedChinese,
        |event| event,
        root(),
    );
    std::hint::black_box(passthrough);

    for locale in [
        config_ui::DesktopLocale::SimplifiedChinese,
        config_ui::DesktopLocale::TraditionalChinese,
        config_ui::DesktopLocale::English,
    ] {
        for (mode, name) in [
            (CustomSectionModalMode::Create { assign_to: None }, ""),
            (CustomSectionModalMode::Create { assign_to: None }, "你好222"),
            (CustomSectionModalMode::Rename { section_id: "sec-1".into() }, "新名称"),
            (
                CustomSectionModalMode::ArchiveChats {
                    section_id: "sec-1".into(),
                    chat_count: 1,
                    project_path: None,
                },
                "高级分区",
            ),
            (
                CustomSectionModalMode::ArchiveChats {
                    section_id: "sec-1".into(),
                    chat_count: 3,
                    project_path: None,
                },
                "高级分区",
            ),
        ] {
            let state = CustomSectionModalState { mode, name: name.into() };
            let modal = with_custom_section_modal(
                Some(&state),
                locale,
                |event: Event| event,
                root(),
            );
            std::hint::black_box(modal);
        }
    }
}
