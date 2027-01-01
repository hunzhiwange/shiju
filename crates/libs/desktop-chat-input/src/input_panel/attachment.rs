use std::borrow::Cow;
use std::path::Path;

use config_tools::MAX_MULTIMODAL_IMAGES;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::image::{Handle as ImageHandle, Image};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::tooltip::Position;
use iced::widget::{Space, button, container, row, scrollable, text, tooltip};
use iced::{Color, ContentFit, Element, Length, Theme};

use desktop_assets::assets::Icon;
use super::composer_icons::ComposerIcon;
use super::icons::icon_svg;
use super::surface_styles::{BOTTOM_BAR_ICON_BUTTON_SIZE, BOTTOM_BAR_ICON_SIZE};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use desktop_ui_controls::selectable_text::markdown_links::{
    LinkTarget, is_raster_image_path as is_supported_image_attachment,
};
use desktop_i18n::I18n;

mod add_icon;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Pick,
    PreviewImage { path: String, index: usize },
    Remove(String),
}

const ATTACH_BUTTON_SIZE: f32 = BOTTOM_BAR_ICON_BUTTON_SIZE;
const ATTACHMENT_NAME_MAX_CHARS: usize = 20;
const ATTACHMENT_NAME_ELLIPSIS: &str = "...";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachmentDisplayKind {
    Image,
    Document,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentDisplayItem {
    pub path: String,
    pub display_name: Option<String>,
    pub kind: AttachmentDisplayKind,
}

impl AttachmentDisplayItem {
    pub fn from_local_path(path: impl Into<String>) -> Self {
        let path = path.into();
        let kind = if is_supported_image_attachment(&path) {
            AttachmentDisplayKind::Image
        } else {
            AttachmentDisplayKind::Document
        };
        Self { path, display_name: None, kind }
    }

    pub(super) fn name(&self) -> &str {
        self.display_name.as_deref().or_else(|| {
            Path::new(&self.path).file_name().and_then(std::ffi::OsStr::to_str)
        }).unwrap_or(&self.path)
    }

    pub(super) fn preview_path(&self) -> Option<&str> {
        (cfg!(not(target_arch = "wasm32")) && self.kind == AttachmentDisplayKind::Image)
            .then_some(self.path.as_str())
    }
}

fn chip_style(theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(iced::Background::Color(theme.palette().text.scale_alpha(0.06))),
        border: iced::Border { radius: 12.0.into(), ..iced::Border::default() },
        text_color: Some(theme.palette().text),
        ..Default::default()
    }
}

fn chip_thumb_style(theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(iced::Background::Color(theme.palette().primary.scale_alpha(0.12))),
        border: iced::Border { radius: 8.0.into(), ..iced::Border::default() },
        ..Default::default()
    }
}

fn chip_close_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let background = match status {
        iced::widget::button::Status::Hovered => Some(iced::Background::Color(
            theme.extended_palette().background.strong.color.scale_alpha(0.42),
        )),
        _ => None,
    };

    iced::widget::button::Style {
        background,
        border: iced::Border { radius: 999.0.into(), width: 0.0, color: Color::TRANSPARENT },
        text_color: theme.palette().text.scale_alpha(0.78),
        ..Default::default()
    }
}

pub fn attachment_button(
    i18n: I18n, files: &[String], max_images: usize, max_image_size_mb: usize,
    button_style: fn(&Theme, iced::widget::button::Status, bool) -> iced::widget::button::Style,
) -> Element<'static, Message> {
    attachment_trigger(i18n, files, max_images, max_image_size_mb, button_style, None, Message::Pick)
}

pub fn composer_add_button<'a, M: Clone + 'a>(
    expanded: bool,
    button_style: fn(&Theme, button::Status, bool) -> button::Style,
    on_press: M,
) -> button::Button<'a, M> {
    button(
        container(Element::new(add_icon::AddIcon::new(expanded)))
            .width(Length::Fixed(ATTACH_BUTTON_SIZE))
            .height(Length::Fixed(ATTACH_BUTTON_SIZE))
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .padding(0)
    .style(move |theme: &Theme, status| button_style(theme, status, true))
    .on_press(on_press)
}

