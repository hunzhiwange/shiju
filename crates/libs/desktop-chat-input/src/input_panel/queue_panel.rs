use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::svg;
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};

use super::attachment::{AttachmentDisplayItem, AttachmentDisplayKind, attachment_thumbnail};
use super::icons::icon_svg;
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::single_line_label::SingleLineLabel;

use super::slice_message::Message;

use super::slice_message::dark_tooltip_content;
use super::styles::{self, square_icon_button_style};

const MAX_QUEUE_PANEL_HEIGHT: f32 = 120.0;
const QUEUE_SCROLLBAR_WIDTH: u32 = 4;
const MAX_QUEUE_LABEL_CHARS: usize = 42;
const QUEUE_ACTION_BUTTON_SIZE: f32 = 22.0;
const QUEUE_CONTENT_TOOLTIP_MAX_WIDTH: f32 = 360.0;
const ATTACHMENT_PREVIEW_SLOTS: usize = 2;
const MAX_OVERFLOW_NAMES: usize = 6;

pub fn is_dark_theme(theme: &Theme) -> bool {
    theme.palette().background.r + theme.palette().background.g + theme.palette().background.b < 1.5
}

pub fn queue_item_style(theme: &Theme, is_next: bool) -> iced::widget::container::Style {
    let palette = theme.palette();
    let background = if is_next {
        palette.primary.scale_alpha(if is_dark_theme(theme) { 0.18 } else { 0.12 })
    } else {
        palette.text.scale_alpha(0.045)
    };
    iced::widget::container::Style {
        background: Some(Background::Color(background)),
        border: Border { radius: 10.0.into(), ..Border::default() },
        ..Default::default()
    }
}

pub fn queue_panel_style(theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(theme.palette().text.scale_alpha(0.045))),
        border: Border { radius: 14.0.into(), ..Border::default() },
        ..Default::default()
    }
}

pub fn queue_item_label(query: &str) -> String {
    let label = query.lines().next().unwrap_or("").trim();

    if label.chars().count() > MAX_QUEUE_LABEL_CHARS {
        format!("{}…", label.chars().take(MAX_QUEUE_LABEL_CHARS).collect::<String>())
    } else {
        label.to_string()
    }
}

fn queue_content_tooltip(query: String) -> Element<'static, Message> {
    container(
        text(query)
            .size(12)
            .style(|_theme: &Theme| iced::widget::text::Style { color: Some(Color::WHITE) }),
    )
    .style(styles::tooltip_dark_style)
    .padding([6, 8])
    .max_width(QUEUE_CONTENT_TOOLTIP_MAX_WIDTH)
    .into()
}

fn attachment_count(i18n: I18n, attachments: &[AttachmentDisplayItem]) -> String {
    let key = if attachments.iter().all(|item| item.kind == AttachmentDisplayKind::Image) {
        "%u 张图片"
    } else {
        "%u 个附件"
    };
    i18n.format(key, &[attachments.len().into()]).expect("valid queue attachment count")
}

pub(super) fn queue_preview_label(i18n: I18n, item: &QueuePreview) -> String {
    if !item.query.trim().is_empty() || item.attachments.is_empty() {
        return queue_item_label(&item.query);
    }
    match item.attachments.as_slice() {
        [image] if image.kind == AttachmentDisplayKind::Image => i18n.__("图片").to_owned(),
        [file] => file.name().to_owned(),
        attachments => attachment_count(i18n, attachments),
    }
}

pub(super) fn queue_attachment_previews(
    i18n: I18n,
    attachments: &[AttachmentDisplayItem],
    created_ms: u64,
) -> Option<Element<'static, Message>> {
    if attachments.is_empty() {
        return None;
    }
    let thumbnail_count = if attachments.len() > ATTACHMENT_PREVIEW_SLOTS {
        ATTACHMENT_PREVIEW_SLOTS - 1
    } else {
        attachments.len()
    };
    let (visible, hidden) = attachments.split_at(thumbnail_count);
    let mut previews = row![].spacing(4).align_y(Alignment::Center);
    for attachment in visible {
        let thumb = attachment_thumbnail(attachment.path.clone(), attachment.kind.clone());
        let thumb: Element<'static, Message> = if let Some(path) = attachment.preview_path() {
            button(thumb)
                .padding(0)
                .style(|theme, status| square_icon_button_style(theme, status, true))
                .on_press(Message::QueueImagePreview { path: path.into(), created_ms })
                .into()
        } else {
            thumb
        };
        previews = previews.push(
            Tooltip::new(
                thumb,
                queue_content_tooltip(attachment.name().to_owned()),
                TooltipPosition::Top,
            )
            .gap(5.0),
        );
    }
    if !hidden.is_empty() {
        let mut summary = attachment_count(i18n, attachments);
        for attachment in hidden.iter().take(MAX_OVERFLOW_NAMES) {
            summary.push('\n');
            summary.extend(
                attachment
                    .name()
                    .chars()
                    .take(96)
                    .map(|character| if character.is_control() { ' ' } else { character }),
            );
        }
        if hidden.len() > MAX_OVERFLOW_NAMES {
            summary.push_str(&format!("\n+{}", hidden.len() - MAX_OVERFLOW_NAMES));
        }
        let count = container(text(format!("+{}", hidden.len())).size(11))
            .padding([0, 6])
            .center_y(28.0)
            .style(|theme: &Theme| iced::widget::container::Style {
                background: Some(theme.palette().text.scale_alpha(0.08).into()),
                border: Border::default().rounded(8.0),
                ..Default::default()
            });
        previews = previews.push(
            Tooltip::new(count, queue_content_tooltip(summary), TooltipPosition::Top).gap(5.0),
        );
    }
    Some(previews.into())
}

