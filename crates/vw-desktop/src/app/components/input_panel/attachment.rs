#[cfg(not(target_arch = "wasm32"))]
use crate::app::skill_hub::ExpertHubSection;
use crate::app::{App, Message, message};
use desktop_chat_input::input_panel::attachment as shared;
use desktop_chat_input::input_panel::attachment::menu_row;
use desktop_chat_input::input_panel::composer::Picker;
use desktop_chat_input::popovers::FileMenuSection;
use desktop_chat_tools::state::SessionToolSelectorTab;
use desktop_ui_controls::composer_icons::ComposerIcon;
use desktop_ui_controls::system_settings_common::settings_divider;
use iced::widget::{Space, column, container, mouse_area, text_editor};
use iced::{Element, Length};
pub(crate) use shared::{AttachmentDisplayItem, parse_attachment_markers};

#[cfg(not(target_arch = "wasm32"))]
fn image_edit_reference(
    app: &App,
    local_reference: Option<&str>,
) -> Element<'static, Message> {
    use crate::app::chat_image_preview::{self, Source};
    use crate::app::message::chat::media_jobs::{self, Event};
    use desktop_chat_input::input_panel::media_shortcuts::media_operation_badge;
    use desktop_ui_controls::system_settings_common::{
        rounded_action_btn_style, settings_muted_text_style,
    };
    use iced::widget::{button, image, row, text};
    use iced::{Alignment, Border};
    use vw_gateway_client::media::MediaOperation;

    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let edit = media_jobs::image_edit_draft(app);
    let reference = if let Some(edit) = edit {
        media_jobs::image_edit_preview(app, edit)
    } else {
        local_reference.map(|path| {
            let handle = std::path::Path::new(path).is_file()
                .then(|| image::Handle::from_path(path.to_owned()));
            (Source::Draft(path.to_owned()), handle)
        })
    };
    let action = |label, message| {
        button(text(i18n.__(label).to_owned()).size(13))
            .padding([4, 8])
            .style(rounded_action_btn_style)
            .on_press(message)
    };
    let has_reference = edit.is_some() || local_reference.is_some();
    let mut controls = row![
        media_operation_badge(MediaOperation::ImageEdit),
        text(i18n.__(if has_reference { "参考图" } else { "改图" }).to_owned())
            .size(13).style(settings_muted_text_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some(path) = local_reference {
        controls = controls.push(action(
            "移除",
            Message::Project(Box::new(message::ProjectMessage::RemoveAttachedFile(path.to_owned()))),
        ));
    } else if !has_reference {
        controls = controls.push(action("选择图片", media_jobs::message(Event::PickEditImage)));
    }
    controls = controls.push(action(
        if edit.is_some() { "移除" } else { "取消" },
        media_jobs::message(Event::ClearImageEdit),
    ));

    let mut card = column![controls].spacing(8);
    if let Some((source, handle)) = reference {
        let open = chat_image_preview::open(source);
        card = match handle {
            Some(handle) => card.push(chat_image_preview::inline_thumbnail(i18n, handle, open)),
            None => card.push(action("预览图片", open)),
        };
    }
    container(card)
        .padding([6, 8])
        .style(|theme: &iced::Theme| container::Style {
            background: Some(theme.palette().text.scale_alpha(0.045).into()),
            border: Border { radius: 10.0.into(), ..Border::default() },
            ..Default::default()
        })
        .into()
}

fn map_message(message: shared::Message, open: impl FnOnce(String, usize) -> Message) -> Message {
    match message {
        shared::Message::Pick => Message::Project(Box::new(message::ProjectMessage::AttachmentFilesPick)),
        shared::Message::PreviewImage { path, index } => open(path, index),
        shared::Message::Remove(path) => {
            Message::Project(Box::new(message::ProjectMessage::RemoveAttachedFile(path)))
        }
    }
}

fn open_draft_image(path: String, _: usize) -> Message {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use crate::app::chat_image_preview::{Source, open};
        open(Source::Draft(path))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path;
        Message::None
    }
}

pub fn attachment_button<'a>(
    app: &'a App, mobile: bool, files: &[String], expanded: bool,
) -> Element<'a, Message> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let max_images = app.multimodal_settings.max_images as usize;
    let max_image_size = app.multimodal_settings.max_image_size_mb as usize;
    if mobile {
        return shared::attachment_button(
            i18n,
            files,
            max_images,
            max_image_size,
            super::styles::round_icon_button_style,
        )
        .map(|event| map_message(event, open_draft_image));
    }

    let trigger = shared::attachment_trigger(
        i18n,
        files,
        max_images,
        max_image_size,
        super::styles::round_icon_button_style,
        Some(expanded),
        Message::View(Box::new(message::ViewMessage::ToggleFilePopover)),
    );
    let close = Message::View(Box::new(message::ViewMessage::CloseFilePopover));
    let menu = if expanded {
        attachment_menu(app, i18n, &close)
    } else {
        Space::new().into()
    };
    attachment_popover(trigger, menu, expanded, close)
}