pub fn composer_add_trigger<'a, M: Clone + 'a>(
    open: bool,
    button_style: fn(&Theme, button::Status, bool) -> button::Style,
    on_press: M,
    hint: Element<'a, M>,
) -> Element<'a, M> {
    let button = composer_add_button(open, button_style, on_press);
    if open {
        tooltip(button, Space::new().width(0).height(0), Position::Top)
            .padding(0)
            .style(|_| iced::widget::container::Style::default())
            .into()
    } else {
        tooltip(button, hint, Position::Top).into()
    }
}

pub fn reference_trigger<'a, M: Clone + 'a>(
    i18n: I18n,
    open: bool,
    on_press: M,
) -> Element<'a, M> {
    let hint = container(text(i18n.__("添加引用")).size(12).color(Color::WHITE))
        .style(tooltip_dark_style)
        .padding([6, 8]);
    composer_add_trigger(open, super::surface_styles::round_icon_button_style, on_press, hint.into())
}

pub fn menu_row<'a, M: Clone + 'a>(
    i18n: I18n,
    icon: ComposerIcon,
    label: &'static str,
    selected: bool,
    submenu: bool,
    action: M,
) -> button::Button<'a, M> {
    let mut content = row![icon.svg(17.0), text(i18n.__(label)).size(13).width(Length::Fill)]
        .spacing(10)
        .align_y(iced::Alignment::Center);
    if submenu {
        content = content.push(icon_svg(Icon::ChevronRight, 11.0).style(|theme: &Theme, _| {
            iced::widget::svg::Style { color: Some(theme.palette().text.scale_alpha(0.56)) }
        }));
    }
    button(content)
        .width(Length::Fill)
        .padding([8, 10])
        .style(move |theme, status| {
            super::surface_styles::selectable_list_button_style(theme, status, selected)
        })
        .on_press(action)
}

pub fn selection_menu<'a, M: Clone + 'a, K: Copy + PartialEq>(
    i18n: I18n,
    entries: impl IntoIterator<Item = (K, ComposerIcon, &'static str)>,
    selected: Option<K>,
    select: impl Fn(K) -> M,
    submenu: impl Fn(K) -> Element<'a, M>,
    footer: Option<Element<'a, M>>,
) -> Element<'a, M> {
    use desktop_ui_controls::overlays::SideOverlay;
    use iced::widget::{column, mouse_area};

    let mut categories = column![].spacing(3);
    for (item, icon, label) in entries {
        let event = select(item);
        let active = selected == Some(item);
        let trigger =
            mouse_area(menu_row(i18n, icon, label, active, true, event.clone())).on_enter(event);
        if active {
            categories =
                categories.push(SideOverlay::new(trigger, submenu(item)).show(true).gap(9.0));
        } else {
            categories = categories.push(trigger);
        }
    }
    container(categories.extend(footer))
        .padding(7)
        .width(Length::Fixed(184.0))
        .style(super::surface_styles::popover_style)
        .into()
}

pub fn attachment_trigger<M: Clone + 'static>(
    i18n: I18n,
    files: &[String],
    max_images: usize,
    max_image_size_mb: usize,
    button_style: fn(&Theme, button::Status, bool) -> button::Style,
    expanded: Option<bool>,
    on_press: M,
) -> Element<'static, M> {
    let image_count = files.iter().filter(|path| is_supported_image_attachment(path)).count();
    let max_images = max_images.clamp(1, MAX_MULTIMODAL_IMAGES);

    let expanded_now = expanded == Some(true);
    let attach_tip = container(
        iced::widget::column![
            text(i18n.__(if expanded.is_some() { "添加文件、专家或技能" } else { "附件" }))
                .size(12)
                .style(|_theme: &Theme| iced::widget::text::Style { color: Some(Color::WHITE) }),
            text(
                desktop_i18n::__!(
                    i18n,
                    "本地文件或截图粘贴，已选 %u 个，图片 %u/%u，单张最多 %u MB",
                    files.len(),
                    image_count,
                    max_images,
                    max_image_size_mb.clamp(1, 20)
                )
                .expect("valid attachment count template")
            )
            .size(11)
            .style(|_theme: &Theme| iced::widget::text::Style {
                color: Some(Color::WHITE.scale_alpha(0.78)),
            }),
        ]
        .spacing(2),
    )
    .style(tooltip_dark_style)
    .padding([6, 8]);

    composer_add_trigger(expanded_now, button_style, on_press, attach_tip.into())
}