pub fn queue_move_availability(index: usize, queue_len: usize) -> (bool, bool) {
    if index >= queue_len {
        return (false, false);
    }
    (index > 0, index + 1 < queue_len)
}

fn queue_action_button(
    icon: Icon,
    tooltip_label: &'static str,
    action: Option<Message>,
) -> Element<'static, Message> {
    let enabled = action.is_some();
    let button_content = container(icon_svg(icon, 12.0))
        .width(Length::Fixed(QUEUE_ACTION_BUTTON_SIZE))
        .height(Length::Fixed(QUEUE_ACTION_BUTTON_SIZE))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center);
    let mut action_button = button(button_content)
        .padding(0)
        .style(move |theme: &Theme, status| square_icon_button_style(theme, status, enabled));
    if let Some(action) = action {
        action_button = action_button.on_press(action);
    }

    Tooltip::new(action_button, dark_tooltip_content(tooltip_label), TooltipPosition::Top)
        .gap(4.0)
        .into()
}

pub fn queue_panel(
    i18n: I18n,
    queue: Vec<QueuePreview>,
    is_requesting: bool,
) -> Element<'static, Message> {
    let mut queue_items = column![].spacing(4);

    for (i, item) in queue.iter().enumerate() {
        let is_next = is_requesting && i == 0;
        let is_guide = item.is_guide;

        let status_icon = if is_guide {
            Icon::ChatTextFill
        } else if is_next {
            Icon::ChevronUp
        } else {
            Icon::Circle
        };
        let status_color = if is_guide || is_next {
            Color::from_rgba8(32, 118, 255, 1.0)
        } else {
            Color::from_rgba8(136, 142, 152, 1.0)
        };

        let status = icon_svg(status_icon, 13.0)
            .style(move |_theme: &Theme, _| svg::Style { color: Some(status_color) });

        let title = SingleLineLabel::new(queue_preview_label(i18n, item), 13.0);
        let info: Element<'static, Message> = if item.query.trim().is_empty() {
            title.into()
        } else {
            Tooltip::new(title, queue_content_tooltip(item.query.clone()), TooltipPosition::Right)
                .gap(8.0)
                .into()
        };
        let (can_move_up, can_move_down) = queue_move_availability(i, queue.len());
        let guide_button = queue_action_button(
            Icon::ChatTextFill,
            i18n.__("立即引导"),
            Some(Message::QueueGuide(i)),
        );
        let edit_button =
            queue_action_button(Icon::Pencil, i18n.__("再次编辑文字"), Some(Message::QueueEdit(i)));
        let copy_button =
            queue_action_button(Icon::Copy, i18n.__("复制"), Some(Message::QueueCopy(i)));
        let move_up_button = queue_action_button(
            Icon::ArrowUp,
            i18n.__("上移"),
            can_move_up.then_some(Message::QueueUp(i)),
        );
        let move_down_button = queue_action_button(
            Icon::ArrowDown,
            i18n.__("下移"),
            can_move_down.then_some(Message::QueueDown(i)),
        );
        let remove_button =
            queue_action_button(Icon::Trash, i18n.__("删除"), Some(Message::QueueRemove(i)));
        let actions = row![
            guide_button,
            edit_button,
            copy_button,
            move_up_button,
            move_down_button,
            remove_button
        ]
        .spacing(3)
        .align_y(Alignment::Center);

        let mut row = row![status].spacing(8).align_y(Alignment::Center);
        if let Some(previews) = queue_attachment_previews(i18n, &item.attachments, item.created_ms) {
            row = row.push(previews);
        }
        let row = row.push(info).push(actions);

        let item_card = container(row)
            .padding([5, 10])
            .width(Length::Fill)
            .style(move |theme: &Theme| queue_item_style(theme, is_next));

        queue_items = queue_items.push(item_card);
    }

    let queue_list = scrollable(
        container(queue_items).width(Length::Fill).padding(iced::Padding::ZERO.right(7)),
    )
    .width(Length::Fill)
    .direction(Direction::Vertical(
        Scrollbar::new().width(QUEUE_SCROLLBAR_WIDTH).scroller_width(QUEUE_SCROLLBAR_WIDTH),
    ))
    .height(Length::Shrink);

    container(queue_list)
        .width(Length::Fill)
        .max_height(MAX_QUEUE_PANEL_HEIGHT)
        .padding(iced::Padding { top: 8.0, right: 12.0, bottom: 8.0, left: 12.0 })
        .style(queue_panel_style)
        .into()
}

pub struct QueuePreview {
    pub query: String,
    pub created_ms: u64,
    pub is_guide: bool,
    pub attachments: Vec<AttachmentDisplayItem>,
}