pub(crate) fn attachment_popover<'a>(
    trigger: Element<'a, Message>,
    menu: Element<'a, Message>,
    expanded: bool,
    close: Message,
) -> Element<'a, Message> {
    Picker::new(expanded.then_some(menu), close).view(trigger)
}

fn attachment_menu(
    app: &App,
    i18n: crate::app::i18n::I18n,
    close: &Message,
) -> Element<'static, Message> {
    let select = |section| Message::View(Box::new(message::ViewMessage::SelectFileMenuSection(section)));
    let section = app.popover_visibility.file_section;
    let show_tools =
        app.current_session_runtime_ref().is_none_or(|runtime| runtime.acp_agent.is_none());
    #[cfg(not(target_arch = "wasm32"))]
    let connector = Some(iced::Element::from(mouse_area(menu_row(
        i18n,
        ComposerIcon::Connector,
        "管理连接器",
        false,
        false,
        close_then(close, Message::SkillHub(Box::new(message::SkillHubMessage::SelectSection(
            ExpertHubSection::Connectors,
        )))),
    )).on_enter(select(None))));
    #[cfg(target_arch = "wasm32")]
    let connector = None;
    attachment_categories(i18n, section, true, show_tools, select, |item| {
        section_menu(app, i18n, item, close)
    }, connector)
}

pub(crate) fn attachment_categories(
    i18n: crate::app::i18n::I18n,
    section: Option<FileMenuSection>,
    show_agent: bool,
    show_tools: bool,
    select: impl Fn(Option<FileMenuSection>) -> Message,
    submenu: impl Fn(FileMenuSection) -> Element<'static, Message>,
    footer: Option<Element<'static, Message>>,
) -> Element<'static, Message> {
    let choices = [
        (FileMenuSection::Files, ComposerIcon::Attachment, "添加文件"),
        (FileMenuSection::Experts, ComposerIcon::Expert, "专家"),
        (FileMenuSection::Agent, ComposerIcon::Agent, "智能体"),
        (FileMenuSection::Tools, ComposerIcon::Tools, "工具"),
        (FileMenuSection::Skills, ComposerIcon::Skill, "技能"),
    ]
    .into_iter()
    .filter(|(item, _, _)| match item {
        FileMenuSection::Tools => show_tools,
        FileMenuSection::Agent => show_agent,
        _ => true,
    });
    shared::selection_menu(i18n, choices, section, |item| select(Some(item)), submenu, footer)
}

fn close_then(close: &Message, action: Message) -> Message {
    Message::Batch(vec![close.clone(), action])
}

fn section_menu(
    app: &App,
    i18n: crate::app::i18n::I18n,
    section: FileMenuSection,
    close: &Message,
) -> Element<'static, Message> {
    let action = |icon, title, message| {
        menu_row(i18n, icon, title, false, false, close_then(close, message))
    };

    if section == FileMenuSection::Files {
        let mut items = column![action(
            ComposerIcon::Upload,
            "本地文件",
            Message::Project(Box::new(message::ProjectMessage::AttachmentFilesPick)),
        )]
        .spacing(3);
        if app.navigation_tabs.project_path.is_some() {
            let input = app
                .current_session_runtime_ref()
                .map_or(&app.session_state.input_editor, |runtime| &runtime.input_editor);
            let draft = input.text();
            let prefix =
                if draft.is_empty() || draft.ends_with(char::is_whitespace) { "@" } else { " @" };
            let mention = Message::Batch(vec![
                Message::Chat(Box::new(message::ChatMessage::InputEditorAction(text_editor::Action::Move(
                    text_editor::Motion::DocumentEnd,
                )))),
                Message::Chat(Box::new(message::ChatMessage::InputEditorAction(text_editor::Action::Edit(
                    text_editor::Edit::Paste(std::sync::Arc::new(prefix.to_owned())),
                )))),
            ]);
            items = items.push(action(ComposerIcon::Attachment, "引用项目文件", mention));
        }
        return container(items)
            .padding(7)
            .width(Length::Fixed(212.0))
            .style(super::styles::popover_style)
            .into();
    }

    let (tab, placeholder) = match section {
        FileMenuSection::Experts => (SessionToolSelectorTab::Skills, "搜索专家"),
        FileMenuSection::Agent => (SessionToolSelectorTab::Agent, "搜索智能体"),
        FileMenuSection::Tools => (SessionToolSelectorTab::Tools, "搜索工具"),
        FileMenuSection::Skills | FileMenuSection::Files => {
            (SessionToolSelectorTab::Skills, "搜索技能")
        }
    };
    let picker = crate::app::components::chat_panel::tool_selector::session_tool_selector_picker(
        app,
        tab,
        i18n.__(placeholder),
        section == FileMenuSection::Experts,
    );
    let mut items = column![picker].spacing(6);
    match section {
        #[cfg(not(target_arch = "wasm32"))]
        FileMenuSection::Experts => {
            items = items.push(settings_divider()).push(action(
                ComposerIcon::Expert,
                "浏览专家中心",
                Message::SkillHub(Box::new(message::SkillHubMessage::SelectSection(
                    ExpertHubSection::Experts,
                ))),
            ));
        }
        FileMenuSection::Agent => {
            items = items.push(settings_divider()).push(action(
                ComposerIcon::Agent,
                "配置智能体",
                Message::View(Box::new(message::ViewMessage::OpenAgentManagement(None))),
            ));
        }
        FileMenuSection::Skills => {
            items = items.push(settings_divider());
            #[cfg(not(target_arch = "wasm32"))]
            {
                items = items
                    .push(action(
                        ComposerIcon::Upload,
                        "从文件夹导入",
                        Message::Settings(Box::new(message::SettingsMessage::SkillsImportFolder)),
                    ))
                    .push(action(
                        ComposerIcon::Upload,
                        "从 ZIP 导入",
                        Message::Settings(Box::new(message::SettingsMessage::SkillsImportZip)),
                    ));
            }
            items = items.push(action(
                ComposerIcon::Skill,
                "技能管理",
                crate::app::components::system_settings_skills::open_message(),
            ));
        }
        #[cfg(target_arch = "wasm32")]
        FileMenuSection::Experts => {}
        FileMenuSection::Files | FileMenuSection::Tools => {}
    }
    container(items)
        .padding(8)
        .width(Length::Fixed(326.0))
        .style(super::styles::popover_style)
        .into()
}