pub(super) fn attachment_thumbnail<Message: 'static>(
    path: String,
    kind: AttachmentDisplayKind,
) -> Element<'static, Message> {
    thumbnail(&path, kind, None, 28.0, 28.0, ContentFit::Cover)
}

fn thumbnail<Message: 'static>(
    path: &str,
    kind: AttachmentDisplayKind,
    handle: Option<ImageHandle>,
    width: f32,
    height: f32,
    fit: ContentFit,
) -> Element<'static, Message> {
    let handle = handle.or_else(|| {
        (kind == AttachmentDisplayKind::Image
            && !path.starts_with("data:")
            && Path::new(path).is_file())
        .then(|| ImageHandle::from_path(path))
    });
    match handle {
        Some(handle) => container(
            Image::new(handle)
                .width(width)
                .height(height)
                .border_radius(8.0)
                .content_fit(fit),
        )
        .width(width)
        .height(height)
        .style(chip_thumb_style)
        .into(),
        None => {
            let icon = match kind {
                AttachmentDisplayKind::Image => Icon::Image,
                AttachmentDisplayKind::Document => Icon::FileText,
            };
            container(icon_svg(icon, BOTTOM_BAR_ICON_SIZE))
                .width(width)
                .height(height)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center)
                .style(chip_thumb_style)
                .into()
        }
    }
}

fn split_attachment_name_extension(name: &str) -> Option<(&str, &str)> {
    let dot_index = name.rfind('.')?;
    if dot_index == 0 || dot_index + 1 >= name.len() {
        return None;
    }

    Some((&name[..dot_index], &name[dot_index..]))
}

fn truncate_attachment_name_middle(name: &str, max_chars: usize) -> String {
    let total_chars = name.chars().count();
    if total_chars <= max_chars {
        return name.to_string();
    }

    let ellipsis_chars = ATTACHMENT_NAME_ELLIPSIS.chars().count();
    if max_chars <= ellipsis_chars {
        return name.chars().take(max_chars).collect();
    }

    let available_chars = max_chars - ellipsis_chars;
    let max_tail_chars = available_chars.saturating_sub(2);
    let tail_chars = split_attachment_name_extension(name)
        .map(|(stem, extension)| {
            let extension_chars = extension.chars().count();
            let desired_tail_chars = extension_chars + stem.chars().count().min(3);
            desired_tail_chars.max(extension_chars).min(max_tail_chars)
        })
        .filter(|tail_chars| *tail_chars > 0)
        .unwrap_or(available_chars / 2);
    let head_chars = available_chars.saturating_sub(tail_chars);

    let head = name.chars().take(head_chars).collect::<String>();
    let tail = name.chars().skip(total_chars.saturating_sub(tail_chars)).collect::<String>();

    format!("{head}{ATTACHMENT_NAME_ELLIPSIS}{tail}")
}

fn attachment_chip(
    i18n: I18n,
    item: AttachmentDisplayItem,
    index: usize,
    remove_message: Option<Message>,
    display: Option<ImageHandle>,
) -> Element<'static, Message> {
    let action = item.preview_path().map(|path| Message::PreviewImage { path: path.into(), index });
    let name = if item.path.starts_with("data:") {
        i18n.__("图片").to_owned()
    } else {
        truncate_attachment_name_middle(item.name(), ATTACHMENT_NAME_MAX_CHARS)
    };
    let AttachmentDisplayItem { path, kind, .. } = item;
    let label = match kind {
        AttachmentDisplayKind::Image => "图片",
        AttachmentDisplayKind::Document => "文件",
    };
    let has_remove = remove_message.is_some();
    let fill: Element<'static, Message> = if kind == AttachmentDisplayKind::Image && !has_remove {
        thumbnail(&path, kind, display, 112.0, 78.0, ContentFit::Contain)
    } else {
        row![
            thumbnail(&path, kind, display, 28.0, 28.0, ContentFit::Cover),
            text(i18n.__(label)).size(11).style(|theme: &Theme| iced::widget::text::Style {
                color: Some(theme.palette().text.scale_alpha(0.65)),
            }),
            text(name).size(12),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into()
    };
    let fill: Element<'static, Message> = if let Some(action) = action {
        button(fill)
            .padding([5, 8])
            .style(|theme, status| {
                let mut style = chip_close_style(theme, status);
                style.border.radius = 12.0.into();
                style
            })
            .on_press(action)
            .into()
    } else {
        container(fill).padding([5, 8]).into()
    };
    let mut chip_row = row![fill].align_y(iced::Alignment::Center);

    if let Some(remove_message) = remove_message {
        let remove = button(
            container(icon_svg(Icon::X, 12.0))
                .width(Length::Fixed(16.0))
                .height(Length::Fixed(16.0))
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center),
        )
        .padding(0)
        .style(chip_close_style)
        .on_press(remove_message);
        chip_row = chip_row.push(remove);
    }

    let content = container(chip_row)
        .padding(iced::Padding::ZERO.right(if has_remove { 4 } else { 0 }))
        .style(chip_style);

    let tip = container(
        text(if path.starts_with("data:") { i18n.__("预览图片").to_owned() } else { path })
            .size(12)
            .wrapping(text::Wrapping::WordOrGlyph)
            .style(|_theme: &Theme| iced::widget::text::Style { color: Some(Color::WHITE) }),
    )
    .style(tooltip_dark_style)
    .max_width(360)
    .padding([6, 8]);

    tooltip(content, tip, Position::Top).gap(6).snap_within_viewport(true).into()
}

#[derive(Clone, Debug)]
pub enum PreviewEvent {
    Chip(Message),
    FileMenu(desktop_chat_tools::card_input::FileMenuRequest),
    PlayVideo(String),
}

pub fn attachment_preview_strip(
    i18n: I18n,
    items: Vec<AttachmentDisplayItem>,
    display: impl Fn(&str, usize) -> Option<ImageHandle>,
    video: impl Fn(&str) -> bool,
) -> Element<'static, PreviewEvent> {
    if items.is_empty() {
        return Space::new().height(Length::Fixed(0.0)).into();
    }

    let mut chips = row![].spacing(8).align_y(iced::Alignment::Center);
    for (index, item) in items.into_iter().enumerate() {
        let handle = item.preview_path().and_then(|path| display(path, index));
        let target = LinkTarget::parse(&item.path);
        let chip = if video(&item.path) {
            let name = truncate_attachment_name_middle(item.name(), ATTACHMENT_NAME_MAX_CHARS);
            button(text(format!("{} {name}", i18n.__("播放"))).size(12))
                .padding([5, 8])
                .style(chip_close_style)
                .on_press(PreviewEvent::PlayVideo(item.path))
                .into()
        } else {
            attachment_chip(i18n, item, index, None, handle).map(PreviewEvent::Chip)
        };
        chips = chips.push(match target {
            Some(LinkTarget::File(path)) => desktop_chat_tools::card_input::file_menu_area(
                chip, path, PreviewEvent::FileMenu,
            ),
            _ => chip,
        });
    }

    scrollable(chips)
        .direction(Direction::Horizontal(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Shrink)
        .into()
}

#[cfg(test)]
#[path = "attachment_tests.rs"]
mod tests;