pub(super) fn attachment_strip<'a>(
    app: &'a App, files: &[String], focused: bool,
) -> Option<Element<'a, Message>> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    #[cfg(not(target_arch = "wasm32"))]
    if focused && crate::app::message::chat::media_jobs::draft_operation(app)
        == Some(vw_gateway_client::media::MediaOperation::ImageEdit)
    {
        let local_reference = if crate::app::message::chat::media_jobs::image_edit_draft(app).is_none() {
            crate::app::message::chat::media_jobs::local_edit_images(files)
                .next().map(|(index, _)| index)
        } else {
            None
        };
        let reference = image_edit_reference(app, local_reference.map(|index| files[index].as_str()));
        let mut files = std::borrow::Cow::Borrowed(files);
        if let Some(index) = local_reference {
            files.to_mut().remove(index);
        }
        if files.is_empty() {
            return Some(reference);
        }
        let other_attachments =
            shared::attachment_strip(i18n, &files).map(|event| map_message(event, open_draft_image));
        return Some(column![reference, other_attachments].spacing(6).into());
    }
    (!files.is_empty()).then(|| {
        shared::attachment_strip(i18n, files).map(|event| map_message(event, open_draft_image))
    })
}
fn map_preview(
    event: shared::PreviewEvent,
    open: impl FnOnce(String, usize) -> Message,
    _sequence: u64,
) -> Message {
    match event {
        shared::PreviewEvent::Chip(event) => map_message(event, open),
        #[cfg(target_os = "macos")]
        shared::PreviewEvent::PlayVideo(path) => {
            use crate::app::chat_video::{self, Event, Source};
            Source::attachment(&path, _sequence)
                .map_or(Message::None, |source| chat_video::event(Event::Open(source)))
        }
        #[cfg(not(target_os = "macos"))]
        shared::PreviewEvent::PlayVideo(_) => Message::None,
        shared::PreviewEvent::FileMenu(request) => Message::Chat(Box::new(message::ChatMessage::OpenFileMenu(request))),
    }
}

pub(crate) fn attachment_preview_strip(
    app: &App,
    session_id: Option<&str>,
    sequence: u64,
    items: Vec<AttachmentDisplayItem>,
) -> Element<'static, Message> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    #[cfg(not(target_arch = "wasm32"))]
    {
        use crate::app::chat_image_preview::{Source, display_handle, open};
        #[cfg(target_os = "macos")]
        let video_enabled =
            session_id.is_some() && session_id == app.session_state.active_session_id.as_deref();
        #[cfg(target_os = "macos")]
        let video_source = |path: &str| {
            video_enabled
                .then(|| crate::app::chat_video::Source::attachment(path, sequence))
                .flatten()
        };
        #[cfg(target_os = "macos")]
        let player = items.iter()
            .filter_map(|item| video_source(&item.path))
            .find_map(|source| crate::app::chat_video::view(app, &source));
        let session_id = session_id.map(str::to_owned);
        let source =
            move |path, index| Source::attachment(path, session_id.as_deref(), sequence, index);
        let strip = shared::attachment_preview_strip(
            i18n,
            items,
            |path, index| display_handle(app, &source(path.to_owned(), index)),
            #[cfg(target_os = "macos")]
            |path| video_source(path).is_some(),
            #[cfg(not(target_os = "macos"))]
            |_| false,
        )
        .map(move |event| map_preview(event, |path, index| open(source(path, index)), sequence));
        #[cfg(target_os = "macos")]
        if let Some(player) = player {
            return column![strip, player].spacing(6).into();
        }
        strip
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = session_id;
        shared::attachment_preview_strip(i18n, items, |_, _| None, |_| false)
            .map(move |event| map_preview(event, |_, _| Message::None, sequence))
    }
}