fn normalize_attachment_text(content: &str) -> Cow<'_, str> {
    let trimmed = content.trim();
    if !trimmed.contains("\r\n") && trimmed.lines().all(|line| line.len() == line.trim_end().len())
    {
        return Cow::Borrowed(trimmed);
    }
    let mut normalized = String::with_capacity(trimmed.len());
    for (index, line) in trimmed.lines().enumerate() {
        if index != 0 {
            normalized.push('\n');
        }
        normalized.push_str(line.trim_end());
    }
    Cow::Owned(normalized)
}

pub fn parse_attachment_markers(
    content: &str,
) -> (Cow<'_, str>, Vec<AttachmentDisplayItem>) {
    if !content.contains('[')
        || !(content.contains("IMAGE:")
            || content.contains("DOCUMENT:")
            || content.contains("Document:"))
    {
        return (normalize_attachment_text(content), Vec::new());
    }
    let mut attachments = Vec::new();
    let mut cleaned = String::with_capacity(content.len());
    let mut cursor = 0usize;

    while cursor < content.len() {
        let remaining = &content[cursor..];
        let Some(rel_start) = remaining.find('[') else {
            cleaned.push_str(remaining);
            break;
        };

        let start = cursor + rel_start;
        cleaned.push_str(&content[cursor..start]);

        let marker_start = start + 1;
        let Some(rel_end) = content[marker_start..].find(']') else {
            cleaned.push_str(&content[start..]);
            break;
        };

        let marker_end = marker_start + rel_end;
        let marker = content[marker_start..marker_end].trim();

        if let Some(path) = marker.strip_prefix("IMAGE:").map(str::trim)
            && !path.is_empty() {
                attachments.push(AttachmentDisplayItem {
                    path: path.to_string(),
                    display_name: None,
                    kind: AttachmentDisplayKind::Image,
                });
                cursor = marker_end + 1;
                continue;
            }

        if let Some(path) = marker.strip_prefix("DOCUMENT:").map(str::trim)
            && !path.is_empty() {
                attachments.push(AttachmentDisplayItem {
                    path: path.to_string(),
                    display_name: None,
                    kind: AttachmentDisplayKind::Document,
                });
                cursor = marker_end + 1;
                continue;
            }

        if let Some(name) = marker.strip_prefix("Document:").map(str::trim) {
            let mut path_cursor = marker_end + 1;
            while path_cursor < content.len() {
                let ch = content[path_cursor..].chars().next().unwrap_or('\n');
                if !ch.is_whitespace() || ch == '\n' || ch == '\r' {
                    break;
                }
                path_cursor += ch.len_utf8();
            }

            let path_start = path_cursor;
            while path_cursor < content.len() {
                let ch = content[path_cursor..].chars().next().unwrap_or('\n');
                if ch == '\n' || ch == '\r' {
                    break;
                }
                path_cursor += ch.len_utf8();
            }

            let path = content[path_start..path_cursor].trim();
            if !path.is_empty() {
                attachments.push(AttachmentDisplayItem {
                    path: path.to_string(),
                    display_name: (!name.is_empty()).then(|| name.to_string()),
                    kind: AttachmentDisplayKind::Document,
                });
                cursor = path_cursor;
                continue;
            }
        }

        cleaned.push_str(&content[start..=marker_end]);
        cursor = marker_end + 1;
    }

    if attachments.is_empty() {
        return (normalize_attachment_text(content), attachments);
    }
    (Cow::Owned(normalize_attachment_text(&cleaned).into_owned()), attachments)
}

pub fn attachment_strip(i18n: I18n, files: &[String]) -> Element<'static, Message> {
    if files.is_empty() {
        return Space::new().height(Length::Fixed(0.0)).into();
    }

    let mut chips = row![].spacing(8).align_y(iced::Alignment::Center);
    for (index, path) in files.iter().enumerate() {
        let item = AttachmentDisplayItem::from_local_path(path.clone());
        chips = chips.push(attachment_chip(
            i18n,
            item,
            index,
            Some(Message::Remove(path.to_string())),
            None,
        ));
    }

    scrollable(chips)
        .direction(Direction::Horizontal(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Shrink)
        .into()
}
